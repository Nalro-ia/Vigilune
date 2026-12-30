//! Le rapport de problème : de quoi comprendre une panne chez quelqu'un d'autre, sans rien savoir de lui.
//! Rien n'est recopié de la base : chaque ligne est choisie ici (versions, nombres, états). Les seuls textes libres,
//! le modèle de la box et les messages d'erreur, sont nettoyés. Rien n'est envoyé : l'utilisateur relit, puis partage.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::io::Write as _;
use std::net::{Ipv4Addr, Ipv6Addr};
use std::path::Path;

use windows::core::{w, PCWSTR};
use windows::Win32::System::Registry::{RegGetValueW, HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ};
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

use crate::base::{Appareil, Porte};
use crate::bbox::Vue;

/// Les mots qui désignent un matériel, jamais une personne.
const MATERIEL: [&str; 46] = [
    "freebox", "livebox", "bboxtv", "bbox", "neufbox", "bouygtel4k", "bouygues", "telecom", "orange", "proximus", "belgacom", "sfr", "free", "sagemcom", "arcadyan",
    "technicolor", "vantiva", "sercomm", "huawei", "zte", "netgear", "tplink", "tp-link", "asus", "askey", "ubee", "nokia", "fritz", "avm", "dlink", "linksys",
    "synology", "ubiquiti", "iliad", "gateway", "router", "routeur", "server", "player", "ultra", "delta", "fibre", "fast", "f@st", "stb", "gen",
];

/// Un message relevé pendant la veille : son texte, la dernière fois, et combien de fois.
#[derive(Clone)]
pub struct Incident {
    pub texte: String,
    pub quand: i64,
    pub fois: u32,
}

/// Les derniers messages, sans répéter le même toutes les deux secondes.
pub fn retenir(incidents: &mut Vec<Incident>, texte: &str, quand: i64) {
    const GARDES: usize = 8;
    let fois = match incidents.iter().position(|i| i.texte == texte) {
        Some(i) => incidents.remove(i).fois.saturating_add(1),
        None => 1,
    };
    incidents.push(Incident { texte: texte.into(), quand, fois });
    if incidents.len() > GARDES {
        incidents.remove(0);
    }
}

pub struct Donnees<'a> {
    pub version: &'a str,
    pub installee: bool,
    pub demo: bool,
    pub windows: String,
    /// Secondes depuis le lancement.
    pub depuis: u64,
    pub maintenant: i64,
    pub reseau: bool,
    pub ailleurs: bool,
    pub passerelle: String,
    pub box_: &'a Vue,
    pub appareils: &'a [Appareil],
    pub portes: &'a [Porte],
    pub ouvertures: usize,
    pub distributeurs: usize,
    pub listes: (i64, usize),
    pub dernier_passage: i64,
    pub dernier_scan: i64,
    pub apprentissage: bool,
    pub incidents: &'a [Incident],
    /// Les refus que la fenêtre a affichés.
    pub affichees: &'a [String],
    /// Ce qui ne doit jamais sortir, même au milieu d'un message : noms du réseau, du PC et de la session.
    pub prives: Vec<String>,
}

const fn oui(b: bool) -> &'static str {
    if b { "oui" } else { "non" }
}

fn age(t: i64, maintenant: i64) -> String {
    match maintenant - t {
        _ if t == 0 => "jamais".into(),
        s if s < 90 => "à l'instant".into(),
        s if s < 7200 => format!("il y a {} min", s / 60),
        s if s < 172_800 => format!("il y a {} h", s / 3600),
        s => format!("il y a {} jours", s / 86_400),
    }
}

fn compter<'a>(mots: impl Iterator<Item = &'a str>) -> String {
    let mut n: BTreeMap<&str, usize> = BTreeMap::new();
    mots.for_each(|m| *n.entry(m).or_default() += 1);
    if n.is_empty() { "aucun".into() } else { n.iter().map(|(m, n)| format!("{m} {n}")).collect::<Vec<_>>().join(", ") }
}

/// Ne garde d'un nom que ce qui désigne le matériel : « NB6VAC-FXC-r2 » reste, « Freebox de Paul » devient « Freebox […] ».
pub fn technique(texte: &str) -> String {
    let mut sortie: Vec<&str> = Vec::new();
    for mot in texte.split(|c: char| !c.is_alphanumeric() && c != '@').filter(|m| !m.is_empty()) {
        let mut reste = mot.to_lowercase();
        let connu = MATERIEL.iter().any(|m| reste.contains(m));
        MATERIEL.iter().for_each(|m| reste = reste.replace(m, " "));
        let longue = |t: &str, garder: fn(char) -> bool| t.split(|c| !garder(c)).map(|s| s.chars().count()).max().unwrap_or(0);
        let chiffre = mot.chars().any(|c| c.is_ascii_digit());
        // Une longue suite de chiffres est un numéro de série ; de longues lettres, peut-être un prénom.
        let sans_numero = longue(mot, |c| c.is_ascii_digit()) < 6 && mot.chars().count() <= 20;
        let garde = sans_numero
            && if connu { longue(&reste, char::is_alphabetic) <= 2 } else { chiffre && longue(mot, char::is_lowercase) <= 2 && longue(mot, char::is_alphabetic) <= 4 };
        if garde {
            sortie.push(mot);
        } else if sortie.last() != Some(&"[…]") {
            sortie.push("[…]");
        }
    }
    sortie.join(" ")
}

/// Remplace un nom entier, sans toucher au milieu d'un mot.
fn masquer(texte: &str, nom: &str, casse: bool) -> String {
    let plat = |c: char| if casse { c } else { c.to_lowercase().next().unwrap_or(c) };
    let (t, n): (Vec<char>, Vec<char>) = (texte.chars().collect(), nom.trim().chars().map(plat).collect());
    let (mut sortie, mut i) = (String::new(), 0);
    while i < t.len() {
        let fin = i + n.len();
        let ici = fin <= t.len()
            && t[i..fin].iter().zip(&n).all(|(a, b)| plat(*a) == *b)
            && !(i > 0 && t[i - 1].is_alphanumeric())
            && !(fin < t.len() && t[fin].is_alphanumeric());
        if ici {
            sortie.push_str("[nom]");
            i = fin;
        } else {
            sortie.push(t[i]);
            i += 1;
        }
    }
    sortie
}

/// Une adresse, un chemin ou un numéro d'appareil, quel que soit ce qui l'entoure.
fn sensible(mot: &str) -> Option<&'static str> {
    let hexa = |c: char| c.is_ascii_hexdigit();
    let coeur = mot.trim_matches(|c: char| !c.is_alphanumeric() && c != ':');
    if mot.contains("://") || mot.contains('@') || mot.split(|c: char| !(c.is_ascii_digit() || c == '.')).any(|p| p.trim_matches('.').parse::<Ipv4Addr>().is_ok()) {
        return Some("[adresse]");
    }
    if mot.contains('\\') || mot.contains("%2F") {
        return Some("[chemin]");
    }
    let mac = |sep: char| mot.split(|c: char| !(hexa(c) || c == sep)).any(|p| p.split(sep).filter(|o| o.len() == 2).count() >= 6);
    if mac(':') || mac('-') || coeur.split('%').next().is_some_and(|a| a.parse::<Ipv6Addr>().is_ok()) {
        return Some("[adresse]");
    }
    let chiffres = |c: char| c.is_ascii_digit();
    let long = mot.split(|c: char| !hexa(c)).any(|p| p.len() >= 12 && p.contains(chiffres)) || mot.split(|c: char| !chiffres(c)).any(|p| p.len() >= 9);
    long.then_some("[numéro]")
}

/// Un message d'erreur, sans nom, adresse, chemin ni numéro.
pub fn nettoyer(texte: &str, prives: &[String], programmes: &[&str]) -> String {
    let mut t: String = texte.chars().map(|c| if c.is_control() { ' ' } else { c }).take(2000).collect();
    // Entre guillemets, c'est presque toujours un nom choisi par quelqu'un.
    let mut sans = String::new();
    while let Some((avant, reste)) = t.split_once('«') {
        sans.push_str(avant);
        sans.push_str("[nom]");
        t = reste.split_once('»').map_or(String::new(), |(_, suite)| suite.to_string());
    }
    t = sans + &t;
    // Un chemin peut contenir des espaces : on coupe jusqu'au guillemet ou à la fin.
    while let Some(i) = t.find(":\\").filter(|i| t[..*i].ends_with(|c: char| c.is_ascii_alphabetic())) {
        let fin = t[i..].find(['"', '\'', '<', '>', '|']).map_or(t.len(), |f| i + f);
        t.replace_range(i - 1..fin, "[chemin]");
    }
    let mut noms: Vec<&String> = prives.iter().filter(|n| n.trim().chars().count() >= 3).collect();
    // Les plus longs d'abord : « PC de Léa » avant « Léa ».
    noms.sort_by_key(|n| std::cmp::Reverse(n.chars().count()));
    for n in noms {
        t = masquer(&t, n, false);
    }
    // « Code » est un programme, « code 403 » n'en est pas un.
    for p in programmes.iter().filter(|p| p.chars().count() >= 3) {
        t = masquer(&t, p, true);
    }
    let propre = t.split_whitespace().map(|m| sensible(m).unwrap_or(m)).collect::<Vec<_>>().join(" ");
    propre.chars().take(300).collect()
}

pub fn composer(d: &Donnees) -> String {
    const GENRES: [&str; 10] = ["telephone", "tablette", "ordinateur", "tv", "console", "montre", "imprimante", "objet", "box", "autre"];
    let connu = |mot: &str, liste: &[&'static str]| liste.iter().find(|m| **m == mot).copied().unwrap_or("autre");
    let box_ = d.appareils.iter().find(|a| a.ip == d.passerelle);
    let mut prives = d.prives.clone();
    for a in d.appareils {
        for n in [&a.nom, &a.presente, &a.nom_reseau] {
            // « Livebox » n'apprend rien sur personne, et rendrait les messages illisibles.
            if technique(n).contains("[…]") {
                prives.push(n.clone());
            }
        }
    }
    let programmes: Vec<&str> = d.portes.iter().map(|p| p.programme.as_str()).collect();
    let propre = |t: &str| nettoyer(t, &prives, &programmes);
    let en_ligne = d.appareils.iter().filter(|a| d.maintenant - a.derniere_vue < 300).count();

    let mut r = String::new();
    let mut ligne = |t: String| {
        let _ = writeln!(r, "{t}");
    };
    ligne("--- Rapport de Vigilune ---".into());
    if d.demo {
        ligne("Démonstration : tout est inventé.".into());
    }
    ligne(format!("Version : {} ({}), lancée {}", d.version, if d.installee { "installée" } else { "copie simple" }, age(d.maintenant - d.depuis as i64, d.maintenant)));
    ligne(format!("Windows : {}", d.windows));
    ligne(String::new());
    let v = d.box_;
    ligne(format!("Box : {}", if !v.presente { "non reconnue" } else if v.genre.is_empty() { "reconnue par UPnP" } else { connu(&v.genre, &["bbox", "freebox", "livebox", "demo"]) }));
    ligne(format!("Modèle : {} | version : {}", ou_rien(technique(&v.modele)), ou_rien(v.version.chars().filter(|c| c.is_ascii_digit() || *c == '.').take(20).collect())));
    ligne(format!("Connectée : {} | portes lisibles : {} | liste complète : {} | blocage possible : {}", oui(v.connectee), oui(v.lisible), oui(v.complete), oui(v.pilotable)));
    if !v.message.is_empty() {
        ligne(format!("Message : {}", propre(&v.message)));
    }
    ligne(match box_ {
        Some(a) => format!("Nom affiché : {} | se présente : {} | nom réseau : {}", ou_rien(a.nom_clair.into()), ou_rien(technique(&a.presente)), ou_rien(technique(&a.nom_reseau))),
        None => "La box n'est pas dans la liste des appareils.".into(),
    });
    ligne(format!("Portes ouvertes vers Internet : {} | distributeurs d'adresses : {}", d.ouvertures, d.distributeurs));
    ligne(String::new());
    ligne(format!("Réseau trouvé : {} | surveillé : {} | apprentissage : {}", oui(d.reseau || d.ailleurs), oui(d.reseau), if d.apprentissage { "en cours" } else { "terminé" }));
    ligne(format!("Appareils : {}, dont {en_ligne} en ligne", d.appareils.len()));
    ligne(format!("Types : {}", compter(d.appareils.iter().map(|a| connu(&a.genre, &GENRES)))));
    ligne(format!("Liaison : {}", compter(d.appareils.iter().map(|a| match a.lien.as_str() { "" => "inconnue", "câble" => "câble", _ => "Wi-Fi" }))));
    ligne(format!("Dernière recherche : {} | déjà examinés : {}", age(d.dernier_scan, d.maintenant), d.appareils.iter().filter(|a| a.examen > 0).count()));
    ligne(String::new());
    ligne(format!("Programmes relevés : {} | dernier passage : {}", d.portes.len(), age(d.dernier_passage, d.maintenant)));
    ligne(format!("Signatures : {}", compter(d.portes.iter().map(|p| connu(&p.signature, &["valide", "absente", "non_reconnue", "alteree", "illisible"])))));
    ligne(format!("Encore à vérifier : {}", d.portes.iter().filter(|p| p.statut == "a_verifier" && p.niveau != "info").count()));
    ligne(format!("Listes de réseaux dangereux : {} entrées, téléchargées {}", d.listes.1, age(d.listes.0, d.maintenant)));
    ligne(String::new());
    if d.incidents.is_empty() && d.affichees.is_empty() {
        ligne("Aucune erreur depuis le lancement.".into());
    } else {
        ligne("Erreurs depuis le lancement :".into());
        for i in d.incidents.iter().rev() {
            ligne(format!("- {} ({} fois, {})", propre(&i.texte), i.fois, age(i.quand, d.maintenant)));
        }
        for t in d.affichees.iter().take(8) {
            ligne(format!("- affiché : {}", propre(t)));
        }
    }
    r
}

fn ou_rien(t: String) -> String {
    if t.is_empty() { "rien".into() } else { t }
}

/// « 10 (22H2, 19045) ». Windows 11 se dit encore « 10 » : seul son numéro le trahit.
pub fn windows() -> String {
    let lire = |nom: PCWSTR| {
        let (mut t, mut n) = ([0u16; 64], 128u32);
        let r = unsafe { RegGetValueW(HKEY_LOCAL_MACHINE, w!("SOFTWARE\\Microsoft\\Windows NT\\CurrentVersion"), nom, RRF_RT_REG_SZ, None, Some(t.as_mut_ptr().cast()), Some(&mut n)) };
        if r.is_ok() { String::from_utf16_lossy(&t[..(n as usize / 2).saturating_sub(1)]) } else { String::new() }
    };
    let numero = lire(w!("CurrentBuildNumber"));
    format!("{} ({}, {numero})", if numero.parse::<u32>().is_ok_and(|n| n >= 22_000) { 11 } else { 10 }, lire(w!("DisplayVersion")))
}

/// Un nouveau fichier à chaque fois : un ancien rapport n'est jamais écrasé.
pub fn enregistrer(dossier: &Path, texte: &str) -> Result<String, String> {
    for n in 1..100 {
        let nom = if n == 1 { "Vigilune-rapport.txt".into() } else { format!("Vigilune-rapport-{n}.txt") };
        match std::fs::File::create_new(dossier.join(&nom)) {
            Ok(mut f) => {
                f.write_all(texte.replace("\r\n", "\n").replace('\n', "\r\n").as_bytes()).map_err(|e| format!("Le rapport n'a pas pu s'enregistrer : {e}"))?;
                return Ok(nom);
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
            Err(e) => return Err(format!("Le rapport n'a pas pu s'enregistrer : {e}")),
        }
    }
    Err("Il y a déjà beaucoup de rapports dans vos téléchargements : supprimez les anciens.".into())
}

/// La page des problèmes, dans le navigateur. L'adresse est fixe et ne contient rien du rapport.
#[tauri::command]
pub fn page_problemes() {
    unsafe {
        ShellExecuteW(None, w!("open"), w!("https://github.com/Nalro-ia/Vigilune/issues/new"), PCWSTR::null(), PCWSTR::null(), SW_SHOWNORMAL);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::base;

    #[test]
    fn garde_le_materiel_pas_les_noms() {
        for (avant, apres) in [
            ("Sagemcom NB6VAC-FXC-r2", "Sagemcom NB6VAC […] r2"),
            ("BboxTV.home", "BboxTV […]"),
            ("F@st5688b", "F@st5688b"),
            ("paul@free.fr", "[…]"),
            ("GEN8", "GEN8"),
            ("BOX10H-SER-r0", "BOX10H […] r0"),
            ("Freebox de Paul", "Freebox […]"),
            ("Livebox-Dupont", "Livebox […]"),
            ("freeboxpaul", "[…]"),
            ("paul2010", "[…]"),
            ("Livebox 123456789", "Livebox […]"),
            ("", ""),
        ] {
            assert_eq!(technique(avant), apres, "{avant}");
        }
    }

    #[test]
    fn messages_nettoyes() {
        let prives = ["Léa".to_string(), "PC de Léa".into(), "WIFI-DUPONT".into(), "TV".into()];
        for (avant, apres) in [
            ("La box a refusé de répondre (hosts, code 403).", "La box a refusé de répondre (hosts, code 403)."),
            ("La box ne répond pas : http://192.168.1.254/api timeout", "La box ne répond pas : [adresse] timeout"),
            ("hôte (192.168.1.12:80), fin", "hôte [adresse] fin"),
            ("Appareil 00:00:5e:00:53:0a absent", "Appareil [adresse] absent"),
            ("Appareil (00-00-5E-00-53-0A) absent", "Appareil [adresse] absent"),
            ("vers fe80::1%12 et 2001:db8::5", "vers [adresse] et [adresse]"),
            ("Fichier C:\\Users\\Jean Paul\\a b.exe", "Fichier [chemin]"),
            ("ouvrir \"D:\\Photos de Léa\\x.db\" échoue", "ouvrir \"[chemin]\" échoue"),
            ("partage \\\\nas\\maison refusé", "partage [chemin] refusé"),
            ("Cet appareil fait partie du profil « Enfants » de la Freebox.", "Cet appareil fait partie du profil [nom] de la Freebox."),
            ("pc de léa et LÉA sur wifi-dupont", "[nom] et [nom] sur [nom]"),
            ("Léandre reste entier", "Léandre reste entier"),
            ("Code vient de se relancer, code 500", "[nom] vient de se relancer, code 500"),
            ("écrire à a.b@exemple.fr", "écrire à [adresse]"),
            ("série 1234567890123", "série [numéro]"),
            ("guillemet « ouvert Paul", "guillemet [nom]"),
        ] {
            assert_eq!(nettoyer(avant, &prives, &["Code"]), apres, "{avant}");
        }
    }

    #[test]
    fn memes_messages_comptes_une_fois() {
        let mut l = Vec::new();
        (0..50).for_each(|i| retenir(&mut l, "panne", i));
        (0..20).for_each(|i| retenir(&mut l, &format!("autre {i}"), 100 + i));
        retenir(&mut l, "autre 19", 200);
        assert_eq!((l.len(), l[7].fois, l[7].quand), (8, 2, 200));
    }

    /// Une maison pleine de secrets : aucun ne doit se retrouver dans le rapport.
    #[test]
    fn rien_de_personnel() {
        let c = base::preparer(rusqlite::Connection::open_in_memory().unwrap()).unwrap();
        let reseau = "192.168.77.0/24 via 192.168.77.1";
        c.execute_batch(&format!(
            "INSERT INTO appareils (reseau, mac, ip, nom_reseau, nom, marque, type, premiere_vue, derniere_vue, presente, modele, lien, examen) VALUES
               ('{reseau}', '00:00:5E:00:53:01', '192.168.77.1', 'NB6VAC-ZOE', 'Boite de Zoé', 'Marquesecrete', 'box', 1, 990, 'SFR Box de Zoé', '', 'câble', 5),
               ('{reseau}', '00:00:5E:00:53:02', '192.168.77.20', 'iphone-de-zoe', 'Téléphone de Zoé', 'Marquesecrete', 'telephone', 1, 990, 'Zoé Phone', 'Modelesecret', 'Wi-Fi', 0),
               ('{reseau}', '00:00:5E:00:53:03', '192.168.77.21', '', '', '', 'type inventé', 1, 10, '', '', '', 0);
             INSERT INTO portes (cle, sens, programme, chemin, service, signature, editeur, proto, port, adresse, exposee, niveau, raison, premiere_vue, derniere_vue, site) VALUES
               ('k', 'sortie', 'jeusecret', 'C:\\Users\\zoe\\jeusecret.exe', 'servicesecret', 'absente', 'Editeursecret', 'TCP', 4455, '203.0.113.9', 1, 'attention', 'raisonsecrete', 1, 2, 'site-secret.example');"
        )).unwrap();
        let (appareils, portes) = (base::appareils(&c, reseau).unwrap(), base::portes(&c).unwrap());
        let vue = Vue { presente: true, modele: "SFR NB6VAC-FXC-r2 série 99887766554433".into(), version: "3.4.5-zoe".into(), message: "Profil « Zoé » sur http://192.168.77.1/x".into(), ..Default::default() };
        let mut incidents = Vec::new();
        retenir(&mut incidents, "Téléphone de Zoé (00:00:5E:00:53:02) absent de MaisonSecrete, base C:\\Users\\zoe\\AppData\\x.db", 900);
        let d = Donnees {
            version: "2.7.0", installee: true, demo: false, windows: "10 (22H2, 19045)".into(), depuis: 3600, maintenant: 1000,
            reseau: true, ailleurs: false, passerelle: "192.168.77.1".into(), box_: &vue, appareils: &appareils, portes: &portes, ouvertures: 2, distributeurs: 1,
            listes: (500, 1234), dernier_passage: 999, dernier_scan: 700, apprentissage: false, incidents: &incidents,
            affichees: &["jeusecret vient de se relancer sur PC-SECRET pour zoe".into()],
            prives: vec!["MaisonSecrete".into(), "PC-SECRET".into(), "zoe".into()],
        };
        let r = composer(&d);
        let plat = r.to_lowercase();
        for secret in ["zoé", "zoe", "192.168", "00:00:5e", "203.0", "secret", "users", "4455", "99887766", "inventé"] {
            assert!(!plat.contains(secret), "« {secret} » est dans le rapport :\n{r}");
        }
        for utile in ["Version : 2.7.0 (installée)", "NB6VAC", "Nom affiché : Box SFR", "Appareils : 3, dont 2 en ligne", "absente 1", "vient de se relancer", "1 fois"] {
            assert!(r.contains(utile), "« {utile} » manque :\n{r}");
        }
    }

    #[test]
    fn jamais_ecrase() {
        let d = std::env::temp_dir().join(format!("vigilune-rapport-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        assert_eq!(enregistrer(&d, "un\ndeux").unwrap(), "Vigilune-rapport.txt");
        assert_eq!(enregistrer(&d, "autre").unwrap(), "Vigilune-rapport-2.txt");
        assert_eq!(std::fs::read_to_string(d.join("Vigilune-rapport.txt")).unwrap(), "un\r\ndeux");
        std::fs::remove_dir_all(&d).unwrap();
        assert!(windows().starts_with('1'));
    }
}
