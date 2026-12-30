//! L'examen d'un appareil : quelles portes risquées répondent ? On frappe, on n'entre pas : rien n'est envoyé, aucun mot de passe essayé.

use std::collections::HashMap;
use std::net::{Ipv4Addr, SocketAddr, TcpStream};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;
use std::time::Duration;

use rusqlite::{params, Connection, OptionalExtension, Result};
use serde::Serialize;

use crate::base::{self, maintenant, Evenement};
use crate::etapes::{etapes, Cible};

const PATIENCE: Duration = Duration::from_millis(1200);

/// Porte, nom, ce que c'est, gravité, quoi faire.
type Fiche = (u16, &'static str, &'static str, &'static str, &'static str);

const COUPER: &str = "Si vous ne vous en servez pas, coupez cette fonction dans les réglages de l'appareil.";
const DEMANDER: &str = "Vérifiez qu'un vrai mot de passe la protège, pas celui d'usine.";
const BASE: &str = "Une base de données n'a pas à être visible par toute la maison : limitez-la à la machine qui s'en sert.";
const RIEN: &str = "Rien à faire.";

const PORTES: [Fiche; 40] = [
    (21, "Transfert de fichiers (FTP)", "Vieux partage de fichiers : le mot de passe y circule en clair.", "attention", COUPER),
    (22, "Commande à distance (SSH)", "Permet de piloter l'appareil à distance avec un mot de passe.", "attention", DEMANDER),
    (23, "Commande à distance (Telnet)", "Très ancien accès à distance, sans protection. C'est la porte préférée des virus d'objets connectés.", "critique", "Coupez Telnet dans les réglages de l'appareil. S'il n'y a pas de réglage, mettez l'appareil à jour ou débranchez-le."),
    (53, "Annuaire d'Internet (DNS)", "Traduit les noms de sites en adresses.", "info", RIEN),
    (80, "Page web", "Une page de réglage ou d'information, ouverte dans un navigateur.", "info", RIEN),
    (135, "Service de Windows", "Présent sur tous les PC Windows.", "info", RIEN),
    (139, "Partage de fichiers Windows", "Dossiers et imprimantes partagés, ancienne version.", "info", RIEN),
    (443, "Page web sécurisée", "Une page de réglage ou d'information, ouverte dans un navigateur.", "info", RIEN),
    (445, "Partage de fichiers Windows", "Dossiers et imprimantes partagés avec la maison.", "info", RIEN),
    (554, "Vidéo en direct (RTSP)", "L'image d'une caméra, visible par toute la maison.", "attention", DEMANDER),
    (631, "Impression", "Reçoit les documents à imprimer.", "info", RIEN),
    (1883, "Messages d'objets connectés (MQTT)", "Les ordres des objets connectés y passent, souvent sans mot de passe.", "attention", DEMANDER),
    (2323, "Commande à distance (Telnet)", "Telnet caché sur une porte de secours, fréquent sur un objet infecté.", "critique", "Mettez l'appareil à jour, ou réinitialisez-le. Dans le doute, débranchez-le."),
    (2375, "Docker sans protection", "Donne le contrôle complet de la machine à toute la maison, sans mot de passe.", "critique", "Désactivez « Expose daemon on tcp » dans les réglages de Docker."),
    (3306, "Base de données (MySQL)", "Des données lisibles depuis la maison.", "attention", BASE),
    (3389, "Bureau à distance", "Permet de prendre la main sur ce PC, écran compris.", "attention", "Si personne ne s'en sert : Paramètres Windows, Système, Bureau à distance, désactiver."),
    (5000, "Page web", "Souvent la page de réglage d'un serveur de fichiers, ou AirPlay sur une TV ou un Mac.", "info", RIEN),
    (5432, "Base de données (PostgreSQL)", "Des données lisibles depuis la maison.", "attention", BASE),
    (5555, "Débogage Android (ADB)", "Donne le contrôle complet d'une TV, d'une clé TV ou d'un téléphone Android. Des virus cherchent cette porte.", "critique", "Dans les réglages de l'appareil, ouvrez « Options pour les développeurs » et coupez le débogage ADB."),
    (5900, "Écran à distance (VNC)", "Permet de voir et de piloter l'écran de l'appareil.", "attention", COUPER),
    (5985, "Administration Windows à distance", "Permet de commander ce PC à distance.", "attention", COUPER),
    (6379, "Base de données (Redis)", "Souvent sans mot de passe : elle permet parfois de prendre la machine.", "critique", BASE),
    (7547, "Gestion par un opérateur", "Permet à un fournisseur de régler l'appareil à distance.", "attention", "Normal sur une box, étonnant ailleurs. Mettez l'appareil à jour."),
    (8008, "Diffusion vers la TV", "Reçoit les vidéos envoyées depuis un téléphone.", "info", RIEN),
    (8009, "Diffusion vers la TV", "Reçoit les vidéos envoyées depuis un téléphone (Chromecast).", "info", RIEN),
    (8080, "Page web", "Une page de réglage ou d'information.", "info", RIEN),
    (8443, "Page web sécurisée", "Une page de réglage ou d'information.", "info", RIEN),
    (8883, "Messages d'objets connectés (MQTT)", "Version protégée des ordres d'objets connectés.", "info", RIEN),
    (9100, "Impression directe", "Reçoit les documents à imprimer.", "info", RIEN),
    (9200, "Base de données (Elasticsearch)", "Des données souvent lisibles sans mot de passe.", "attention", BASE),
    (9295, "Lecture à distance PlayStation", "Sert à jouer à distance.", "info", RIEN),
    (11434, "Intelligence artificielle (Ollama)", "Toute la maison peut utiliser cette IA, et effacer ses modèles.", "attention", "Si ce n'est pas voulu, coupez « Expose Ollama to the network » dans ses réglages."),
    (25565, "Serveur Minecraft", "Une partie ouverte à la maison.", "info", RIEN),
    (27017, "Base de données (MongoDB)", "Des données souvent lisibles sans mot de passe.", "attention", BASE),
    (30120, "Serveur de jeu FiveM", "Une partie ouverte à la maison.", "info", RIEN),
    (32400, "Serveur de films (Plex)", "Partage films et musique avec la maison.", "info", RIEN),
    (32764, "Accès caché de routeur", "Porte dérobée connue de vieux routeurs et répéteurs.", "critique", "Mettez l'appareil à jour. Si elle reste ouverte, remplacez-le."),
    (34567, "Caméra ou enregistreur", "Accès direct utilisé par des caméras bon marché, souvent mal protégées.", "attention", DEMANDER),
    (37777, "Caméra ou enregistreur", "Accès direct des caméras Dahua et de leurs copies.", "attention", DEMANDER),
    (62078, "Synchronisation Apple", "Présente sur tous les iPhone et iPad.", "info", RIEN),
];
pub const NOMBRE: usize = PORTES.len();

#[derive(Debug, Serialize)]
pub struct Service {
    pub mac: String,
    pub port: u16,
    pub nom: &'static str,
    pub quoi: &'static str,
    pub niveau: &'static str,
    pub conseil: &'static str,
    /// Le même conseil, pas à pas et adapté à l'appareil. Vide quand il n'y a rien à faire.
    pub etapes: Vec<String>,
    pub accepte: bool,
    pub premiere_vue: i64,
}

/// Ce qui est banal sur une box ou un PC ne l'est pas sur une ampoule.
fn niveau(f: &Fiche, genre: &str) -> &'static str {
    match f.0 {
        7547 | 22 if genre == "box" => "info",
        139 | 445 if !matches!(genre, "ordinateur" | "box" | "imprimante" | "autre") => "attention",
        _ => f.3,
    }
}

/// Une porte banale ailleurs, mais étonnante ici, mérite mieux que « Rien à faire ».
fn conseil(f: &Fiche, niveau: &str) -> &'static str {
    if niveau != "info" && f.4 == RIEN { "C'est étonnant sur cet appareil. Si vous ne partagez pas de fichiers avec lui, coupez cette fonction dans ses réglages." } else { f.4 }
}

/// Frappe à toutes les portes de la liste, plusieurs à la fois.
pub fn frapper(ip: Ipv4Addr) -> Vec<u16> {
    let portes: Vec<u16> = PORTES.iter().map(|f| f.0).collect();
    let mut ouvertes = frapper_a(ip, &portes);
    ouvertes.sort_unstable();
    ouvertes
}

pub fn frapper_a(ip: Ipv4Addr, portes: &[u16]) -> Vec<u16> {
    let (suivante, ouvertes) = (AtomicUsize::new(0), Mutex::new(Vec::new()));
    std::thread::scope(|s| {
        // Dix à la fois : un petit objet connecté n'en supporte pas toujours plus.
        for _ in 0..10 {
            s.spawn(|| {
                while let Some(p) = portes.get(suivante.fetch_add(1, Ordering::Relaxed)) {
                    if TcpStream::connect_timeout(&SocketAddr::from((ip, *p)), PATIENCE).is_ok() {
                        ouvertes.lock().unwrap_or_else(|e| e.into_inner()).push(*p);
                    }
                }
            });
        }
    });
    ouvertes.into_inner().unwrap_or_else(|e| e.into_inner())
}

pub fn connues(c: &Connection, reseau: &str, mac: &str) -> Result<Vec<u16>> {
    c.prepare("SELECT port FROM services WHERE reseau = ?1 AND mac = ?2 AND ouvert = 1")?.query_map([reseau, mac], |l| l.get(0))?.collect()
}

/// Range le résultat et renvoie ce qui mérite une notification.
pub fn enregistrer(c: &Connection, reseau: &str, mac: &str, ouvertes: &[u16]) -> Result<Vec<Evenement>> {
    let quand = maintenant();
    let Some((genre, nom, dernier)) = c
        .query_row(
            "SELECT type, COALESCE(NULLIF(nom, ''), NULLIF(presente, ''), NULLIF(nom_reseau, ''), ip), examen FROM appareils WHERE reseau = ?1 AND mac = ?2",
            [reseau, mac],
            |l| Ok((l.get::<_, String>(0)?, l.get::<_, String>(1)?, l.get::<_, i64>(2)?)),
        )
        .optional()?
    else {
        return Ok(Vec::new());
    };
    let mut alertes = Vec::new();
    let avant = connues(c, reseau, mac)?;
    for f in PORTES.iter().filter(|f| ouvertes.contains(&f.0)) {
        let deja: Option<bool> = c
            .query_row("SELECT accepte FROM services WHERE reseau = ?1 AND mac = ?2 AND port = ?3", params![reseau, mac, f.0], |l| l.get(0))
            .optional()?;
        c.execute(
            "INSERT INTO services (reseau, mac, port, premiere_vue, derniere_vue) VALUES (?1, ?2, ?3, ?4, ?4)
             ON CONFLICT(reseau, mac, port) DO UPDATE SET ouvert = 1, derniere_vue = ?4",
            params![reseau, mac, f.0, quand],
        )?;
        let gravite = niveau(f, &genre);
        if avant.contains(&f.0) || deja == Some(true) || (gravite == "info" && dernier == 0) {
            continue;
        }
        let e = base::noter(c, gravite, "examen", &format!("{nom} : {}", f.1), &format!("Porte {} ouverte. {} {}", f.0, f.2, conseil(f, gravite)))?;
        // Au premier examen, seul le plus grave prévient : le reste attend dans la fenêtre.
        if gravite == "critique" || (gravite == "attention" && dernier > 0) {
            alertes.push(e);
        }
    }
    for p in avant.iter().filter(|p| !ouvertes.contains(p)) {
        c.execute("UPDATE services SET ouvert = 0 WHERE reseau = ?1 AND mac = ?2 AND port = ?3", params![reseau, mac, p])?;
    }
    c.execute("UPDATE appareils SET examen = ?3 WHERE reseau = ?1 AND mac = ?2", params![reseau, mac, quand])?;
    Ok(alertes)
}

pub fn services(c: &Connection, reseau: &str) -> Result<Vec<Service>> {
    let fiches: HashMap<u16, &Fiche> = PORTES.iter().map(|f| (f.0, f)).collect();
    let lignes: Vec<(String, u16, bool, i64, [String; 4])> = c
        .prepare(
            "SELECT s.mac, s.port, s.accepte, s.premiere_vue, a.type, a.marque, a.modele, a.ip FROM services s JOIN appareils a ON a.reseau = s.reseau AND a.mac = s.mac
             WHERE s.reseau = ?1 AND s.ouvert = 1 ORDER BY s.port",
        )?
        .query_map([reseau], |l| Ok((l.get(0)?, l.get(1)?, l.get(2)?, l.get(3)?, [l.get(4)?, l.get(5)?, l.get(6)?, l.get(7)?])))?
        .collect::<Result<_>>()?;
    Ok(lignes
        .into_iter()
        .filter_map(|(mac, port, accepte, premiere_vue, [genre, marque, modele, ip])| {
            let f = fiches.get(&port)?;
            let niveau = niveau(f, &genre);
            let etapes = if niveau == "info" { Vec::new() } else { etapes(port, &Cible { genre: &genre, marque: &marque, modele: &modele, ip: &ip }) };
            Some(Service { mac, port, nom: f.1, quoi: f.2, niveau, conseil: conseil(f, niveau), etapes, accepte, premiere_vue })
        })
        .collect())
}

pub fn accepter(c: &Connection, reseau: &str, mac: &str, port: u16, accepte: bool) -> Result<()> {
    c.execute("UPDATE services SET accepte = ?4 WHERE reseau = ?1 AND mac = ?2 AND port = ?3", params![reseau, mac, port, accepte])?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frappe_vraiment() {
        let ecoute = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = ecoute.local_addr().unwrap().port();
        assert_eq!(frapper_a(Ipv4Addr::LOCALHOST, &[port, 1]), vec![port]);
    }

    #[test]
    fn liste_sans_doublon() {
        assert!(PORTES.windows(2).all(|p| p[0].0 < p[1].0));
    }

    #[test]
    fn chaque_risque_a_ses_etapes() {
        for genre in ["telephone", "tablette", "ordinateur", "tv", "console", "montre", "imprimante", "objet", "box", "autre"] {
            for f in PORTES.iter().filter(|f| niveau(f, genre) != "info") {
                let e = etapes(f.0, &Cible { genre, marque: "", modele: "", ip: "192.168.0.9" });
                assert!((2..=4).contains(&e.len()), "porte {} sur {genre}", f.0);
                assert_ne!(conseil(f, niveau(f, genre)), RIEN, "porte {} sur {genre}", f.0);
            }
        }
        let tele = |marque| etapes(5555, &Cible { genre: "tv", marque, modele: "", ip: "" }).concat();
        assert!(tele("Amazon Technologies Inc.").contains("Ma Fire TV") && !tele("TCL").contains("Fire TV"));
        // Seule la règle générale parle de « cette fonction » : toute porte risquée de la liste doit avoir son propre texte.
        assert!(PORTES.iter().filter(|f| f.3 != "info").all(|f| !etapes(f.0, &Cible { genre: "autre", marque: "", modele: "", ip: "" }).concat().contains("Cherchez cette fonction")));
    }

    #[test]
    fn suivi_des_portes() {
        let c = base::preparer(Connection::open_in_memory().unwrap()).unwrap();
        c.execute("INSERT INTO appareils (reseau, mac, ip, type, premiere_vue, derniere_vue) VALUES ('r', 'M', '1.2.3.4', 'tv', 1, 1)", []).unwrap();
        let voir = |p: &[u16]| enregistrer(&c, "r", "M", p).unwrap().len();
        assert_eq!(voir(&[80, 22]), 0, "premier examen sans notification");
        assert_eq!(voir(&[80, 22]), 0, "pas de répétition");
        assert_eq!(voir(&[80, 22, 5555]), 1, "une porte grave s'ouvre");
        assert_eq!(voir(&[80, 22]), 0);
        assert_eq!(services(&c, "r").unwrap().len(), 2, "refermée");
        assert_eq!(voir(&[22, 5555, 80]), 1, "rouverte : resignalée");
        accepter(&c, "r", "M", 5555, true).unwrap();
        voir(&[]);
        assert_eq!(voir(&[5555]), 0, "acceptée : silencieuse");
        assert_eq!(enregistrer(&c, "r", "inconnu", &[23]).unwrap().len(), 0);
        assert_eq!(niveau(PORTES.iter().find(|f| f.0 == 7547).unwrap(), "box"), "info");
        assert_eq!(niveau(PORTES.iter().find(|f| f.0 == 445).unwrap(), "objet"), "attention");
    }
}
