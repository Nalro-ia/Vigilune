//! « Nouvel appareil = bloqué » : au choix de l'utilisateur, réseau par réseau. Ici, on décide seulement qui couper ; la box s'en charge ailleurs.

use rusqlite::{Connection, Result};

use crate::appareils::Reseau;
use crate::base::{self, Appareil, Evenement};

/// Au-delà, ce n'est plus un intrus : une panne, une box changée, ou quelqu'un qui change sans cesse d'identité.
pub const MAXIMUM: usize = 5;
const JOUR: i64 = 86_400;
/// On ne coupe que ceux qui sont là : la box ne connaît pas toujours les autres.
const PRESENT: i64 = 180;

fn cle(reseau: &str) -> String {
    format!("barrage|{reseau}")
}

/// Depuis quand le mode est en service sur ce réseau.
pub fn depuis(c: &Connection, reseau: &str) -> Result<Option<i64>> {
    Ok(base::reglage(c, &cle(reseau))?.and_then(|v| v.parse().ok()).filter(|d| *d > 0))
}

pub fn regler(c: &Connection, reseau: &str, oui: bool) -> Result<()> {
    if oui == depuis(c, reseau)?.is_some() {
        return Ok(());
    }
    base::regler(c, &cle(reseau), &if oui { base::maintenant() } else { 0 }.to_string())?;
    let (titre, detail) = if oui {
        ("Nouveaux appareils : bloqués d'office", "La box coupera Internet à chaque nouvel arrivant, jusqu'à votre accord. Les appareils déjà vus ne changent pas.")
    } else {
        ("Nouveaux appareils : simple alerte", "Vigilune prévient sans rien couper. Les appareils déjà bloqués le restent.")
    };
    base::noter(c, "info", "appareil", titre, detail)?;
    Ok(())
}

/// Ceux à couper maintenant. `locales` : toutes les cartes réseau de ce PC, qui ne doit jamais se couper lui-même.
/// `nouveau` n'est posé qu'après la première journée, et retiré par la moindre décision : ce qui a été débloqué ne l'est plus jamais d'office.
pub fn a_couper(c: &Connection, r: &Reseau, locales: &[String], quand: i64) -> Result<Vec<Appareil>> {
    let Some(debut) = depuis(c, &r.cle)? else { return Ok(Vec::new()) };
    let mut tous = base::appareils(c, &r.cle)?;
    tous.retain(|a| {
        a.nouveau && !a.auto && a.bloque == 0 && a.statut == "a_identifier" && a.premiere_vue >= debut && a.derniere_vue > quand - PRESENT
            && a.ip != r.passerelle.to_string() && a.ip != r.ip.to_string() && a.mac != r.mac_locale && !locales.contains(&a.mac)
    });
    tous.sort_by_key(|a| a.premiere_vue);
    Ok(tous)
}

/// Combien d'appareils ont encore le droit d'être coupés d'office aujourd'hui.
pub fn reste(c: &Connection, reseau: &str, quand: i64) -> Result<usize> {
    let coupes: usize = c.query_row("SELECT COUNT(*) FROM appareils WHERE reseau = ?1 AND auto = 1 AND premiere_vue > ?2", rusqlite::params![reseau, quand - JOUR], |l| l.get(0))?;
    Ok(MAXIMUM.saturating_sub(coupes))
}

/// Trop d'arrivées : on prévient une fois par jour, sans plus rien couper.
pub fn debordement(c: &Connection, reseau: &str, quand: i64) -> Result<Option<Evenement>> {
    let cle = format!("barrage_plein|{reseau}");
    if base::reglage(c, &cle)?.and_then(|v| v.parse::<i64>().ok()).is_some_and(|q| q > quand - JOUR) {
        return Ok(None);
    }
    base::regler(c, &cle, &quand.to_string())?;
    let detail = format!("{MAXIMUM} appareils ont déjà été bloqués d'office en 24 h. Par prudence, les suivants ne sont pas coupés : regardez-les un par un, et changez le mot de passe du Wi-Fi si vous ne les connaissez pas.");
    base::noter(c, "attention", "appareil", "Beaucoup de nouveaux appareils", &detail).map(Some)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::appareils::Trouve;
    use crate::veille::{enregistrer_appareils, verifier_blocages};
    use std::collections::HashMap;
    use std::net::Ipv4Addr;

    fn maison() -> (Connection, Reseau) {
        let c = base::preparer(Connection::open_in_memory().unwrap()).unwrap();
        let ip = |n| Ipv4Addr::new(192, 168, 1, n);
        let r = Reseau { cle: "test".into(), ip: ip(10), masque: 24, passerelle: ip(254), mac_locale: "02:00:00:00:00:10".into(), identite: String::new(), nom: String::new() };
        base::regler(&c, "debut|test", "1000").unwrap(); // première journée passée
        (c, r)
    }
    fn arrive(c: &Connection, r: &Reseau, n: u8) -> String {
        let mac = format!("AA:00:00:00:00:{n:02X}");
        enregistrer_appareils(c, r, &[Trouve { ip: Ipv4Addr::new(192, 168, 1, n), mac: mac.clone(), nom: String::new() }], &HashMap::new()).unwrap();
        mac
    }
    fn qui(c: &Connection, r: &Reseau) -> Vec<String> {
        a_couper(c, r, &["AA:00:00:00:00:11".into()], base::maintenant()).unwrap().into_iter().map(|a| a.mac).collect()
    }

    #[test]
    fn seulement_les_nouveaux_et_seulement_si_demande() {
        let (c, r) = maison();
        let avant = arrive(&c, &r, 20);
        assert!(qui(&c, &r).is_empty(), "éteint par défaut");
        c.execute("UPDATE appareils SET premiere_vue = premiere_vue - 60", []).unwrap();
        regler(&c, "test", true).unwrap();
        assert!(qui(&c, &r).is_empty(), "déjà là avant : on n'y touche pas");
        for n in [254, 10, 17] {
            arrive(&c, &r, n); // la box, ce PC, et sa seconde carte réseau
        }
        assert!(qui(&c, &r).is_empty());
        let mac = arrive(&c, &r, 66);
        assert_eq!(qui(&c, &r), [mac.clone()]);
        c.execute("UPDATE appareils SET derniere_vue = derniere_vue - 600 WHERE mac = ?1", [&mac]).unwrap();
        assert!(qui(&c, &r).is_empty(), "reparti avant d'être coupé");
        arrive(&c, &r, 66);
        base::nommer(&c, "test", &mac, "Téléphone", "telephone", "connu").unwrap();
        assert!(qui(&c, &r).is_empty(), "reconnu entre-temps");
        let autre = arrive(&c, &r, 67);
        regler(&c, "test", false).unwrap();
        assert!(qui(&c, &r).is_empty(), "éteint : {autre} et {avant} ne risquent rien");
    }

    #[test]
    fn premiere_journee_sans_coupure() {
        let (c, r) = maison();
        base::regler(&c, "debut|test", &base::maintenant().to_string()).unwrap();
        regler(&c, "test", true).unwrap();
        arrive(&c, &r, 66);
        assert!(qui(&c, &r).is_empty());
    }

    #[test]
    fn une_decision_est_definitive() {
        let (c, r) = maison();
        regler(&c, "test", true).unwrap();
        let mac = arrive(&c, &r, 66);
        c.execute("UPDATE appareils SET bloque = 1000, auto = 1", []).unwrap();
        assert!(qui(&c, &r).is_empty());
        // Débloqué depuis la page de la box : Vigilune ne le recoupe pas.
        assert_eq!(verifier_blocages(&c, "test", &[]).unwrap().len(), 1);
        arrive(&c, &r, 66);
        assert!(qui(&c, &r).is_empty(), "{mac}");
    }

    #[test]
    fn pas_plus_de_cinq_par_jour() {
        let (c, r) = maison();
        regler(&c, "test", true).unwrap();
        let quand = base::maintenant();
        for n in 60..64 {
            arrive(&c, &r, n);
        }
        c.execute("UPDATE appareils SET auto = 1, bloque = 1", []).unwrap();
        assert_eq!(reste(&c, "test", quand).unwrap(), 1);
        arrive(&c, &r, 64);
        c.execute("UPDATE appareils SET auto = 1, bloque = 1", []).unwrap();
        assert_eq!((reste(&c, "test", quand).unwrap(), reste(&c, "test", quand + JOUR + 60).unwrap()), (0, MAXIMUM));
        assert!(debordement(&c, "test", quand).unwrap().is_some());
        assert!(debordement(&c, "test", quand + 60).unwrap().is_none(), "une seule alerte par jour");
    }
}
