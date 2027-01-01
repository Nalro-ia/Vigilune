#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod appareils;
mod barrage;
mod base;
mod bbox;
mod boitier;
mod coffre;
mod connaissances;
mod debit;
mod demo;
mod distributeur;
mod etapes;
mod examen;
mod freebox;
mod igd;
mod listes;
mod livebox;
mod maj;
mod origine;
mod page;
mod paquet;
mod parefeu;
mod presence;
mod presentation;
mod rapport;
mod systeme;
mod veille;

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicI64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, RwLock};
use std::time::{Duration, Instant};

use rusqlite::{params, Connection};
use serde_json::{json, Value};
use tauri::image::Image;
use tauri::menu::{Menu, MenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, Manager, RunEvent, State, WebviewWindowBuilder, WindowEvent};
use tauri_plugin_notification::NotificationExt;
use tauri_plugin_window_state::{AppHandleExt, StateFlags};

const PAUSE_VEILLE: Duration = Duration::from_secs(2);
const PAUSE_DEBIT: Duration = Duration::from_secs(1);
const PAUSE_DEBIT_BOX: Duration = Duration::from_secs(10);
const PAUSE_SCAN: Duration = Duration::from_secs(60);
const PAUSE_PRESENTATION: Duration = Duration::from_secs(600);
const PAUSE_DISTRIBUTEUR: Duration = Duration::from_secs(300);
/// Chaque appareil est réexaminé une fois par jour, en secondes.
const PAUSE_EXAMEN: i64 = 86_400;
/// Un essai par recherche : la box peut être occupée, ou ne pas encore connaître l'appareil.
const ESSAIS_BARRAGE: u32 = 3;

/// Un réseau que Vigilune ne surveille pas : elle attend la réponse de l'utilisateur, ou il a dit non.
#[derive(Clone, serde::Serialize)]
struct Ailleurs {
    #[serde(skip)]
    cle: String,
    nom: String,
    refuse: bool,
}

struct Vigilune {
    /// Une maison inventée, pour essayer sans rien toucher.
    demo: bool,
    ailleurs: Mutex<Option<Ailleurs>>,
    base: Mutex<Connection>,
    dossier: PathBuf,
    reseau: Mutex<Option<appareils::Reseau>>,
    dernier_passage: AtomicI64,
    dernier_scan: AtomicI64,
    scan_en_cours: AtomicBool,
    scan_demande: AtomicBool,
    /// Les appareils à examiner sans attendre, celui en cours, et la dernière réponse sur les distributeurs d'adresses.
    examens_demandes: Mutex<HashSet<String>>,
    examen_en_cours: Mutex<String>,
    distributeurs: Mutex<(i64, Vec<String>)>,
    listes: RwLock<listes::Listes>,
    /// La fenêtre affiche ses premières données, ou il n'y en a pas à attendre.
    affichee: AtomicBool,
    erreur: Mutex<String>,
    /// Les dernières erreurs, pour le rapport de problème.
    incidents: Mutex<Vec<rapport::Incident>>,
    lancee: Instant,
    page: Mutex<Option<page::Page>>,
    boitier: boitier::Boitier,
    debit: Mutex<debit::Releve>,
    /// Les programmes coupés par le pare-feu de Windows, en minuscules.
    bloques: RwLock<HashSet<String>>,
    /// La version publiée après celle-ci, s'il y en a une.
    nouvelle: Mutex<Option<maj::Nouvelle>>,
    maj_en_cours: AtomicBool,
    /// Un blocage, un déblocage ou une décision à la fois : le blocage d'office ne doit pas croiser un « C'est à moi ».
    decision: Mutex<()>,
}

type Partage = Arc<Vigilune>;

impl Vigilune {
    fn base(&self) -> MutexGuard<'_, Connection> {
        self.base.lock().unwrap_or_else(|e| e.into_inner())
    }
    fn retenir(&self, texte: &str) {
        rapport::retenir(&mut self.incidents.lock().unwrap_or_else(|e| e.into_inner()), texte, base::maintenant());
    }
    fn signaler(&self, texte: String) {
        if !texte.is_empty() {
            self.retenir(&texte);
        }
        *self.erreur.lock().unwrap_or_else(|e| e.into_inner()) = texte;
    }
    fn cle_reseau(&self) -> String {
        self.reseau.lock().unwrap_or_else(|e| e.into_inner()).as_ref().map(|r| r.cle.clone()).unwrap_or_default()
    }

    /// Un portable passe d'un Wi-Fi à l'autre : on ne fouille que la maison, jamais l'hôtel ou le bureau, sans un oui.
    fn chez_moi(&self, r: appareils::Reseau) -> rusqlite::Result<Option<appareils::Reseau>> {
        let cle = format!("foyer|{}", if r.identite.is_empty() { &r.cle } else { &r.identite });
        let reponse = base::reglage(&self.base(), &cle)?;
        let oui = match reponse.as_deref() {
            Some(r) => r == "oui",
            None => {
                // La même box qu'avant : c'est la maison, même si Windows a renuméroté le réseau.
                let mac = appareils::question_arp(r.passerelle);
                let c = self.base();
                let connue = mac.is_some() && base::reglage(&c, &format!("box|{}", r.cle))? == mac;
                if connue {
                    base::regler(&c, &cle, "oui")?;
                }
                connue
            }
        };
        *self.ailleurs.lock().unwrap_or_else(|e| e.into_inner()) = (!oui).then(|| Ailleurs { cle, nom: r.nom.clone(), refuse: reponse.is_some() });
        Ok(oui.then_some(r))
    }

    /// calme, attention ou critique : la couleur du bouclier.
    fn niveau(&self) -> rusqlite::Result<&'static str> {
        let reseau = self.cle_reseau();
        let c = self.base();
        // Ce que l'utilisateur a bloqué est décidé : ce n'est plus une alerte.
        let coupes: HashSet<String> = base::appareils(&c, &reseau)?.into_iter().filter(|a| a.bloque > 0).map(|a| a.mac).collect();
        let services = examen::services(&c, &reseau)?;
        let services = |niveau: &str| services.iter().filter(|s| !s.accepte && s.niveau == niveau && !coupes.contains(&s.mac)).count();
        let bloques = self.bloques.read().unwrap_or_else(|e| e.into_inner());
        // Un programme arrêté n'est plus un danger, sauf s'il était grave : il a pu agir avant.
        let portes: Vec<(String, String)> = c
            .prepare("SELECT niveau, chemin FROM portes WHERE statut = 'a_verifier' AND (ouverte = 1 OR (niveau = 'critique' AND derniere_vue > ?1))")?
            .query_map([base::maintenant() - 86_400], |l| Ok((l.get(0)?, l.get(1)?)))?
            .collect::<rusqlite::Result<_>>()?;
        let compte = |niveau: &str| portes.iter().filter(|(n, chemin)| n == niveau && !bloques.contains(&chemin.to_lowercase())).count();
        let (critiques, attentions) = (compte("critique"), compte("attention"));
        let nouveaux: usize = c.query_row("SELECT COUNT(*) FROM appareils WHERE nouveau = 1 AND (bloque = 0 OR auto = 1) AND reseau = ?1", [&reseau], |l| l.get(0))?;
        let portes_box: usize = c.query_row("SELECT COUNT(*) FROM ouvertures WHERE nouveau = 1", [], |l| l.get(0))?;
        let intrusions: usize = c.query_row(
            "SELECT COUNT(*) FROM evenements WHERE categorie = 'intrusion' AND id > COALESCE((SELECT CAST(valeur AS INTEGER) FROM reglages WHERE cle = 'intrusions_lues'), 0)",
            [],
            |l| l.get(0),
        )?;
        Ok(if critiques + intrusions + services("critique") > 0 {
            "critique"
        } else if attentions + nouveaux + portes_box + services("attention") > 0 {
            "attention"
        } else {
            "calme"
        })
    }
}

/// Petit bouclier rond dessiné à la volée : vert, orange ou rouge.
/// Le logo simplifié (`outils/icone.svg`), dessiné ici pour que son centre prenne la couleur du moment.
fn icone(niveau: &str) -> Image<'static> {
    const TAILLE: usize = 32;
    const FINESSE: usize = 4;
    let coeur = match niveau {
        "critique" => [255.0, 80.0, 80.0],
        "attention" => [240.0, 178.0, 74.0],
        _ => [53.0, 180.0, 255.0],
    };
    let points: [(f32, f32); 3] = [(559.0, 340.0), (838.0, 359.0), (713.0, 623.0)];
    let couleur = |x: f32, y: f32| -> Option<[f32; 3]> {
        let loin = |(a, b): (f32, f32)| (x - a).hypot(y - b);
        let centre = (695.0, 458.0);
        if loin((621.0, 463.0)) > 320.0 {
            return None;
        }
        // Un peu plus gros que sur le logo : l'icône ne fait que quelques millimètres.
        if loin(centre) <= 100.0 {
            return Some(coeur);
        }
        if points.iter().any(|p| loin(*p) <= 50.0) {
            return Some([234.0, 244.0, 255.0]);
        }
        let trait_ = points.iter().any(|p| {
            let (dx, dy) = (p.0 - centre.0, p.1 - centre.1);
            let t = (((x - centre.0) * dx + (y - centre.1) * dy) / (dx * dx + dy * dy)).clamp(0.0, 1.0);
            loin((centre.0 + t * dx, centre.1 + t * dy)) <= 17.0
        });
        if trait_ {
            return Some([74.0, 168.0, 255.0]);
        }
        if loin((676.0, 437.0)) > 268.0 {
            let t = (((x - 400.0) * 400.0 + (y - 200.0) * 540.0) / (400.0f32 * 400.0 + 540.0 * 540.0)).clamp(0.0, 1.0);
            let (a, b, u) = if t < 0.55 { ([168.0, 230.0, 255.0], [90.0, 139.0, 255.0], t / 0.55) } else { ([90.0, 139.0, 255.0], [182.0, 92.0, 255.0], (t - 0.55) / 0.45) };
            return Some(std::array::from_fn(|i| a[i] + (b[i] - a[i]) * u));
        }
        Some([7.0, 11.0, 28.0])
    };
    let pas = 656.0 / (TAILLE * FINESSE) as f32;
    let mut pixels = Vec::with_capacity(TAILLE * TAILLE * 4);
    for i in 0..TAILLE * TAILLE {
        let (mut somme, mut pleins) = ([0.0f32; 3], 0.0f32);
        for k in 0..FINESSE * FINESSE {
            let (px, py) = ((i % TAILLE) * FINESSE + k % FINESSE, (i / TAILLE) * FINESSE + k / FINESSE);
            if let Some(c) = couleur(293.0 + (px as f32 + 0.5) * pas, 135.0 + (py as f32 + 0.5) * pas) {
                (0..3).for_each(|n| somme[n] += c[n]);
                pleins += 1.0;
            }
        }
        pixels.extend(somme.map(|v| (v / pleins.max(1.0)) as u8));
        pixels.push((255.0 * pleins / (FINESSE * FINESSE) as f32) as u8);
    }
    Image::new_owned(pixels, TAILLE as u32, TAILLE as u32)
}

fn peindre(app: &AppHandle, s: &Vigilune, avant: &mut &'static str) {
    let Ok(niveau) = s.niveau() else { return };
    if niveau == *avant {
        return;
    }
    *avant = niveau;
    if let Some(t) = app.tray_by_id("vigilune") {
        let _ = t.set_icon(Some(icone(niveau)));
        let _ = t.set_tooltip(Some(match niveau {
            "critique" => "Vigilune : alerte importante",
            "attention" => "Vigilune : quelque chose est à regarder",
            _ => "Vigilune : tout est calme",
        }));
    }
}

fn prevenir(app: &AppHandle, alertes: &[base::Evenement]) {
    let envoyer = |titre: &str, corps: &str| {
        let _ = app.notification().builder().title(titre).body(corps).show();
    };
    if alertes.len() > 3 {
        envoyer("Vigilune", &format!("{} nouvelles alertes. Ouvrez Vigilune pour les voir.", alertes.len()));
    } else {
        for a in alertes {
            envoyer(&a.titre, &a.detail);
        }
    }
}

fn boucle_veille(app: AppHandle, s: Partage) {
    // La première vérification occupe le disque : elle laisse d'abord la fenêtre s'ouvrir.
    let debut = Instant::now();
    while !s.affichee.load(Ordering::Relaxed) && debut.elapsed() < Duration::from_secs(5) {
        std::thread::sleep(Duration::from_millis(50));
    }
    let mut signatures = systeme::Signatures::default();
    let mut origines = origine::Origines::default();
    let lecteurs = systeme::lecteurs();
    let mut services = systeme::services();
    let mut services_lus = Instant::now();
    let mut couleur = "";
    loop {
        if services_lus.elapsed() > Duration::from_secs(30) {
            services = systeme::services();
            services_lus = Instant::now();
            *s.bloques.write().unwrap_or_else(|e| e.into_inner()) = parefeu::bloques();
        }
        let resultat = systeme::connexions().and_then(|brut| {
            let mut vues = veille::observer(&brut, &lecteurs, &mut signatures);
            let mut contacts = listes::reperer(&brut, &s.listes.read().unwrap_or_else(|e| e.into_inner()), &lecteurs);
            origines.completer(&mut vues, &mut contacts, &lecteurs, &mut signatures);
            let mut c = s.base();
            let t = c.transaction().map_err(|e| e.to_string())?;
            let mut alertes = listes::enregistrer(&t, &contacts).map_err(|e| e.to_string())?;
            alertes.extend(veille::enregistrer_portes(&t, &vues, &services).map_err(|e| e.to_string())?);
            t.commit().map_err(|e| e.to_string())?;
            Ok(alertes)
        });
        match resultat {
            Ok(alertes) => {
                s.dernier_passage.store(base::maintenant(), Ordering::Relaxed);
                s.signaler(String::new());
                if !alertes.is_empty() {
                    prevenir(&app, &alertes);
                    let _ = app.emit("maj", ());
                }
            }
            Err(e) => s.signaler(e),
        }
        peindre(&app, &s, &mut couleur);
        std::thread::sleep(PAUSE_VEILLE);
    }
}

/// Au lancement, on retrouve tout de suite les appareils déjà connus, sans attendre la recherche complète.
fn retrouver(app: &AppHandle, s: &Vigilune, r: &appareils::Reseau, connus: &[base::Appareil]) {
    let noter = |mut vus: Vec<appareils::Trouve>, hotes: &[bbox::Hote]| {
        // Un inconnu attend la vraie recherche, qui sait dire qui il est.
        vus.retain(|t| connus.iter().any(|a| a.mac == t.mac));
        if vus.is_empty() {
            return;
        }
        let resultat = {
            let mut c = s.base();
            c.transaction().and_then(|t| {
                let alertes = veille::enregistrer_appareils(&t, r, &vus, &HashMap::new())?;
                veille::enregistrer_liens(&t, &r.cle, hotes)?;
                t.commit()?;
                Ok(alertes)
            })
        };
        match resultat {
            Ok(alertes) => prevenir(app, &alertes),
            Err(e) => s.signaler(e.to_string()),
        }
        let _ = app.emit("maj", ());
    };
    std::thread::scope(|e| {
        e.spawn(|| {
            let hotes = s.boitier.ouvertures(r.ip, r.passerelle).and_then(|_| s.boitier.hotes()).unwrap_or_default();
            noter(hotes.iter().filter(|h| h.actif).map(|h| appareils::Trouve { ip: h.ip, mac: h.mac.clone(), nom: String::new() }).collect(), &hotes);
        });
        let reponses = appareils::saluer(connus.iter().filter_map(|a| a.ip.parse().ok()).collect());
        while let Ok(premier) = reponses.recv() {
            // Les réponses arrivent en rafale : on les note ensemble.
            std::thread::sleep(Duration::from_millis(120));
            noter(std::iter::once(premier).chain(reponses.try_iter()).collect(), &[]);
        }
    });
}

/// Le blocage d'office des nouveaux, s'il est demandé. Une seule notification par appareil : son arrivée, ou son blocage.
fn barrer(s: &Vigilune, r: &appareils::Reseau, essais: &mut HashMap<String, u32>, alertes: &mut Vec<base::Evenement>) {
    if !matches!(barrage::depuis(&s.base(), &r.cle), Ok(Some(_))) {
        essais.clear();
        return;
    }
    let locales = appareils::cartes_locales();
    // Sans la liste de nos propres cartes, on risquerait de couper ce PC.
    if locales.is_empty() {
        return;
    }
    let trouver = || barrage::a_couper(&s.base(), r, &locales, base::maintenant()).unwrap_or_default();
    for a in trouver() {
        if essais.get(&a.mac).is_some_and(|n| *n >= ESSAIS_BARRAGE) {
            continue;
        }
        let _seul = s.decision.lock().unwrap_or_else(|e| e.into_inner());
        // La box est lente : l'utilisateur a pu décider entre-temps, ou éteindre le mode.
        if !trouver().iter().any(|b| b.mac == a.mac) {
            continue;
        }
        let quand = base::maintenant();
        if barrage::reste(&s.base(), &r.cle, quand).unwrap_or(0) == 0 {
            if let Ok(Some(e)) = barrage::debordement(&s.base(), &r.cle, quand) {
                alertes.push(e);
            }
            break;
        }
        match couper(s, &a.mac, true) {
            Ok(e) => {
                essais.remove(&a.mac);
                alertes.retain(|v| !(v.categorie == "appareil" && v.detail.contains(&a.mac)));
                alertes.push(e);
            }
            Err(e) => {
                let n = essais.entry(a.mac.clone()).or_default();
                *n += 1;
                s.retenir(&e);
                if *n == ESSAIS_BARRAGE {
                    let detail = format!("{e} Il a donc accès à Internet : ouvrez sa fiche pour décider.");
                    if let Ok(e) = base::noter(&s.base(), "attention", "appareil", &format!("{} n'a pas pu être bloqué", a.nom_affiche()), &detail) {
                        alertes.push(e);
                    }
                }
            }
        }
    }
}

fn boucle_appareils(app: AppHandle, s: Partage) {
    let mut presentes: Option<Instant> = None;
    let mut essais: HashMap<String, u32> = HashMap::new();
    loop {
        let demande = s.scan_demande.swap(false, Ordering::Relaxed);
        let avant = s.ailleurs.lock().unwrap_or_else(|e| e.into_inner()).as_ref().map(|a| a.cle.clone());
        let r = appareils::reseau().and_then(|r| s.chez_moi(r).unwrap_or_else(|e| { s.signaler(e.to_string()); None }));
        let attente = s.ailleurs.lock().unwrap_or_else(|e| e.into_inner()).clone();
        if let Some(a) = attente.filter(|a| !a.refuse && avant.as_ref() != Some(&a.cle)) {
            let _ = app.notification().builder().title("Nouveau réseau").body(format!("Êtes-vous chez vous{} ? Vigilune attend votre réponse avant de le surveiller.", if a.nom.is_empty() { String::new() } else { format!(", sur « {} »", a.nom) })).show();
        }
        *s.reseau.lock().unwrap_or_else(|e| e.into_inner()) = r.clone();
        if let Some(r) = r {
            s.scan_en_cours.store(true, Ordering::Relaxed);
            let _ = app.emit("maj", ());
            let connus = base::appareils(&s.base(), &r.cle).unwrap_or_default();
            if s.dernier_scan.load(Ordering::Relaxed) == 0 {
                retrouver(&app, &s, &r, &connus);
            }
            let habitues = connus.iter().filter_map(|a| a.ip.parse().ok()).collect();
            let mut trouves = appareils::scanner(&r, &habitues);
            // La box voit aussi les appareils en veille, qui ne répondent pas à la recherche.
            let ouvertures = s.boitier.ouvertures(r.ip, r.passerelle);
            let hotes = ouvertures.as_ref().and_then(|_| s.boitier.hotes()).unwrap_or_default();
            let mut a_verifier: Vec<String> = hotes.iter().filter(|h| h.inscrit).map(|h| h.mac.clone()).collect();
            a_verifier.extend(connus.iter().filter(|a| a.bloque > 0 && !hotes.iter().any(|h| h.inscrit && h.mac == a.mac)).map(|a| a.mac.clone()));
            let coupes = if hotes.is_empty() || a_verifier.is_empty() { None } else { s.boitier.coupes(&a_verifier) };
            for h in hotes.iter().filter(|h| h.actif) {
                if !trouves.iter().any(|t| t.mac == h.mac || t.ip == h.ip) {
                    trouves.push(appareils::Trouve { ip: h.ip, mac: h.mac.clone(), nom: if appareils::nom_banal(&h.nom) { String::new() } else { h.nom.clone() } });
                }
            }
            // Les absents aussi ont un nom chez la box, sauf si leur adresse a été donnée à un autre.
            let noms: Vec<(String, String)> = connus
                .iter()
                .filter(|a| (a.nom_reseau.is_empty() || a.genre == "autre") && !trouves.iter().any(|t| t.mac == a.mac || t.ip.to_string() == a.ip))
                .filter_map(|a| Some((a.mac.clone(), appareils::nom_reseau(r.passerelle, a.ip.parse().ok()?))))
                .collect();
            // Un inconnu vient d'arriver : on lui demande qui il est avant de prévenir.
            let inconnu = trouves.iter().any(|t| !connus.iter().any(|a| a.mac == t.mac));
            let cartes = if demande || inconnu || presentes.is_none_or(|p| p.elapsed() > PAUSE_PRESENTATION) {
                presentes = Some(Instant::now());
                presentation::presenter(r.ip)
            } else {
                HashMap::new()
            };
            let resultat = {
                let mut c = s.base();
                c.transaction().and_then(|t| {
                    let mut alertes = veille::enregistrer_appareils(&t, &r, &trouves, &cartes)?;
                    if let Some(o) = &ouvertures {
                        alertes.extend(veille::enregistrer_ouvertures(&t, &r.cle, o, s.boitier.releve())?);
                    }
                    veille::enregistrer_liens(&t, &r.cle, &hotes)?;
                    if let Some(coupes) = &coupes {
                        alertes.extend(veille::verifier_blocages(&t, &r.cle, coupes)?);
                    }
                    for (mac, nom) in &noms {
                        veille::retenir_nom(&t, &r.cle, mac, nom)?;
                    }
                    t.commit()?;
                    Ok(alertes)
                })
            };
            match resultat {
                Ok(mut alertes) => {
                    s.dernier_scan.store(base::maintenant(), Ordering::Relaxed);
                    barrer(&s, &r, &mut essais, &mut alertes);
                    prevenir(&app, &alertes);
                }
                Err(e) => s.signaler(e.to_string()),
            }
            s.scan_en_cours.store(false, Ordering::Relaxed);
        }
        let _ = app.emit("maj", ());
        let debut = Instant::now();
        while debut.elapsed() < PAUSE_SCAN && !s.scan_demande.load(Ordering::Relaxed) {
            std::thread::sleep(Duration::from_millis(250));
        }
    }
}

/// Les listes d'adresses dangereuses, relues au démarrage puis renouvelées chaque jour.
/// La box répond parfois lentement : elle a sa propre boucle, pour ne pas retarder les relevés de ce PC.
fn boucle_debit_box(s: Partage) {
    let debut = Instant::now();
    let mut lu = false;
    loop {
        let reseau = s.cle_reseau();
        let mesure = if reseau.is_empty() { None } else { s.boitier.debit() };
        s.debit.lock().unwrap_or_else(|e| e.into_inner()).noter_maison(&reseau, mesure, base::maintenant());
        lu |= mesure.is_some();
        // Au démarrage, la box vient à peine d'être reconnue : le premier chiffre ne doit pas se faire attendre.
        std::thread::sleep(if lu || debut.elapsed() > PAUSE_DEBIT_BOX { PAUSE_DEBIT_BOX } else { Duration::from_millis(500) });
    }
}

fn boucle_debit_pc(s: Partage) {
    loop {
        s.debit.lock().unwrap_or_else(|e| e.into_inner()).noter_pc(debit::compteurs(), Instant::now());
        std::thread::sleep(PAUSE_DEBIT);
    }
}

fn boucle_listes(app: AppHandle, s: Partage) {
    let dossier = s.dossier.join("listes");
    let charger = || {
        *s.listes.write().unwrap_or_else(|e| e.into_inner()) = listes::Listes::charger(&dossier);
        let _ = app.emit("maj", ());
    };
    charger();
    // Le démarrage d'abord, le téléchargement ensuite.
    std::thread::sleep(Duration::from_secs(10));
    loop {
        if listes::actualiser(&dossier) {
            charger();
        }
        std::thread::sleep(Duration::from_secs(3600));
    }
}

/// Une fois par jour, on frappe aux portes de chaque appareil présent ; toutes les cinq minutes, on demande qui distribue les adresses.
fn boucle_examen(app: AppHandle, s: Partage) {
    let verrou = |m: &Mutex<HashSet<String>>| m.lock().unwrap_or_else(|e| e.into_inner()).clone();
    let mut distribue: Option<Instant> = None;
    let mut absents: HashMap<String, Instant> = HashMap::new();
    loop {
        std::thread::sleep(Duration::from_secs(1));
        // La première recherche doit être finie : on n'examine que les présents. Un examen demandé n'attend pas.
        if s.dernier_scan.load(Ordering::Relaxed) == 0 && verrou(&s.examens_demandes).is_empty() {
            continue;
        }
        let Some(r) = s.reseau.lock().unwrap_or_else(|e| e.into_inner()).clone() else { continue };
        if verrou(&s.examens_demandes).is_empty() && distribue.is_none_or(|d| d.elapsed() > PAUSE_DISTRIBUTEUR) {
            distribue = Some(Instant::now());
            // Port occupé un instant par Windows : on réessaiera au tour suivant.
            if let Ok(offres) = distributeur::demander(&r) {
                let resultat = distributeur::enregistrer(&s.base(), &r, &offres);
                match resultat {
                    Ok(alertes) => prevenir(&app, &alertes),
                    Err(e) => s.signaler(e.to_string()),
                }
                *s.distributeurs.lock().unwrap_or_else(|e| e.into_inner()) = (base::maintenant(), offres.iter().map(|o| o.de.to_string()).collect());
                let _ = app.emit("maj", ());
            }
        }
        let demandes = verrou(&s.examens_demandes);
        let quand = base::maintenant();
        let appareils = base::appareils(&s.base(), &r.cle).unwrap_or_default();
        let suivant = appareils
            .into_iter()
            .filter(|a| demandes.contains(&a.mac) || absents.get(&a.mac).is_none_or(|d| d.elapsed() > PAUSE_DISTRIBUTEUR))
            .filter(|a| a.ip != r.ip.to_string() && (demandes.contains(&a.mac) || (a.derniere_vue > quand - 180 && a.examen < quand - PAUSE_EXAMEN)))
            .min_by_key(|a| (!demandes.contains(&a.mac), a.examen));
        let Some(a) = suivant else { continue };
        *s.examen_en_cours.lock().unwrap_or_else(|e| e.into_inner()) = a.mac.clone();
        let _ = app.emit("maj", ());
        let ip = a.ip.parse().ok();
        // L'adresse est-elle toujours à lui ? Sinon on noterait les portes d'un autre.
        if let Some(ip) = ip.filter(|ip| appareils::question_arp(*ip).is_some_and(|m| m == a.mac)) {
            let mut ouvertes = examen::frapper(ip);
            let connues = examen::connues(&s.base(), &r.cle, &a.mac).unwrap_or_default();
            // Une porte qui ne répond plus a droit à un second essai avant d'être dite fermée.
            let muettes: Vec<u16> = connues.into_iter().filter(|p| !ouvertes.contains(p)).collect();
            ouvertes.extend(examen::frapper_a(ip, &muettes));
            let resultat = {
                let mut c = s.base();
                c.transaction().and_then(|t| {
                    let alertes = examen::enregistrer(&t, &r.cle, &a.mac, &ouvertes)?;
                    t.commit()?;
                    Ok(alertes)
                })
            };
            match resultat {
                Ok(alertes) => prevenir(&app, &alertes),
                Err(e) => s.signaler(e.to_string()),
            }
        } else {
            // Endormi ou parti : on le laisse tranquille quelques minutes.
            std::thread::sleep(Duration::from_secs(2));
            absents.insert(a.mac.clone(), Instant::now());
        }
        s.examens_demandes.lock().unwrap_or_else(|e| e.into_inner()).remove(&a.mac);
        s.examen_en_cours.lock().unwrap_or_else(|e| e.into_inner()).clear();
        let _ = app.emit("maj", ());
    }
}

fn texte<T>(r: rusqlite::Result<T>) -> Result<T, String> {
    r.map_err(|e| e.to_string())
}

#[tauri::command(async)]
fn etat(app: AppHandle, s: State<Partage>) -> Result<Value, String> {
    s.affichee.store(true, Ordering::Relaxed);
    let niveau = texte(s.niveau())?;
    let reseau = s.cle_reseau();
    let erreur = s.erreur.lock().unwrap_or_else(|e| e.into_inner()).clone();
    let vue_box = s.boitier.vue();
    let ailleurs = s.ailleurs.lock().unwrap_or_else(|e| e.into_inner()).clone();
    let examen = s.examen_en_cours.lock().unwrap_or_else(|e| e.into_inner()).clone();
    let listes = { let l = s.listes.read().unwrap_or_else(|e| e.into_inner()); (l.quand, l.nombre) };
    let demandes = s.examens_demandes.lock().unwrap_or_else(|e| e.into_inner()).clone();
    let distributeurs = s.distributeurs.lock().unwrap_or_else(|e| e.into_inner()).clone();
    let bloques = s.bloques.read().unwrap_or_else(|e| e.into_inner()).clone();
    let c = s.base();
    let mut portes = texte(base::portes(&c))?;
    for p in &mut portes {
        p.bloque = bloques.contains(&p.chemin.to_lowercase());
    }
    Ok(json!({
        "box": vue_box,
        "demo": s.demo,
        "version": app.package_info().version.to_string(),
        "nouvelle": s.nouvelle.lock().unwrap_or_else(|e| e.into_inner()).clone(),
        "ailleurs": ailleurs,
        "passerelle": s.reseau.lock().unwrap_or_else(|e| e.into_inner()).as_ref().map(|r| r.passerelle.to_string()).unwrap_or_default(),
        "bloques": bloques,
        "barrage": texte(barrage::depuis(&c, &reseau))?.is_some(),
        "ouvertures": texte(base::ouvertures(&c, &reseau))?,
        "niveau": niveau,
        "reseau": reseau,
        "ce_pc": s.reseau.lock().unwrap_or_else(|e| e.into_inner()).as_ref().map(|r| r.mac_locale.clone()).unwrap_or_default(),
        "maintenant": base::maintenant(),
        "dernier_passage": s.dernier_passage.load(Ordering::Relaxed),
        "dernier_scan": s.dernier_scan.load(Ordering::Relaxed),
        "scan_en_cours": s.scan_en_cours.load(Ordering::Relaxed),
        "fin_apprentissage": texte(veille::fin_apprentissage(&c, &reseau))?,
        "intrusions_lues": texte(base::reglage(&c, "intrusions_lues"))?.and_then(|v| v.parse::<i64>().ok()).unwrap_or(0),
        "appareils": texte(base::appareils(&c, &reseau))?,
        "services": texte(examen::services(&c, &reseau))?,
        "portes_testees": examen::NOMBRE,
        "examen_en_cours": examen,
        "examens_demandes": demandes,
        "distributeurs": { "quand": distributeurs.0, "liste": distributeurs.1 },
        "listes": { "quand": listes.0, "nombre": listes.1 },
        "portes": portes,
        "evenements": texte(base::evenements(&c, 500))?,
        "erreur": erreur,
        "dossier": if s.demo { "%LOCALAPPDATA%\\Vigilune".into() } else { s.dossier.display().to_string() },
    }))
}

/// Le rapport de problème, à relire avant de le partager. `erreurs` : les refus que la fenêtre a affichés.
#[tauri::command(async)]
fn rapport(app: AppHandle, s: State<Partage>, erreurs: Vec<String>) -> Result<String, String> {
    let r = s.reseau.lock().unwrap_or_else(|e| e.into_inner()).clone();
    let ailleurs = s.ailleurs.lock().unwrap_or_else(|e| e.into_inner()).clone();
    let vue = s.boitier.vue();
    let incidents = s.incidents.lock().unwrap_or_else(|e| e.into_inner()).clone();
    let distributeurs = s.distributeurs.lock().unwrap_or_else(|e| e.into_inner()).1.len();
    let listes = { let l = s.listes.read().unwrap_or_else(|e| e.into_inner()); (l.quand, l.nombre) };
    let cle = r.as_ref().map(|r| r.cle.clone()).unwrap_or_default();
    let mut prives: Vec<String> = ["USERNAME", "COMPUTERNAME"].iter().filter_map(|v| std::env::var(v).ok()).collect();
    prives.extend(r.iter().map(|r| r.nom.clone()).chain(ailleurs.iter().map(|a| a.nom.clone())));
    let version = app.package_info().version.to_string();
    let c = s.base();
    let (appareils, portes) = (texte(base::appareils(&c, &cle))?, texte(base::portes(&c))?);
    Ok(rapport::composer(&rapport::Donnees {
        version: &version,
        installee: maj::installee(),
        demo: s.demo,
        windows: rapport::windows(),
        depuis: s.lancee.elapsed().as_secs(),
        maintenant: base::maintenant(),
        reseau: r.is_some(),
        ailleurs: ailleurs.is_some(),
        passerelle: r.map(|r| r.passerelle.to_string()).unwrap_or_default(),
        box_: &vue,
        appareils: &appareils,
        portes: &portes,
        ouvertures: texte(base::ouvertures(&c, &cle))?.iter().filter(|o| o.active).count(),
        distributeurs,
        listes,
        dernier_passage: s.dernier_passage.load(Ordering::Relaxed),
        dernier_scan: s.dernier_scan.load(Ordering::Relaxed),
        apprentissage: base::maintenant() < texte(veille::fin_apprentissage(&c, &cle))?,
        incidents: &incidents,
        affichees: &erreurs,
        prives,
    }))
}

/// Dans les téléchargements. La fenêtre donne le texte, jamais l'endroit ni le nom du fichier.
#[tauri::command(async)]
fn enregistrer_rapport(app: AppHandle, texte: String) -> Result<String, String> {
    if texte.len() > 100_000 {
        return Err("Ce texte est trop long.".into());
    }
    rapport::enregistrer(&app.path().download_dir().map_err(|e| e.to_string())?, &texte)
}

#[tauri::command]
fn debit(s: State<Partage>) -> debit::Vue {
    if s.demo {
        return demo::debit();
    }
    let suivie = s.boitier.donne_debit();
    debit::Vue { suivie, ..s.debit.lock().unwrap_or_else(|e| e.into_inner()).vue(base::maintenant()) }
}

#[tauri::command(async)]
fn presence(s: State<Partage>, mac: String) -> Result<presence::Vue, String> {
    let reseau = s.cle_reseau();
    texte(presence::lire(&s.base(), &reseau, &mac))
}

#[tauri::command(async)]
fn journal(s: State<Partage>, depuis: i64) -> Result<Vec<base::Evenement>, String> {
    texte(base::journal(&s.base(), depuis, 5000))
}

#[tauri::command(async)]
fn definir_appareil(s: State<Partage>, mac: String, nom: String, genre: String, statut: String) -> Result<(), String> {
    if !["connu", "a_identifier", "surveille"].contains(&statut.as_str()) {
        return Err("Statut inconnu".into());
    }
    let _seul = s.decision.lock().unwrap_or_else(|e| e.into_inner());
    if statut == "connu" {
        accueillir(&s, &mac)?;
    }
    texte(base::nommer(&s.base(), &s.cle_reseau(), &mac, &nom, &genre, &statut))
}

/// Un appareil reconnu retrouve Internet s'il avait été coupé d'office. Un blocage voulu, lui, ne se retire qu'avec « Débloquer ».
fn accueillir(s: &Vigilune, mac: &str) -> Result<(), String> {
    let coupe = texte(base::appareils(&s.base(), &s.cle_reseau()))?.iter().any(|a| a.mac == mac && a.auto && a.bloque > 0);
    if coupe { rendre(s, mac) } else { Ok(()) }
}

/// Avant d'activer le blocage d'office : est-ce possible, et combien d'appareils la box désinscrira-t-elle de ses pauses ?
#[tauri::command(async)]
fn prevoir_barrage(s: State<Partage>) -> Result<usize, String> {
    let vue = s.boitier.vue();
    if s.cle_reseau().is_empty() || !vue.pilotable {
        return Err("Vigilune ne sait pas commander cette box.".into());
    }
    if !vue.connectee {
        return Err("Connectez d'abord Vigilune à la box.".into());
    }
    if s.demo { Ok(0) } else { s.boitier.prevoir_barrage() }
}

#[tauri::command(async)]
fn definir_barrage(s: State<Partage>, oui: bool) -> Result<(), String> {
    if oui {
        prevoir_barrage(s.clone())?;
    }
    texte(barrage::regler(&s.base(), &s.cle_reseau(), oui))
}

/// « Êtes-vous chez vous ? »
#[tauri::command(async)]
fn definir_foyer(s: State<Partage>, oui: bool) -> Result<(), String> {
    let a = s.ailleurs.lock().unwrap_or_else(|e| e.into_inner()).clone().ok_or("Ce réseau est déjà surveillé.")?;
    texte(base::regler(&s.base(), &a.cle, if oui { "oui" } else { "non" }))?;
    *s.ailleurs.lock().unwrap_or_else(|e| e.into_inner()) = (!oui).then_some(Ailleurs { refuse: true, ..a });
    s.scan_demande.store(true, Ordering::Relaxed);
    Ok(())
}

#[tauri::command(async)]
fn examiner(s: State<Partage>, mac: String) {
    if s.demo {
        return;
    }
    s.examens_demandes.lock().unwrap_or_else(|e| e.into_inner()).insert(mac);
}

#[tauri::command(async)]
fn accepter_service(s: State<Partage>, mac: String, port: u16, accepte: bool) -> Result<(), String> {
    let reseau = s.cle_reseau();
    texte(examen::accepter(&s.base(), &reseau, &mac, port, accepte))
}

/// Réponse immédiate : cet appareil est-il là, maintenant ?
#[tauri::command(async)]
fn sonder(s: State<Partage>, mac: String) -> Result<bool, String> {
    if s.demo {
        return Ok(true);
    }
    let reseau = s.cle_reseau();
    let ip: String = texte(s.base().query_row("SELECT ip FROM appareils WHERE reseau = ?1 AND mac = ?2", params![reseau, mac], |l| l.get(0)))?;
    let present = ip.parse().ok().and_then(appareils::question_arp).is_some_and(|m| m == mac);
    if present {
        texte(s.base().execute("UPDATE appareils SET derniere_vue = ?3 WHERE reseau = ?1 AND mac = ?2", params![reseau, mac, base::maintenant()]))?;
    }
    Ok(present)
}

/// Ouvre la page « C'est moi » et renvoie son adresse et le code à scanner.
#[tauri::command(async)]
fn ouvrir_page(app: AppHandle, s: State<Partage>) -> Result<Value, String> {
    if s.demo {
        return Err(demo::REFUS.into());
    }
    let r = s.reseau.lock().unwrap_or_else(|e| e.into_inner()).clone().ok_or("Aucun réseau domestique trouvé sur ce PC.")?;
    // En développement, la page reste sur ce PC : pas de question du pare-feu pendant les essais.
    let ip = if cfg!(debug_assertions) { std::net::Ipv4Addr::LOCALHOST } else { r.ip };
    let partage = s.inner().clone();
    let mut page = s.page.lock().unwrap_or_else(|e| e.into_inner());
    if !page.as_ref().is_some_and(|p| p.ouverte()) {
        *page = None;
        *page = Some(page::Page::ouvrir(ip, Arc::new(move |de, nom: &str, genre: &str| {
            let de = if de.is_loopback() { r.ip } else { de };
            let mac = if de == r.ip { Some(r.mac_locale.clone()) } else { appareils::question_arp(de) };
            let mac = mac.ok_or("Vigilune n'a pas retrouvé cet appareil. Vérifiez qu'il est bien sur le Wi-Fi de la maison, puis réessayez.")?;
            let _seul = partage.decision.lock().unwrap_or_else(|e| e.into_inner());
            accueillir(&partage, &mac)?;
            {
                let mut c = partage.base();
                let t = texte(c.transaction())?;
                texte(veille::enregistrer_appareils(&t, &r, &[appareils::Trouve { ip: de, mac: mac.clone(), nom: String::new() }], &HashMap::new()))?;
                texte(base::nommer(&t, &r.cle, &mac, nom, genre, "connu"))?;
                texte(t.commit())?;
            }
            let _ = app.emit("maj", ());
            let _ = app.emit("reconnu", nom);
            Ok(())
        }))?);
    }
    let adresse = page.as_ref().map(|p| p.adresse.clone()).unwrap_or_default();
    let code = qrcode::QrCode::new(&adresse).map_err(|e| e.to_string())?;
    let points: Vec<bool> = code.to_colors().into_iter().map(|c| c == qrcode::Color::Dark).collect();
    Ok(json!({ "adresse": adresse, "largeur": code.width(), "points": points }))
}

#[tauri::command(async)]
fn fermer_page(s: State<Partage>) {
    *s.page.lock().unwrap_or_else(|e| e.into_inner()) = None;
}

#[tauri::command(async)]
fn definir_porte(s: State<Partage>, cle: String, statut: String) -> Result<(), String> {
    if !["autorise", "a_verifier", "regle"].contains(&statut.as_str()) {
        return Err("Statut inconnu".into());
    }
    let c = s.base();
    let programme: String = texte(c.query_row("SELECT programme FROM portes WHERE cle = ?1", [&cle], |l| l.get(0)))?;
    if texte(c.execute("UPDATE portes SET statut = ?2 WHERE cle = ?1 AND (?2 <> 'regle' OR ouverte = 0)", params![cle, statut]))? == 0 {
        return Err(format!("{programme} vient de se relancer : il n'est pas encore réglé."));
    }
    let quoi = match statut.as_str() {
        "autorise" => "accepté",
        "regle" => "réglé, nouvelle alerte s'il revient",
        _ => "à vérifier de nouveau",
    };
    texte(base::noter(&c, "info", "programme", &format!("{programme} : {quoi}"), "Décision prise dans Vigilune."))?;
    Ok(())
}

/// Un appareil qu'on a le droit de bloquer : ni la box, ni ce PC. Renvoie son nom et combien d'autres sont déjà bloqués.
fn a_bloquer(s: &Vigilune, mac: &str) -> Result<(String, usize), String> {
    let r = s.reseau.lock().unwrap_or_else(|e| e.into_inner()).clone().ok_or("Aucun réseau domestique trouvé sur ce PC.")?;
    let tous = texte(base::appareils(&s.base(), &r.cle))?;
    let a = tous.iter().find(|a| a.mac == mac).ok_or("Appareil inconnu.")?;
    if a.genre == "box" || a.ip == r.passerelle.to_string() {
        return Err("C'est votre box : la bloquer couperait toute la maison.".into());
    }
    if a.mac == r.mac_locale || a.ip == r.ip.to_string() {
        return Err("C'est ce PC : Vigilune ne se coupe pas elle-même d'Internet.".into());
    }
    if !s.boitier.vue().pilotable {
        return Err("Vigilune ne sait pas commander cette box. Faites-le depuis sa page de réglages.".into());
    }
    Ok((a.nom_affiche(), tous.iter().filter(|b| b.bloque > 0 && b.mac != mac).count()))
}

/// Avant de confirmer : est-ce possible, et qu'est-ce que la box va changer d'autre ?
#[tauri::command(async)]
fn prevoir_blocage(s: State<Partage>, mac: String) -> Result<usize, String> {
    a_bloquer(&s, &mac)?;
    if s.demo {
        return Ok(0);
    }
    Ok(s.boitier.prevoir(&mac)?.autres)
}

#[tauri::command(async)]
fn bloquer_appareil(s: State<Partage>, mac: String) -> Result<(), String> {
    let _seul = s.decision.lock().unwrap_or_else(|e| e.into_inner());
    couper(&s, &mac, false).map(|_| ())
}

/// `auto` : personne ne l'a demandé pour cet appareil-là, il reste donc à regarder.
fn couper(s: &Vigilune, mac: &str, auto: bool) -> Result<base::Evenement, String> {
    let (nom, _) = a_bloquer(s, mac)?;
    let cle = s.boitier.memoire(&s.cle_reseau(), mac);
    let avant = if s.demo { None } else { s.boitier.prevoir(mac)?.avant };
    if let Some(a) = &avant {
        // Écrit avant de toucher à la box : même après une panne, on saura la remettre comme avant.
        texte(base::regler(&s.base(), &cle, a))?;
    }
    if !s.demo {
        s.boitier.bloquer(mac, avant.as_deref())?;
    }
    let c = s.base();
    texte(c.execute("UPDATE appareils SET bloque = ?3, auto = ?4, nouveau = ?4 WHERE reseau = ?1 AND mac = ?2", params![s.cle_reseau(), mac, base::maintenant(), auto]))?;
    texte(if auto {
        base::noter(&c, "attention", "appareil", &format!("Nouvel appareil bloqué : {nom}"), "La box lui coupe Internet. S'il est à vous, ouvrez Vigilune et cliquez sur « C'est à moi » : il le retrouvera.")
    } else {
        base::noter(&c, "info", "appareil", &format!("{nom} : bloqué"), "La box lui coupe Internet, jour et nuit. Décision prise dans Vigilune.")
    })
}

#[tauri::command(async)]
fn debloquer_appareil(s: State<Partage>, mac: String) -> Result<(), String> {
    let _seul = s.decision.lock().unwrap_or_else(|e| e.into_inner());
    rendre(&s, &mac)
}

fn rendre(s: &Vigilune, mac: &str) -> Result<(), String> {
    let (nom, autres) = a_bloquer(s, mac)?;
    let cle = s.boitier.memoire(&s.cle_reseau(), mac);
    let avant = texte(base::reglage(&s.base(), &cle))?;
    if !s.demo {
        s.boitier.debloquer(mac, avant.as_deref(), autres == 0)?;
    }
    let c = s.base();
    texte(c.execute("UPDATE appareils SET bloque = 0, auto = 0, nouveau = 0 WHERE reseau = ?1 AND mac = ?2", params![s.cle_reseau(), mac]))?;
    texte(base::noter(&c, "info", "appareil", &format!("{nom} : débloqué"), "Il retrouve Internet. Décision prise dans Vigilune."))?;
    Ok(())
}

/// Coupe ou rend le réseau à un programme de ce PC. Windows demande lui-même l'accord.
#[tauri::command(async)]
fn bloquer_programme(s: State<Partage>, chemin: String, bloquer: bool) -> Result<(), String> {
    if s.demo {
        return Err(demo::REFUS.into());
    }
    if !bloquer && !s.bloques.read().unwrap_or_else(|e| e.into_inner()).contains(&chemin.to_lowercase()) {
        return Err("Ce programme n'est pas bloqué par Vigilune.".into());
    }
    let resultat = parefeu::demander(&chemin, bloquer);
    *s.bloques.write().unwrap_or_else(|e| e.into_inner()) = parefeu::bloques();
    resultat?;
    let nom = chemin.rsplit('\\').next().unwrap_or(&chemin);
    let (quoi, detail) = if bloquer { ("bloqué", "Le pare-feu de Windows lui coupe le réseau, dans les deux sens.") } else { ("débloqué", "Il retrouve le réseau.") };
    texte(base::noter(&s.base(), "info", "programme", &format!("{nom} : {quoi}"), &format!("{detail} Fichier : {chemin}")))?;
    Ok(())
}

/// L'empreinte d'un programme déjà relevé. Elle s'affiche ici ; Vigilune ne l'envoie nulle part.
#[tauri::command(async)]
fn empreinte(s: State<Partage>, chemin: String) -> Result<String, String> {
    if s.demo {
        return Err(demo::REFUS.into());
    }
    let connu: i64 = texte(s.base().query_row("SELECT COUNT(*) FROM portes WHERE chemin = ?1", [&chemin], |l| l.get(0)))?;
    if connu == 0 {
        return Err("Programme inconnu.".into());
    }
    paquet::empreinte(&chemin).ok_or_else(|| "Windows ne laisse pas lire ce fichier, ou il a été supprimé.".into())
}

#[tauri::command(async)]
fn intrusions_lues(s: State<Partage>) -> Result<(), String> {
    let c = s.base();
    let dernier: i64 = texte(c.query_row("SELECT COALESCE(MAX(id), 0) FROM evenements", [], |l| l.get(0)))?;
    texte(base::regler(&c, "intrusions_lues", &dernier.to_string()))
}

/// Le mot de passe va à la box, puis dans le coffre de Windows. Il n'est jamais écrit ailleurs.
#[tauri::command(async)]
fn connecter_box(s: State<Partage>, secret: String) -> Result<(), String> {
    if s.demo {
        return Err(demo::REFUS.into());
    }
    if !s.boitier.vue().pilotable {
        return Err("Vigilune ne sait pas se connecter à cette box.".into());
    }
    s.boitier.connecter(&secret)?;
    texte(base::noter(&s.base(), "info", "box", "Vigilune est connectée à la box", "Aucun réglage n'est modifié, sauf pour bloquer un appareil : à votre demande, ou d'office si vous l'activez."))?;
    s.scan_demande.store(true, Ordering::Relaxed);
    Ok(())
}

#[tauri::command(async)]
fn oublier_box(s: State<Partage>) {
    if s.demo {
        return;
    }
    s.boitier.oublier();
}

#[tauri::command(async)]
fn ouvertures_lues(s: State<Partage>) -> Result<(), String> {
    texte(s.base().execute("UPDATE ouvertures SET nouveau = 0", []))?;
    Ok(())
}

#[tauri::command]
fn scanner(s: State<Partage>) {
    s.scan_demande.store(true, Ordering::Relaxed);
}

/// Ouvre la fenêtre, ou la ramène devant. À part, car Windows se bloque si on la crée depuis un clic.
fn montrer(app: &AppHandle) {
    let app = app.clone();
    std::thread::spawn(move || {
        let fenetre = app.get_webview_window("main").or_else(|| {
            let modele = app.config().app.windows.first()?;
            WebviewWindowBuilder::from_config(&app, modele).ok()?.build().ok()
        });
        if let Some(f) = fenetre {
            let _ = f.show();
            let _ = f.unminimize();
            let _ = f.set_focus();
        }
    });
}

/// Endort la page quand la fenêtre est réduite dans la barre des tâches, la réveille quand elle revient.
/// Sans cela, WebView2 se croit toujours à l'écran et le globe continue d'être dessiné pour personne.
fn endormir(f: &tauri::Window) {
    static REDUITE: AtomicBool = AtomicBool::new(false);
    let Ok(reduite) = f.is_minimized() else { return };
    if REDUITE.swap(reduite, Ordering::Relaxed) == reduite {
        return;
    }
    if let Some(page) = f.app_handle().get_webview_window("main") {
        let _ = page.with_webview(move |v| {
            let _ = unsafe { v.controller().SetIsVisible(!reduite) };
        });
    }
}

/// Ce que la fenêtre retient. Pas la visibilité : c'est le mode de lancement qui en décide.
fn memoire_fenetre() -> StateFlags {
    StateFlags::SIZE | StateFlags::POSITION | StateFlags::MAXIMIZED
}

fn main() {
    // Lancée avec les droits d'administrateur, juste le temps de poser ou retirer une règle du pare-feu.
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    if arguments.first().is_some_and(|a| a == parefeu::OPTION) {
        std::process::exit(parefeu::executer(&arguments[1..]));
    }
    let demo = arguments.iter().any(|a| a == demo::OPTION);
    let dossier = demo.then(|| std::env::temp_dir().join("Vigilune-demo"))
        .or_else(|| std::env::var_os("VIGILUNE_DATA").map(PathBuf::from))
        // Fixé à la construction, pour les essais de mise à jour : absent de la version livrée.
        .or_else(|| option_env!("VIGILUNE_DOSSIER_ESSAI").map(PathBuf::from))
        .or_else(|| std::env::var_os("LOCALAPPDATA").map(|d| PathBuf::from(d).join("Vigilune")))
        .expect("Dossier de données introuvable");
    // Avant la fenêtre, qui relit sa place dès son ouverture.
    let reprise = if demo || std::env::var_os("VIGILUNE_DATA").is_some() || option_env!("VIGILUNE_DOSSIER_ESSAI").is_some() {
        Ok(())
    } else {
        std::fs::create_dir_all(&dossier).map_err(Into::into).and_then(|_| base::reprendre(&dossier.with_file_name("Sentinelle"), &dossier)).map_err(|e| e.to_string())
    };
    let fichier_fenetre = dossier.join("fenetre.json").display().to_string();
    let mut application = tauri::Builder::default();
    // La démonstration peut tourner à côté de la vraie veille.
    if !demo {
        application = application.plugin(tauri_plugin_single_instance::init(|app, _, _| montrer(app)));
    }
    application
        .plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .plugin(tauri_plugin_autostart::init(tauri_plugin_autostart::MacosLauncher::LaunchAgent, Some(vec!["--discret"])))
        .plugin(
            tauri_plugin_window_state::Builder::default()
                .with_state_flags(memoire_fenetre())
                .with_filename(fichier_fenetre)
                .build(),
        )
        .invoke_handler(tauri::generate_handler![etat, prevoir_barrage, definir_barrage, debit, presence, journal, definir_foyer, definir_appareil, examiner, accepter_service, definir_porte, intrusions_lues, scanner, sonder, ouvrir_page, fermer_page, connecter_box, oublier_box, ouvertures_lues, prevoir_blocage, bloquer_appareil, debloquer_appareil, bloquer_programme, empreinte, maj::chercher_maj, maj::installer_maj, maj::page_maj, maj::page_projet, rapport, enregistrer_rapport, rapport::page_problemes])
        .setup(move |app| {
            reprise?;
            std::fs::create_dir_all(&dossier)?;
            let discret = std::env::args().any(|a| a == "--discret");
            // Une maison neuve à chaque démonstration.
            let base = if demo { base::preparer(Connection::open_in_memory()?)? } else { base::ouvrir(&dossier.join("vigilune.db"))? };
            if demo {
                demo::remplir(&base)?;
            }
            let s: Partage = Arc::new(Vigilune {
                demo,
                ailleurs: Mutex::new(None),
                base: Mutex::new(base),
                dossier,
                reseau: Mutex::new(None),
                dernier_passage: AtomicI64::new(0),
                dernier_scan: AtomicI64::new(0),
                scan_en_cours: AtomicBool::new(false),
                scan_demande: AtomicBool::new(false),
                examens_demandes: Mutex::new(HashSet::new()),
                examen_en_cours: Mutex::new(String::new()),
                distributeurs: Mutex::new((0, Vec::new())),
                listes: RwLock::new(listes::Listes::default()),
                affichee: AtomicBool::new(discret),
                erreur: Mutex::new(String::new()),
                incidents: Mutex::new(Vec::new()),
                lancee: Instant::now(),
                page: Mutex::new(None),
                boitier: boitier::Boitier::new(),
                debit: Mutex::new(debit::Releve::default()),
                bloques: RwLock::new(if demo { HashSet::new() } else { parefeu::bloques() }),
                nouvelle: Mutex::new(None),
                maj_en_cours: AtomicBool::new(false),
                decision: Mutex::new(()),
            });
            app.manage(s.clone());

            let ouvrir = MenuItem::with_id(app, "ouvrir", "Ouvrir", true, None::<&str>)?;
            let arreter = MenuItem::with_id(app, "arreter", "Arrêter la veille", true, None::<&str>)?;
            TrayIconBuilder::with_id("vigilune")
                .icon(icone("calme"))
                .tooltip("Vigilune")
                .menu(&Menu::with_items(app, &[&ouvrir, &arreter])?)
                .show_menu_on_left_click(false)
                .on_menu_event(|app, e| match e.id.as_ref() {
                    "ouvrir" => montrer(app),
                    "arreter" => app.exit(0),
                    _ => {}
                })
                .on_tray_icon_event(|t, e| {
                    if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = e {
                        montrer(t.app_handle());
                    }
                })
                .build(app)?;

            // Au démarrage de Windows, la veille se lance sans ouvrir de fenêtre.
            if !discret {
                montrer(app.handle());
            }
            if demo {
                *s.reseau.lock().unwrap() = Some(demo::reseau());
                s.boitier.montrer(demo::vue());
                *s.distributeurs.lock().unwrap() = (base::maintenant(), vec![demo::reseau().passerelle.to_string()]);
                let a = app.handle().clone();
                std::thread::spawn(move || {
                    let mut couleur = "";
                    loop {
                        let _ = demo::vivre(&s.base());
                        s.dernier_passage.store(base::maintenant(), Ordering::Relaxed);
                        s.dernier_scan.store(base::maintenant(), Ordering::Relaxed);
                        peindre(&a, &s, &mut couleur);
                        std::thread::sleep(PAUSE_VEILLE);
                    }
                });
                return Ok(());
            }
            maj::demarrer(app.handle(), &s);
            let (a, b) = (app.handle().clone(), s.clone());
            std::thread::spawn(move || boucle_veille(a, b));
            let a = app.handle().clone();
            let (b, partage) = (app.handle().clone(), s.clone());
            std::thread::spawn(move || boucle_examen(b, partage));
            let (b, partage) = (app.handle().clone(), s.clone());
            std::thread::spawn(move || boucle_listes(b, partage));
            let (b, c) = (s.clone(), s.clone());
            std::thread::spawn(move || boucle_debit_pc(b));
            std::thread::spawn(move || boucle_debit_box(c));
            std::thread::spawn(move || boucle_appareils(a, s));
            Ok(())
        })
        .on_window_event(|f, e| match e {
            // La fenêtre est vraiment fermée : près de l'horloge, seule la veille reste en mémoire.
            WindowEvent::CloseRequested { .. } => {
                let _ = f.app_handle().save_window_state(memoire_fenetre());
            }
            WindowEvent::Resized(_) => endormir(f),
            WindowEvent::Destroyed => {
                if let Some(s) = f.try_state::<Partage>() {
                    *s.page.lock().unwrap_or_else(|e| e.into_inner()) = None;
                }
            }
            // Aussi en quittant la fenêtre des yeux : le PC peut s'éteindre sans prévenir.
            WindowEvent::Focused(false) => {
                let _ = f.app_handle().save_window_state(memoire_fenetre());
            }
            _ => {}
        })
        .build(tauri::generate_context!())
        .expect("Vigilune n'a pas pu démarrer")
        .run(|_, e| {
            // Fermer la fenêtre n'arrête pas la veille ; seul « Arrêter la veille » le fait.
            if let RunEvent::ExitRequested { api, code: None, .. } = e {
                api.prevent_exit();
            }
        });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn icone_change_avec_l_alerte() {
        for (niveau, coeur) in [("calme", [53, 180, 255]), ("attention", [240, 178, 74]), ("critique", [255, 80, 80])] {
            let i = icone(niveau);
            let pixel = |x: usize, y: usize| &i.rgba()[(y * 32 + x) * 4..][..4];
            assert_eq!((&pixel(19, 15)[..3], pixel(19, 15)[3], pixel(0, 0)[3]), (&coeur[..], 255, 0));
        }
    }
}
