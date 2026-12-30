//! Lecture de l'état réseau de ce PC : connexions, programmes, signatures. Aucune écriture.

use std::collections::{HashMap, HashSet};
use std::ffi::c_void;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};
use std::os::windows::io::AsRawHandle;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::SystemTime;

use windows::core::{s, w, GUID, PCWSTR, PWSTR};
use windows::Win32::Foundation::{HANDLE, HWND};
use windows::Win32::NetworkManagement::Dns::*;
use windows::Win32::NetworkManagement::IpHelper::*;
use windows::Win32::Networking::WinSock::{AF_INET, AF_INET6};
use windows::Win32::Security::Cryptography::Catalog::*;
use windows::Win32::Security::Cryptography::{CertGetNameStringW, CERT_NAME_SIMPLE_DISPLAY_TYPE};
use windows::Win32::Security::WinTrust::*;
use windows::Win32::Storage::FileSystem::{GetFileVersionInfoSizeW, GetFileVersionInfoW, QueryDosDeviceW, VerQueryValueW};
use windows::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryExW, LOAD_LIBRARY_SEARCH_SYSTEM32};
use windows::Win32::System::Services::*;

#[derive(Clone, Debug, PartialEq)]
pub enum Etat {
    Ecoute,
    Etablie,
    Autre,
}

#[derive(Clone, Debug)]
pub struct Connexion {
    pub udp: bool,
    pub local: IpAddr,
    pub port: u16,
    pub distant: IpAddr,
    pub port_distant: u16,
    pub etat: Etat,
    pub pid: u32,
}

fn port(brut: u32) -> u16 {
    u16::from_be(brut as u16)
}
fn v4(brut: u32) -> IpAddr {
    IpAddr::V4(Ipv4Addr::from(brut.to_ne_bytes()))
}
fn v6(brut: [u8; 16]) -> IpAddr {
    IpAddr::V6(Ipv6Addr::from(brut))
}
fn etat_tcp(brut: u32) -> Etat {
    match brut {
        2 => Etat::Ecoute,
        5 => Etat::Etablie,
        _ => Etat::Autre,
    }
}

/// Appelle une fonction « table » de Windows et recopie ses lignes.
fn lire_table<L: Copy>(appel: impl Fn(Option<*mut c_void>, *mut u32) -> u32) -> Result<Vec<L>, String> {
    let mut taille = 0u32;
    appel(None, &mut taille);
    for _ in 0..5 {
        taille += 4096;
        let mut tampon = vec![0u32; taille as usize / 4 + 1];
        match appel(Some(tampon.as_mut_ptr().cast()), &mut taille) {
            0 => {
                let nombre = tampon[0] as usize;
                let debut = unsafe { tampon.as_ptr().add(1).cast::<L>() };
                return Ok((0..nombre).map(|i| unsafe { debut.add(i).read_unaligned() }).collect());
            }
            122 => continue,
            code => return Err(format!("Lecture des connexions impossible (code {code})")),
        }
    }
    Err("Lecture des connexions impossible".into())
}

pub fn connexions() -> Result<Vec<Connexion>, String> {
    let tcp = |famille: u32| {
        move |t: Option<*mut c_void>, n: *mut u32| unsafe {
            GetExtendedTcpTable(t, n, false, famille, TCP_TABLE_OWNER_PID_ALL, 0)
        }
    };
    let udp = |famille: u32| {
        move |t: Option<*mut c_void>, n: *mut u32| unsafe {
            GetExtendedUdpTable(t, n, false, famille, UDP_TABLE_OWNER_PID, 0)
        }
    };
    let (f4, f6) = (AF_INET.0 as u32, AF_INET6.0 as u32);
    let vide = IpAddr::V4(Ipv4Addr::UNSPECIFIED);
    let mut tout = Vec::new();
    for l in lire_table::<MIB_TCPROW_OWNER_PID>(tcp(f4))? {
        tout.push(Connexion {
            udp: false,
            local: v4(l.dwLocalAddr),
            port: port(l.dwLocalPort),
            distant: v4(l.dwRemoteAddr),
            port_distant: port(l.dwRemotePort),
            etat: etat_tcp(l.dwState),
            pid: l.dwOwningPid,
        });
    }
    for l in lire_table::<MIB_TCP6ROW_OWNER_PID>(tcp(f6))? {
        tout.push(Connexion {
            udp: false,
            local: v6(l.ucLocalAddr),
            port: port(l.dwLocalPort),
            distant: v6(l.ucRemoteAddr),
            port_distant: port(l.dwRemotePort),
            etat: etat_tcp(l.dwState),
            pid: l.dwOwningPid,
        });
    }
    for l in lire_table::<MIB_UDPROW_OWNER_PID>(udp(f4))? {
        tout.push(Connexion {
            udp: true,
            local: v4(l.dwLocalAddr),
            port: port(l.dwLocalPort),
            distant: vide,
            port_distant: 0,
            etat: Etat::Ecoute,
            pid: l.dwOwningPid,
        });
    }
    for l in lire_table::<MIB_UDP6ROW_OWNER_PID>(udp(f6))? {
        tout.push(Connexion {
            udp: true,
            local: v6(l.ucLocalAddr),
            port: port(l.dwLocalPort),
            distant: vide,
            port_distant: 0,
            etat: Etat::Ecoute,
            pid: l.dwOwningPid,
        });
    }
    Ok(tout)
}

/// Une adresse d'Internet, donc ni ce PC, ni la maison.
pub fn est_publique(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(a) => {
            let o = a.octets();
            !(a.is_private()
                || a.is_loopback()
                || a.is_link_local()
                || a.is_unspecified()
                || a.is_multicast()
                || o[0] == 0
                || o[0] >= 240
                || (o[0] == 100 && (64..128).contains(&o[1])))
        }
        IpAddr::V6(a) => {
            if let Some(v4) = a.to_ipv4_mapped() {
                return est_publique(IpAddr::V4(v4));
            }
            let s = a.segments()[0];
            !(a.is_loopback() || a.is_unspecified() || a.is_multicast() || s & 0xffc0 == 0xfe80 || s & 0xfe00 == 0xfc00)
        }
    }
}

// ---------------------------------------------------------------- programmes

#[repr(C)]
struct ImageParPid {
    pid: usize,
    longueur: u16,
    maximum: u16,
    texte: *mut u16,
}

#[link(name = "ntdll")]
extern "system" {
    fn NtQuerySystemInformation(classe: i32, info: *mut c_void, taille: u32, retour: *mut u32) -> i32;
}

/// Chemin du programme, même quand il appartient à un service protégé (aucun droit administrateur requis).
/// Relu à chaque passage : Windows réutilise les numéros de processus.
pub fn chemin_programme(pid: u32, lecteurs: &[(String, String)]) -> String {
    if pid == 0 || pid == 4 {
        return "Système Windows".into();
    }
    let mut tampon = vec![0u16; 32_000];
    let mut info = ImageParPid { pid: pid as usize, longueur: 0, maximum: 64_000, texte: tampon.as_mut_ptr() };
    let code = unsafe {
        NtQuerySystemInformation(88, (&mut info as *mut ImageParPid).cast(), size_of::<ImageParPid>() as u32, std::ptr::null_mut())
    };
    if code != 0 {
        return String::new();
    }
    let brut = String::from_utf16_lossy(&tampon[..info.longueur as usize / 2]);
    for (materiel, lettre) in lecteurs {
        if let Some(reste) = brut.strip_prefix(materiel.as_str()) {
            if reste.starts_with('\\') {
                return format!("{lettre}{reste}");
            }
        }
    }
    brut
}

#[derive(Clone, Copy)]
pub struct Processus {
    pub parent: u32,
    pub debut: i64,
}

/// Tous les programmes en marche, avec leur parent et l'heure de leur lancement (aucun droit administrateur requis).
pub fn processus() -> HashMap<u32, Processus> {
    let mut tous = HashMap::new();
    let mut tampon = vec![0u64; 128 * 1024];
    let mut lu = 0u32;
    for _ in 0..5 {
        let code = unsafe { NtQuerySystemInformation(5, tampon.as_mut_ptr().cast(), (tampon.len() * 8) as u32, &mut lu) };
        match code as u32 {
            0 => break,
            // Tampon trop petit.
            0xC0000004 => tampon = vec![0u64; tampon.len().max(lu as usize / 8) * 2],
            _ => return tous,
        }
        lu = 0;
    }
    // Une fiche par programme (Windows 64 bits) : suivante à 0, lancement à 32, numéro à 80, parent à 88.
    let octets = unsafe { std::slice::from_raw_parts(tampon.as_ptr().cast::<u8>(), lu as usize) };
    let mut place = 0usize;
    while let Some(fiche) = octets.get(place..place + 96) {
        let nombre = |i: usize| i64::from_le_bytes(fiche[i..i + 8].try_into().unwrap_or_default());
        tous.insert(nombre(80) as u32, Processus { parent: nombre(88) as u32, debut: nombre(32) });
        match nombre(0) as u32 {
            0 => break,
            suivante => place += suivante as usize,
        }
    }
    tous
}

#[repr(C)]
struct NomEnMemoire {
    suivant: *mut NomEnMemoire,
    nom: *mut u16,
    genre: u16,
    longueur: u16,
    drapeaux: u32,
}

/// Les adresses d'un site, seulement si Windows les a déjà en mémoire : « NO_WIRE » interdit toute question vers Internet.
unsafe fn en_memoire(nom: PCWSTR, genre: DNS_TYPE) -> Vec<IpAddr> {
    /// Sans elle, Windows ne rend que les réponses obtenues avec exactement les mêmes options.
    const TOUTES_OPTIONS: DNS_QUERY_OPTIONS = DNS_QUERY_OPTIONS(0x8000);
    let mut reponse: *mut DNS_RECORDA = std::ptr::null_mut();
    let code = DnsQuery_W(nom, genre, DNS_QUERY_NO_WIRE_QUERY | TOUTES_OPTIONS, None, &mut reponse, None);
    let mut trouvees = Vec::new();
    let mut r = if code.0 == 0 { reponse } else { std::ptr::null_mut() };
    while !r.is_null() {
        match DNS_TYPE((*r).wType) {
            DNS_TYPE_A => trouvees.push(v4((*r).Data.A.IpAddress)),
            DNS_TYPE_AAAA => trouvees.push(v6((*r).Data.AAAA.Ip6Address.IP6Byte)),
            _ => {}
        }
        r = (*r).pNext;
    }
    if !reponse.is_null() {
        DnsFree(Some(reponse.cast()), DnsFreeRecordList);
    }
    trouvees
}

/// Les sites que ce PC a demandés récemment et qui mènent à ces adresses, d'après la mémoire de Windows. Aucune question n'est envoyée.
pub fn noms_connus(adresses: &[IpAddr]) -> HashMap<IpAddr, Vec<String>> {
    let mut trouves: HashMap<IpAddr, Vec<String>> = HashMap::new();
    unsafe {
        // Fonction non documentée : cherchée à la main, pour que Vigilune démarre même si Windows la retire un jour.
        let Some(lire) = LoadLibraryExW(w!("dnsapi.dll"), None, LOAD_LIBRARY_SEARCH_SYSTEM32).ok().and_then(|d| GetProcAddress(d, s!("DnsGetCacheDataTable"))) else {
            return trouves;
        };
        let lire: extern "system" fn(*mut *mut NomEnMemoire) -> i32 = std::mem::transmute(lire);
        let mut ligne: *mut NomEnMemoire = std::ptr::null_mut();
        if lire(&mut ligne) == 0 {
            return trouves;
        }
        while !ligne.is_null() {
            let l = std::ptr::read(ligne);
            if !l.nom.is_null() {
                if l.genre == DNS_TYPE_A.0 || l.genre == DNS_TYPE_AAAA.0 {
                    for ip in en_memoire(PCWSTR(l.nom), DNS_TYPE(l.genre)).into_iter().filter(|ip| adresses.contains(ip)) {
                        let nom: String = texte(PWSTR(l.nom)).trim_end_matches('.').to_lowercase().chars().take(100).collect();
                        trouves.entry(ip).or_default().push(nom);
                    }
                }
                DnsFree(Some(l.nom.cast()), DnsFreeFlat);
            }
            DnsFree(Some(ligne.cast()), DnsFreeFlat);
            ligne = l.suivant;
        }
    }
    trouves
}

/// Correspondance « \Device\HarddiskVolume3 » → « C: ».
pub fn lecteurs() -> Vec<(String, String)> {
    ('A'..='Z')
        .filter_map(|l| {
            let lettre = format!("{l}:");
            let large = large(&lettre);
            let mut tampon = [0u16; 512];
            let n = unsafe { QueryDosDeviceW(PCWSTR(large.as_ptr()), Some(&mut tampon)) };
            (n > 0).then(|| (depuis_large(&tampon), lettre))
        })
        .collect()
}

pub fn large(texte: &str) -> Vec<u16> {
    texte.encode_utf16().chain([0]).collect()
}
fn depuis_large(tampon: &[u16]) -> String {
    let fin = tampon.iter().position(|c| *c == 0).unwrap_or(tampon.len());
    String::from_utf16_lossy(&tampon[..fin])
}

/// Noms lisibles des services Windows en marche, par numéro de processus.
pub fn services() -> HashMap<u32, Vec<String>> {
    let mut noms: HashMap<u32, Vec<String>> = HashMap::new();
    unsafe {
        let Ok(gestion) = OpenSCManagerW(PCWSTR::null(), PCWSTR::null(), SC_MANAGER_ENUMERATE_SERVICE) else {
            return noms;
        };
        let mut tampon = vec![0u64; 32 * 1024]; // 256 Ko : le maximum accepté par Windows
        let (mut besoin, mut nombre, mut reprise) = (0u32, 0u32, 0u32);
        let octets = std::slice::from_raw_parts_mut(tampon.as_mut_ptr().cast::<u8>(), tampon.len() * 8);
        let lu = EnumServicesStatusExW(
            gestion,
            SC_ENUM_PROCESS_INFO,
            SERVICE_WIN32,
            SERVICE_ACTIVE,
            Some(octets),
            &mut besoin,
            &mut nombre,
            Some(&mut reprise),
            PCWSTR::null(),
        );
        if lu.is_ok() {
            let debut = tampon.as_ptr().cast::<ENUM_SERVICE_STATUS_PROCESSW>();
            for i in 0..nombre as usize {
                let s = &*debut.add(i);
                noms.entry(s.ServiceStatusProcess.dwProcessId).or_default().push(texte(s.lpDisplayName));
            }
        }
        let _ = CloseServiceHandle(gestion);
    }
    noms
}

unsafe fn texte(p: PWSTR) -> String {
    if p.is_null() { String::new() } else { p.to_string().unwrap_or_default() }
}

/// La description écrite dans le fichier par son auteur (« Intel(R) Local Management Service »).
fn description(chemin: &str) -> String {
    let nom = large(chemin);
    unsafe {
        let taille = GetFileVersionInfoSizeW(PCWSTR(nom.as_ptr()), None);
        if taille == 0 {
            return String::new();
        }
        let mut bloc = vec![0u8; taille as usize];
        if GetFileVersionInfoW(PCWSTR(nom.as_ptr()), None, taille, bloc.as_mut_ptr().cast()).is_err() {
            return String::new();
        }
        let chercher = |cle: &str| {
            let cle = large(cle);
            let (mut debut, mut n) = (std::ptr::null_mut::<c_void>(), 0u32);
            (VerQueryValueW(bloc.as_ptr().cast(), PCWSTR(cle.as_ptr()), &mut debut, &mut n).as_bool() && n > 0).then_some((debut, n as usize))
        };
        let Some((langue, _)) = chercher("\\VarFileInfo\\Translation").filter(|(_, n)| *n >= 4) else {
            return String::new();
        };
        let langue = std::slice::from_raw_parts(langue.cast::<u16>(), 2);
        chercher(&format!("\\StringFileInfo\\{:04x}{:04x}\\FileDescription", langue[0], langue[1]))
            .map(|(t, n)| depuis_large(std::slice::from_raw_parts(t.cast::<u16>(), n)).trim().chars().take(90).collect())
            .unwrap_or_default()
    }
}

// ---------------------------------------------------------------- signatures

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Signature {
    /// valide, absente, non_reconnue, alteree ou illisible
    pub etat: String,
    pub editeur: String,
    /// Ce que le fichier dit de lui-même.
    pub description: String,
    /// Le programme n'est pas signé lui-même : c'est son paquet d'installation qui le garantit.
    pub paquet: bool,
}

#[derive(Default)]
pub struct Signatures {
    connues: HashMap<String, (Option<SystemTime>, u64, Signature)>,
}

impl Signatures {
    /// Vérifie d'avance, plusieurs à la fois, les programmes pas encore vus : un par un, le démarrage prenait dix secondes.
    pub fn preparer<'a>(&mut self, chemins: impl Iterator<Item = &'a String>) {
        let nouveaux: Vec<&String> = chemins.filter(|c| !self.connues.contains_key(*c)).collect::<HashSet<_>>().into_iter().collect();
        if nouveaux.len() < 2 {
            return;
        }
        let suivant = AtomicUsize::new(0);
        let equipe = std::thread::available_parallelism().map_or(4, |n| n.get()).clamp(2, 6);
        std::thread::scope(|s| {
            let taches: Vec<_> = (0..equipe)
                .map(|_| {
                    s.spawn(|| {
                        let mut lues = Signatures::default();
                        while let Some(chemin) = nouveaux.get(suivant.fetch_add(1, Ordering::Relaxed)) {
                            lues.lire(chemin);
                        }
                        lues.connues
                    })
                })
                .collect();
            for t in taches {
                self.connues.extend(t.join().unwrap_or_default());
            }
        });
    }

    /// Vérifie la signature d'un programme ; le résultat est gardé tant que le fichier ne change pas.
    pub fn lire(&mut self, chemin: &str) -> Signature {
        if chemin == "Système Windows" {
            return Signature { etat: "valide".into(), editeur: "Microsoft Windows".into(), ..Default::default() };
        }
        let Ok(infos) = std::fs::metadata(chemin) else {
            return Signature { etat: "illisible".into(), ..Default::default() };
        };
        let (date, taille) = (infos.modified().ok(), infos.len());
        if let Some((d, t, s)) = self.connues.get(chemin) {
            if *d == date && *t == taille {
                return s.clone();
            }
        }
        let mut s = Signature { description: description(chemin), ..verifier(chemin) };
        if s.etat == "absente" || s.etat == "non_reconnue" {
            let signataire = |f: &str| Some(verifier(f)).filter(|v| v.etat == "valide").map(|v| v.editeur);
            if let Some(editeur) = crate::paquet::garant(chemin, signataire) {
                (s.etat, s.editeur, s.paquet) = ("valide".into(), editeur, true);
            }
        }
        self.connues.insert(chemin.into(), (date, taille, s.clone()));
        s
    }
}

fn verifier(chemin: &str) -> Signature {
    let Ok(fichier) = std::fs::File::open(chemin) else {
        return Signature { etat: "illisible".into(), ..Default::default() };
    };
    let poignee = HANDLE(fichier.as_raw_handle());
    let nom = large(chemin);
    let mut info = WINTRUST_FILE_INFO {
        cbStruct: size_of::<WINTRUST_FILE_INFO>() as u32,
        pcwszFilePath: PCWSTR(nom.as_ptr()),
        hFile: poignee,
        pgKnownSubject: std::ptr::null_mut(),
    };
    let (code, editeur) = controler(WTD_CHOICE_FILE, WINTRUST_DATA_0 { pFile: &mut info });
    let etat = match code as u32 {
        0 => "valide",
        // Pas de signature dans le fichier : celles de Windows sont souvent rangées dans un catalogue à part.
        0x800B0100 | 0x800B0003 | 0x800B0001 => return par_catalogue(&nom, poignee),
        // Contenu modifié après signature, certificat révoqué ou explicitement refusé.
        0x80096010 | 0x800B010C | 0x800B0111 => "alteree",
        _ => "non_reconnue",
    };
    Signature { etat: etat.into(), editeur, ..Default::default() }
}

fn par_catalogue(nom: &[u16], poignee: HANDLE) -> Signature {
    let absente = Signature { etat: "absente".into(), ..Default::default() };
    unsafe {
        let mut admin = 0isize;
        if CryptCATAdminAcquireContext2(&mut admin, None, w!("SHA256"), None, None).is_err() {
            return absente;
        }
        let mut taille = 64u32;
        let mut empreinte = [0u8; 64];
        let mut resultat = absente;
        if CryptCATAdminCalcHashFromFileHandle2(admin, poignee, &mut taille, Some(empreinte.as_mut_ptr()), None).is_ok() {
            let empreinte = &mut empreinte[..taille as usize];
            let catalogue = CryptCATAdminEnumCatalogFromHash(admin, empreinte, None, None);
            if catalogue != 0 {
                let mut fiche = CATALOG_INFO { cbStruct: size_of::<CATALOG_INFO>() as u32, ..Default::default() };
                if CryptCATCatalogInfoFromContext(catalogue, &mut fiche, 0).is_ok() {
                    let etiquette = large(&empreinte.iter().map(|o| format!("{o:02X}")).collect::<String>());
                    let mut info = WINTRUST_CATALOG_INFO {
                        cbStruct: size_of::<WINTRUST_CATALOG_INFO>() as u32,
                        pcwszCatalogFilePath: PCWSTR(fiche.wszCatalogFile.as_ptr()),
                        pcwszMemberTag: PCWSTR(etiquette.as_ptr()),
                        pcwszMemberFilePath: PCWSTR(nom.as_ptr()),
                        hMemberFile: poignee,
                        pbCalculatedFileHash: empreinte.as_mut_ptr(),
                        cbCalculatedFileHash: empreinte.len() as u32,
                        hCatAdmin: admin,
                        ..Default::default()
                    };
                    let (code, editeur) = controler(WTD_CHOICE_CATALOG, WINTRUST_DATA_0 { pCatalog: &mut info });
                    if code == 0 {
                        resultat = Signature { etat: "valide".into(), editeur, ..Default::default() };
                    }
                }
                let _ = CryptCATAdminReleaseCatalogContext(admin, catalogue, 0);
            }
        }
        let _ = CryptCATAdminReleaseContext(admin, 0);
        resultat
    }
}

/// Contrôle hors ligne (aucune requête vers Internet) ; renvoie le code et le nom du signataire.
fn controler(choix: WINTRUST_DATA_UNION_CHOICE, sujet: WINTRUST_DATA_0) -> (i32, String) {
    unsafe {
        let mut action: GUID = WINTRUST_ACTION_GENERIC_VERIFY_V2;
        let mut donnees = WINTRUST_DATA {
            cbStruct: size_of::<WINTRUST_DATA>() as u32,
            dwUIChoice: WTD_UI_NONE,
            fdwRevocationChecks: WTD_REVOKE_NONE,
            dwUnionChoice: choix,
            Anonymous: sujet,
            dwStateAction: WTD_STATEACTION_VERIFY,
            dwProvFlags: WTD_CACHE_ONLY_URL_RETRIEVAL,
            ..Default::default()
        };
        let sans_fenetre = HWND(-1isize as *mut c_void);
        let code = WinVerifyTrust(sans_fenetre, &mut action, (&mut donnees as *mut WINTRUST_DATA).cast());
        let mut editeur = String::new();
        let fournisseur = WTHelperProvDataFromStateData(donnees.hWVTStateData);
        if !fournisseur.is_null() {
            let signataire = WTHelperGetProvSignerFromChain(fournisseur, 0, false, 0);
            if !signataire.is_null() && (*signataire).csCertChain > 0 && !(*signataire).pasCertChain.is_null() {
                let certificat = (*(*signataire).pasCertChain).pCert;
                if !certificat.is_null() {
                    let mut tampon = [0u16; 256];
                    CertGetNameStringW(certificat, CERT_NAME_SIMPLE_DISPLAY_TYPE, 0, None, Some(&mut tampon));
                    editeur = depuis_large(&tampon);
                }
            }
        }
        donnees.dwStateAction = WTD_STATEACTION_CLOSE;
        WinVerifyTrust(sans_fenetre, &mut action, (&mut donnees as *mut WINTRUST_DATA).cast());
        (code, editeur)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Un vrai site, jamais demandé par ce PC : si une question partait vers Internet, il aurait une réponse.
    #[test]
    #[ignore]
    fn aucune_question_envoyee() {
        for site in ["www.iana.org", "www.rfc-editor.org", "example.net"] {
            let nom = large(site);
            let lire = || unsafe { en_memoire(PCWSTR(nom.as_ptr()), DNS_TYPE_A) };
            let avant = lire();
            std::thread::sleep(std::time::Duration::from_millis(700));
            let apres = lire();
            use std::net::ToSocketAddrs;
            let existe = (site, 443).to_socket_addrs().is_ok();
            println!("{site} : {} puis {} en mémoire ; existe {existe} ; après une vraie demande {}", avant.len(), apres.len(), lire().len());
            assert!(avant.is_empty() && apres.is_empty() && existe && !lire().is_empty());
        }
    }

    /// Sur ce PC : tous les programmes de Windows et du Store, avec et sans la vérification du paquet.
    #[test]
    #[ignore]
    fn programmes_du_store() {
        let mut chemins = Vec::new();
        let ps = std::process::Command::new("powershell").args(["-NoProfile", "-Command", "[Console]::OutputEncoding=[Text.Encoding]::UTF8; Get-AppxPackage | ? InstallLocation | % { Get-ChildItem $_.InstallLocation -Recurse -Depth 3 -Filter *.exe -ErrorAction SilentlyContinue } | % FullName; Get-ChildItem C:\\Windows\\System32\\*.exe | % FullName"]).output().unwrap();
        chemins.extend(String::from_utf8_lossy(&ps.stdout).lines().map(|l| l.trim().to_string()).filter(|l| !l.is_empty()));
        let (mut paquets, mut restent) = (0, Vec::new());
        let debut = std::time::Instant::now();
        let mut s = Signatures::default();
        s.preparer(chemins.iter());
        for c in &chemins {
            let r = s.lire(c);
            if r.paquet {
                paquets += 1;
                println!("PAQUET {} | {}", r.editeur, c.rsplit('\\').next().unwrap());
            } else if r.etat != "valide" {
                restent.push(format!("{} | {c}", r.etat));
            }
        }
        println!("{} programmes en {:?}, {paquets} garantis par leur paquet, {} restent :", chemins.len(), debut.elapsed(), restent.len());
        restent.iter().for_each(|r| println!("  {r}"));
        assert!(paquets > 0);
        // Un vrai paquet dont on change un seul octet du programme.
        let vrai = chemins.iter().find(|c| s.connues.get(*c).is_some_and(|x| x.2.paquet) && std::path::Path::new(c).parent().unwrap().join("AppxBlockMap.xml").is_file()).unwrap();
        let (de, vers) = (std::path::Path::new(vrai).parent().unwrap(), std::env::temp_dir().join(format!("vigilune-store-{}", std::process::id())));
        std::fs::create_dir_all(&vers).unwrap();
        for f in ["AppxSignature.p7x", "AppxBlockMap.xml", "AppxManifest.xml"] {
            std::fs::write(vers.join(f), std::fs::read(de.join(f)).unwrap()).unwrap();
        }
        let copie = vers.join(std::path::Path::new(vrai).file_name().unwrap());
        let mut octets = std::fs::read(vrai).unwrap();
        std::fs::write(&copie, &octets).unwrap();
        let etat = || Signatures::default().lire(copie.to_str().unwrap()).paquet;
        let intact = etat();
        let n = octets.len() / 2;
        octets[n] ^= 1;
        std::fs::write(&copie, &octets).unwrap();
        let modifie = etat();
        octets[n] ^= 1;
        std::fs::write(&copie, &octets).unwrap();
        // Une liste refaite par un pirate ne correspond plus à la signature.
        let mut liste = std::fs::read(vers.join("AppxBlockMap.xml")).unwrap();
        liste.push(b' ');
        std::fs::write(vers.join("AppxBlockMap.xml"), liste).unwrap();
        let liste_refaite = etat();
        std::fs::remove_dir_all(&vers).unwrap();
        println!("intact {intact}, modifié {modifie}, liste refaite {liste_refaite}");
        assert_eq!((intact, modifie, liste_refaite), (true, false, false));
    }
}
