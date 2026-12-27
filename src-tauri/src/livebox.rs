//! La Livebox 4 et suivantes, par le service de son propre panneau (`/ws`). Orange ne le documente pas : les demandes
//! suivent les projets libres LiveboxMonitor (p-dor), livebox (maelvls) et sysbus (rene-d). Essayée sur une box simulée seulement.

use std::net::Ipv4Addr;
use std::sync::Mutex;
use std::time::Duration;

use serde_json::{json, Value};

use crate::bbox::{liste, nombre, texte, verrou, vrai, Hote, Ouverture, Wifi};
use crate::coffre;

const COFFRE: &str = "Livebox";

pub struct Livebox {
    essai: Option<String>,
    adresse: Mutex<String>,
    agent: ureq::Agent,
    /// Le jeton de session, et les cookies qui vont avec.
    session: Mutex<Option<(String, String)>>,
    changement: Mutex<()>,
}

enum Echec {
    Refuse,
    Autre(String),
}

impl Livebox {
    pub fn new(essai: Option<String>) -> Livebox {
        let agent = ureq::Agent::config_builder().timeout_global(Some(Duration::from_secs(12))).http_status_as_error(false).max_redirects(0).proxy(None).build().into();
        Livebox { essai, adresse: Mutex::new(String::new()), agent, session: Mutex::new(None), changement: Mutex::new(()) }
    }

    fn poster(&self, autorisation: Option<&str>, session: Option<&(String, String)>, corps: &Value) -> Result<(u16, String, Value), String> {
        let mut q = self.agent.post(format!("{}/ws", verrou(&self.adresse))).header("Content-Type", "application/x-sah-ws-4-call+json");
        if let Some(a) = autorisation {
            q = q.header("Authorization", a);
        }
        if let Some((jeton, cookies)) = session {
            q = q.header("Authorization", format!("X-Sah {jeton}")).header("X-Context", jeton).header("Cookie", cookies);
        }
        let mut r = q.send(corps.to_string()).map_err(|e| format!("La Livebox ne répond pas : {e}"))?;
        let cookies: Vec<&str> = r.headers().get_all("set-cookie").iter().filter_map(|v| v.to_str().ok()?.split(';').next()).filter(|c| c.contains('=')).collect();
        let cookies = cookies.join("; ");
        let t = r.body_mut().with_config().limit(8_000_000).read_to_string().map_err(|e| e.to_string())?;
        let v: Value = serde_json::from_str(&t).unwrap_or_default();
        // Selon les versions, la réponse est rangée ou non dans « result ».
        Ok((r.status().as_u16(), cookies, if v["result"].is_object() { v["result"].clone() } else { v }))
    }

    /// La box de la maison est-elle une Livebox ? Elle donne son modèle sans mot de passe.
    pub fn reconnaitre(&self, passerelle: Ipv4Addr) -> Option<(String, String)> {
        let adresse = self.essai.clone().unwrap_or_else(|| format!("http://{passerelle}"));
        {
            let mut a = verrou(&self.adresse);
            if *a != adresse {
                // Une autre maison : la session d'avant n'y vaut rien.
                *a = adresse;
                *verrou(&self.session) = None;
            }
        }
        let v = self.poster(None, None, &json!({ "service": "sysbus.DeviceInfo", "method": "get", "parameters": {} })).ok()?.2;
        let d = &v["status"];
        let modele = [&d["ProductClass"], &d["ModelName"]].into_iter().map(texte).find(|m| m.to_lowercase().contains("livebox"))?;
        Some((modele, texte(&d["SoftwareVersion"])))
    }

    fn entrer(&self, secret: &str) -> Result<(), Echec> {
        *verrou(&self.session) = None;
        let demande = json!({ "service": "sah.Device.Information", "method": "createContext", "parameters": { "applicationName": "webui", "username": "admin", "password": secret } });
        let (code, cookies, v) = self.poster(Some("X-Sah-Login"), None, &demande).map_err(Echec::Autre)?;
        match v["data"]["contextID"].as_str().filter(|j| !j.is_empty()) {
            Some(j) => {
                *verrou(&self.session) = Some((j.into(), cookies));
                Ok(())
            }
            None if v.is_object() || code == 401 => Err(Echec::Refuse),
            None => Err(Echec::Autre(format!("La Livebox a répondu d'une façon inattendue (code {code})."))),
        }
    }

    pub fn connecter(&self, secret: &str) -> Result<(), String> {
        match self.entrer(secret) {
            Ok(()) => coffre::garder(COFFRE, secret),
            Err(Echec::Refuse) => Err("La Livebox refuse ce mot de passe. Vérifiez-le avant de réessayer : elle se verrouille après plusieurs erreurs. À l'origine, ce sont les 8 premiers caractères de la clé Wi-Fi écrite sur son étiquette.".into()),
            Err(Echec::Autre(m)) => Err(m),
        }
    }

    pub fn oublier(&self) {
        coffre::oublier(COFFRE);
        let s = verrou(&self.session).take();
        if s.is_some() {
            let _ = self.poster(None, s.as_ref(), &json!({ "service": "sah.Device.Information", "method": "releaseContext", "parameters": { "applicationName": "webui" } }));
        }
    }

    pub fn connue(&self) -> bool {
        coffre::lire(COFFRE).is_some()
    }

    /// La réponse entière. Une session finie est rouverte une seule fois.
    fn demander(&self, service: &str, methode: &str, parametres: Value) -> Result<Value, String> {
        let secret = coffre::lire(COFFRE).ok_or("Connectez d'abord Sentinelle à votre box, dans la partie « Ma box ».")?;
        let entrer = || {
            self.entrer(&secret).map_err(|e| match e {
                // Un seul refus suffit : réessayer verrouillerait la box.
                Echec::Refuse => {
                    coffre::oublier(COFFRE);
                    "La Livebox n'accepte plus le mot de passe enregistré. Saisissez-le de nouveau.".to_string()
                }
                Echec::Autre(m) => m,
            })
        };
        let question = json!({ "service": format!("sysbus.{service}"), "method": methode, "parameters": parametres });
        let mut neuve = verrou(&self.session).is_none();
        if neuve {
            entrer()?;
        }
        loop {
            let s = verrou(&self.session).clone();
            let (code, _, v) = self.poster(None, s.as_ref(), &question)?;
            let interdit = code == 401 || code == 403 || erreurs(&v).any(|e| texte(&e["error"]) == "13");
            if interdit && !neuve {
                entrer()?;
                neuve = true;
                continue;
            }
            if let Some(e) = erreurs(&v).next() {
                return Err(format!("La Livebox a refusé la demande : {} ({service}).", texte(&e["description"])));
            }
            return if code == 200 && v.is_object() { Ok(v) } else { Err(format!("La Livebox a refusé la demande (code {code}).")) };
        }
    }

    pub fn hotes(&self) -> Result<Vec<Hote>, String> {
        let v = self.demander("Devices", "get", json!({ "expression": "physical and !self and !voice" }))?;
        // Une réponse sans liste ne doit pas passer pour une maison vide.
        v["status"].as_array().ok_or("La Livebox n'a pas donné la liste des appareils.")?;
        Ok(lire_hotes(&v["status"]))
    }

    pub fn ouvertures(&self) -> Result<Vec<Ouverture>, String> {
        let regles = self.demander("Firewall", "getPortForwarding", json!({}))?;
        let dmz = self.demander("Firewall", "getDMZ", json!({}))?;
        if !regles["status"].is_object() {
            return Err("La Livebox n'a pas donné la liste de ses portes.".into());
        }
        Ok(lire_ouvertures(&regles["status"], &dmz["status"]))
    }

    /// Le planning de l'appareil dans la box. Rien s'il n'en a jamais eu.
    fn planning(&self, mac: &str) -> Result<Option<Value>, String> {
        let v = self.demander("Scheduler", "getSchedule", json!({ "type": "ToD", "ID": mac }))?;
        Ok(vrai(&v["status"]).then(|| v["data"]["scheduleInfo"].clone()).filter(Value::is_object))
    }

    pub fn coupes(&self, a_verifier: &[String]) -> Result<Vec<String>, String> {
        let _seul = verrou(&self.changement);
        let mut c = Vec::new();
        for m in a_verifier {
            if self.planning(m)?.is_some_and(|p| coupe(&p)) {
                c.push(m.clone());
            }
        }
        Ok(c)
    }

    /// Le planning d'avant le blocage, à rendre au déblocage. `None` : déjà bloqué, rien de plus à retenir.
    pub fn prevoir(&self, mac: &str) -> Result<Option<Value>, String> {
        let _seul = verrou(&self.changement);
        Ok(match self.planning(mac)? {
            Some(p) if coupe(&p) => None,
            p => Some(p.unwrap_or_default()),
        })
    }

    pub fn bloquer(&self, mac: &str, avant: &Value) -> Result<(), String> {
        let _seul = verrou(&self.changement);
        self.poser_blocage(mac).map_err(|e| match self.rendre(mac, avant) {
            Ok(()) => format!("{e} L'appareil n'est pas bloqué."),
            Err(_) => format!("{e} La Livebox n'a pas pu être remise comme avant : regardez le contrôle parental dans l'application Orange."),
        })
    }

    fn poser_blocage(&self, mac: &str) -> Result<(), String> {
        if self.planning(mac)?.is_some() {
            self.regler("overrideSchedule", json!({ "type": "ToD", "ID": mac, "override": "Disable" }))?;
        } else {
            self.regler("addSchedule", json!({ "type": "ToD", "info": { "base": "Weekly", "def": "Enable", "schedule": [], "enable": true, "override": "Disable", "ID": mac } }))?;
        }
        for essai in 0..5 {
            std::thread::sleep(Duration::from_millis(400 * essai));
            if self.planning(mac)?.is_some_and(|p| coupe(&p)) {
                return Ok(());
            }
        }
        Err("La Livebox n'a pas confirmé le blocage.".into())
    }

    fn regler(&self, methode: &str, parametres: Value) -> Result<(), String> {
        let v = self.demander("Scheduler", methode, parametres)?;
        if v["status"] == json!(false) { Err("La Livebox a refusé ce réglage.".into()) } else { Ok(()) }
    }

    fn rendre(&self, mac: &str, avant: &Value) -> Result<(), String> {
        if self.planning(mac)?.is_none() {
            return Ok(());
        }
        if avant.is_object() && texte(&avant["override"]).is_empty() {
            // La famille avait un planning en service : on le remet tel quel.
            let mut info = json!({ "ID": mac, "enable": true, "override": "" });
            for c in ["base", "def", "schedule"] {
                info[c] = avant[c].clone();
            }
            self.regler("addSchedule", json!({ "type": "ToD", "info": info }))?;
        } else {
            self.regler("overrideSchedule", json!({ "type": "ToD", "ID": mac, "override": "Enable" }))?;
        }
        if self.planning(mac)?.is_some_and(|p| coupe(&p)) {
            return Err("La Livebox n'a pas confirmé le déblocage. Réessayez, ou regardez le contrôle parental dans l'application Orange.".into());
        }
        Ok(())
    }

    pub fn debloquer(&self, mac: &str, avant: &Value) -> Result<(), String> {
        let _seul = verrou(&self.changement);
        self.rendre(mac, avant)
    }
}

fn erreurs(v: &Value) -> impl Iterator<Item = &Value> {
    liste(&v["errors"]).iter()
}

/// Coupé sans limite de temps, et non par une heure du planning de la famille.
fn coupe(p: &Value) -> bool {
    p["override"] == "Disable" && p["value"] == "Disable"
}

fn lire_hotes(v: &Value) -> Vec<Hote> {
    liste(v)
        .iter()
        .filter_map(|h| {
            let mac = [&h["PhysAddress"], &h["Key"]].into_iter().map(texte).find(|m| m.len() == 17)?.to_uppercase();
            let etiquettes = texte_entier(&h["Tags"]);
            let a = |e: &str| etiquettes.split(' ').any(|t| t == e);
            let (actif, wifi) = (vrai(&h["Active"]), a("wifi"));
            let signal = nombre(&h["SignalStrength"]);
            let bande = match texte(&h["OperatingFrequencyBand"]) {
                b if b.starts_with("2.4") => Some("2,4"),
                b if b.starts_with('5') => Some("5"),
                b if b.starts_with('6') => Some("6"),
                _ => None,
            };
            Some(Hote {
                ip: texte(&h["IPAddress"]).parse().ok()?,
                nom: texte(&h["Name"]),
                lien: if wifi { "Wi-Fi" } else if a("eth") { "câble" } else { "" }.into(),
                actif,
                inscrit: !texte(&h["WANAccess"]["BlockedReasons"]).is_empty(),
                // Débit en kb/s. Zéro : la box n'a pas de mesure.
                wifi: bande.filter(|_| actif && wifi && signal > -110.0 && signal < 0.0).map(|bande| Wifi { bande, signal: signal.round() as i64, debit: (nombre(&h["LastDataDownlinkRate"]).max(0.0) / 1000.0).round() as i64 }),
                mac,
            })
        })
        .collect()
}

fn texte_entier(v: &Value) -> String {
    v.as_str().unwrap_or_default().to_string()
}

fn lire_ouvertures(regles: &Value, dmz: &Value) -> Vec<Ouverture> {
    let valeurs = |v: &Value| v.as_object().map(|o| o.values().cloned().collect::<Vec<_>>()).unwrap_or_default();
    let mut o: Vec<Ouverture> = valeurs(regles)
        .iter()
        .map(|r| {
            let source = if texte(&r["Origin"]) == "upnp" { "upnp" } else { "regle" };
            let (port, ip) = (texte(&r["ExternalPort"]), texte(&r["DestinationIPAddress"]));
            let proto = match texte(&r["Protocol"]).as_str() {
                "6" => "tcp".into(),
                "17" => "udp".into(),
                "6,17" | "17,6" => "tcp et udp".into(),
                p => p.to_string(),
            };
            let nom = [&r["Description"], &r["Id"]].into_iter().map(texte).find(|n| !n.is_empty()).unwrap_or_default();
            Ouverture { cle: format!("{source}|{proto}|{port}|{ip}|{}", texte(&r["InternalPort"])), source: source.into(), nom, port, ip, proto, active: vrai(&r["Enable"]), nouveau: false }
        })
        .collect();
    o.extend(valeurs(dmz).iter().filter(|d| vrai(&d["Enable"]) && !texte(&d["DestinationIPAddress"]).is_empty()).map(|d| {
        let ip = texte(&d["DestinationIPAddress"]);
        Ouverture { cle: format!("dmz|{ip}"), source: "dmz".into(), nom: "DMZ".into(), port: "toutes".into(), ip, proto: String::new(), active: true, nouveau: false }
    }));
    o
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lecture_livebox() {
        // La forme des réponses d'une vraie Livebox, adresses changées.
        let h = lire_hotes(&json!([
            {"Key":"00:00:5E:00:53:01","PhysAddress":"00:00:5E:00:53:01","Name":"Télévision","Active":true,"Tags":"lan edev mac physical eth ipv4","IPAddress":"192.168.1.10","WANAccess":{"BlockedReasons":""}},
            {"Key":"00:00:5e:00:53:02","PhysAddress":"00:00:5e:00:53:02","Name":"Téléphone","Active":true,"Tags":"lan mac physical wifi ssw_sta","IPAddress":"192.168.1.18","SignalStrength":-78,"OperatingFrequencyBand":"2.4GHz","LastDataDownlinkRate":73120,"WANAccess":{"BlockedReasons":"ToD"}},
            {"Key":"00:00:5E:00:53:03","PhysAddress":"00:00:5E:00:53:03","Active":true,"Tags":"wifi","IPAddress":"","SignalStrength":0}]));
        assert_eq!((h.len(), h[0].lien.as_str(), h[0].inscrit), (2, "câble", false));
        assert_eq!((h[1].mac.as_str(), h[1].inscrit, h[1].wifi.clone()), ("00:00:5E:00:53:02", true, Some(Wifi { bande: "2,4", signal: -78, debit: 73 })));
        let o = lire_ouvertures(
            &json!({"webui_pi":{"Id":"webui_pi","Origin":"webui","Description":"pi443","Protocol":"6","ExternalPort":"443","InternalPort":"443","DestinationIPAddress":"192.168.1.60","Enable":true},
                "upnp_x":{"Id":"upnp_x","Origin":"upnp","Description":"","Protocol":"17","ExternalPort":"9308","InternalPort":"9308","DestinationIPAddress":"192.168.1.17","Enable":true}}),
            &json!({"webui":{"DestinationIPAddress":"192.168.1.60","Enable":true}}),
        );
        let vus: Vec<_> = o.iter().map(|o| (o.source.as_str(), o.nom.as_str(), o.proto.as_str())).collect();
        assert!(vus.contains(&("regle", "pi443", "tcp")) && vus.contains(&("upnp", "upnp_x", "udp")) && vus.contains(&("dmz", "DMZ", "")), "{vus:?}");
        assert!(lire_ouvertures(&json!({}), &Value::Null).is_empty());
    }

    #[test]
    fn planning_de_la_famille() {
        assert!(coupe(&json!({"override":"Disable","value":"Disable"})));
        assert!(!coupe(&json!({"override":"","value":"Disable"})), "l'heure du coucher n'est pas un blocage de Sentinelle");
        assert!(!coupe(&json!({"override":"Enable","value":"Enable"})));
    }
}
