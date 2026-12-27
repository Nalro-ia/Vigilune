//! Lecture de la Bbox : les appareils qu'elle voit et les portes qu'elle ouvre vers Internet.
//! Une seule chose y est modifiée, à la demande : les « pauses Internet », pour bloquer un appareil. Le mot de passe ne part que vers elle, après vérification de son certificat.

use std::net::{Ipv4Addr, ToSocketAddrs};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use serde_json::Value;
use ureq::tls::{RootCerts, TlsConfig, TlsProvider};

use crate::coffre;
use crate::debit::Mesure;

const NOM: &str = "mabbox.bytel.fr";
const COFFRE: &str = "Bbox";
/// Le nom de la pause permanente que Vigilune ajoute à la box. Elle ne touche jamais aux autres.
const REGLE: &str = "Vigilune";
/// Le premier nom du programme : ses blocages restent reconnus, et se retirent.
const ANCIENNE_REGLE: &str = "Sentinelle";

fn a_nous(nom: &str) -> bool {
    nom == REGLE || nom == ANCIENNE_REGLE
}
const PAUSE_REFUS: Duration = Duration::from_secs(15 * 60);

#[derive(Clone, Debug, PartialEq)]
pub struct Hote {
    pub mac: String,
    pub ip: Ipv4Addr,
    pub nom: String,
    pub lien: String,
    pub actif: bool,
    /// Inscrit aux « pauses Internet » de la box.
    pub inscrit: bool,
    pub wifi: Option<Wifi>,
}

/// Les pauses Internet de la box, telles qu'elles étaient avant le premier blocage. Rendues au dernier déblocage.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Avant {
    actives: bool,
    nouveaux_inscrits: bool,
    pub inscrits: Vec<String>,
}

#[derive(Debug)]
struct Pauses {
    actives: bool,
    /// La box inscrit d'office chaque nouvel appareil.
    nouveaux_inscrits: bool,
    /// Numéro, nom, en service.
    regles: Vec<(String, String, bool)>,
    inscrits: Vec<String>,
}

impl Pauses {
    fn bloque(&self) -> bool {
        self.actives && self.regles.iter().any(|r| a_nous(&r.1) && r.2)
    }
}

/// Comment un appareil capte le Wi-Fi, mesuré par la box.
#[derive(Clone, Debug, PartialEq)]
pub struct Wifi {
    /// « 2,4 », « 5 » ou « 6 » GHz.
    pub bande: &'static str,
    /// En dBm : plus c'est proche de zéro, mieux il capte.
    pub signal: i64,
    /// Vitesse de la liaison en Mb/s, 0 si la box ne la donne pas.
    pub debit: i64,
}

/// Une porte ouverte depuis Internet vers un appareil de la maison.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Ouverture {
    pub cle: String,
    /// regle (posée à la main), upnp (demandée par un appareil) ou dmz (tout est ouvert).
    pub source: String,
    pub nom: String,
    pub port: String,
    pub ip: String,
    pub proto: String,
    pub active: bool,
    pub nouveau: bool,
}

/// Ce que l'interface affiche de la box.
#[derive(Clone, Debug, Default, Serialize)]
pub struct Vue {
    pub presente: bool,
    /// bbox, freebox ou livebox. Vide pour les autres box.
    pub genre: String,
    /// Vigilune sait lire ses appareils et en bloquer. Sinon, elle guide seulement.
    pub pilotable: bool,
    /// Toutes ses portes ouvertes sont lues, pas seulement celles demandées par UPnP.
    pub complete: bool,
    /// La box accepte de donner ses portes ouvertes.
    pub lisible: bool,
    pub modele: String,
    pub version: String,
    pub connectee: bool,
    pub message: String,
}

enum Echec {
    Refuse,
    Attendre(String),
    Autre(String),
}

pub struct Bbox {
    adresse: String,
    agent: ureq::Agent,
    cookie: Mutex<Option<String>>,
    /// Après trop d'essais, la box se verrouille : on la laisse tranquille jusque-là.
    pause: Mutex<Option<Instant>>,
    /// Pour les réglages : plus de patience, et une connexion neuve à chaque demande.
    ecriture: ureq::Agent,
    /// La dernière demande de réglage qui a mal tourné.
    incident: Mutex<String>,
    /// Un seul changement à la fois sur la box.
    changement: Mutex<()>,
    pub vue: Mutex<Vue>,
}

pub fn verrou<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

impl Bbox {
    pub fn new() -> Bbox {
        // Une fausse box sert aux essais, jamais dans la version livrée.
        let essai = if cfg!(debug_assertions) { std::env::var("VIGILUNE_BOX").ok() } else { None };
        let tls = TlsConfig::builder().provider(TlsProvider::NativeTls).root_certs(RootCerts::PlatformVerifier).build();
        let agent = |patience: u64, gardees: usize| -> ureq::Agent {
            ureq::Agent::config_builder()
                .timeout_global(Some(Duration::from_secs(patience)))
                .max_idle_connections(gardees)
                .http_status_as_error(false)
                .max_redirects(0)
                .proxy(None)
                .tls_config(tls.clone())
                .build()
                .into()
        };
        Bbox {
            adresse: essai.unwrap_or_else(|| format!("https://{NOM}")),
            agent: agent(8, 3),
            ecriture: agent(25, 0),
            incident: Mutex::new(String::new()),
            cookie: Mutex::new(None),
            pause: Mutex::new(None),
            changement: Mutex::new(()),
            vue: Mutex::new(Vue::default()),
        }
    }

    pub fn vue(&self) -> Vue {
        verrou(&self.vue).clone()
    }

    /// Ce nom doit mener à la box de la maison, pas à un site Internet.
    fn chez_nous(&self, passerelle: Ipv4Addr) -> bool {
        // « aucune » : les essais font comme si la maison avait une autre box.
        self.adresse != "aucune" && (!self.adresse.ends_with(NOM) || (NOM, 443).to_socket_addrs().is_ok_and(|mut a| a.any(|a| a.ip() == passerelle)))
    }

    fn lire(&self, chemin: &str) -> Result<(u16, Value), String> {
        let mut q = self.agent.get(format!("{}/api/v1/{chemin}", self.adresse));
        if let Some(c) = verrou(&self.cookie).as_ref() {
            q = q.header("Cookie", c);
        }
        let mut r = q.call().map_err(|e| format!("La box ne répond pas : {e}"))?;
        let texte = r.body_mut().with_config().limit(4_000_000).read_to_string().map_err(|e| e.to_string())?;
        Ok((r.status().as_u16(), serde_json::from_str(&texte).unwrap_or(Value::Null)))
    }

    fn lire_ok(&self, chemin: &str) -> Result<Value, String> {
        match self.lire(chemin)? {
            (200, v) => Ok(v),
            (code, _) => Err(format!("La box a refusé de répondre ({chemin}, code {code}).")),
        }
    }

    fn entrer(&self, secret: &str) -> Result<(), Echec> {
        if let Some(fin) = *verrou(&self.pause) {
            if let Some(reste) = fin.checked_duration_since(Instant::now()) {
                return Err(Echec::Attendre(format!("La box est verrouillée après trop d'essais. Réessayez dans {} min.", reste.as_secs() / 60 + 1)));
            }
        }
        *verrou(&self.cookie) = None;
        let mut r = self
            .agent
            .post(format!("{}/api/v1/login", self.adresse))
            .header("Origin", &self.adresse)
            .header("Referer", format!("{}/login", self.adresse))
            .send_form([("password", secret), ("remember", "0")])
            .map_err(|e| Echec::Autre(format!("La box ne répond pas : {e}")))?;
        match r.status().as_u16() {
            200 => {
                let cookies: Vec<&str> =
                    r.headers().get_all("set-cookie").iter().filter_map(|v| v.to_str().ok()?.split(';').next()).filter(|c| c.contains('=')).collect();
                if cookies.is_empty() {
                    return Err(Echec::Autre("La box a accepté le mot de passe, mais n'a pas ouvert de session.".into()));
                }
                *verrou(&self.cookie) = Some(cookies.join("; "));
                Ok(())
            }
            401 => Err(Echec::Refuse),
            429 => {
                let raison = r.body_mut().read_to_string().unwrap_or_default();
                let demande = secondes(&raison).unwrap_or(0).min(86_400);
                *verrou(&self.pause) = Some(Instant::now() + PAUSE_REFUS.max(Duration::from_secs(demande)));
                Err(Echec::Attendre("La box s'est verrouillée après trop d'essais. Attendez un quart d'heure avant de réessayer.".into()))
            }
            code => Err(Echec::Autre(format!("Connexion impossible (code {code})."))),
        }
    }

    /// Le mot de passe saisi par l'utilisateur : gardé seulement si la box l'accepte.
    pub fn connecter(&self, secret: &str) -> Result<(), String> {
        match self.entrer(secret) {
            Ok(()) => {
                coffre::garder(COFFRE, secret)?;
                let mut v = verrou(&self.vue);
                v.connectee = true;
                v.message.clear();
                Ok(())
            }
            Err(Echec::Refuse) => Err("La box refuse ce mot de passe. Vérifiez-le avant de réessayer : elle se verrouille après plusieurs erreurs.".into()),
            Err(Echec::Attendre(m) | Echec::Autre(m)) => Err(m),
        }
    }

    pub fn oublier(&self) {
        coffre::oublier(COFFRE);
        if verrou(&self.cookie).is_some() {
            let _ = self.agent.post(format!("{}/api/v1/logout", self.adresse)).header("Cookie", verrou(&self.cookie).clone().unwrap_or_default()).send_empty();
        }
        *verrou(&self.cookie) = None;
        let mut v = verrou(&self.vue);
        v.connectee = false;
        v.message.clear();
    }

    /// Lisible sans mot de passe : le modèle et les portes ouvertes vers Internet.
    pub fn ouvertures(&self, passerelle: Ipv4Addr) -> Option<Vec<Ouverture>> {
        let bbox = self.chez_nous(passerelle);
        let modele = if bbox { self.lire_ok("device") } else { Err(String::new()) };
        let Ok(d) = modele else {
            let mut v = verrou(&self.vue);
            if bbox || v.pilotable {
                *v = Vue { pilotable: bbox, genre: if bbox { "bbox" } else { "" }.into(), ..Default::default() };
            }
            return None;
        };
        {
            let mut v = verrou(&self.vue);
            (v.presente, v.pilotable, v.lisible, v.complete) = (true, true, true, true);
            v.genre = "bbox".into();
            v.modele = texte(&d[0]["device"]["modelname"]);
            v.version = texte(&d[0]["device"]["main"]["version"]);
        }
        // Une réponse manquante ne doit pas passer pour une porte refermée.
        let (nat, upnp, dmz) = (self.lire_ok("nat/rules").ok()?, self.lire_ok("upnp/igd/rules").ok()?, self.lire_ok("nat/dmz").ok()?);
        Some(lire_ouvertures(&nat, &upnp, &dmz))
    }

    /// Lisible sans mot de passe. La Bbox refait ce calcul une fois par minute : c'est une moyenne.
    pub fn debit(&self) -> Option<Mesure> {
        if !self.vue().pilotable {
            return None;
        }
        lire_debit(&self.lire_ok("wan/ip/stats").ok()?)
    }

    /// Pose une question à la box en ouvrant la session s'il le faut, une seule fois.
    fn avec_session(&self, secret: &str, question: &dyn Fn() -> Result<(u16, Value), String>) -> Result<Value, Echec> {
        if verrou(&self.cookie).is_none() {
            self.entrer(secret)?;
        }
        let mut r = question().map_err(Echec::Autre)?;
        if r.0 == 401 {
            self.entrer(secret)?;
            r = question().map_err(Echec::Autre)?;
        }
        if !(200..300).contains(&r.0) {
            return Err(Echec::Autre(format!("La box a refusé la demande (code {}).", r.0)));
        }
        Ok(r.1)
    }

    fn expliquer(e: Echec) -> String {
        match e {
            // Un seul refus suffit : réessayer verrouillerait la box.
            Echec::Refuse => {
                coffre::oublier(COFFRE);
                "La box n'accepte plus le mot de passe enregistré. Saisissez-le de nouveau.".into()
            }
            Echec::Attendre(m) | Echec::Autre(m) => m,
        }
    }

    /// Les appareils vus par la box. Rien si aucun mot de passe n'est enregistré.
    pub fn hotes(&self) -> Option<Vec<Hote>> {
        // Le mot de passe d'une Bbox ne part jamais vers une autre box.
        if !self.vue().pilotable {
            return None;
        }
        let secret = coffre::lire(COFFRE)?;
        let resultat = self.avec_session(&secret, &|| self.lire("hosts")).map(|v| lire_hotes(&v)).map_err(Self::expliquer);
        let mut v = verrou(&self.vue);
        v.connectee = resultat.is_ok();
        v.message = resultat.as_ref().err().cloned().unwrap_or_default();
        resultat.ok()
    }

    fn prive(&self, question: &dyn Fn() -> Result<(u16, Value), String>) -> Result<Value, String> {
        let secret = coffre::lire(COFFRE).ok_or("Connectez d'abord Vigilune à votre box, dans la partie « Ma box ».")?;
        self.avec_session(&secret, question).map_err(Self::expliquer)
    }

    /// Même forme que les boutons du panneau de la Bbox : un formulaire, répété dans l'en-tête ForceData.
    fn envoyer(&self, methode: &str, url: &str, corps: &str) -> Result<u16, ureq::Error> {
        let mut url = url.to_string();
        for _ in 0..2 {
            let mut q = ureq::http::Request::builder().method(methode).uri(&url).header("Origin", &self.adresse).header("Referer", format!("{}/", self.adresse));
            if let Some(c) = verrou(&self.cookie).as_ref() {
                q = q.header("Cookie", c);
            }
            let r = if methode == "DELETE" {
                self.ecriture.run(q.body(())?)?
            } else {
                self.ecriture.run(q.header("Content-Type", "application/x-www-form-urlencoded").header("ForceData", corps).body(corps.to_string())?)?
            };
            // Certaines versions renvoient d'abord vers une autre adresse, toujours chez elles.
            let suite = r.headers().get("location").and_then(|v| v.to_str().ok()).filter(|s| r.status().is_redirection() && s.starts_with(&format!("{}/api/", self.adresse)));
            match suite {
                Some(s) => url = s.to_string(),
                None => return Ok(r.status().as_u16()),
            }
        }
        Ok(302)
    }

    /// Une demande restée sans réponse a pu être appliquée : c'est la relecture de la box qui tranche, pas cette fonction.
    fn ecrire(&self, methode: &str, chemin: &str, champs: &[(&str, &str)]) -> Result<(), String> {
        let corps = champs.iter().map(|(c, v)| format!("{c}={}", v.replace(':', "%3A").replace(',', "%2C"))).collect::<Vec<_>>().join("&");
        self.prive(&|| {
            let mut url = format!("{}/api/v1/{chemin}", self.adresse);
            if methode == "POST" {
                // Une création demande un jeton à usage court.
                let (code, v) = self.lire("device/token")?;
                if code != 200 {
                    return Ok((code, Value::Null));
                }
                url = format!("{url}?btoken={}", v[0]["device"]["token"].as_str().unwrap_or_default());
            }
            let mut reponse = self.envoyer(methode, &url, &corps);
            if let Err(e) = &reponse {
                self.retenir(methode, chemin, &e.to_string());
                self.attendre();
                // Répéter une création la ferait deux fois ; le reste peut être redemandé sans risque.
                if methode != "POST" {
                    reponse = self.envoyer(methode, &url, &corps);
                }
            }
            match reponse {
                Ok(code) => {
                    if !(200..300).contains(&code) && code != 401 {
                        self.retenir(methode, chemin, &format!("code {code}"));
                    }
                    Ok((code, Value::Null))
                }
                Err(e) => {
                    self.retenir(methode, chemin, &e.to_string());
                    self.attendre();
                    Ok((200, Value::Null))
                }
            }
        })
        .map(|_| ())
    }

    /// Ce qui a coincé, sans adresse ni secret : c'est ce qu'il faudra lire si un blocage échoue.
    fn retenir(&self, methode: &str, chemin: &str, raison: &str) {
        *verrou(&self.incident) = format!("{methode} {}, {raison}", chemin.trim_end_matches(|c: char| c.is_ascii_digit()));
    }

    /// Après un réglage, la box peut se taire un moment.
    fn attendre(&self) {
        for _ in 0..10 {
            std::thread::sleep(Duration::from_secs(1));
            if self.lire("device").is_ok_and(|r| r.0 == 200) {
                return;
            }
        }
    }

    fn pauses(&self) -> Result<Pauses, String> {
        let (general, plages, hotes) =
            (self.prive(&|| self.lire("parentalcontrol"))?, self.prive(&|| self.lire("parentalcontrol/scheduler"))?, self.prive(&|| self.lire("hosts"))?);
        lire_pauses(&general, &plages, &hotes).ok_or_else(|| "La box a répondu d'une façon inattendue. Rien n'a été changé.".into())
    }

    fn inscrire(&self, mac: &str, oui: bool) -> Result<(), String> {
        self.ecrire("PUT", "parentalcontrol/hosts", &[("enable", if oui { "1" } else { "0" }), ("macaddress", &mac.to_lowercase())])
    }

    fn retirer_regle(&self, p: &Pauses) -> Result<(), String> {
        p.regles.iter().filter(|r| a_nous(&r.1)).try_for_each(|r| self.ecrire("DELETE", &format!("parentalcontrol/scheduler/rule/{}", r.0), &[]))
    }

    /// Les appareils que la pause de Vigilune coupe en ce moment, d'après la box.
    pub fn coupes(&self) -> Option<Vec<String>> {
        let _seul = verrou(&self.changement);
        self.pauses().ok().map(|p| if p.bloque() { p.inscrits } else { Vec::new() })
    }

    /// Ce qu'il faudra rendre à la box plus tard. `None` : un blocage est déjà en service, rien de plus à retenir.
    pub fn prevoir(&self) -> Result<Option<Avant>, String> {
        let _seul = verrou(&self.changement);
        prevoir(&self.pauses()?)
    }

    /// Coupe Internet à un appareil, jour et nuit. Rien n'est dit fait avant que la box l'ait confirmé.
    pub fn bloquer(&self, mac: &str, avant: Option<&Avant>) -> Result<(), String> {
        let _seul = verrou(&self.changement);
        verrou(&self.incident).clear();
        let resultat = self.poser_blocage(mac, avant);
        if let Err(e) = &resultat {
            let incident = verrou(&self.incident).clone();
            let detail = if incident.is_empty() { String::new() } else { format!(" (Détail technique : {incident}.)") };
            let rendu = match avant {
                Some(a) => self.rendre(a),
                None => self.inscrire(mac, false),
            };
            return Err(match rendu {
                Ok(()) => format!("{e} L'appareil n'est pas bloqué, et la box est revenue comme avant.{detail}"),
                Err(_) => format!("{e} La box n'a pas pu être remise comme avant : regardez « Pauses Internet » dans son panneau.{detail}"),
            });
        }
        resultat
    }

    fn poser_blocage(&self, mac: &str, avant: Option<&Avant>) -> Result<(), String> {
        if let Some(a) = avant {
            // La pause vaut pour tous les inscrits : on vide la liste d'abord, pour ne couper personne d'autre.
            self.retirer_regle(&self.pauses()?)?;
            if a.nouveaux_inscrits {
                self.ecrire("PUT", "parentalcontrol", &[("defaultpolicy", "Accept")])?;
            }
            for m in a.inscrits.iter().filter(|m| *m != mac) {
                self.inscrire(m, false)?;
            }
            let p = self.pauses()?;
            prevoir(&p)?;
            if p.nouveaux_inscrits || p.inscrits.iter().any(|m| m != mac) {
                return Err("La box aurait aussi coupé d'autres appareils.".into());
            }
        }
        self.inscrire(mac, true)?;
        if avant.is_some() {
            self.ecrire("POST", "parentalcontrol/scheduler/rule", &[("enable", "1"), ("intervals", "00:00,24:00"), ("name", REGLE), ("occurency", "1,2,3,4,5,6,0")])?;
            self.ecrire("PUT", "parentalcontrol", &[("enable", "1")])?;
        }
        // La box met parfois quelques secondes à appliquer un réglage.
        for essai in 0..5 {
            std::thread::sleep(Duration::from_millis(400 * essai));
            let p = self.pauses()?;
            if p.bloque() && p.inscrits.iter().any(|m| m == mac) {
                return Ok(());
            }
        }
        Err("La box n'a pas confirmé le blocage.".into())
    }

    /// Rend Internet à un appareil. `avant` accompagne le dernier déblocage : la box retrouve ses réglages d'origine.
    pub fn debloquer(&self, mac: &str, avant: Option<&Avant>) -> Result<(), String> {
        let _seul = verrou(&self.changement);
        if let Some(a) = avant {
            self.rendre(a)?;
        } else {
            self.inscrire(mac, false)?;
        }
        let p = self.pauses()?;
        if p.bloque() && p.inscrits.iter().any(|m| m == mac) {
            return Err("La box n'a pas confirmé le déblocage. Réessayez, ou regardez « Pauses Internet » dans son panneau.".into());
        }
        Ok(())
    }

    fn rendre(&self, a: &Avant) -> Result<(), String> {
        let p = self.pauses()?;
        // La règle part en premier : personne ne peut plus être coupé par la suite.
        self.retirer_regle(&p)?;
        self.ecrire("PUT", "parentalcontrol", &[("enable", if a.actives { "1" } else { "0" })])?;
        for m in p.inscrits.iter().filter(|m| !a.inscrits.contains(m)) {
            self.inscrire(m, false)?;
        }
        for m in a.inscrits.iter().filter(|m| !p.inscrits.contains(m)) {
            self.inscrire(m, true)?;
        }
        if a.nouveaux_inscrits != p.nouveaux_inscrits {
            self.ecrire("PUT", "parentalcontrol", &[("defaultpolicy", if a.nouveaux_inscrits { "Forbidden" } else { "Accept" })])?;
        }
        // Sans la règle, plus personne n'est coupé : le reste n'est que du rangement.
        if self.pauses()?.regles.iter().any(|r| a_nous(&r.1)) {
            return Err("La box a gardé la pause de Vigilune.".into());
        }
        Ok(())
    }
}

/// Refuse si la famille se sert déjà des pauses : la règle de Vigilune couperait aussi ces appareils-là.
fn prevoir(p: &Pauses) -> Result<Option<Avant>, String> {
    if p.bloque() {
        return Ok(None);
    }
    if let Some(r) = p.regles.iter().find(|r| !a_nous(&r.1) && r.2) {
        return Err(format!("Votre box a déjà une pause Internet en service, « {} ». Un blocage couperait aussi les appareils qui y sont inscrits. Désactivez-la d'abord dans le panneau de la box.", r.1));
    }
    Ok(Some(Avant { actives: p.actives, nouveaux_inscrits: p.nouveaux_inscrits, inscrits: p.inscrits.clone() }))
}

fn lire_pauses(general: &Value, plages: &Value, hotes: &Value) -> Option<Pauses> {
    let (general, plages) = (&general[0]["parentalcontrol"]["scheduler"], &plages[0]["parentalcontrol"]["scheduler"]);
    // Une réponse incomplète ne doit pas passer pour « aucune pause ».
    let regles = plages["savedRules"].as_array()?;
    let politique = general["defaultpolicy"].as_str().or(plages["defaultpolicy"].as_str())?;
    if plages["enable"].is_null() || !hotes[0]["hosts"]["list"].is_array() {
        return None;
    }
    Some(Pauses {
        actives: vrai(&plages["enable"]),
        nouveaux_inscrits: politique == "Forbidden",
        regles: regles.iter().map(|r| (texte(&r["id"]), texte(&r["name"]), vrai(&r["enable"]))).collect(),
        inscrits: lire_hotes(hotes).into_iter().filter(|h| h.inscrit).map(|h| h.mac).collect(),
    })
}

/// Selon les versions, la box écrit 1, "1" ou true.
pub fn vrai(v: &Value) -> bool {
    v.as_bool().unwrap_or_else(|| matches!(texte(v).as_str(), "1" | "true"))
}

pub fn texte(v: &Value) -> String {
    let t = match v {
        Value::String(t) => t.clone(),
        Value::Number(n) => n.to_string(),
        _ => String::new(),
    };
    t.chars().filter(|c| !c.is_control()).take(80).collect()
}

pub fn liste(v: &Value) -> &[Value] {
    v.as_array().map_or(&[], |l| l)
}

fn secondes(raison: &str) -> Option<u64> {
    let mots: Vec<&str> = raison.split_whitespace().collect();
    mots.windows(2).find(|m| m[1].starts_with("second"))?[0].parse().ok()
}

fn lire_ouvertures(nat: &Value, upnp: &Value, dmz: &Value) -> Vec<Ouverture> {
    let (nat, upnp, dmz) = (&nat[0]["nat"], &upnp[0]["upnp"]["igd"], &dmz[0]["nat"]["dmz"]);
    let regle = |source: &str, r: &Value, permis: bool| {
        let (port, ip, proto) = (texte(&r["externalport"]), texte(&r["internalip"]), texte(&r["protocol"]).to_lowercase());
        Ouverture {
            cle: format!("{source}|{proto}|{port}|{ip}|{}", texte(&r["internalport"])),
            source: source.into(),
            nom: texte(&r["description"]),
            port,
            ip,
            proto,
            active: permis && vrai(&r["enable"]),
            nouveau: false,
        }
    };
    let mut o: Vec<Ouverture> = liste(&nat["rules"]).iter().map(|r| regle("regle", r, vrai(&nat["enable"]))).collect();
    o.extend(liste(&upnp["rules"]).iter().map(|r| Ouverture {
        // Sans indication, une règle UPnP est en service.
        active: r["enable"].is_null() || vrai(&r["enable"]),
        ..regle("upnp", r, true)
    }));
    if vrai(&dmz["enable"]) {
        let ip = texte(&dmz["ipaddress"]);
        o.push(Ouverture { cle: format!("dmz|{ip}"), source: "dmz".into(), nom: "DMZ".into(), port: "toutes".into(), ip, proto: String::new(), active: true, nouveau: false });
    }
    o
}

fn lire_hotes(v: &Value) -> Vec<Hote> {
    // Un bloc pour la maison, d'autres pour le Wi-Fi invité.
    liste(v)
        .iter()
        .flat_map(|b| liste(&b["hosts"]["list"]))
        .filter_map(|h| {
            let mac = texte(&h["macaddress"]).to_uppercase().replace('-', ":");
            (mac.len() == 17).then_some(())?;
            let brut = texte(&h["link"]);
            let (lien, actif) = (lien(&brut), vrai(&h["active"]));
            Some(Hote {
                mac,
                ip: texte(&h["ipaddress"]).parse().ok()?,
                nom: texte(&h["hostname"]),
                lien: lien.into(),
                actif,
                inscrit: vrai(&h["parentalcontrol"]["enable"]),
                wifi: if actif && lien == "Wi-Fi" { lire_wifi(h, &brut) } else { None },
            })
        })
        .collect()
}

pub fn nombre(v: &Value) -> f64 {
    v.as_f64().or_else(|| texte(v).trim().parse().ok()).unwrap_or(0.0)
}

fn lire_debit(v: &Value) -> Option<Mesure> {
    let s = &v[0]["wan"]["ip"]["stats"];
    let (recu, envoye) = (&s["rx"], &s["tx"]);
    if recu["bandwidth"].is_null() || recu["bytes"].is_null() {
        return None;
    }
    // La box compte en kilobits par seconde.
    let bits = |v: &Value| (nombre(v) * 1000.0) as u64;
    Some(Mesure { recu: bits(&recu["bandwidth"]), envoye: bits(&envoye["bandwidth"]), ligne: bits(&recu["maxBandwidth"]), total: Some((nombre(&recu["bytes"]) as u64, nombre(&envoye["bytes"]) as u64)) })
}

fn lire_wifi(h: &Value, lien: &str) -> Option<Wifi> {
    // Un appareil récent peut utiliser plusieurs bandes à la fois : on garde celle qu'il capte le mieux.
    std::iter::once(&h["wireless"])
        .chain(liste(&h["wirelessByBand"]))
        .filter_map(|w| {
            let signal = nombre(&w["rssi0"]);
            let bande = bande(&texte(&w["band"])).or_else(|| bande(lien))?;
            // Zéro ou moins de -110 : la box n'a pas de mesure.
            if !(signal > -110.0 && signal < 0.0) {
                return None;
            }
            let debit = nombre(&w["rate"]).max(0.0);
            // Aucun Wi-Fi n'atteint 10 000 Mb/s ici : au-delà, la box compte en kb/s.
            Some(Wifi { bande, signal: signal.round() as i64, debit: (if debit > 10_000.0 { debit / 1000.0 } else { debit }).round() as i64 })
        })
        .max_by_key(|w| w.signal)
}

fn bande(brut: &str) -> Option<&'static str> {
    [("2.4", "2,4"), ("6", "6"), ("5", "5")].into_iter().find(|(b, _)| brut.contains(b)).map(|(_, nom)| nom)
}

fn lien(brut: &str) -> &'static str {
    let b = brut.to_lowercase();
    if b.contains("wifi") || b.contains("wi-fi") {
        "Wi-Fi"
    } else if b.contains("eth") {
        "câble"
    } else {
        ""
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn debit_de_la_box() {
        let v = serde_json::json!([{ "wan": { "ip": { "stats": { "rx": { "bytes": "7006236800871", "bandwidth": 369, "maxBandwidth": 1000000 }, "tx": { "bytes": "297814756962", "bandwidth": 363 } } } } }]);
        assert_eq!(lire_debit(&v), Some(Mesure { recu: 369_000, envoye: 363_000, ligne: 1_000_000_000, total: Some((7006236800871, 297814756962)) }));
        assert_eq!(lire_debit(&Value::Null), None, "une box muette n'est pas une maison à l'arrêt");
    }

    #[test]
    fn portes_de_la_box() {
        // La réponse réelle de la box, adresse comprise.
        let nat = json!([{"nat":{"enable":1,"rules":[{"id":1,"enable":0,"description":"Serveur de jeu","externalip":"","externalport":30120,"internalport":30120,"internalip":"192.168.1.50","protocol":"all"}]}}]);
        let (upnp, dmz) = (json!([{"upnp":{"igd":{"rules":[]}}}]), json!([{"nat":{"dmz":{"ipaddress":"","state":0,"enable":0,"dnsprotect":0}}}]));
        let o = lire_ouvertures(&nat, &upnp, &dmz);
        assert_eq!((o.len(), o[0].nom.as_str(), o[0].port.as_str(), o[0].active), (1, "Serveur de jeu", "30120", false));

        let mut ouvert = nat.clone();
        ouvert[0]["nat"]["rules"][0]["enable"] = json!("1");
        assert!(lire_ouvertures(&ouvert, &upnp, &dmz)[0].active);
        ouvert[0]["nat"]["enable"] = json!(0);
        assert!(!lire_ouvertures(&ouvert, &upnp, &dmz)[0].active, "les redirections sont coupées en bloc");
        let tout = lire_ouvertures(&nat, &upnp, &json!([{"nat":{"dmz":{"ipaddress":"192.168.1.50","enable":1}}}]));
        assert!(tout[1].active && tout[1].source == "dmz");
        assert!(lire_ouvertures(&Value::Null, &json!("?"), &json!([])).is_empty());
    }

    #[test]
    fn appareils_de_la_box() {
        let h = lire_hotes(&json!([{"hosts":{"list":[
            {"macaddress":"aa:bb:cc:00:00:01","ipaddress":"192.168.1.33","hostname":"Galaxy","link":"Wifi 5","active":1},
            {"macaddress":"","ipaddress":"","active":0}]}},{"hosts":{"list":[
            {"macaddress":"aa:bb:cc:00:00:02","ipaddress":"10.0.0.5","hostname":7,"link":null,"active":"0"}]}}]));
        assert_eq!(h[0], Hote { mac: "AA:BB:CC:00:00:01".into(), ip: Ipv4Addr::new(192, 168, 1, 33), nom: "Galaxy".into(), lien: "Wi-Fi".into(), actif: true, inscrit: false, wifi: None });
        assert_eq!((h.len(), h[1].actif), (2, false));
        assert_eq!(secondes("3 attempts, wait 120 seconds"), Some(120));
    }

    #[test]
    fn pauses_de_la_box() {
        let hotes = json!([{"hosts":{"list":[
            {"macaddress":"aa:bb:cc:00:00:01","ipaddress":"192.168.1.33","parentalcontrol":{"enable":1}},
            {"macaddress":"aa:bb:cc:00:00:02","ipaddress":"192.168.1.34","parentalcontrol":{"enable":0}}]}}]);
        let general = json!([{"parentalcontrol":{"scheduler":{"defaultpolicy":"Forbidden"}}}]);
        let plages = |enable: i32, regles: Value| json!([{"parentalcontrol":{"scheduler":{"enable":enable,"savedRules":regles}}}]);
        let p = lire_pauses(&general, &plages(0, json!([])), &hotes).unwrap();
        assert_eq!(prevoir(&p), Ok(Some(Avant { actives: false, nouveaux_inscrits: true, inscrits: vec!["AA:BB:CC:00:00:01".into()] })));
        let soir = json!({"id":3,"name":"Soir des enfants","enable":1});
        assert!(prevoir(&lire_pauses(&general, &plages(0, json!([soir])), &hotes).unwrap()).is_err(), "la pause de la famille serait réveillée");
        let p = lire_pauses(&general, &plages(1, json!([{"id":"4","name":"Vigilune","enable":"1"}])), &hotes).unwrap();
        assert!(p.bloque() && prevoir(&p) == Ok(None));
        assert!(lire_pauses(&general, &plages(1, json!([{"id":"4","name":"Sentinelle","enable":"1"}])), &hotes).unwrap().bloque(), "un blocage posé sous l'ancien nom compte toujours");
        assert!(!lire_pauses(&general, &plages(0, json!([{"id":4,"name":"Vigilune","enable":1}])), &hotes).unwrap().bloque(), "pauses coupées en bloc");
        assert!(lire_pauses(&general, &json!([]), &hotes).is_none() && lire_pauses(&general, &plages(1, json!([])), &Value::Null).is_none());
    }

    #[test]
    fn signal_wifi() {
        let un = |h: Value| {
            let mut h = h;
            h["macaddress"] = json!("aa:bb:cc:00:00:01");
            h["ipaddress"] = json!("192.168.1.33");
            lire_hotes(&json!([{"hosts":{"list":[h]}}])).remove(0).wifi
        };
        let w = |bande, signal, debit| Some(Wifi { bande, signal, debit });
        assert_eq!(un(json!({"link":"Wifi 5","active":1,"wireless":{"band":"5","rssi0":-52,"rate":866}})), w("5", -52, 866));
        assert_eq!(un(json!({"link":"Wifi 2.4","active":1,"wireless":{"band":2.4,"rssi0":"-81","rate":"72000"}})), w("2,4", -81, 72), "débit en kb/s, nombres en texte");
        assert_eq!(un(json!({"link":"Wifi 6","active":1,"wireless":{"band":"","rssi0":-60}})), w("6", -60, 0), "bande lue dans la liaison");
        assert_eq!(un(json!({"link":"Wifi","active":1,"wireless":{"rssi0":0},"wirelessByBand":[{"band":"2.4","rssi0":-70,"rate":100},{"band":"6","rssi0":-55,"rate":2400}]})), w("6", -55, 2400));
        assert_eq!(un(json!({"link":"Wifi 5","active":1,"wireless":{"band":"5","rssi0":0}})), None, "pas de mesure");
        assert_eq!(un(json!({"link":"Wifi 5","active":0,"wireless":{"band":"5","rssi0":-52}})), None, "appareil parti");
        assert_eq!(un(json!({"link":"Ethernet","active":1,"wireless":{"band":"5","rssi0":-52}})), None, "par câble");
    }

    #[test]
    #[ignore = "demande à la vraie box un réglage sans effet, sans mot de passe : elle doit refuser"]
    fn vraie_box_ecriture() {
        let b = Bbox::new();
        for (m, c) in [("PUT", "parentalcontrol/hosts"), ("POST", "parentalcontrol/scheduler/rule"), ("DELETE", "parentalcontrol/scheduler/rule/99999")] {
            let debut = Instant::now();
            println!("{m} {:?} en {:?}", b.envoyer(m, &format!("{}/api/v1/{c}", b.adresse), "enable=0&macaddress=02%3A00%3A00%3A00%3A00%3A01"), debut.elapsed());
        }
        let vieux = b.agent.put(format!("{}/api/v1/parentalcontrol/hosts", b.adresse)).header("ForceData", "enable=0").header("Content-Type", "application/x-www-form-urlencoded").send("enable=0");
        println!("ancienne façon {:?}", vieux.map(|r| r.status()));
    }

    #[test]
    #[ignore = "interroge la vraie box, sans mot de passe"]
    fn vraie_box() {
        let b = Bbox::new();
        println!("{:#?}\n{:?}", b.ouvertures(Ipv4Addr::new(192, 168, 1, 254)), verrou(&b.vue));
        assert!(b.ouvertures(Ipv4Addr::new(192, 168, 1, 77)).is_none(), "seule la box de la maison compte");
    }
}
