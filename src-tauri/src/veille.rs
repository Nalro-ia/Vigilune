//! Les règles : ce qui est normal, ce qui est à regarder, ce qui est grave.

use std::collections::{HashMap, HashSet};
use std::net::IpAddr;

use rusqlite::{params, Connection, OptionalExtension, Result};

use crate::bbox::{Hote, Ouverture};
use crate::appareils::{self, Reseau, Trouve};
use crate::base::{self, maintenant, Evenement};
use crate::connaissances;
use crate::presence;
use crate::presentation::Carte;
use crate::systeme::{self, Connexion, Etat, Signature, Signatures};

/// Programmes signés Microsoft, mais capables d'exécuter n'importe quel ordre : souvent détournés.
const INTERPRETES: [&str; 14] = [
    "powershell.exe", "powershell_ise.exe", "pwsh.exe", "cmd.exe", "wscript.exe", "cscript.exe", "mshta.exe",
    "rundll32.exe", "regsvr32.exe", "certutil.exe", "bitsadmin.exe", "nc.exe", "ncat.exe", "msbuild.exe",
];
/// Au-delà, Windows attribue les numéros au hasard : on les regroupe par programme.
const PREMIER_PORT_LIBRE: u16 = 49152;
/// Pendant la première journée, les appareils découverts sont listés sans déclencher d'alerte.
const APPRENTISSAGE: i64 = 24 * 3600;
/// Un appareil surveillé est « revenu » après cette absence. Plus court, un téléphone en veille sonnerait sans arrêt.
const ABSENCE: i64 = 30 * 60;

#[derive(Clone, Debug)]
pub struct Observation {
    pub cle: String,
    pub sortie: bool,
    pub programme: String,
    pub chemin: String,
    pub signature: Signature,
    pub udp: bool,
    pub port: u16,
    pub adresse: String,
    pub exposee: bool,
    pub pid: u32,
    /// Qui l'a lancé, et le site contacté : voir `origine.rs`.
    pub lanceur: String,
    pub site: String,
}

fn nom_fichier(chemin: &str) -> String {
    chemin.rsplit(['\\', '/']).next().unwrap_or("").to_string()
}

pub fn dossier_risque(chemin: &str) -> bool {
    let c = chemin.to_lowercase();
    ["\\downloads\\", "\\téléchargements\\", "\\telechargements\\", "\\temp\\", "\\tmp\\", "\\$recycle.bin\\", "\\users\\public\\"]
        .iter()
        .any(|d| c.contains(d))
}

/// Un outil de commande de Windows : ce qu'il fait dépend entièrement de qui le lance.
pub fn est_outil(chemin: &str) -> bool {
    INTERPRETES.contains(&nom_fichier(chemin).to_lowercase().as_str())
}

fn est_vigilune(chemin: &str) -> bool {
    static MOI: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    MOI.get_or_init(|| std::env::current_exe().map(|c| c.display().to_string()).unwrap_or_default()).eq_ignore_ascii_case(chemin)
}

fn signe_par(s: &Signature) -> String {
    format!("Signé par {}{}", s.editeur, if s.paquet { " (c'est son paquet d'installation qui est signé, et le fichier est bien celui d'origine)" } else { "" })
}

/// Niveau (info, attention, critique) et explication en français simple.
pub fn evaluer(o: &Observation) -> (&'static str, String) {
    let risque = dossier_risque(&o.chemin);
    let signe = o.signature.etat == "valide";
    let interprete = est_outil(&o.chemin);
    let windows = signe && o.signature.editeur.starts_with("Microsoft Windows");

    if est_vigilune(&o.chemin) {
        return ("info", "Vigilune elle-même : la page qui sert à reconnaître vos téléphones, ouverte seulement quand vous la demandez.".into());
    }
    if o.signature.etat != "illisible" && connaissances::deguise_en_windows(&o.programme, &o.signature.editeur) {
        return ("critique", "Il porte le nom d'un composant de Windows, mais Microsoft ne l'a pas signé : déguisement classique d'un virus.".into());
    }
    if o.signature.etat == "alteree" {
        return ("critique", "Le fichier a été modifié après sa signature : il est peut-être infecté.".into());
    }
    if o.sortie {
        return if risque && !signe {
            ("critique", "Programme sans signature, lancé depuis Téléchargements ou un dossier temporaire, qui parle avec Internet.".into())
        } else if interprete {
            ("attention", "Outil de commande de Windows qui parle avec Internet. Normal si vous avez lancé un script, sinon à vérifier.".into())
        } else if risque {
            ("attention", "Programme lancé depuis Téléchargements ou un dossier temporaire, qui parle avec Internet.".into())
        } else if o.chemin.is_empty() || !signe {
            ("attention", "Programme sans signature reconnue qui parle avec Internet. Fréquent pour un outil fait maison ou libre.".into())
        } else {
            ("info", format!("{}.", signe_par(&o.signature)))
        };
    }
    if !o.exposee {
        return if risque {
            ("attention", "Lancé depuis Téléchargements ou un dossier temporaire. La porte reste limitée à ce PC.".into())
        } else {
            ("info", "Porte limitée à ce PC : les autres appareils ne peuvent pas l'utiliser.".into())
        };
    }
    if interprete {
        return ("critique", "Un outil de commande attend des connexions depuis le réseau : c'est la méthode classique pour prendre le contrôle d'un PC.".into());
    }
    if risque && !signe {
        return ("critique", "Programme sans signature, lancé depuis Téléchargements ou un dossier temporaire, joignable depuis le réseau.".into());
    }
    if o.chemin.is_empty() {
        return ("attention", "Programme impossible à identifier, joignable depuis le réseau.".into());
    }
    if windows {
        return ("info", "Service de Windows, signé par Microsoft.".into());
    }
    if !signe {
        return ("attention", "Programme sans signature reconnue, joignable par les autres appareils si le pare-feu l'autorise.".into());
    }
    if o.udp {
        return ("info", format!("{}. Sert en général à trouver les appareils proches.", signe_par(&o.signature)));
    }
    ("attention", format!("{}, mais joignable par les autres appareils si le pare-feu l'autorise. Est-ce voulu ?", signe_par(&o.signature)))
}

/// Regroupe les connexions brutes : une ligne par programme et par porte.
pub fn observer(connexions: &[Connexion], lecteurs: &[(String, String)], signatures: &mut Signatures) -> Vec<Observation> {
    let mut programmes: HashMap<u32, (String, Signature)> = HashMap::new();
    let mut vues: HashMap<String, Observation> = HashMap::new();
    let est_sortie = |c: &Connexion| !c.udp && c.etat == Etat::Etablie && systeme::est_publique(c.distant);
    let utiles: Vec<&Connexion> = connexions
        .iter()
        .filter(|c| c.pid != 0 && (est_sortie(c) || (c.etat == Etat::Ecoute && !(c.udp && c.port >= PREMIER_PORT_LIBRE))))
        .collect();
    for c in &utiles {
        programmes.entry(c.pid).or_insert_with(|| (systeme::chemin_programme(c.pid, lecteurs), Signature::default()));
    }
    signatures.preparer(programmes.values().map(|(chemin, _)| chemin));
    for (chemin, signature) in programmes.values_mut() {
        *signature = signatures.lire(chemin);
    }
    for c in utiles {
        let sortie = est_sortie(c);
        let (chemin, signature) = programmes[&c.pid].clone();
        let o = observation(c, sortie, chemin, signature);
        // `Origines::completer` regroupe ensuite les outils de commande par lanceur.
        let place = if sortie && est_outil(&o.chemin) { format!("{}|{}", o.cle, o.pid) } else { o.cle.clone() };
        match vues.get(&place) {
            // Une même porte ouverte en local et sur le réseau : on garde la plus exposée.
            Some(v) if v.exposee || !o.exposee => {}
            _ => {
                vues.insert(place, o);
            }
        }
    }
    vues.into_values().collect()
}

pub fn observation(c: &Connexion, sortie: bool, chemin: String, signature: Signature) -> Observation {
    let programme = match nom_fichier(&chemin) {
        n if n.is_empty() => "Programme inconnu".to_string(),
        n => n.strip_suffix(".exe").or(n.strip_suffix(".EXE")).unwrap_or(&n).to_string(),
    };
    let exposee = !sortie && !c.local.is_loopback();
    let qui = if chemin.is_empty() { "inconnu".into() } else { chemin.to_lowercase() };
    let cle = if sortie {
        format!("sortie|{qui}")
    } else {
        let port = if c.port >= PREMIER_PORT_LIBRE { "libre".into() } else { c.port.to_string() };
        // L'exposition fait partie de la clé : une porte autorisée en local ne l'est pas pour le réseau.
        format!("ecoute|{}|{port}|{}|{qui}", if c.udp { "udp" } else { "tcp" }, if exposee { "reseau" } else { "local" })
    };
    let (ip, port): (IpAddr, u16) = if sortie { (c.distant, c.port_distant) } else { (c.local, c.port) };
    Observation { cle, sortie, programme, chemin, signature, udp: c.udp, port, adresse: ip.to_string(), exposee, pid: c.pid, lanceur: String::new(), site: String::new() }
}

/// Compare avec la mémoire, note les changements et renvoie les événements qui méritent une notification.
pub fn enregistrer_portes(c: &Connection, vues: &[Observation], services: &HashMap<u32, Vec<String>>) -> Result<Vec<Evenement>> {
    let premier = base::reglage(c, "base_portes")?.is_none();
    let quand = maintenant();
    let mut alertes = Vec::new();
    let mut ouvertes: HashSet<String> =
        c.prepare("SELECT cle FROM portes WHERE ouverte = 1")?.query_map([], |l| l.get(0))?.collect::<Result<_>>()?;

    for o in vues {
        let connue: Option<(String, String, String, bool)> = c
            .query_row("SELECT signature, editeur, statut, ouverte FROM portes WHERE cle = ?1", [&o.cle], |l| {
                Ok((l.get(0)?, l.get(1)?, l.get(2)?, l.get(3)?))
            })
            .optional()?;
        let (niveau, raison) = evaluer(o);
        let service = services.get(&o.pid).map(|s| s.join(", ")).unwrap_or_default();
        let lieu = if o.sortie {
            format!("parle avec Internet ({}, porte {})", if o.site.is_empty() { &o.adresse } else { &o.site }, o.port)
        } else if o.exposee {
            format!("a ouvert la porte {} au réseau", o.port)
        } else {
            format!("a ouvert la porte {} sur ce PC", o.port)
        };
        let site = if o.site.is_empty() { String::new() } else { format!("Site probable : {} ({}). ", o.site, o.adresse) };
        let lanceur = if o.lanceur.is_empty() { String::new() } else { format!("{} ", o.lanceur) };
        let detail = format!("{raison} {lanceur}{site}Fichier : {}", if o.chemin.is_empty() { "inconnu" } else { &o.chemin });
        ouvertes.remove(&o.cle);

        match connue {
            None => {
                c.execute(
                    "INSERT INTO portes (cle, sens, programme, chemin, service, signature, editeur, proto, port, adresse,
                        exposee, niveau, raison, premiere_vue, derniere_vue, description, lanceur, site)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?14, ?15, ?16, ?17)",
                    params![
                        o.cle, if o.sortie { "sortie" } else { "ecoute" }, o.programme, o.chemin, service, o.signature.etat,
                        o.signature.editeur, if o.udp { "UDP" } else { "TCP" }, o.port, o.adresse, o.exposee, niveau, raison, quand,
                        o.signature.description, o.lanceur, o.site
                    ],
                )?;
                if !premier {
                    let e = base::noter(c, niveau, "programme", &format!("{} {lieu}", o.programme), &detail)?;
                    if niveau != "info" {
                        alertes.push(e);
                    }
                }
            }
            Some((signature, editeur, statut, ouverte)) => {
                // Même programme, autre signature : le fichier a été remplacé, l'autorisation ne tient plus.
                // Un paquet vérifié pour la première fois n'est pas un remplacement : avant, Vigilune ne savait pas le lire.
                let mieux_lu = o.signature.paquet && signature != "valide" && signature != "alteree";
                let remplace = !mieux_lu && (signature != o.signature.etat || editeur != o.signature.editeur) && o.signature.etat != "illisible" && signature != "illisible";
                // « C'est réglé » vaut tant que le programme ne revient pas.
                let revient = statut == "regle";
                let statut = if remplace || revient { "a_verifier" } else { statut.as_str() };
                // Rien n'a bougé : on n'use pas le disque toutes les deux secondes pour réécrire la même chose.
                c.execute(
                    "UPDATE portes SET port = ?2, adresse = ?3, niveau = ?4, raison = ?5, signature = ?6, editeur = ?7,
                        statut = ?8, ouverte = 1, derniere_vue = ?9, service = CASE WHEN ?10 = '' THEN service ELSE ?10 END,
                        description = ?11, lanceur = ?12,
                        site = CASE WHEN ?13 = '' AND adresse = ?3 THEN site ELSE ?13 END
                     WHERE cle = ?1 AND (ouverte = 0 OR derniere_vue <= ?9 - 30 OR port <> ?2 OR adresse <> ?3 OR niveau <> ?4
                        OR raison <> ?5 OR signature <> ?6 OR editeur <> ?7 OR statut <> ?8 OR description <> ?11
                        OR lanceur <> ?12 OR (?13 <> '' AND site <> ?13))",
                    params![o.cle, o.port, o.adresse, niveau, raison, o.signature.etat, o.signature.editeur, statut, quand, service, o.signature.description, o.lanceur, o.site],
                )?;
                if remplace {
                    let avant = if editeur.is_empty() { "sans signature".into() } else { format!("signé par {editeur}") };
                    let niveau = if niveau == "info" { "attention" } else { niveau };
                    alertes.push(base::noter(c, niveau, "programme", &format!("{} a changé de signature", o.programme), &format!("Avant : {avant}. {detail}"))?);
                } else if !ouverte && (!o.sortie || revient) && niveau != "info" && statut != "autorise" {
                    alertes.push(base::noter(c, niveau, "programme", &format!("{} {lieu}, à nouveau", o.programme), &detail)?);
                }
            }
        }
    }
    for cle in ouvertes {
        c.execute("UPDATE portes SET ouverte = 0 WHERE cle = ?1", [cle])?;
    }
    if premier {
        base::regler(c, "base_portes", &quand.to_string())?;
        base::noter(c, "info", "vigilune", "Première veille", &format!("{} portes et programmes relevés comme point de départ.", vues.len()))?;
    }
    Ok(alertes)
}

pub fn fin_apprentissage(c: &Connection, reseau: &str) -> Result<i64> {
    let debut = base::reglage(c, &format!("debut|{reseau}"))?.and_then(|v| v.parse::<i64>().ok());
    Ok(debut.map_or(0, |d| d + APPRENTISSAGE))
}

/// Un nom arrive parfois après l'appareil : il sert aussi à deviner le type, s'il était inconnu.
pub fn retenir_nom(c: &Connection, reseau: &str, mac: &str, nom: &str) -> Result<()> {
    if !nom.is_empty() {
        c.execute(
            "UPDATE appareils SET nom_reseau = ?3, type = CASE WHEN type = 'autre' AND statut <> 'connu' THEN ?4 ELSE type END
             WHERE reseau = ?1 AND mac = ?2",
            params![reseau, mac, nom, appareils::deviner_type(nom, "")],
        )?;
    }
    Ok(())
}

/// Retient ce que les appareils disent d'eux-mêmes. Le type choisi par l'utilisateur n'est jamais remplacé.
pub fn enregistrer_presentations(c: &Connection, r: &Reseau, cartes: &HashMap<std::net::Ipv4Addr, Carte>, trouves: &[Trouve]) -> Result<()> {
    for t in trouves {
        if let Some(carte) = cartes.get(&t.ip) {
            // Un répéteur ou un second routeur se dit « box » lui aussi : la vraie est celle qui mène à Internet.
            let genre = if carte.genre == "box" && t.ip != r.passerelle { "" } else { &carte.genre };
            c.execute(
                "UPDATE appareils SET presente = CASE WHEN ?3 = '' THEN presente ELSE ?3 END,
                    modele = CASE WHEN ?4 = '' THEN modele ELSE ?4 END,
                    type = CASE WHEN ?5 = '' OR statut = 'connu' THEN type ELSE ?5 END
                 WHERE reseau = ?1 AND mac = ?2",
                params![r.cle, t.mac, carte.nom, carte.modele, genre],
            )?;
        }
    }
    Ok(())
}

pub fn enregistrer_appareils(c: &Connection, r: &Reseau, trouves: &[Trouve], cartes: &HashMap<std::net::Ipv4Addr, Carte>) -> Result<Vec<Evenement>> {
    let quand = maintenant();
    let mut alertes = Vec::new();
    let cle_debut = format!("debut|{}", r.cle);
    if base::reglage(c, &cle_debut)?.is_none() {
        base::regler(c, &cle_debut, &quand.to_string())?;
        base::noter(c, "info", "appareil", "Premier relevé de la maison", &format!("{} appareils trouvés. Pendant 24 h, les suivants sont ajoutés sans alerte.", trouves.len()))?;
    }
    let apprentissage = quand < fin_apprentissage(c, &r.cle)?;

    for t in trouves {
        let connu: Option<(String, i64, i64, String)> = c
            .query_row(
                "SELECT statut, derniere_vue, bloque, COALESCE(NULLIF(nom, ''), NULLIF(presente, ''), NULLIF(nom_reseau, ''), NULLIF(marque, ''), mac)
                 FROM appareils WHERE reseau = ?1 AND mac = ?2",
                params![r.cle, t.mac],
                |l| Ok((l.get(0)?, l.get(1)?, l.get(2)?, l.get(3)?)),
            )
            .optional()?;
        if let Some((statut, vue, bloque, nom)) = connu {
            if statut == "surveille" && vue < quand - ABSENCE {
                let detail = format!("Adresse {}. Vous avez demandé à être prévenu de ses retours.{}", t.ip, if bloque > 0 { " Son accès à Internet reste coupé." } else { "" });
                alertes.push(base::noter(c, "attention", "appareil", &format!("Appareil surveillé de retour : {nom}"), &detail)?);
            }
            c.execute(
                "UPDATE appareils SET ip = ?3, derniere_vue = ?4 WHERE reseau = ?1 AND mac = ?2",
                params![r.cle, t.mac, t.ip.to_string(), quand],
            )?;
            retenir_nom(c, &r.cle, &t.mac, &t.nom)?;
            continue;
        }
        let marque = appareils::constructeur(&t.mac);
        let (genre, statut) = if t.ip == r.passerelle {
            ("box", "connu")
        } else if t.ip == r.ip {
            ("ordinateur", "connu")
        } else {
            (appareils::deviner_type(&t.nom, &marque), "a_identifier")
        };
        let nouveau = !apprentissage && statut != "connu";
        c.execute(
            "INSERT INTO appareils (reseau, mac, ip, nom_reseau, marque, type, statut, nouveau, premiere_vue, derniere_vue)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?9)",
            params![r.cle, t.mac, t.ip.to_string(), t.nom, marque, genre, statut, nouveau, quand],
        )?;
        let presente = cartes.get(&t.ip).map(|c| c.nom.clone()).unwrap_or_default();
        let clair = appareils::nom_clair(genre, &presente, &t.nom, "", &marque);
        let qui = [clair, &presente, &t.nom, &marque].into_iter().find(|s| !s.is_empty()).unwrap_or("Appareil sans nom").to_string();
        let e = base::noter(
            c,
            if nouveau { "attention" } else { "info" },
            "appareil",
            &format!("{} : {qui}", if nouveau { "Nouvel appareil sur le réseau" } else { "Appareil relevé" }),
            &format!(
                "Adresse {}, identifiant {}.{}",
                t.ip,
                t.mac,
                if nouveau { " S'il est à vous, donnez-lui un nom ; sinon, changez le mot de passe du Wi-Fi." } else { "" }
            ),
        )?;
        if nouveau {
            alertes.push(e);
        }
    }
    presence::noter(c, &r.cle, trouves.iter().map(|t| t.mac.as_str()), quand)?;
    enregistrer_presentations(c, r, cartes, trouves)?;
    alertes.extend(surveiller_box(c, r, trouves)?);
    Ok(alertes)
}

/// Retient comment chaque appareil est relié à la box, et ce qu'il capte en Wi-Fi.
pub fn enregistrer_liens(c: &Connection, reseau: &str, hotes: &[Hote]) -> Result<()> {
    for h in hotes.iter().filter(|h| h.actif && !h.lien.is_empty()) {
        c.execute("UPDATE appareils SET lien = ?3 WHERE reseau = ?1 AND mac = ?2", params![reseau, h.mac, h.lien])?;
        if let Some(w) = &h.wifi {
            c.execute(
                "UPDATE appareils SET bande = ?3, signal = ?4, debit = ?5, mesure = ?6 WHERE reseau = ?1 AND mac = ?2",
                params![reseau, h.mac, w.bande, w.signal, w.debit, maintenant()],
            )?;
        }
    }
    Ok(())
}

/// La box fait foi : un blocage retiré depuis son panneau disparaît ici, un blocage qu'elle applique sans l'avoir confirmé s'affiche.
pub fn verifier_blocages(c: &Connection, reseau: &str, coupes: &[String]) -> Result<Vec<Evenement>> {
    let mut alertes = Vec::new();
    for a in base::appareils(c, reseau)? {
        let coupe = coupes.contains(&a.mac);
        // Un blocage tout récent n'est peut-être pas encore dans la réponse de la box.
        if coupe == (a.bloque > 0) || (!coupe && a.bloque > maintenant() - 120) {
            continue;
        }
        // Coupé d'office puis rendu depuis la box : la marque reste, pour ne pas le recouper.
        c.execute("UPDATE appareils SET bloque = ?3, auto = CASE WHEN ?3 > 0 THEN 0 ELSE auto END WHERE reseau = ?1 AND mac = ?2", params![reseau, a.mac, if coupe { maintenant() } else { 0 }])?;
        let nom = a.nom_affiche();
        alertes.push(if coupe {
            base::noter(c, "attention", "appareil", &format!("{nom} est bloqué"), "La box lui coupe Internet. Pour le lui rendre, ouvrez sa fiche et cliquez sur « Débloquer ».")?
        } else {
            base::noter(c, "attention", "appareil", &format!("{nom} n'est plus bloqué"), "Le blocage a été retiré dans la box, sans passer par Vigilune. Vous pouvez le remettre depuis sa fiche.")?
        });
    }
    Ok(alertes)
}

/// Compare les portes ouvertes dans la box avec le relevé précédent.
pub fn enregistrer_ouvertures(c: &Connection, reseau: &str, vues: &[Ouverture], releve: &str) -> Result<Vec<Evenement>> {
    let mut alertes = Vec::new();
    let avant = base::ouvertures(c, reseau)?;
    // Une box tout juste connectée montre d'un coup ses vieilles règles : ce premier relevé n'alerte pas.
    let cle = format!("ouvertures{releve}|{reseau}");
    let premier = base::reglage(c, &cle)?.is_none();
    base::regler(c, &cle, "1")?;
    c.execute("DELETE FROM ouvertures WHERE reseau = ?1", [reseau])?;
    for o in vues {
        let ancienne = avant.iter().find(|a| a.cle == o.cle);
        let ouverte = o.active && !ancienne.is_some_and(|a| a.active);
        // Les jeux et consoles ouvrent et ferment des portes tout seuls (UPnP) : journal, sans alerte.
        let alerte = ouverte && !premier && o.source != "upnp";
        let nouveau = o.active && (alerte || ancienne.is_some_and(|a| a.nouveau));
        c.execute(
            "INSERT OR REPLACE INTO ouvertures VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
            params![reseau, o.cle, o.source, o.nom, o.port, o.ip, o.proto, o.active, nouveau],
        )?;
        if ouverte {
            let (titre, detail) = if o.source == "dmz" {
                ("La box ouvre tout un appareil à Internet".to_string(), format!("{} reçoit toutes les connexions venues d'Internet (DMZ).", o.ip))
            } else {
                (format!("La box ouvre la porte {} à Internet", o.port), format!("« {} » mène à l'appareil {}.", o.nom, o.ip))
            };
            let conseil = if alerte { " Si vous n'avez rien changé dans la box, fermez-la et changez le mot de passe de la box." } else { "" };
            let e = base::noter(c, if alerte { "attention" } else { "info" }, "box", &titre, &format!("{detail}{conseil}"))?;
            if alerte {
                alertes.push(e);
            }
        }
    }
    for a in avant.iter().filter(|a| a.active && !vues.iter().any(|o| o.cle == a.cle && o.active)) {
        base::noter(c, "info", "box", &format!("La box a refermé la porte {}", a.port), &format!("« {} », vers l'appareil {}.", a.nom, a.ip))?;
    }
    Ok(alertes)
}

/// Un intrus qui veut espionner la maison se fait passer pour la box (« ARP spoofing »).
fn surveiller_box(c: &Connection, r: &Reseau, trouves: &[Trouve]) -> Result<Vec<Evenement>> {
    let mut alertes = Vec::new();
    let Some(mac) = trouves.iter().find(|t| t.ip == r.passerelle).map(|t| t.mac.clone()) else {
        return Ok(alertes);
    };
    let cle = format!("box|{}", r.cle);
    match base::reglage(c, &cle)? {
        Some(avant) if avant != mac => {
            alertes.push(base::noter(
                c,
                "critique",
                "intrusion",
                "La box a changé d'identité",
                &format!("L'adresse {} répondait avec {avant}, maintenant avec {mac}. Normal si vous venez de changer de box ; sinon, un appareil se fait peut-être passer pour elle.", r.passerelle),
            )?);
            base::regler(c, &cle, &mac)?;
        }
        Some(_) => {}
        None => base::regler(c, &cle, &mac)?,
    }
    for t in trouves.iter().filter(|t| t.mac == mac && t.ip != r.passerelle) {
        let cle = format!("double|{}|{}|{mac}", r.cle, t.ip);
        if base::reglage(c, &cle)?.is_none() {
            base::regler(c, &cle, "1")?;
            alertes.push(base::noter(
                c,
                "attention",
                "intrusion",
                "Deux adresses pour la box",
                &format!("{} et {} répondent avec le même identifiant {mac}. Certaines box le font ; un appareil espion aussi.", r.passerelle, t.ip),
            )?);
        }
    }
    Ok(alertes)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::Ipv4Addr;

    fn memoire() -> Connection {
        base::preparer(Connection::open_in_memory().unwrap()).unwrap()
    }
    fn signe(par: &str) -> Signature {
        Signature { etat: "valide".into(), editeur: par.into(), ..Default::default() }
    }
    fn sans() -> Signature {
        Signature { etat: "absente".into(), ..Default::default() }
    }
    fn ecoute(ip: &str, port: u16, chemin: &str, s: Signature) -> Observation {
        let c = Connexion { udp: false, local: ip.parse().unwrap(), port, distant: "0.0.0.0".parse().unwrap(), port_distant: 0, etat: Etat::Ecoute, pid: 9 };
        observation(&c, false, chemin.into(), s)
    }
    fn sortie(chemin: &str, s: Signature) -> Observation {
        let c = Connexion { udp: false, local: "192.168.1.10".parse().unwrap(), port: 50000, distant: "203.0.113.9".parse().unwrap(), port_distant: 4444, etat: Etat::Etablie, pid: 9 };
        observation(&c, true, chemin.into(), s)
    }
    fn niveau(o: Observation) -> &'static str {
        evaluer(&o).0
    }

    // Les cas que la première version laissait passer.
    #[test]
    fn powershell_ouvert_au_reseau() {
        assert_eq!(niveau(ecoute("0.0.0.0", 4444, r"C:\Windows\System32\WindowsPowerShell\v1.0\powershell.exe", signe("Microsoft Windows"))), "critique");
    }
    #[test]
    fn programme_dans_windows_temp() {
        assert_eq!(niveau(ecoute("0.0.0.0", 4444, r"C:\Windows\Temp\evil.exe", sans())), "critique");
    }
    #[test]
    fn programme_illisible() {
        assert_eq!(niveau(ecoute("0.0.0.0", 4444, "", Signature { etat: "illisible".into(), ..Default::default() })), "attention");
    }
    #[test]
    fn porte_sur_adresse_locale() {
        let o = ecoute("192.168.1.10", 9000, r"C:\Program Files\X\x.exe", signe("X"));
        assert!(o.exposee);
        assert_eq!(niveau(o), "attention");
    }
    #[test]
    fn sortie_depuis_telechargements() {
        assert_eq!(niveau(sortie(r"C:\Users\a\Downloads\evil.exe", sans())), "critique");
    }
    #[test]
    fn faux_dossier_windows() {
        assert_eq!(niveau(ecoute("0.0.0.0", 80, r"C:\WindowsFaux\a.exe", sans())), "attention");
    }
    #[test]
    fn ce_qui_est_normal_reste_calme() {
        assert_eq!(niveau(ecoute("0.0.0.0", 445, "Système Windows", signe("Microsoft Windows"))), "info");
        assert_eq!(niveau(ecoute("127.0.0.1", 5432, r"C:\Program Files\D\d.exe", signe("Docker Inc"))), "info");
        assert_eq!(niveau(sortie(r"C:\Program Files\F\firefox.exe", signe("Mozilla Corporation"))), "info");
        assert_eq!(niveau(ecoute("::1", 5432, r"C:\Program Files\D\d.exe", signe("Docker Inc"))), "info");
    }

    #[test]
    fn alerte_avec_son_origine() {
        let (c, s) = (memoire(), HashMap::new());
        enregistrer_portes(&c, &[], &s).unwrap();
        let mut o = sortie(r"C:\Windows\System32\WindowsPowerShell\v1.0\powershell.exe", signe("Microsoft Windows"));
        (o.lanceur, o.site) = ("Lancé par Cursor.".into(), "exemple.fr".into());
        let e = enregistrer_portes(&c, &[o.clone()], &s).unwrap().remove(0);
        assert_eq!((e.titre.as_str(), e.niveau.as_str()), ("powershell parle avec Internet (exemple.fr, porte 4444)", "attention"));
        assert!(e.detail.contains("Lancé par Cursor. Site probable : exemple.fr (203.0.113.9). Fichier :"), "{}", e.detail);
        let lue = |c: &Connection| base::portes(c).unwrap().remove(0);
        // Windows a oublié le nom, mais l'adresse n'a pas bougé : on le garde. Autre adresse : on l'oublie.
        o.site.clear();
        enregistrer_portes(&c, &[o.clone()], &s).unwrap();
        assert_eq!((lue(&c).site.as_str(), lue(&c).lanceur.as_str()), ("exemple.fr", "Lancé par Cursor."));
        o.adresse = "203.0.113.10".into();
        enregistrer_portes(&c, &[o], &s).unwrap();
        assert_eq!(lue(&c).site, "");
    }

    #[test]
    fn historique_des_portes() {
        let (c, s) = (memoire(), HashMap::new());
        let porte = || ecoute("0.0.0.0", 9000, r"C:\P\x.exe", sans());
        assert!(enregistrer_portes(&c, &[], &s).unwrap().is_empty(), "point de départ silencieux");
        assert_eq!(enregistrer_portes(&c, &[porte()], &s).unwrap().len(), 1, "nouvelle porte");
        assert!(enregistrer_portes(&c, &[porte()], &s).unwrap().is_empty(), "pas de répétition");
        assert!(enregistrer_portes(&c, &[], &s).unwrap().is_empty());
        assert!(!base::portes(&c).unwrap()[0].ouverte, "fermée mais gardée en mémoire");
        assert_eq!(enregistrer_portes(&c, &[porte()], &s).unwrap().len(), 1, "rouverte : resignalée");
        c.execute("UPDATE portes SET statut = 'autorise'", []).unwrap();
        enregistrer_portes(&c, &[], &s).unwrap();
        assert!(enregistrer_portes(&c, &[porte()], &s).unwrap().is_empty(), "autorisée : silencieuse");
        let remplace = ecoute("0.0.0.0", 9000, r"C:\P\x.exe", signe("Autre"));
        assert_eq!(enregistrer_portes(&c, &[remplace], &s).unwrap().len(), 1, "fichier remplacé");
        assert_eq!(base::portes(&c).unwrap()[0].statut, "a_verifier");
    }

    #[test]
    fn regle_jusqu_au_retour() {
        let (c, s) = (memoire(), HashMap::new());
        let porte = || ecoute("0.0.0.0", 9000, r"C:\P\x.exe", sans());
        enregistrer_portes(&c, &[porte()], &s).unwrap();
        enregistrer_portes(&c, &[], &s).unwrap();
        c.execute("UPDATE portes SET statut = 'regle'", []).unwrap();
        assert!(enregistrer_portes(&c, &[], &s).unwrap().is_empty());
        assert_eq!(enregistrer_portes(&c, &[porte()], &s).unwrap().len(), 1, "il revient : nouvelle alerte");
        let statut: String = c.query_row("SELECT statut FROM portes", [], |l| l.get(0)).unwrap();
        assert_eq!(statut, "a_verifier");
    }
    #[test]
    fn autorisation_locale_ne_vaut_pas_pour_le_reseau() {
        let (c, s) = (memoire(), HashMap::new());
        enregistrer_portes(&c, &[ecoute("127.0.0.1", 9000, r"C:\P\x.exe", sans())], &s).unwrap();
        c.execute("UPDATE portes SET statut = 'autorise'", []).unwrap();
        assert_eq!(enregistrer_portes(&c, &[ecoute("0.0.0.0", 9000, r"C:\P\x.exe", sans())], &s).unwrap().len(), 1);
    }

    fn maison() -> Reseau {
        Reseau { cle: "test".into(), ip: Ipv4Addr::new(192, 168, 1, 10), masque: 24, passerelle: Ipv4Addr::new(192, 168, 1, 254), mac_locale: "02:00:00:00:00:10".into(), identite: String::new(), nom: String::new() }
    }
    fn t(fin: u8, mac: &str) -> Trouve {
        Trouve { ip: Ipv4Addr::new(192, 168, 1, fin), mac: mac.into(), nom: String::new() }
    }

    #[test]
    fn nouvel_appareil_et_fausse_box() {
        let (c, r, sans_carte) = (memoire(), maison(), HashMap::new());
        let depart = [t(254, "AA:00:00:00:00:01"), t(20, "AA:00:00:00:00:20")];
        assert!(enregistrer_appareils(&c, &r, &depart, &sans_carte).unwrap().is_empty());
        assert!(enregistrer_appareils(&c, &r, &[t(21, "AA:00:00:00:00:21")], &sans_carte).unwrap().is_empty(), "apprentissage silencieux");
        base::regler(&c, "debut|test", "1000").unwrap(); // apprentissage terminé
        let alertes = enregistrer_appareils(&c, &r, &[t(66, "AA:00:00:00:00:66")], &sans_carte).unwrap();
        assert_eq!((alertes.len(), alertes[0].niveau.as_str()), (1, "attention"));
        assert!(enregistrer_appareils(&c, &r, &[t(66, "AA:00:00:00:00:66")], &sans_carte).unwrap().is_empty());
        // L'intrus répond à la place de la box.
        let alertes = enregistrer_appareils(&c, &r, &[t(254, "AA:00:00:00:00:66"), t(66, "AA:00:00:00:00:66")], &sans_carte).unwrap();
        assert!(alertes.iter().any(|a| a.niveau == "critique" && a.categorie == "intrusion"));
        assert_eq!(alertes.len(), 2);
    }

    #[test]
    fn portes_de_la_box() {
        let c = memoire();
        let o = |active, source: &str| Ouverture {
            cle: format!("{source}|all|30120"), source: source.into(), nom: "FiveM".into(), port: "30120".into(),
            ip: "192.168.1.50".into(), proto: "all".into(), active, nouveau: false,
        };
        let voir = |v: &[Ouverture]| enregistrer_ouvertures(&c, "test", v, "").unwrap().len();
        assert_eq!(voir(&[o(false, "regle")]), 0);
        assert_eq!(voir(&[o(true, "regle")]), 1, "une règle rallumée prévient");
        assert_eq!(voir(&[o(true, "regle")]), 0, "une seule fois");
        assert!(base::ouvertures(&c, "test").unwrap()[0].nouveau, "mais elle reste à vérifier");
        assert_eq!(voir(&[o(true, "regle"), o(true, "upnp")]), 0, "UPnP : journal seulement");
        assert_eq!(voir(&[]), 0);
        assert_eq!(base::evenements(&c, 9).unwrap().iter().filter(|e| e.titre.contains("refermé")).count(), 2);
        assert_eq!(voir(&[o(true, "dmz")]), 1);
    }

    #[test]
    fn mesure_du_wifi() {
        let (c, r) = (memoire(), maison());
        let mac = "22:00:00:00:00:49";
        enregistrer_appareils(&c, &r, &[t(49, mac)], &HashMap::new()).unwrap();
        let voir = |actif, wifi| {
            let h = Hote { mac: mac.into(), ip: Ipv4Addr::new(192, 168, 1, 49), nom: String::new(), lien: "Wi-Fi".into(), actif, inscrit: false, wifi };
            enregistrer_liens(&c, "test", &[h]).unwrap();
            let a = base::appareils(&c, "test").unwrap().remove(0);
            (a.lien, a.bande, a.signal, a.debit, a.mesure > 0)
        };
        let w = |signal| Some(crate::bbox::Wifi { bande: "5", signal, debit: 866 });
        let attendu = |bande: &str, signal, debit, mesure| ("Wi-Fi".to_string(), bande.to_string(), signal, debit, mesure);
        assert_eq!(voir(true, None), attendu("", 0, 0, false));
        assert_eq!(voir(true, w(-52)), attendu("5", -52, 866, true));
        assert_eq!(voir(true, None), attendu("5", -52, 866, true), "sans nouvelle mesure, la dernière reste");
        assert_eq!(voir(false, w(-90)), attendu("5", -52, 866, true), "un absent ne compte pas");
    }

    #[test]
    fn la_box_porte_le_nom_de_son_operateur() {
        let (c, r) = (memoire(), Reseau { cle: "192.168.1.0/24 via 192.168.1.254".into(), ..maison() });
        let mut carte = Carte::default();
        (carte.nom, carte.genre) = ("Repeteur".into(), "box".into());
        let mut box_ = t(254, "22:00:00:00:00:FE");
        box_.nom = "BOX10H-SER-r0".into();
        enregistrer_appareils(&c, &r, &[box_, t(30, "22:00:00:00:00:30")], &HashMap::from([(std::net::Ipv4Addr::new(192, 168, 1, 30), carte)])).unwrap();
        // Un nom donné à la main avant cette version ne compte plus pour la box.
        base::nommer(&c, &r.cle, "22:00:00:00:00:FE", "Ma boite", "autre", "surveille").unwrap();
        let tous = base::appareils(&c, &r.cle).unwrap();
        let lire = |mac: &str| tous.iter().find(|a| a.mac == mac).map(|a| (a.nom_affiche(), a.genre.clone(), a.statut.clone())).unwrap();
        assert_eq!(lire("22:00:00:00:00:FE"), ("Box SFR".into(), "box".into(), "connu".into()));
        // Un répéteur qui se dit « box » ne prend pas sa place.
        assert_eq!(lire("22:00:00:00:00:30").0, "Repeteur");
        assert_ne!(lire("22:00:00:00:00:30").1, "box");
    }

    #[test]
    fn nom_arrive_apres_l_appareil() {
        let (c, r) = (memoire(), maison());
        enregistrer_appareils(&c, &r, &[t(49, "22:00:00:00:00:49")], &HashMap::new()).unwrap();
        assert_eq!(base::appareils(&c, "test").unwrap()[0].genre, "autre");
        retenir_nom(&c, "test", "22:00:00:00:00:49", "Galaxy-Tab-S9").unwrap();
        let a = &base::appareils(&c, "test").unwrap()[0];
        assert_eq!((a.nom_reseau.as_str(), a.genre.as_str()), ("Galaxy-Tab-S9", "tablette"));
    }

    #[test]
    fn explications() {
        let c = memoire();
        let mettre = |p: &str, chemin: &str, s: Signature| {
            let mut o = ecoute("0.0.0.0", 9000, chemin, s);
            o.cle = p.into();
            enregistrer_portes(&c, &[o], &HashMap::new()).unwrap();
            base::portes(&c).unwrap().into_iter().find(|x| x.cle == p).unwrap()
        };
        assert!(mettre("1", r"C:\Users\a\.rustup\toolchains\x\bin\cargo.exe", sans()).quoi.contains("Rust"));
        // Un virus qui se ferait passer pour cargo ou pour Windows ne profite pas de l'explication rassurante.
        assert!(mettre("2", r"C:\Users\a\Downloads\cargo.exe", sans()).conseil.contains("Ne l'acceptez"));
        assert_eq!(mettre("3", r"C:\ProgramData\svchost.exe", sans()).niveau, "critique");
        assert!(mettre("4", r"C:\Program Files\Z\zz.exe", signe("Zed SARL")).quoi.contains("Zed SARL"));
    }

    #[test]
    #[ignore = "lit le vrai PC"]
    fn vrai_pc() {
        let debut = std::time::Instant::now();
        let mut signatures = Signatures::default();
        let lecteurs = systeme::lecteurs();
        let vues = observer(&systeme::connexions().unwrap(), &lecteurs, &mut signatures);
        println!("premier passage : {} lignes en {:.2} s", vues.len(), debut.elapsed().as_secs_f32());
        let debut = std::time::Instant::now();
        let mut vues = observer(&systeme::connexions().unwrap(), &lecteurs, &mut signatures);
        println!("passage suivant : {} ms", debut.elapsed().as_millis());
        assert!(systeme::services().len() > 10, "liste des services vide");
        vues.sort_by_key(|o| (evaluer(o).0, o.programme.clone()));
        for o in &vues {
            println!("{:<10}{:<7}{:<7}{:<28}{:<13}{}", evaluer(o).0, if o.sortie { "sortie" } else if o.exposee { "RESEAU" } else { "local" }, o.port, o.programme, o.signature.etat, o.signature.editeur);
        }
        assert!(vues.iter().all(|o| !o.chemin.is_empty()));
        assert!(vues.iter().any(|o| o.signature.etat == "valide" && o.signature.editeur.starts_with("Microsoft Windows")));
    }
}
