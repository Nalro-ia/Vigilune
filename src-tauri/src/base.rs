//! Mémoire de Vigilune : une base SQLite, lisible aussi par un autre programme.

use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

use rusqlite::{params, Connection, OptionalExtension, Result};
use serde::Serialize;

use crate::bbox::Ouverture;

pub fn maintenant() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64)
}

/// Le programme s'appelait Sentinelle : la première fois, il reprend une copie de l'historique. L'ancien dossier reste intact.
pub fn reprendre(ancien: &Path, dossier: &Path) -> std::result::Result<(), Box<dyn std::error::Error>> {
    let (de, vers) = (ancien.join("sentinelle.db"), dossier.join("vigilune.db"));
    if vers.exists() || !de.exists() {
        return Ok(());
    }
    // Copie faite par SQLite, donc complète même si l'ancien programme tourne, et mise en place d'un seul coup.
    let provisoire = dossier.join("reprise.db");
    let _ = std::fs::remove_file(&provisoire);
    let c = Connection::open(&de)?;
    c.busy_timeout(std::time::Duration::from_secs(5))?;
    c.execute("VACUUM INTO ?1", [provisoire.display().to_string()])?;
    let _ = std::fs::copy(ancien.join("fenetre.json"), dossier.join("fenetre.json"));
    std::fs::rename(&provisoire, &vers)?;
    Ok(())
}

pub fn ouvrir(fichier: &Path) -> Result<Connection> {
    preparer(Connection::open(fichier)?)
}

pub fn preparer(c: Connection) -> Result<Connection> {
    c.busy_timeout(std::time::Duration::from_secs(5))?;
    c.execute_batch(
        "PRAGMA journal_mode = WAL;
         CREATE TABLE IF NOT EXISTS appareils (
            reseau TEXT NOT NULL, mac TEXT NOT NULL, ip TEXT NOT NULL,
            nom_reseau TEXT NOT NULL DEFAULT '', nom TEXT NOT NULL DEFAULT '',
            marque TEXT NOT NULL DEFAULT '', type TEXT NOT NULL DEFAULT 'autre',
            statut TEXT NOT NULL DEFAULT 'a_identifier', nouveau INTEGER NOT NULL DEFAULT 0,
            premiere_vue INTEGER NOT NULL, derniere_vue INTEGER NOT NULL,
            PRIMARY KEY (reseau, mac));
         CREATE TABLE IF NOT EXISTS portes (
            cle TEXT PRIMARY KEY, sens TEXT NOT NULL, programme TEXT NOT NULL, chemin TEXT NOT NULL,
            service TEXT NOT NULL DEFAULT '', signature TEXT NOT NULL, editeur TEXT NOT NULL,
            proto TEXT NOT NULL, port INTEGER NOT NULL, adresse TEXT NOT NULL, exposee INTEGER NOT NULL,
            niveau TEXT NOT NULL, raison TEXT NOT NULL, statut TEXT NOT NULL DEFAULT 'a_verifier',
            ouverte INTEGER NOT NULL DEFAULT 1, premiere_vue INTEGER NOT NULL, derniere_vue INTEGER NOT NULL);
         CREATE TABLE IF NOT EXISTS evenements (
            id INTEGER PRIMARY KEY, quand INTEGER NOT NULL, niveau TEXT NOT NULL,
            categorie TEXT NOT NULL, titre TEXT NOT NULL, detail TEXT NOT NULL);
         CREATE TABLE IF NOT EXISTS ouvertures (
            reseau TEXT NOT NULL, cle TEXT NOT NULL, source TEXT NOT NULL, nom TEXT NOT NULL, port TEXT NOT NULL,
            ip TEXT NOT NULL, proto TEXT NOT NULL, active INTEGER NOT NULL, nouveau INTEGER NOT NULL DEFAULT 0,
            PRIMARY KEY (reseau, cle));
         CREATE TABLE IF NOT EXISTS services (
            reseau TEXT NOT NULL, mac TEXT NOT NULL, port INTEGER NOT NULL, ouvert INTEGER NOT NULL DEFAULT 1,
            accepte INTEGER NOT NULL DEFAULT 0, premiere_vue INTEGER NOT NULL, derniere_vue INTEGER NOT NULL,
            PRIMARY KEY (reseau, mac, port));
         CREATE TABLE IF NOT EXISTS presences (
            reseau TEXT NOT NULL, mac TEXT NOT NULL, debut INTEGER NOT NULL, fin INTEGER NOT NULL,
            PRIMARY KEY (reseau, mac, debut)) WITHOUT ROWID;
         CREATE TABLE IF NOT EXISTS reglages (cle TEXT PRIMARY KEY, valeur TEXT NOT NULL);",
    )?;
    // Colonnes ajoutées après la première version.
    const TEXTE: &str = "TEXT NOT NULL DEFAULT ''";
    const NOMBRE: &str = "INTEGER NOT NULL DEFAULT 0";
    for (table, colonne, genre) in [
        ("appareils", "presente", TEXTE),
        ("appareils", "modele", TEXTE),
        ("appareils", "lien", TEXTE),
        ("appareils", "bande", TEXTE),
        ("appareils", "signal", NOMBRE),
        ("appareils", "debit", NOMBRE),
        ("appareils", "mesure", NOMBRE),
        ("appareils", "examen", NOMBRE),
        ("appareils", "bloque", NOMBRE),
        ("appareils", "auto", NOMBRE),
        ("portes", "description", TEXTE),
        ("portes", "lanceur", TEXTE),
        ("portes", "site", TEXTE),
    ] {
        let existe: bool = c.query_row("SELECT COUNT(*) FROM pragma_table_info(?1) WHERE name = ?2", [table, colonne], |l| l.get(0))?;
        if !existe {
            c.execute_batch(&format!("ALTER TABLE {table} ADD COLUMN {colonne} {genre}"))?;
        }
    }
    // « Suspect » ne faisait que colorer en rouge : ces appareils sont maintenant surveillés.
    c.execute("UPDATE appareils SET statut = 'surveille' WHERE statut = 'suspect'", [])?;
    Ok(c)
}

pub fn reglage(c: &Connection, cle: &str) -> Result<Option<String>> {
    c.query_row("SELECT valeur FROM reglages WHERE cle = ?1", [cle], |l| l.get(0)).optional()
}

pub fn regler(c: &Connection, cle: &str, valeur: &str) -> Result<()> {
    c.execute("INSERT INTO reglages VALUES (?1, ?2) ON CONFLICT(cle) DO UPDATE SET valeur = ?2", params![cle, valeur])?;
    Ok(())
}

#[derive(Clone, Debug, Serialize)]
pub struct Evenement {
    pub id: i64,
    pub quand: i64,
    pub niveau: String,
    pub categorie: String,
    pub titre: String,
    pub detail: String,
}

pub fn noter(c: &Connection, niveau: &str, categorie: &str, titre: &str, detail: &str) -> Result<Evenement> {
    let quand = maintenant();
    c.execute(
        "INSERT INTO evenements (quand, niveau, categorie, titre, detail) VALUES (?1, ?2, ?3, ?4, ?5)",
        params![quand, niveau, categorie, titre, detail],
    )?;
    Ok(Evenement {
        id: c.last_insert_rowid(),
        quand,
        niveau: niveau.into(),
        categorie: categorie.into(),
        titre: titre.into(),
        detail: detail.into(),
    })
}

#[derive(Debug, Serialize)]
pub struct Appareil {
    pub mac: String,
    pub ip: String,
    pub nom_reseau: String,
    pub nom: String,
    pub marque: String,
    #[serde(rename = "type")]
    pub genre: String,
    pub statut: String,
    pub nouveau: bool,
    pub premiere_vue: i64,
    pub derniere_vue: i64,
    pub mac_aleatoire: bool,
    /// Le nom et le modèle que l'appareil donne lui-même.
    pub presente: String,
    pub modele: String,
    /// Un nom compréhensible quand le sien est technique, sinon rien.
    pub nom_clair: &'static str,
    /// « Wi-Fi » ou « câble », d'après la box.
    pub lien: String,
    /// Le Wi-Fi mesuré par la box : bande en GHz, signal en dBm, vitesse en Mb/s, heure de la mesure (0 : jamais).
    pub bande: String,
    pub signal: i64,
    pub debit: i64,
    pub mesure: i64,
    /// Heure du dernier examen de ses portes (0 : jamais).
    pub examen: i64,
    /// Depuis quand la box lui coupe Internet, à la demande de l'utilisateur (0 : non).
    pub bloque: i64,
    /// Bloqué d'office à son arrivée, sans que personne l'ait demandé.
    pub auto: bool,
}

impl Appareil {
    /// Le nom affiché partout : celui de l'utilisateur d'abord.
    pub fn nom_affiche(&self) -> String {
        [&self.nom, self.nom_clair, &self.presente, &self.nom_reseau, &self.mac].into_iter().find(|n| !n.is_empty()).unwrap_or_default().to_string()
    }
}

/// Enregistre la décision de l'utilisateur sur un appareil.
pub fn nommer(c: &Connection, reseau: &str, mac: &str, nom: &str, genre: &str, statut: &str) -> Result<()> {
    let nom: String = nom.trim().chars().filter(|c| !c.is_control()).take(60).collect();
    let avant: String = c.query_row("SELECT statut FROM appareils WHERE reseau = ?1 AND mac = ?2", params![reseau, mac], |l| l.get(0))?;
    c.execute(
        "UPDATE appareils SET nom = ?3, type = ?4, statut = ?5, nouveau = 0 WHERE reseau = ?1 AND mac = ?2",
        params![reseau, mac, nom, genre, statut],
    )?;
    if avant != statut {
        let quoi = match statut {
            "connu" => "reconnu comme un appareil de la maison",
            "surveille" => "surveillé, chaque retour sera signalé",
            _ => "remis à identifier",
        };
        noter(c, "info", "appareil", &format!("{} : {quoi}", if nom.is_empty() { mac } else { &nom }), "Décision prise dans Vigilune.")?;
    }
    Ok(())
}

pub fn appareils(c: &Connection, reseau: &str) -> Result<Vec<Appareil>> {
    c.prepare(
        "SELECT mac, ip, nom_reseau, nom, marque, type, statut, nouveau, premiere_vue, derniere_vue, presente, modele, lien,
                bande, signal, debit, mesure, examen, bloque, auto
         FROM appareils WHERE reseau = ?1",
    )?
    .query_map([reseau], |l| {
        let mac: String = l.get(0)?;
        let mut a = Appareil {
            nom_clair: "",
            mac_aleatoire: crate::appareils::mac_aleatoire(&mac),
            mac,
            ip: l.get(1)?,
            nom_reseau: l.get::<_, String>(2).map(|n| if crate::appareils::nom_banal(&n) { String::new() } else { n })?,
            nom: l.get(3)?,
            marque: l.get(4)?,
            genre: l.get(5)?,
            statut: l.get(6)?,
            nouveau: l.get(7)?,
            premiere_vue: l.get(8)?,
            derniere_vue: l.get(9)?,
            presente: l.get(10)?,
            modele: l.get(11)?,
            lien: l.get(12)?,
            bande: l.get(13)?,
            signal: l.get(14)?,
            debit: l.get(15)?,
            mesure: l.get(16)?,
            examen: l.get(17)?,
            bloque: l.get(18)?,
            auto: l.get(19)?,
        };
        // La box ne se renomme pas : c'est elle qui mène à Internet, et Vigilune lui donne le nom de son opérateur.
        if reseau.ends_with(&format!(" via {}", a.ip)) {
            (a.genre, a.statut, a.nouveau) = ("box".into(), "connu".into(), false);
            a.nom.clear();
        }
        a.nom_clair = crate::appareils::nom_clair(&a.genre, &a.presente, &a.nom_reseau, &a.modele, &a.marque);
        Ok(a)
    })?
    .collect()
}

#[derive(Debug, Serialize)]
pub struct Porte {
    pub cle: String,
    pub sens: String,
    pub programme: String,
    pub chemin: String,
    pub service: String,
    pub signature: String,
    pub editeur: String,
    pub proto: String,
    pub port: u16,
    pub adresse: String,
    pub exposee: bool,
    pub niveau: String,
    pub raison: String,
    pub statut: String,
    pub ouverte: bool,
    pub premiere_vue: i64,
    pub derniere_vue: i64,
    pub description: String,
    pub lanceur: String,
    pub site: String,
    pub quoi: String,
    pub conseil: String,
    /// Le pare-feu de Windows lui coupe le réseau, à la demande de l'utilisateur.
    pub bloque: bool,
}

pub fn portes(c: &Connection) -> Result<Vec<Porte>> {
    let mut liste = lire_portes(c)?;
    for p in &mut liste {
        (p.quoi, p.conseil) = crate::connaissances::expliquer(p);
    }
    Ok(liste)
}

fn lire_portes(c: &Connection) -> Result<Vec<Porte>> {
    c.prepare(
        "SELECT cle, sens, programme, chemin, service, signature, editeur, proto, port, adresse, exposee,
                niveau, raison, statut, ouverte, premiere_vue, derniere_vue, description, lanceur, site
         FROM portes ORDER BY ouverte DESC, derniere_vue DESC LIMIT 1000",
    )?
    .query_map([], |l| {
        Ok(Porte {
            cle: l.get(0)?,
            sens: l.get(1)?,
            programme: l.get(2)?,
            chemin: l.get(3)?,
            service: l.get(4)?,
            signature: l.get(5)?,
            editeur: l.get(6)?,
            proto: l.get(7)?,
            port: l.get(8)?,
            adresse: l.get(9)?,
            exposee: l.get(10)?,
            niveau: l.get(11)?,
            raison: l.get(12)?,
            statut: l.get(13)?,
            ouverte: l.get(14)?,
            premiere_vue: l.get(15)?,
            derniere_vue: l.get(16)?,
            description: l.get(17)?,
            lanceur: l.get(18)?,
            site: l.get(19)?,
            quoi: String::new(),
            conseil: String::new(),
            bloque: false,
        })
    })?
    .collect()
}

pub fn ouvertures(c: &Connection, reseau: &str) -> Result<Vec<Ouverture>> {
    c.prepare("SELECT cle, source, nom, port, ip, proto, active, nouveau FROM ouvertures WHERE reseau = ?1 ORDER BY active DESC, source, nom")?
        .query_map([reseau], |l| {
            Ok(Ouverture {
                cle: l.get(0)?,
                source: l.get(1)?,
                nom: l.get(2)?,
                port: l.get(3)?,
                ip: l.get(4)?,
                proto: l.get(5)?,
                active: l.get(6)?,
                nouveau: l.get(7)?,
            })
        })?
        .collect()
}

pub fn evenements(c: &Connection, nombre: u32) -> Result<Vec<Evenement>> {
    journal(c, 0, nombre)
}

/// Les événements depuis une date, le plus récent d'abord.
pub fn journal(c: &Connection, depuis: i64, nombre: u32) -> Result<Vec<Evenement>> {
    c.prepare("SELECT id, quand, niveau, categorie, titre, detail FROM evenements WHERE quand >= ?1 ORDER BY id DESC LIMIT ?2")?
        .query_map(params![depuis, nombre], |l| {
            Ok(Evenement { id: l.get(0)?, quand: l.get(1)?, niveau: l.get(2)?, categorie: l.get(3)?, titre: l.get(4)?, detail: l.get(5)? })
        })?
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn journal_par_periode() {
        let c = preparer(Connection::open_in_memory().unwrap()).unwrap();
        for quand in [100, 200, 300] {
            c.execute("INSERT INTO evenements (quand, niveau, categorie, titre, detail) VALUES (?1, 'info', 'essai', 't', 'd')", [quand]).unwrap();
        }
        let dates = |depuis, nombre| journal(&c, depuis, nombre).unwrap().iter().map(|e| e.quand).collect::<Vec<_>>();
        assert_eq!(dates(200, 10), [300, 200]);
        assert_eq!(dates(0, 2), [300, 200], "les plus récents quand il y en a trop");
    }

    #[test]
    fn historique_repris_une_seule_fois() {
        let racine = std::env::temp_dir().join(format!("vigilune-reprise-{}", std::process::id()));
        let (ancien, nouveau) = (racine.join("Sentinelle"), racine.join("Vigilune"));
        std::fs::create_dir_all(&ancien).unwrap();
        std::fs::create_dir_all(&nouveau).unwrap();
        reprendre(&ancien, &nouveau).unwrap();
        assert!(!nouveau.join("vigilune.db").exists(), "rien à reprendre");
        // L'ancien programme tourne encore : sa base reste ouverte pendant la copie.
        let avant = ouvrir(&ancien.join("sentinelle.db")).unwrap();
        noter(&avant, "info", "appareil", "Montre : bloqué", "").unwrap();
        reprendre(&ancien, &nouveau).unwrap();
        let apres = ouvrir(&nouveau.join("vigilune.db")).unwrap();
        assert_eq!(evenements(&apres, 10).unwrap().len(), 1);
        noter(&apres, "info", "appareil", "Montre : débloqué", "").unwrap();
        reprendre(&ancien, &nouveau).unwrap();
        assert_eq!(evenements(&apres, 10).unwrap().len(), 2, "la nouvelle base n'est jamais écrasée");
        assert_eq!(evenements(&avant, 10).unwrap().len(), 1, "l'ancienne reste intacte");
        drop((avant, apres));
        let _ = std::fs::remove_dir_all(racine);
    }
}
