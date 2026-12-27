//! Les adresses dangereuses connues. Les listes viennent à nous une fois par jour ; la comparaison se fait ici, aucune connexion de ce PC n'est envoyée.

use std::net::IpAddr;
use std::path::Path;
use std::time::Duration;

use rusqlite::{Connection, Result};
use serde_json::Value;
use ureq::tls::{RootCerts, TlsConfig, TlsProvider};

use crate::base::{self, maintenant, Evenement};
use crate::systeme::{self, Connexion, Etat};

const JOUR: i64 = 86_400;

struct Source {
    fichier: &'static str,
    adresse: &'static str,
    /// En dessous, le téléchargement est sans doute abîmé : on garde l'ancienne liste.
    minimum: usize,
    qui: &'static str,
}

const SOURCES: [Source; 3] = [
    Source { fichier: "spamhaus-v4.txt", adresse: "https://www.spamhaus.org/drop/drop_v4.json", minimum: 300, qui: "réseau tenu par des criminels, selon Spamhaus" },
    Source { fichier: "spamhaus-v6.txt", adresse: "https://www.spamhaus.org/drop/drop_v6.json", minimum: 10, qui: "réseau tenu par des criminels, selon Spamhaus" },
    // Cette liste est parfois vide, quand la police a fait le ménage.
    Source { fichier: "feodo.txt", adresse: "https://feodotracker.abuse.ch/downloads/ipblocklist.txt", minimum: 0, qui: "serveur qui commande des PC infectés, selon abuse.ch" },
];

/// Toutes les adresses au même format, pour les comparer d'un seul coup.
fn nombre(ip: IpAddr) -> u128 {
    match ip {
        IpAddr::V4(a) => a.to_ipv6_mapped().into(),
        IpAddr::V6(a) => a.into(),
    }
}

fn plage(texte: &str) -> Option<(u128, u128)> {
    let (ip, masque) = texte.split_once('/').map_or((texte, None), |(i, m)| (i, Some(m)));
    let ip: IpAddr = ip.parse().ok()?;
    let taille = if ip.is_ipv4() { 32 } else { 128 };
    let masque: u32 = masque.map_or(Some(taille), |m| m.parse().ok()).filter(|m| (1..=taille).contains(m))?;
    let reste = (1u128 << (taille - masque)) - 1;
    let debut = nombre(ip) & !reste;
    Some((debut, debut | reste))
}

fn lire(texte: &str) -> Vec<(u128, u128)> {
    let mut v: Vec<_> = texte
        .lines()
        .map(str::trim)
        .filter_map(|l| {
            if l.starts_with('{') {
                plage(serde_json::from_str::<Value>(l).ok()?.get("cidr")?.as_str()?)
            } else {
                plage(l)
            }
        })
        .collect();
    v.sort_unstable();
    v
}

#[derive(Default)]
pub struct Listes {
    plages: Vec<Vec<(u128, u128)>>,
    /// Heure de la liste la plus ancienne (0 : il en manque une).
    pub quand: i64,
    pub nombre: usize,
}

impl Listes {
    pub fn charger(dossier: &Path) -> Listes {
        let plages: Vec<_> = SOURCES.iter().map(|s| lire(&std::fs::read_to_string(dossier.join(s.fichier)).unwrap_or_default())).collect();
        Listes { quand: SOURCES.iter().map(|s| age(&dossier.join(s.fichier))).min().unwrap_or(0), nombre: plages.iter().map(Vec::len).sum(), plages }
    }

    pub fn chercher(&self, ip: IpAddr) -> Option<&'static str> {
        let n = nombre(ip);
        self.plages.iter().zip(&SOURCES).find_map(|(p, s)| {
            let i = p.partition_point(|(debut, _)| *debut <= n);
            (i > 0 && n <= p[i - 1].1).then_some(s.qui)
        })
    }
}

/// Heure du dernier téléchargement, 0 si le fichier manque.
fn age(fichier: &Path) -> i64 {
    std::fs::metadata(fichier).and_then(|m| m.modified()).ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map_or(0, |d| d.as_secs() as i64)
}

/// Télécharge ce qui a plus d'un jour. En cas de panne, l'ancienne liste continue de servir.
pub fn actualiser(dossier: &Path) -> bool {
    let perimees: Vec<&Source> = SOURCES.iter().filter(|s| maintenant() - age(&dossier.join(s.fichier)) > JOUR).collect();
    if perimees.is_empty() || std::fs::create_dir_all(dossier).is_err() {
        return false;
    }
    let tls = TlsConfig::builder().provider(TlsProvider::NativeTls).root_certs(RootCerts::PlatformVerifier).build();
    let agent: ureq::Agent = ureq::Agent::config_builder().timeout_global(Some(Duration::from_secs(30))).tls_config(tls).build().into();
    let mut change = false;
    for s in perimees {
        let Some(texte) = agent.get(s.adresse).call().ok().and_then(|mut r| r.body_mut().read_to_string().ok()) else { continue };
        // Une page d'erreur n'est pas une liste.
        if lire(&texte).len() < s.minimum || texte.trim_start().starts_with('<') {
            continue;
        }
        let brouillon = dossier.join(format!("{}.tmp", s.fichier));
        change |= std::fs::write(&brouillon, texte).and_then(|_| std::fs::rename(&brouillon, dossier.join(s.fichier))).is_ok();
    }
    change
}

pub struct Contact {
    pub pid: u32,
    pub chemin: String,
    pub ip: IpAddr,
    pub port: u16,
    pub qui: &'static str,
    pub lanceur: String,
    pub site: String,
}

/// Les programmes en liaison avec une adresse dangereuse, même si la liaison n'a pas abouti.
pub fn reperer(connexions: &[Connexion], listes: &Listes, lecteurs: &[(String, String)]) -> Vec<Contact> {
    connexions
        .iter()
        .filter(|c| !c.udp && c.pid != 0 && c.etat != Etat::Ecoute && systeme::est_publique(c.distant))
        .filter_map(|c| Some(Contact { qui: listes.chercher(c.distant)?, chemin: systeme::chemin_programme(c.pid, lecteurs), ip: c.distant, port: c.port_distant, pid: c.pid, lanceur: String::new(), site: String::new() }))
        .collect()
}

/// Une alerte par jour au plus pour un même programme et une même adresse.
pub fn enregistrer(c: &Connection, contacts: &[Contact]) -> Result<Vec<Evenement>> {
    let mut alertes = Vec::new();
    for d in contacts {
        let cle = format!("contact|{}|{}", d.chemin.to_lowercase(), d.ip);
        if base::reglage(c, &cle)?.and_then(|v| v.parse::<i64>().ok()).is_some_and(|v| maintenant() - v < JOUR) {
            continue;
        }
        c.execute("DELETE FROM reglages WHERE cle LIKE 'contact|%' AND CAST(valeur AS INTEGER) < ?1", [maintenant() - JOUR])?;
        base::regler(c, &cle, &maintenant().to_string())?;
        let programme = d.chemin.rsplit('\\').next().filter(|n| !n.is_empty()).unwrap_or("Un programme inconnu");
        let detail = format!(
            "Adresse {}, porte {} : {}. {}{}Si vous ne connaissez pas ce programme, fermez-le et lancez une analyse antivirus. Un navigateur ou un logiciel de partage peut aussi y passer par hasard. Fichier : {}",
            d.ip, d.port, d.qui,
            if d.site.is_empty() { String::new() } else { format!("Site probable : {}. ", d.site) },
            if d.lanceur.is_empty() { String::new() } else { format!("{} ", d.lanceur) },
            if d.chemin.is_empty() { "inconnu" } else { &d.chemin }
        );
        alertes.push(base::noter(c, "critique", "intrusion", &format!("{programme} a contacté une adresse dangereuse"), &detail)?);
    }
    Ok(alertes)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn listes() -> Listes {
        let plages = vec![
            lire("{\"cidr\":\"1.19.0.0/16\"}\n{\"cidr\":\"1.10.16.0/20\"}\n{\"type\":\"metadata\"}\nabîmé"),
            lire("{\"cidr\":\"2a06:e480::/29\"}"),
            lire("# commentaire\r\n162.243.103.246\r\n"),
        ];
        Listes { nombre: plages.iter().map(Vec::len).sum(), quand: 1, plages }
    }

    #[test]
    fn recherche() {
        let l = listes();
        let vu = |ip: &str| l.chercher(ip.parse().unwrap()).is_some();
        assert_eq!(l.nombre, 4);
        assert!(vu("1.10.16.0") && vu("1.10.31.255") && vu("1.19.200.3") && vu("162.243.103.246") && vu("2a06:e487::1") && vu("::ffff:1.19.0.1"));
        assert!(!vu("1.10.15.255") && !vu("1.10.32.0") && !vu("8.8.8.8") && !vu("162.243.103.247") && !vu("2a06:e488::1"));
        assert!(plage("0.0.0.0/0").is_none(), "une plage qui couvre tout serait une erreur");
        assert!(Listes::default().chercher("1.1.1.1".parse().unwrap()).is_none());
    }

    #[test]
    fn une_alerte_par_jour() {
        let c = base::preparer(Connection::open_in_memory().unwrap()).unwrap();
        let contact = |ip: &str| Contact { chemin: "C:\\a\\Faux.exe".into(), ip: ip.parse().unwrap(), port: 443, qui: "essai", pid: 9, lanceur: String::new(), site: String::new() };
        let a = enregistrer(&c, &[contact("1.19.0.1"), contact("1.19.0.1")]).unwrap();
        assert_eq!((a.len(), a[0].titre.as_str()), (1, "Faux.exe a contacté une adresse dangereuse"));
        assert!(enregistrer(&c, &[contact("1.19.0.1")]).unwrap().is_empty());
        assert_eq!(enregistrer(&c, &[contact("1.19.0.2")]).unwrap().len(), 1);
    }

    #[test]
    #[ignore = "télécharge les vraies listes"]
    fn vraies_listes() {
        let d = std::env::temp_dir().join(format!("vigilune-listes-{}", std::process::id()));
        assert!(actualiser(&d));
        let l = Listes::charger(&d);
        println!("{} adresses ou réseaux", l.nombre);
        assert!(l.quand > 0 && l.nombre > 500);
        assert!(!actualiser(&d), "pas deux fois le même jour");
        for ip in ["8.8.8.8", "1.1.1.1", "192.168.1.254", "140.82.121.4"] {
            assert!(l.chercher(ip.parse().unwrap()).is_none(), "{ip}");
        }
        std::fs::remove_dir_all(d).unwrap();
    }
}
