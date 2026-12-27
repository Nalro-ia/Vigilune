//! La Freebox, par son API officielle (https://dev.freebox.fr/sdk/os/). Essayée sur une box simulée seulement.
//! Pour bloquer : un profil « Vigilune », en pause permanente, supprimé avec le dernier déblocage.

use std::net::Ipv4Addr;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use serde_json::{json, Value};
use ureq::tls::{Certificate, RootCerts, TlsConfig, TlsProvider};
use windows::Win32::Security::Cryptography::{BCryptHash, BCRYPT_HMAC_SHA1_ALG_HANDLE};

use crate::bbox::{liste, nombre, texte, verrou, vrai, Hote, Ouverture};
use crate::coffre;
use crate::debit::Mesure;

const COFFRE: &str = "Freebox";
const ADRESSE: &str = "https://mafreebox.freebox.fr";
const APP: &str = "fr.ia.vigilune";
const PROFIL: &str = "Vigilune";
/// Seules les vraies Freebox ont un certificat signé par ces deux racines, publiées par Free.
const RACINES: &str = include_str!("racines_freebox.pem");
const PATIENCE_ACCORD: Duration = Duration::from_secs(150);

pub struct Freebox {
    adresse: String,
    agent: ureq::Agent,
    /// Pour reconnaître la box, sans rien lui confier.
    curieux: ureq::Agent,
    uid: Mutex<String>,
    session: Mutex<Option<String>>,
    changement: Mutex<()>,
}

/// Le code d'erreur de la Freebox, puis ce qu'elle en dit.
type Refus = (String, String);

fn racines() -> Vec<Certificate<'static>> {
    RACINES.split_inclusive("-----END CERTIFICATE-----").filter_map(|c| Certificate::from_pem(c.trim().as_bytes()).ok()).collect()
}

/// Le mot de passe de session : la clé elle-même ne part jamais sur le réseau.
fn hmac_sha1(cle: &str, message: &str) -> Result<String, String> {
    let mut r = [0u8; 20];
    unsafe { BCryptHash(BCRYPT_HMAC_SHA1_ALG_HANDLE, Some(cle.as_bytes()), message.as_bytes(), &mut r) }.ok().map_err(|e| e.message())?;
    Ok(r.iter().map(|o| format!("{o:02x}")).collect())
}

impl Freebox {
    pub fn new(essai: Option<String>) -> Freebox {
        let agent = |patience: u64, tls: TlsConfig| -> ureq::Agent {
            ureq::Agent::config_builder()
                .timeout_global(Some(Duration::from_secs(patience)))
                .http_status_as_error(false)
                .max_redirects(0)
                .proxy(None)
                .tls_config(tls)
                .build()
                .into()
        };
        let tls = TlsConfig::builder().provider(TlsProvider::NativeTls).root_certs(RootCerts::new_with_certs(&racines())).build();
        Freebox {
            adresse: essai.unwrap_or_else(|| ADRESSE.into()),
            agent: agent(20, tls.clone()),
            curieux: agent(3, tls),
            uid: Mutex::new(String::new()),
            session: Mutex::new(None),
            changement: Mutex::new(()),
        }
    }

    /// La box de la maison est-elle une Freebox ? Son modèle et sa version, sans rien lui confier.
    pub fn reconnaitre(&self, passerelle: Ipv4Addr) -> Option<(String, String)> {
        let url = if self.adresse == ADRESSE { format!("http://{passerelle}") } else { self.adresse.clone() };
        let v = json_de(self.curieux.get(format!("{url}/api_version")).call()).ok()?;
        let (uid, version) = (texte(&v["uid"]), texte(&v["api_version"]));
        // Les profils existent depuis la version 8 de l'API (2020).
        if uid.is_empty() || version.split('.').next()?.parse::<u32>().ok()? < 8 {
            return None;
        }
        *verrou(&self.uid) = uid;
        let nom = [&v["box_model_name"], &v["device_name"]].into_iter().map(texte).find(|n| !n.is_empty()).unwrap_or("Freebox".into());
        Some((nom, version))
    }

    fn poser(&self, methode: &str, chemin: &str, corps: Option<&Value>) -> Result<Value, Refus> {
        let panne = |e: String| ("panne".to_string(), format!("La Freebox ne répond pas : {e}"));
        let mut q = ureq::http::Request::builder().method(methode).uri(format!("{}/api/v8/{chemin}", self.adresse));
        if let Some(s) = verrou(&self.session).as_ref() {
            q = q.header("X-Fbx-App-Auth", s);
        }
        let r = match corps {
            Some(c) => self.agent.run(q.header("Content-Type", "application/json").body(c.to_string()).map_err(|e| panne(e.to_string()))?),
            None => self.agent.run(q.body(()).map_err(|e| panne(e.to_string()))?),
        };
        let v = json_de(r).map_err(panne)?;
        if vrai(&v["success"]) {
            return Ok(v["result"].clone());
        }
        let code = texte(&v["error_code"]);
        let message = match code.as_str() {
            "" => "La Freebox a répondu d'une façon inattendue.".into(),
            "insufficient_rights" => "La Freebox refuse : Vigilune n'en a pas le droit. Dans Freebox OS, ouvrez Paramètres, « Gestion des accès », onglet « Applications », puis Vigilune, et cochez « Modification des réglages de la Freebox » et la gestion des profils.".into(),
            _ => format!("La Freebox a refusé ({code}) : {}", texte(&v["msg"])),
        };
        Err((code, message))
    }

    /// Avant toute confidence : est-ce bien la box de cette maison qui répond, avec un certificat de Free ?
    fn verifier(&self) -> Result<(), String> {
        let v = json_de(self.agent.get(format!("{}/api_version", self.adresse)).call()).map_err(|e| format!("La Freebox ne répond pas en connexion sécurisée : {e}"))?;
        let uid = verrou(&self.uid).clone();
        if uid.is_empty() || texte(&v["uid"]) != uid {
            return Err("La Freebox qui répond n'est pas celle de cette maison. Rien ne lui a été envoyé.".into());
        }
        Ok(())
    }

    fn entrer(&self, cle: &str) -> Result<(), Refus> {
        let autre = |m: String| (String::new(), m);
        self.verifier().map_err(autre)?;
        *verrou(&self.session) = None;
        let defi = texte_long(&self.poser("GET", "login/", None)?["challenge"]);
        let s = self.poser("POST", "login/session/", Some(&json!({ "app_id": APP, "app_version": env!("CARGO_PKG_VERSION"), "password": hmac_sha1(cle, &defi).map_err(autre)? })))?;
        *verrou(&self.session) = Some(texte_long(&s["session_token"]));
        Ok(())
    }

    /// Demande l'accès. La personne doit l'accepter sur l'écran de la Freebox : c'est elle qui a la box sous la main.
    pub fn connecter(&self) -> Result<(), String> {
        self.verifier()?;
        *verrou(&self.session) = None;
        let demande = json!({ "app_id": APP, "app_name": "Vigilune", "app_version": env!("CARGO_PKG_VERSION"), "device_name": "PC Windows" });
        let r = self.poser("POST", "login/authorize/", Some(&demande)).map_err(|(code, m)| match code.as_str() {
            "new_apps_denied" | "apps_denied" => "La Freebox n'accepte pas de nouvelle application. Autorisez-les dans Freebox OS, Paramètres, « Gestion des accès ».".into(),
            _ => m,
        })?;
        let (cle, suivi) = (texte_long(&r["app_token"]), texte(&r["track_id"]));
        if cle.is_empty() || suivi.is_empty() {
            return Err("La Freebox a répondu d'une façon inattendue.".into());
        }
        let debut = Instant::now();
        while debut.elapsed() < PATIENCE_ACCORD {
            match self.poser("GET", &format!("login/authorize/{suivi}"), None).map_err(|e| e.1)?["status"].as_str() {
                Some("pending") => std::thread::sleep(Duration::from_secs(1)),
                Some("granted") => {
                    self.entrer(&cle).map_err(|e| e.1)?;
                    return coffre::garder(COFFRE, &cle);
                }
                Some("denied") => return Err("L'accès a été refusé sur la Freebox.".into()),
                _ => break,
            }
        }
        Err("Personne n'a accepté à temps sur l'écran de la Freebox. Recommencez quand vous êtes devant elle.".into())
    }

    pub fn oublier(&self) {
        coffre::oublier(COFFRE);
        if verrou(&self.session).is_some() {
            let _ = self.poser("POST", "login/logout/", Some(&json!({})));
        }
        *verrou(&self.session) = None;
    }

    pub fn connue(&self) -> bool {
        coffre::lire(COFFRE).is_some()
    }

    fn demander(&self, methode: &str, chemin: &str, corps: Option<&Value>) -> Result<Value, Refus> {
        let cle = coffre::lire(COFFRE).ok_or((String::new(), "Connectez d'abord Vigilune à votre box, dans la partie « Ma box ».".to_string()))?;
        let ouvrir = || {
            self.entrer(&cle).map_err(|(code, m)| {
                if code == "invalid_token" {
                    coffre::oublier(COFFRE);
                    return (code, "La Freebox n'accepte plus Vigilune. Redemandez l'accès.".into());
                }
                (code, m)
            })
        };
        if verrou(&self.session).is_none() {
            ouvrir()?;
        }
        match self.poser(methode, chemin, corps) {
            Err((code, _)) if code == "auth_required" => {
                ouvrir()?;
                self.poser(methode, chemin, corps)
            }
            r => r,
        }
    }

    fn lire(&self, chemin: &str) -> Result<Value, String> {
        self.demander("GET", chemin, None).map_err(|e| e.1)
    }

    pub fn hotes(&self) -> Result<Vec<Hote>, String> {
        let _seul = verrou(&self.changement);
        // Sans le droit sur les profils, la liste des appareils reste utile.
        let coupes = self.profil().ok().flatten().map(|p| p.coupes()).unwrap_or_default();
        Ok(lire_hotes(&self.lire("lan/browser/pub/")?, &coupes))
    }

    pub fn ouvertures(&self) -> Result<Vec<Ouverture>, String> {
        Ok(lire_ouvertures(&self.lire("fw/redir/")?, &self.lire("upnpigd/redir/")?, &self.lire("fw/dmz/")?))
    }

    /// La Freebox donne l'instant présent, en octets par seconde.
    pub fn debit(&self) -> Option<Mesure> {
        let _seul = verrou(&self.changement);
        lire_debit(&self.lire("connection/").ok()?)
    }

    fn controles(&self) -> Result<Vec<Profil>, String> {
        // Sans aucun profil, la Freebox ne donne pas de liste du tout.
        let (noms, regles) = (self.lire("profile")?, self.lire("network_control")?);
        Ok(liste(&noms)
            .iter()
            .map(|p| {
                let numero = texte(&p["id"]);
                let c = liste(&regles).iter().find(|c| texte(&c["profile_id"]) == numero).cloned().unwrap_or_default();
                Profil { nom: texte(&p["name"]), numero, mode: texte(&c["current_mode"]), macs: liste(&c["macs"]).iter().map(|m| texte(m).to_uppercase()).collect() }
            })
            .collect())
    }

    fn profil(&self) -> Result<Option<Profil>, String> {
        Ok(self.controles()?.into_iter().find(|p| p.nom == PROFIL))
    }

    pub fn coupes(&self) -> Result<Vec<String>, String> {
        let _seul = verrou(&self.changement);
        Ok(self.profil()?.map(|p| p.coupes()).unwrap_or_default())
    }

    /// Un appareil n'a qu'un profil : on ne le retire pas de celui que la famille lui a donné.
    pub fn prevoir(&self, mac: &str) -> Result<(), String> {
        let _seul = verrou(&self.changement);
        prevoir(&self.controles()?, mac)
    }

    pub fn bloquer(&self, mac: &str) -> Result<(), String> {
        let _seul = verrou(&self.changement);
        prevoir(&self.controles()?, mac)?;
        self.poser_blocage(mac).map_err(|e| match self.retirer(mac) {
            Ok(()) => format!("{e} L'appareil n'est pas bloqué, et la Freebox est revenue comme avant."),
            Err(_) => format!("{e} La Freebox n'a pas pu être remise comme avant : regardez le profil « Vigilune » dans l'application Freebox Connect."),
        })
    }

    fn poser_blocage(&self, mac: &str) -> Result<(), String> {
        let (numero, mut macs) = match self.profil()? {
            Some(p) => (p.numero, p.macs),
            None => {
                let r = self.demander("POST", "profile/", Some(&json!({ "name": PROFIL, "url": "/resources/images/profile/profile_01.png" }))).map_err(|e| e.1)?;
                (texte(&r["id"]), Vec::new())
            }
        };
        if !macs.iter().any(|m| m == mac) {
            macs.push(mac.into());
        }
        self.regler(&numero, &macs)?;
        for essai in 0..5 {
            std::thread::sleep(Duration::from_millis(400 * essai));
            if self.profil()?.is_some_and(|p| p.coupes().iter().any(|m| m == mac)) {
                return Ok(());
            }
        }
        Err("La Freebox n'a pas confirmé le blocage.".into())
    }

    fn regler(&self, numero: &str, macs: &[String]) -> Result<(), String> {
        let mut c = json!({ "macs": macs, "override": true, "override_mode": "denied", "override_until": 0 });
        match self.demander("PUT", &format!("network_control/{numero}"), Some(&c)) {
            // Un profil tout neuf peut ne pas encore avoir de contrôle.
            Err((code, _)) if code == "noent" => {
                c["profile_id"] = json!(numero.parse::<i64>().unwrap_or_default());
                self.demander("POST", "network_control/", Some(&c)).map(|_| ()).map_err(|e| e.1)
            }
            r => r.map(|_| ()).map_err(|e| e.1),
        }
    }

    fn retirer(&self, mac: &str) -> Result<(), String> {
        let Some(p) = self.profil()? else { return Ok(()) };
        let reste: Vec<String> = p.macs.iter().filter(|m| *m != mac).cloned().collect();
        if reste.is_empty() {
            self.demander("DELETE", &format!("profile/{}", p.numero), None).map_err(|e| e.1)?;
        } else {
            self.regler(&p.numero, &reste)?;
        }
        if self.profil()?.is_some_and(|p| p.macs.iter().any(|m| m == mac)) {
            return Err("La Freebox n'a pas confirmé le déblocage. Réessayez, ou retirez l'appareil du profil « Vigilune » dans Freebox Connect.".into());
        }
        Ok(())
    }

    pub fn debloquer(&self, mac: &str) -> Result<(), String> {
        let _seul = verrou(&self.changement);
        self.retirer(mac)
    }
}

struct Profil {
    numero: String,
    nom: String,
    mode: String,
    macs: Vec<String>,
}

impl Profil {
    fn coupes(self) -> Vec<String> {
        if self.mode == "denied" { self.macs } else { Vec::new() }
    }
}

fn prevoir(profils: &[Profil], mac: &str) -> Result<(), String> {
    match profils.iter().find(|p| p.nom != PROFIL && p.macs.iter().any(|m| m == mac)) {
        Some(p) => Err(format!("Cet appareil fait partie du profil « {} » de la Freebox. Mettez ce profil en pause dans l'application Freebox Connect, ou retirez-en l'appareil, puis réessayez.", p.nom)),
        None => Ok(()),
    }
}

/// Les clés de la Freebox sont plus longues que les textes affichés.
fn texte_long(v: &Value) -> String {
    v.as_str().unwrap_or_default().chars().filter(|c| !c.is_control()).take(512).collect()
}

fn json_de(r: Result<ureq::http::Response<ureq::Body>, ureq::Error>) -> Result<Value, String> {
    let mut r = r.map_err(|e| e.to_string())?;
    let t = r.body_mut().with_config().limit(4_000_000).read_to_string().map_err(|e| e.to_string())?;
    serde_json::from_str(&t).map_err(|_| format!("réponse illisible, code {}", r.status().as_u16()))
}

fn lire_debit(v: &Value) -> Option<Mesure> {
    let bits = |v: &Value| (nombre(v) * 8.0) as u64;
    (!v["rate_down"].is_null()).then(|| Mesure { recu: bits(&v["rate_down"]), envoye: bits(&v["rate_up"]), ligne: nombre(&v["bandwidth_down"]) as u64, total: None })
}

fn lire_hotes(v: &Value, coupes: &[String]) -> Vec<Hote> {
    liste(v)
        .iter()
        .filter_map(|h| {
            // Selon les versions, un objet ou une liste d'un seul objet.
            let l2 = if h["l2ident"].is_array() { &h["l2ident"][0] } else { &h["l2ident"] };
            let mac = texte(&l2["id"]).to_uppercase();
            let ips = || liste(&h["l3connectivities"]).iter().filter(|c| c["af"] == "ipv4");
            let ip = ips().find(|c| vrai(&c["active"])).or_else(|| ips().next())?;
            (mac.len() == 17).then_some(())?;
            Some(Hote {
                ip: texte(&ip["addr"]).parse().ok()?,
                nom: texte(&h["primary_name"]),
                lien: String::new(),
                actif: vrai(&h["active"]),
                inscrit: coupes.contains(&mac),
                wifi: None,
                mac,
            })
        })
        .collect()
}

fn lire_ouvertures(regles: &Value, upnp: &Value, dmz: &Value) -> Vec<Ouverture> {
    let porte = |source: &str, nom: String, port: String, ip: String, proto: String, interne: String, active: bool| Ouverture {
        cle: format!("{source}|{proto}|{port}|{ip}|{interne}"),
        source: source.into(),
        nom,
        port,
        ip,
        proto,
        active,
        nouveau: false,
    };
    let mut o: Vec<Ouverture> = liste(regles)
        .iter()
        .map(|r| {
            let (debut, fin) = (texte(&r["wan_port_start"]), texte(&r["wan_port_end"]));
            let port = if fin.is_empty() || fin == debut { debut } else { format!("{debut}-{fin}") };
            let nom = [&r["comment"], &r["hostname"]].into_iter().map(texte).find(|n| !n.is_empty()).unwrap_or_default();
            porte("regle", nom, port, texte(&r["lan_ip"]), texte(&r["ip_proto"]).to_lowercase(), texte(&r["lan_port"]), vrai(&r["enabled"]))
        })
        .collect();
    o.extend(liste(upnp).iter().map(|r| {
        porte("upnp", texte(&r["desc"]), texte(&r["ext_port"]), texte(&r["int_ip"]), texte(&r["proto"]).to_lowercase(), texte(&r["int_port"]), r["enabled"].is_null() || vrai(&r["enabled"]))
    }));
    if vrai(&dmz["enabled"]) {
        let ip = texte(&dmz["ip"]);
        o.push(Ouverture { cle: format!("dmz|{ip}"), ..porte("dmz", "DMZ".into(), "toutes".into(), ip, String::new(), String::new(), true) });
    }
    o
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn securite_freebox() {
        assert_eq!(racines().len(), 2);
        // Exemple de la norme RFC 2202.
        assert_eq!(hmac_sha1("Jefe", "what do ya want for nothing?").unwrap(), "effcdf6ae5eb2fa2d27416d5f184df9c259a7c79");
    }

    #[test]
    fn debit_freebox() {
        // Débit en octets par seconde, ligne en bits par seconde.
        let v = json!({"rate_down":1_250_000,"rate_up":2500,"bandwidth_down":1_000_000_000,"bandwidth_up":600_000_000,"state":"up"});
        assert_eq!(lire_debit(&v), Some(Mesure { recu: 10_000_000, envoye: 20_000, ligne: 1_000_000_000, total: None }));
        assert_eq!(lire_debit(&Value::Null), None);
    }

    #[test]
    fn lecture_freebox() {
        // Les exemples de la documentation officielle.
        let h = lire_hotes(
            &json!([{"l2ident":{"id":"d0:23:db:36:15:aa","type":"mac_address"},"active":true,"primary_name":"iPhone r0ro","l3connectivities":[
                {"addr":"fe80::1","active":true,"af":"ipv6"},{"addr":"192.168.69.9","active":false,"af":"ipv4"},{"addr":"192.168.69.20","active":true,"af":"ipv4"}]},
                {"l2ident":{"id":"d0:23:db:36:15:ab"},"active":false,"l3connectivities":[]}]),
            &["D0:23:DB:36:15:AA".into()],
        );
        assert_eq!((h.len(), h[0].ip, h[0].nom.as_str(), h[0].inscrit), (1, Ipv4Addr::new(192, 168, 69, 20), "iPhone r0ro", true));
        let o = lire_ouvertures(
            &json!([{"enabled":true,"comment":"","hostname":"android","lan_port":1337,"wan_port_end":1340,"wan_port_start":1337,"lan_ip":"192.168.1.22","ip_proto":"udp"}]),
            &json!([{"enabled":true,"proto":"udp","desc":"iC53644","int_port":16402,"int_ip":"192.168.1.44","ext_port":53644}]),
            &json!({"enabled":true,"ip":"192.168.1.42"}),
        );
        assert_eq!(o.iter().map(|o| (o.source.as_str(), o.nom.as_str(), o.port.as_str())).collect::<Vec<_>>(), [("regle", "android", "1337-1340"), ("upnp", "iC53644", "53644"), ("dmz", "DMZ", "toutes")]);
        assert!(lire_ouvertures(&Value::Null, &Value::Null, &json!({"enabled":false,"ip":""})).is_empty());
    }

    #[test]
    fn profil_de_la_famille() {
        let p = |nom: &str, mode: &str| Profil { numero: "2".into(), nom: nom.into(), mode: mode.into(), macs: vec!["AA".into()] };
        assert!(prevoir(&[p("Enfants", "allowed")], "AA").is_err() && prevoir(&[p("Enfants", "allowed")], "BB").is_ok());
        assert!(prevoir(&[p(PROFIL, "denied")], "AA").is_ok());
        assert!(p(PROFIL, "allowed").coupes().is_empty() && p(PROFIL, "denied").coupes() == ["AA"]);
    }
}
