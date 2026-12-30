//! Recherche des appareils de la maison : une question ARP par adresse, sans droit administrateur.

use std::collections::{HashMap, HashSet};
use std::net::{Ipv4Addr, UdpSocket};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::Duration;

use windows::Win32::NetworkManagement::IpHelper::*;
use windows::Win32::NetworkManagement::Ndis::IfOperStatusUp;
use windows::Win32::Networking::NetworkListManager::{INetworkListManager, NetworkListManager};
use windows::Win32::Networking::WinSock::*;
use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CLSCTX_ALL, COINIT_MULTITHREADED};

use crate::presentation;

#[derive(Clone, Debug)]
pub struct Reseau {
    pub cle: String,
    pub ip: Ipv4Addr,
    pub masque: u8,
    pub passerelle: Ipv4Addr,
    pub mac_locale: String,
    /// Le numéro et le nom que Windows donne à ce réseau. Deux maisons ont souvent les mêmes adresses, jamais le même numéro.
    pub identite: String,
    pub nom: String,
}

#[derive(Clone, Debug)]
pub struct Trouve {
    pub ip: Ipv4Addr,
    pub mac: String,
    pub nom: String,
}

fn en_mac(octets: &[u8]) -> String {
    octets.iter().map(|o| format!("{o:02X}")).collect::<Vec<_>>().join(":")
}

unsafe fn ipv4(adresse: &SOCKET_ADDRESS) -> Option<Ipv4Addr> {
    let sa = adresse.lpSockaddr;
    if sa.is_null() || (*sa).sa_family != AF_INET {
        return None;
    }
    Some(Ipv4Addr::from((*sa.cast::<SOCKADDR_IN>()).sin_addr.S_un.S_addr.to_ne_bytes()))
}

/// Toutes les cartes réseau de ce PC, même débranchées : câble et Wi-Fi ont chacun leur identifiant.
pub fn cartes_locales() -> Vec<String> {
    unsafe {
        let mut taille = 32 * 1024u32;
        for _ in 0..3 {
            let mut tampon = vec![0u64; taille as usize / 8 + 1];
            match GetAdaptersAddresses(AF_UNSPEC.0 as u32, GET_ADAPTERS_ADDRESSES_FLAGS(0), None, Some(tampon.as_mut_ptr().cast()), &mut taille) {
                0 => {
                    let mut macs = Vec::new();
                    let mut carte = tampon.as_ptr().cast::<IP_ADAPTER_ADDRESSES_LH>();
                    while !carte.is_null() {
                        let c = &*carte;
                        if c.PhysicalAddressLength == 6 {
                            macs.push(en_mac(&c.PhysicalAddress[..6]));
                        }
                        carte = c.Next;
                    }
                    return macs;
                }
                111 => continue,
                _ => break,
            }
        }
        Vec::new()
    }
}

/// Le réseau de la maison : la carte active qui a une passerelle (la box).
pub fn reseau() -> Option<Reseau> {
    unsafe {
        let mut taille = 32 * 1024u32;
        let mut tampon = vec![0u64; taille as usize / 8];
        for _ in 0..3 {
            let code = GetAdaptersAddresses(AF_INET.0 as u32, GAA_FLAG_INCLUDE_GATEWAYS, None, Some(tampon.as_mut_ptr().cast()), &mut taille);
            match code {
                0 => break,
                111 => tampon = vec![0u64; taille as usize / 8 + 1],
                _ => return None,
            }
        }
        let mut meilleur: Option<(u32, Reseau, String)> = None;
        let mut carte = tampon.as_ptr().cast::<IP_ADAPTER_ADDRESSES_LH>();
        while !carte.is_null() {
            let c = &*carte;
            carte = c.Next;
            if c.OperStatus != IfOperStatusUp || c.PhysicalAddressLength != 6 || c.FirstGatewayAddress.is_null() || c.FirstUnicastAddress.is_null() {
                continue;
            }
            let (Some(passerelle), Some(ip)) = (ipv4(&(*c.FirstGatewayAddress).Address), ipv4(&(*c.FirstUnicastAddress).Address)) else {
                continue;
            };
            let masque = (*c.FirstUnicastAddress).OnLinkPrefixLength;
            if !ip.is_private() || meilleur.as_ref().is_some_and(|(m, ..)| *m <= c.Ipv4Metric) {
                continue;
            }
            meilleur = Some((
                c.Ipv4Metric,
                Reseau {
                    cle: format!("{}/{} via {}", base(ip, masque), masque, passerelle),
                    ip,
                    masque,
                    passerelle,
                    mac_locale: en_mac(&c.PhysicalAddress[..6]),
                    identite: String::new(),
                    nom: String::new(),
                },
                c.AdapterName.to_string().unwrap_or_default(),
            ));
        }
        meilleur.map(|(_, mut r, carte)| {
            (r.identite, r.nom) = identite(&carte).unwrap_or_default();
            r
        })
    }
}

/// Windows reconnaît chaque réseau où ce PC s'est branché.
unsafe fn identite(carte: &str) -> Option<(String, String)> {
    let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
    let gestion: INetworkListManager = CoCreateInstance(&NetworkListManager, None, CLSCTX_ALL).ok()?;
    let liaisons = gestion.GetNetworkConnections().ok()?;
    loop {
        let mut une = [None];
        liaisons.Next(&mut une, None).ok()?;
        let liaison = une[0].take()?;
        if liaison.GetAdapterId().is_ok_and(|id| format!("{{{id:?}}}").eq_ignore_ascii_case(carte)) {
            let reseau = liaison.GetNetwork().ok()?;
            return Some((format!("{:?}", reseau.GetNetworkId().ok()?), reseau.GetName().map(|n| n.to_string()).unwrap_or_default()));
        }
    }
}

fn base(ip: Ipv4Addr, masque: u8) -> Ipv4Addr {
    Ipv4Addr::from(u32::from(ip) & u32::MAX.checked_shl(32 - masque as u32).unwrap_or(0))
}

/// Adresses à interroger ; un très grand réseau est ramené aux 254 voisines de ce PC.
pub fn adresses(r: &Reseau) -> Vec<Ipv4Addr> {
    let masque = r.masque.clamp(22, 30);
    let masque = if r.masque < 22 { 24 } else { masque };
    let debut = u32::from(base(r.ip, masque));
    let nombre = 1u32 << (32 - masque as u32);
    (1..nombre - 1).map(|i| Ipv4Addr::from(debut + i)).filter(|a| *a != r.ip).collect()
}

/// Pose vraiment la question sur le réseau : la réponse gardée en mémoire par Windows est d'abord oubliée.
pub fn question_arp(ip: Ipv4Addr) -> Option<String> {
    let mut ligne = MIB_IPNET_ROW2::default();
    ligne.Address.Ipv4.sin_family = AF_INET;
    ligne.Address.Ipv4.sin_addr.S_un.S_addr = u32::from_ne_bytes(ip.octets());
    unsafe {
        if GetBestInterface(u32::from_ne_bytes(ip.octets()), &mut ligne.InterfaceIndex) != 0 {
            return None;
        }
        if ResolveIpNetEntry2(&mut ligne, None).is_err() {
            return None;
        }
    }
    let mac = &ligne.PhysicalAddress[..6];
    (ligne.PhysicalAddressLength == 6 && mac != [0; 6] && mac != [0xff; 6]).then(|| en_mac(mac))
}

/// Le nom que la box connaît pour cette adresse. La question va droit à la box : elle répond en
/// quelques millisecondes, même quand l'appareil dort.
pub fn nom_reseau(box_: Ipv4Addr, ip: Ipv4Addr) -> String {
    let o = ip.octets();
    let mut q = vec![0x53, o[3], 1, 0, 0, 1, 0, 0, 0, 0, 0, 0];
    for mot in [o[3].to_string(), o[2].to_string(), o[1].to_string(), o[0].to_string(), "in-addr".into(), "arpa".into()] {
        q.push(mot.len() as u8);
        q.extend_from_slice(mot.as_bytes());
    }
    q.extend_from_slice(&[0, 0, 12, 0, 1]);
    let demander = || -> Option<String> {
        let s = UdpSocket::bind("0.0.0.0:0").ok()?;
        s.connect((box_, 53)).ok()?;
        s.set_read_timeout(Some(Duration::from_millis(1500))).ok()?;
        s.send(&q).ok()?;
        let mut tampon = [0u8; 1500];
        let n = s.recv(&mut tampon).ok()?;
        let reponse = tampon[..n].get(..).filter(|r| r.len() > 12 && r[..2] == q[..2])?;
        let nom = presentation::enregistrements(reponse).into_iter().find(|(quoi, _, _)| *quoi == 12)?.2.pop()?;
        Some(nom.split('.').next().unwrap_or("").chars().filter(|c| !c.is_control()).take(60).collect())
    };
    let nom = demander().or_else(demander).unwrap_or_default();
    if nom_banal(&nom) { String::new() } else { nom }
}

/// « Host-012 » : un numéro donné par la box quand l'appareil n'a rien dit. Il n'aide personne.
pub fn nom_banal(nom: &str) -> bool {
    nom.strip_prefix("Host-").is_some_and(|n| n.chars().all(|c| c.is_ascii_digit()))
}

/// Interroge toute la plage. Un appareil déjà connu (`habitues`) a droit à deux essais de plus : en veille, il répond mal.
pub fn scanner(r: &Reseau, habitues: &HashSet<Ipv4Addr>) -> Vec<Trouve> {
    let cibles = adresses(r);
    let suivante = AtomicUsize::new(0);
    let trouves = Mutex::new(Vec::new());
    std::thread::scope(|s| {
        for _ in 0..128 {
            s.spawn(|| {
                while let Some(ip) = cibles.get(suivante.fetch_add(1, Ordering::Relaxed)) {
                    let essais = if habitues.contains(ip) { 3 } else { 1 };
                    if let Some(mac) = (0..essais).find_map(|_| question_arp(*ip)) {
                        let nom = nom_reseau(r.passerelle, *ip);
                        trouves.lock().unwrap().push(Trouve { ip: *ip, mac, nom });
                    }
                }
            });
        }
    });
    let mut liste = trouves.into_inner().unwrap();
    let nom = std::env::var("COMPUTERNAME").unwrap_or_else(|_| "Ce PC".into());
    liste.push(Trouve { ip: r.ip, mac: r.mac_locale.clone(), nom });
    liste.sort_by_key(|t| t.ip);
    liste
}

/// Une seule question à chaque appareil déjà connu, tous à la fois : les présents répondent en quelques millisecondes.
pub fn saluer(ips: Vec<Ipv4Addr>) -> std::sync::mpsc::Receiver<Trouve> {
    let (dire, entendre) = std::sync::mpsc::channel();
    for ip in ips {
        let dire = dire.clone();
        std::thread::spawn(move || {
            if let Some(mac) = question_arp(ip) {
                let _ = dire.send(Trouve { ip, mac, nom: String::new() });
            }
        });
    }
    entendre
}

/// Adresse « privée » tirée au hasard, comme le font les téléphones récents : la marque est alors introuvable.
pub fn mac_aleatoire(mac: &str) -> bool {
    u8::from_str_radix(mac.get(..2).unwrap_or("0"), 16).is_ok_and(|o| o & 0b10 != 0)
}

pub fn constructeur(mac: &str) -> String {
    static LISTE: OnceLock<HashMap<&'static str, &'static str>> = OnceLock::new();
    if mac_aleatoire(mac) {
        return String::new();
    }
    let liste = LISTE.get_or_init(|| include_str!("constructeurs.txt").lines().filter_map(|l| l.split_once('\t')).collect());
    let brut = mac.replace(':', "");
    [9, 7, 6].iter().find_map(|n| liste.get(brut.get(..*n)?)).map(|n| n.to_string()).unwrap_or_default()
}

/// Le nom que tout le monde comprend, à la place d'un nom technique : la box porte celui de son opérateur,
/// et son décodeur ne se confond pas avec elle. Vide si l'appareil se nomme déjà bien tout seul.
pub fn nom_clair(genre: &str, presente: &str, nom_reseau: &str, modele: &str, marque: &str) -> &'static str {
    let noms = [presente, nom_reseau, modele, marque].map(str::to_lowercase);
    let dit = |mots: &[&str]| noms.iter().any(|n| mots.iter().any(|m| n.contains(m)));
    let suivi_d_un_chiffre = |n: &String, debut: &str| n.strip_prefix(debut).is_some_and(|r| r.starts_with(|c: char| c.is_ascii_digit()));
    if genre != "box" {
        let decodeur = dit(&["bouygtel4k"]) || noms.iter().any(|n| n.starts_with("bbox") && n.contains("tv") || suivi_d_un_chiffre(n, "stb"));
        return if genre == "tv" && decodeur { "Décodeur TV" } else { "" };
    }
    // SFR nomme ses box « NB6VAC », « GEN8 » ou « BOX10H-SER-r0 », sans jamais écrire SFR.
    if dit(&["sfr", "neufbox"]) || noms[..2].iter().any(|n| ["box", "gen", "nb"].iter().any(|d| suivi_d_un_chiffre(n, d))) {
        "Box SFR"
    } else if dit(&["freebox"]) {
        "Freebox"
    } else if dit(&["livebox"]) {
        "Livebox"
    } else if dit(&["proximus", "belgacom"]) {
        "Box Proximus"
    } else if dit(&["bbox", "bouygues"]) {
        "Bbox"
    } else if presente.is_empty() || noms[0] == noms[1] || noms[0].contains("gateway") {
        "Box Internet"
    } else {
        ""
    }
}

/// Première idée du type d'appareil ; l'utilisateur peut toujours la corriger.
pub fn deviner_type(nom: &str, marque: &str) -> &'static str {
    let t = format!("{nom} {marque}").to_lowercase();
    let a = |mots: &[&str]| mots.iter().any(|m| t.contains(m));
    if a(&["watch", "montre"]) {
        "montre"
    } else if a(&["ipad", "-pad", "pad-", "tablet", "tablette", "galaxy-tab", "sm-t", "sm-x"]) {
        "tablette"
    } else if a(&["iphone", "android", "phone", "galaxy", "pixel", "redmi", "xiaomi", "oppo", "honor"]) {
        "telephone"
    } else if a(&["nintendo", "playstation", "sony interactive", "xbox", "ps4", "ps5", "switch-"]) {
        "console"
    } else if a(&["tv", "freebox-player", "chromecast", "bravia", "roku", "decodeur", "hisense", "tcl", "qingdao intelligent", "vantiva"]) {
        "tv"
    } else if a(&["printer", "epson", "canon", "brother", "imprimante"]) {
        "imprimante"
    } else if a(&["desktop-", "laptop", "pc-", "macbook", "imac"]) {
        "ordinateur"
    } else if a(&["espressif", "tuya", "shelly", "philips lighting", "signify", "sonos", "amazon", "google", "ring"]) {
        "objet"
    } else {
        "autre"
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chaque_box_porte_le_nom_de_son_operateur() {
        let nom = |presente, reseau, modele, marque| nom_clair("box", presente, reseau, modele, marque);
        for sfr in ["BOX10H-SER-r0", "GEN8", "NB6VAC", "neufbox"] {
            assert_eq!(nom("", sfr, "", ""), "Box SFR", "{sfr}");
            assert_eq!(nom(sfr, sfr, "", ""), "Box SFR", "{sfr}");
        }
        assert_eq!(nom("Bbox", "bbox", "Bouygues Telecom Sagemcom", "Sagemcom Broadband SAS"), "Bbox");
        assert_eq!(nom("Freebox Server", "", "", ""), "Freebox");
        assert_eq!(nom("", "", "", "FREEBOX SAS"), "Freebox");
        assert_eq!(nom("Orange Livebox", "livebox", "", "Sagemcom Broadband SAS"), "Livebox");
        // Une box inconnue garde le nom qu'elle se donne, sauf s'il est technique.
        assert_eq!(nom("FRITZ!Box 7590", "fritz", "", "AVM"), "");
        assert_eq!(nom("", "XG-2000-r1", "", "ZTE"), "Box Internet");
        assert_eq!(nom("Residential Gateway Device", "", "", ""), "Box Internet");
        assert_eq!(nom("", "", "", ""), "Box Internet");
    }

    #[test]
    fn le_decodeur_n_est_pas_la_box() {
        assert_eq!(nom_clair("tv", "BboxTV", "Bbox-TV-001", "BboxTV", "Vantiva USA LLC"), "Décodeur TV");
        assert_eq!(nom_clair("tv", "", "STB8", "", ""), "Décodeur TV");
        assert_eq!(nom_clair("tv", "TV du salon", "", "", "LG"), "");
        assert_eq!(nom_clair("telephone", "", "BOX10H-SER-r0", "", ""), "");
    }

    fn r(masque: u8) -> Reseau {
        Reseau { cle: String::new(), ip: Ipv4Addr::new(192, 168, 1, 10), masque, passerelle: Ipv4Addr::new(192, 168, 1, 254), mac_locale: String::new(), identite: String::new(), nom: String::new() }
    }

    #[test]
    fn plage_interrogee() {
        assert_eq!(adresses(&r(24)).len(), 253); // 254 moins ce PC
        assert_eq!(adresses(&r(16)).len(), 253); // grand réseau : ramené à 254
        assert_eq!(adresses(&r(30)).len(), 1);
    }

    #[test]
    fn marques_et_adresses_aleatoires() {
        assert!(mac_aleatoire("DA:A1:19:00:00:01"));
        assert!(!mac_aleatoire("98:B6:E9:00:00:01"));
        assert!(constructeur("98:B6:E9:00:00:01").contains("Nintendo"));
        assert_eq!(constructeur("DA:A1:19:00:00:01"), "");
    }

    #[test]
    fn types_devines() {
        assert_eq!(deviner_type("Galaxy-Tab-S9", ""), "tablette");
        assert_eq!(deviner_type("Galaxy-A54", ""), "telephone");
        assert!(nom_banal("Host-012") && !nom_banal("Host-salon") && !nom_banal("Galaxy-Tab-S9"));
    }

    #[test]
    #[ignore = "interroge le vrai réseau"]
    fn vrai_reseau() {
        let r = reseau().expect("réseau");
        let debut = std::time::Instant::now();
        let liste = scanner(&r, &HashSet::new());
        println!("/{} : {} appareils en {:.1} s", r.masque, liste.len(), debut.elapsed().as_secs_f32());
        for t in &liste {
            println!("  .{:<4}{:<8} {:<34} {:<24} {}", t.ip.octets()[3], &t.mac[..8], constructeur(&t.mac), t.nom, deviner_type(&t.nom, &constructeur(&t.mac)));
        }
        assert!(liste.iter().any(|t| t.ip == r.passerelle));
    }
}
