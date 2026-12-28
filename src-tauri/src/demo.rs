//! La démonstration (`--demo`) : une maison inventée. Rien n'est cherché, lu ni modifié sur le vrai réseau.

use std::net::Ipv4Addr;

use rusqlite::{params, Connection, Result};

use crate::appareils::Reseau;
use crate::base::{self, maintenant};
use crate::bbox::Vue;
use crate::debit::{Point, Vue as Vue_};

pub const OPTION: &str = "--demo";
pub const REFUS: &str = "Cette action n'existe pas dans la démonstration.";
const CLE: &str = "demo";

pub fn reseau() -> Reseau {
    Reseau { cle: CLE.into(), ip: Ipv4Addr::new(192, 168, 0, 10), masque: 24, passerelle: Ipv4Addr::new(192, 168, 0, 1), mac_locale: mac(10), identite: CLE.into(), nom: "Maison".into() }
}

pub fn vue() -> Vue {
    Vue { presente: true, genre: "demo".into(), pilotable: true, complete: true, lisible: true, modele: "de démonstration".into(), version: "1.0".into(), connectee: true, message: String::new() }
}

/// Le préfixe 00:00:5E:00:53 est réservé aux exemples : il n'appartient à aucun appareil.
fn mac(n: u8) -> String {
    format!("00:00:5E:00:53:{n:02X}")
}

/// Adresse, nom, type, marque, statut, liaison, bande, signal, débit, en ligne.
type Fiche = (u8, &'static str, &'static str, &'static str, &'static str, &'static str, &'static str, i64, i64, bool);
const APPAREILS: [Fiche; 16] = [
    (1, "Box Internet", "box", "", "connu", "", "", 0, 0, true),
    (10, "PC du bureau", "ordinateur", "Intel", "connu", "câble", "", 0, 0, true),
    (11, "PC portable de Léa", "ordinateur", "Intel", "connu", "Wi-Fi", "5", -52, 866, true),
    (12, "Téléphone de Léa", "telephone", "", "connu", "Wi-Fi", "5", -48, 1200, true),
    (13, "Téléphone d'Hugo", "telephone", "", "connu", "Wi-Fi", "5", -57, 866, true),
    (14, "Tablette du salon", "tablette", "Samsung", "connu", "Wi-Fi", "5", -63, 433, true),
    (15, "TV du salon", "tv", "LG", "connu", "câble", "", 0, 0, true),
    (16, "Clé TV de la chambre", "tv", "Amazon", "connu", "Wi-Fi", "2,4", -71, 72, true),
    (17, "Console d'Hugo", "console", "Sony", "connu", "câble", "", 0, 0, true),
    (18, "Imprimante", "imprimante", "Epson", "connu", "Wi-Fi", "2,4", -66, 72, true),
    (19, "Montre de Léa", "montre", "", "connu", "Wi-Fi", "2,4", -58, 65, false),
    (20, "Enceinte de la cuisine", "objet", "Sonos", "connu", "Wi-Fi", "5", -55, 300, true),
    (21, "Ampoule du couloir", "objet", "Espressif", "connu", "Wi-Fi", "2,4", -78, 24, true),
    (22, "Console portable", "console", "Nintendo", "connu", "Wi-Fi", "5", -60, 433, false),
    (23, "", "autre", "Tuya Smart", "a_identifier", "Wi-Fi", "2,4", -69, 65, true),
    (24, "Téléphone d'un invité", "telephone", "", "surveille", "Wi-Fi", "5", -64, 433, true),
];

/// Clé, sens, programme, chemin, éditeur, port, adresse, exposée, niveau, raison, statut.
type Programme = (&'static str, &'static str, &'static str, &'static str, u16, &'static str, bool, &'static str, &'static str, &'static str);
const PROGRAMMES: [Programme; 8] = [
    ("sortie", "firefox", r"C:\Program Files\Mozilla Firefox\firefox.exe", "Mozilla Corporation", 443, "203.0.113.10", false, "info", "Signé par Mozilla Corporation.", "a_verifier"),
    ("sortie", "steam", r"C:\Program Files (x86)\Steam\steam.exe", "Valve Corp.", 443, "203.0.113.24", false, "info", "Signé par Valve Corp..", "a_verifier"),
    ("ecoute", "steam", r"C:\Program Files (x86)\Steam\steam.exe", "Valve Corp.", 27036, "0.0.0.0", true, "attention", "Signé par Valve Corp., mais joignable par les autres appareils si le pare-feu l'autorise. Est-ce voulu ?", "autorise"),
    ("sortie", "Discord", r"C:\Program Files\Discord\Discord.exe", "Discord Inc.", 443, "203.0.113.31", false, "info", "Signé par Discord Inc..", "a_verifier"),
    ("ecoute", "svchost", r"C:\Windows\System32\svchost.exe", "Microsoft Windows Publisher", 135, "0.0.0.0", true, "info", "Service de Windows, signé par Microsoft.", "a_verifier"),
    ("ecoute", "Système Windows", r"C:\Windows\System32\ntoskrnl.exe", "Microsoft Windows", 445, "0.0.0.0", true, "info", "Service de Windows, signé par Microsoft.", "a_verifier"),
    ("ecoute", "serveur-photos", r"D:\Photos\serveur-photos.exe", "", 8090, "0.0.0.0", true, "attention", "Programme sans signature reconnue, joignable par les autres appareils si le pare-feu l'autorise.", "a_verifier"),
    ("ecoute", "spoolsv", r"C:\Windows\System32\spoolsv.exe", "Microsoft Windows", 49670, "127.0.0.1", false, "info", "Porte limitée à ce PC : les autres appareils ne peuvent pas l'utiliser.", "a_verifier"),
];

pub fn remplir(c: &Connection) -> Result<()> {
    let (quand, jour) = (maintenant(), 86_400);
    base::regler(c, &format!("debut|{CLE}"), &(quand - 30 * jour).to_string())?;
    base::noter(c, "info", "vigilune", "Première veille", "8 portes et programmes relevés comme point de départ.")?;
    base::noter(c, "info", "appareil", "Premier relevé de la maison", "15 appareils trouvés. Pendant 24 h, les suivants sont ajoutés sans alerte.")?;
    for (n, nom, genre, marque, statut, lien, bande, signal, debit, present) in APPAREILS {
        let vue = if present { quand } else { quand - 5 * 3600 };
        let nouveau = statut == "a_identifier";
        c.execute(
            "INSERT INTO appareils (reseau, mac, ip, nom, marque, type, statut, nouveau, premiere_vue, derniere_vue, lien, bande, signal, debit, mesure, examen)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16)",
            params![CLE, mac(n), format!("192.168.0.{n}"), nom, marque, genre, statut, nouveau, if nouveau { quand - 900 } else { quand - 30 * jour },
                vue, lien, bande, signal, debit, if signal < 0 { vue } else { 0 }, if n == 10 { 0 } else { quand - 3 * 3600 }],
        )?;
    }
    for (n, port, accepte) in [(1, 53, false), (1, 80, false), (1, 443, false), (15, 8008, false), (16, 5555, false), (16, 8009, false), (17, 9295, false), (18, 631, false), (18, 9100, false), (11, 445, false), (20, 80, false)] {
        c.execute("INSERT INTO services VALUES (?1, ?2, ?3, 1, ?4, ?5, ?5)", params![CLE, mac(n), port, accepte, quand - 3 * 3600])?;
    }
    for (sens, programme, chemin, editeur, port, adresse, exposee, niveau, raison, statut) in PROGRAMMES {
        c.execute(
            "INSERT INTO portes (cle, sens, programme, chemin, signature, editeur, proto, port, adresse, exposee, niveau, raison, statut, premiere_vue, derniere_vue)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, 'TCP', ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14)",
            params![format!("{sens}|{port}|{programme}"), sens, programme, chemin, if editeur.is_empty() { "absente" } else { "valide" }, editeur, port, adresse, exposee, niveau, raison, statut, quand - 20 * jour, quand],
        )?;
    }
    c.execute("UPDATE portes SET lanceur = 'Lancé depuis le Bureau, un dossier ou le menu Démarrer.' WHERE programme = 'serveur-photos'", [])?;
    c.execute("INSERT INTO ouvertures VALUES (?1, 'upnp|1', 'upnp', 'Console d''Hugo', '9308', '192.168.0.17', 'udp', 1, 0)", [CLE])?;
    base::noter(c, "info", "box", "La box ouvre la porte 9308 à Internet", "« Console d'Hugo » mène à l'appareil 192.168.0.17.")?;
    base::noter(c, "critique", "appareil", "Clé TV de la chambre : Débogage Android (ADB)", "La porte 5555 est ouverte à toute la maison.")?;
    base::noter(c, "attention", "appareil", "Nouvel appareil sur le réseau : Tuya Smart", &format!("Adresse 192.168.0.23, identifiant {}. S'il est à vous, donnez-lui un nom ; sinon, changez le mot de passe du Wi-Fi.", mac(23)))?;
    Ok(())
}

/// Une soirée tranquille : une vidéo en cours sur ce PC, un peu de tout dans la maison.
pub fn debit() -> Vue_ {
    let quand = maintenant();
    let vague = |t: i64, n: i64| ((t * 7919 + n * 104_729) % 1000) as f64 / 1000.0;
    let point = |t: i64, base: f64| {
        let paquet = if t.rem_euclid(17) < 5 { 1.0 } else { 0.25 };
        ((base * (paquet + 0.3 * vague(t, 1))) as u64, (base * (0.06 + 0.05 * vague(t, 2))) as u64)
    };
    let maison = (0..45).map(|i| { let t = quand / 60 - 44 + i; let (recu, envoye) = point(t, 86e6); Point { quand: t * 60, recu, envoye } }).collect();
    Vue_ { maintenant: quand, pc: (0..120).map(|i| point(quand - 119 + i, 34e6)).collect(), maison, ligne: 1_000_000_000, suivie: Some(true), par_minute: true }
}

/// Le temps passe aussi dans la maison inventée : les présents restent présents.
pub fn vivre(c: &Connection) -> Result<()> {
    let quand = maintenant();
    c.execute("UPDATE appareils SET derniere_vue = ?1, mesure = CASE WHEN mesure > 0 THEN ?1 ELSE 0 END WHERE derniere_vue > ?1 - 300", [quand])?;
    c.execute("UPDATE portes SET derniere_vue = ?1", [quand])?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maison_inventee() {
        let c = base::preparer(Connection::open_in_memory().unwrap()).unwrap();
        remplir(&c).unwrap();
        vivre(&c).unwrap();
        let tous = base::appareils(&c, CLE).unwrap();
        assert_eq!(tous.len(), APPAREILS.len());
        assert_eq!(tous.iter().filter(|a| a.derniere_vue < maintenant() - 300).count(), 2);
        assert!(tous.iter().all(|a| a.mac.starts_with("00:00:5E:00:53:")));
    }
}
