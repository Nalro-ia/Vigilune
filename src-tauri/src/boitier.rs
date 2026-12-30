//! La box de la maison, quelle que soit sa marque. Bbox, Freebox et Livebox se commandent ; les autres se lisent par UPnP.

use std::net::Ipv4Addr;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use serde_json::Value;

use crate::bbox::{verrou, Avant, Bbox, Hote, Ouverture, Vue};
use crate::debit::Mesure;
use crate::{freebox::Freebox, igd, livebox::Livebox};

/// Une box inconnue est réinterrogée de temps en temps : elle démarrait peut-être.
const REDEMANDER: Duration = Duration::from_secs(600);

#[derive(Clone, Copy, PartialEq)]
enum Genre {
    Freebox,
    Livebox,
    Autre,
}

pub struct Boitier {
    bbox: Bbox,
    freebox: Freebox,
    livebox: Livebox,
    igd: igd::Lecteur,
    /// La dernière box reconnue : à quelle adresse, quand, sa sorte, son modèle et sa version.
    reconnue: Mutex<Option<(Ipv4Addr, Instant, Genre, String, String)>>,
}

/// Avant un blocage : combien d'autres appareils la box va désinscrire, et de quoi tout remettre en place.
#[derive(Default)]
pub struct Prevision {
    pub autres: usize,
    pub avant: Option<String>,
}

impl Boitier {
    pub fn new() -> Boitier {
        // « freebox=http://127.0.0.1:5400 » : une fausse box pour les essais, jamais dans la version livrée.
        let essai = |nom: &str| {
            let v = if cfg!(debug_assertions) { std::env::var("VIGILUNE_AUTRE").ok() } else { None };
            v.and_then(|v| v.strip_prefix(&format!("{nom}=")).map(String::from))
        };
        Boitier { bbox: Bbox::new(), freebox: Freebox::new(essai("freebox")), livebox: Livebox::new(essai("livebox")), igd: igd::Lecteur::default(), reconnue: Mutex::new(None) }
    }

    pub fn vue(&self) -> Vue {
        self.bbox.vue()
    }

    pub fn montrer(&self, vue: Vue) {
        *verrou(&self.bbox.vue) = vue;
    }

    fn genre(&self) -> String {
        self.vue().genre
    }

    fn reconnaitre(&self, passerelle: Ipv4Addr) -> (Genre, String, String) {
        if let Some((ip, quand, genre, modele, version)) = verrou(&self.reconnue).clone() {
            if ip == passerelle && quand.elapsed() < REDEMANDER {
                return (genre, modele, version);
            }
        }
        let vue = self
            .freebox
            .reconnaitre(passerelle)
            .map(|(m, v)| (Genre::Freebox, m, v))
            .or_else(|| self.livebox.reconnaitre(passerelle).map(|(m, v)| (Genre::Livebox, m, v)))
            .unwrap_or((Genre::Autre, String::new(), String::new()));
        *verrou(&self.reconnue) = Some((passerelle, Instant::now(), vue.0, vue.1.clone(), vue.2.clone()));
        vue
    }

    /// Les portes ouvertes vers Internet. Sans accès à la box, seulement ce que l'UPnP en sait.
    pub fn ouvertures(&self, moi: Ipv4Addr, passerelle: Ipv4Addr) -> Option<Vec<Ouverture>> {
        let lues = self.bbox.ouvertures(passerelle);
        if lues.is_some() || self.genre() == "bbox" {
            return lues;
        }
        let (genre, modele, version) = self.reconnaitre(passerelle);
        let (nom, connue) = match genre {
            Genre::Freebox => ("freebox", self.freebox.connue()),
            Genre::Livebox => ("livebox", self.livebox.connue()),
            Genre::Autre => ("", false),
        };
        if connue {
            let r = if genre == Genre::Freebox { self.freebox.ouvertures() } else { self.livebox.ouvertures() };
            // Une panne passagère ne doit pas faire croire que des portes se sont refermées.
            self.montrer(Vue { presente: true, genre: nom.into(), pilotable: true, complete: true, lisible: r.is_ok(), modele, version, connectee: r.is_ok(), message: r.as_ref().err().cloned().unwrap_or_default() });
            return r.ok();
        }
        let (mut vue, portes) = self.igd.lire(moi, passerelle);
        if genre != Genre::Autre {
            // Le dernier refus reste affiché jusqu'à la prochaine connexion.
            let message = Some(self.vue()).filter(|v| v.genre == nom).map(|v| v.message).unwrap_or_default();
            vue = Vue { presente: true, genre: nom.into(), pilotable: true, modele, version, message, ..vue };
        }
        self.montrer(vue);
        portes
    }

    /// Le relevé complet d'une box fraîchement connectée se compare à part.
    pub fn releve(&self) -> &'static str {
        let v = self.vue();
        if v.complete && v.genre != "bbox" { "_completes" } else { "" }
    }

    pub fn hotes(&self) -> Option<Vec<Hote>> {
        let r = match self.genre().as_str() {
            "bbox" => return self.bbox.hotes(),
            "freebox" if self.freebox.connue() => self.freebox.hotes(),
            "livebox" if self.livebox.connue() => self.livebox.hotes(),
            _ => return None,
        };
        let mut v = verrou(&self.bbox.vue);
        v.connectee = r.is_ok();
        v.message = r.as_ref().err().cloned().unwrap_or_default();
        r.ok()
    }

    /// La box dit-elle le débit de la maison ? Rien tant qu'elle n'est pas reconnue.
    pub fn donne_debit(&self) -> Option<bool> {
        match self.genre().as_str() {
            "bbox" => Some(self.vue().pilotable),
            "freebox" => Some(self.freebox.connue()),
            "" => verrou(&self.reconnue).is_some().then_some(false),
            _ => Some(false),
        }
    }

    /// Ce qui passe entre la maison et Internet, sur les box qui le disent.
    pub fn debit(&self) -> Option<Mesure> {
        match self.genre().as_str() {
            "bbox" => self.bbox.debit(),
            "freebox" if self.freebox.connue() => self.freebox.debit(),
            _ => None,
        }
    }

    /// Les appareils coupés en ce moment. `a_verifier` : la Livebox répond un appareil à la fois.
    pub fn coupes(&self, a_verifier: &[String]) -> Option<Vec<String>> {
        match self.genre().as_str() {
            "bbox" => self.bbox.coupes(),
            "freebox" => self.freebox.coupes().ok(),
            "livebox" => self.livebox.coupes(a_verifier).ok(),
            _ => None,
        }
    }

    pub fn connecter(&self, secret: &str) -> Result<(), String> {
        match self.genre().as_str() {
            "bbox" => return self.bbox.connecter(secret),
            "freebox" => self.freebox.connecter()?,
            "livebox" => self.livebox.connecter(secret)?,
            _ => return Err("Vigilune ne sait pas se connecter à cette box.".into()),
        }
        let mut v = verrou(&self.bbox.vue);
        v.connectee = true;
        v.message.clear();
        Ok(())
    }

    pub fn oublier(&self) {
        match self.genre().as_str() {
            "freebox" => self.freebox.oublier(),
            "livebox" => self.livebox.oublier(),
            _ => return self.bbox.oublier(),
        }
        let mut v = verrou(&self.bbox.vue);
        (v.connectee, v.complete) = (false, false);
        v.message.clear();
    }

    /// Où ranger l'état d'avant : la Bbox a un seul réglage pour toute la maison, les autres un par appareil.
    pub fn memoire(&self, reseau: &str, mac: &str) -> String {
        if self.genre() == "bbox" { format!("box_avant|{reseau}") } else { format!("box_avant|{reseau}|{mac}") }
    }

    pub fn prevoir(&self, mac: &str) -> Result<Prevision, String> {
        let ecrire = |r: serde_json::Result<String>| r.map_err(|e| e.to_string());
        match self.genre().as_str() {
            "bbox" => match self.bbox.prevoir()? {
                Some(a) => Ok(Prevision { autres: a.inscrits.iter().filter(|m| *m != mac).count(), avant: Some(ecrire(serde_json::to_string(&a))?) }),
                None => Ok(Prevision::default()),
            },
            "freebox" => self.freebox.prevoir(mac).map(|_| Prevision::default()),
            "livebox" => Ok(Prevision { autres: 0, avant: self.livebox.prevoir(mac)?.map(|a| a.to_string()) }),
            _ => Err("Vigilune ne sait pas bloquer un appareil avec cette box.".into()),
        }
    }

    /// Avant d'activer le blocage d'office : combien d'appareils la Bbox désinscrira de ses pauses au premier blocage.
    pub fn prevoir_barrage(&self) -> Result<usize, String> {
        if self.genre() == "bbox" { Ok(self.prevoir("")?.autres) } else { Ok(0) }
    }

    pub fn bloquer(&self, mac: &str, avant: Option<&str>) -> Result<(), String> {
        match self.genre().as_str() {
            "bbox" => self.bbox.bloquer(mac, avant.and_then(|a| serde_json::from_str::<Avant>(a).ok()).as_ref()),
            "freebox" => self.freebox.bloquer(mac),
            "livebox" => self.livebox.bloquer(mac, &lire_avant(avant)),
            _ => Err("Vigilune ne sait pas bloquer un appareil avec cette box.".into()),
        }
    }

    /// `dernier` : plus aucun autre appareil n'est bloqué, la Bbox retrouve ses réglages d'origine.
    pub fn debloquer(&self, mac: &str, avant: Option<&str>, dernier: bool) -> Result<(), String> {
        match self.genre().as_str() {
            "bbox" => self.bbox.debloquer(mac, dernier.then(|| avant.and_then(|a| serde_json::from_str::<Avant>(a).ok()).unwrap_or_default()).as_ref()),
            "freebox" => self.freebox.debloquer(mac),
            "livebox" => self.livebox.debloquer(mac, &lire_avant(avant)),
            _ => Err("Vigilune ne sait pas commander cette box.".into()),
        }
    }
}

fn lire_avant(avant: Option<&str>) -> Value {
    avant.and_then(|a| serde_json::from_str(a).ok()).unwrap_or_default()
}
