//! Quand chaque appareil était là, sur sept jours. Des périodes plutôt que des relevés : « de 8 h à 12 h ».
//! Vigilune note aussi quand elle regardait : un PC éteint n'est pas une absence.

use rusqlite::{params, Connection, Result};
use serde::Serialize;

use crate::base::maintenant;

/// Un téléphone qui s'endort quelques minutes n'est pas parti. Au-delà, pour Vigilune, le PC dormait.
const TROU: i64 = 300;
/// Sept jours, plus de quoi remplir le premier depuis minuit.
const HISTOIRE: i64 = 8 * 86_400;
/// La ligne de Vigilune elle-même, à côté de celles des appareils.
const VEILLE: &str = "";

#[derive(Debug, Default, PartialEq, Serialize)]
pub struct Vue {
    pub veille: Vec<(i64, i64)>,
    pub present: Vec<(i64, i64)>,
}

/// À chaque recherche : ceux qui sont là prolongent leur période, ou en commencent une.
pub fn noter<'a>(c: &Connection, reseau: &str, macs: impl Iterator<Item = &'a str>, quand: i64) -> Result<()> {
    // Les vieilles périodes, et celles d'une horloge qui avançait.
    c.execute("DELETE FROM presences WHERE fin < ?1 OR debut > ?2", [quand - HISTOIRE, quand])?;
    let mut prolonger = c.prepare_cached("UPDATE presences SET fin = ?3 WHERE reseau = ?1 AND mac = ?2 AND fin >= ?4")?;
    let mut commencer = c.prepare_cached("INSERT OR REPLACE INTO presences (reseau, mac, debut, fin) VALUES (?1, ?2, ?3, ?3)")?;
    for mac in std::iter::once(VEILLE).chain(macs) {
        if prolonger.execute(params![reseau, mac, quand, quand - TROU])? == 0 {
            commencer.execute(params![reseau, mac, quand])?;
        }
    }
    Ok(())
}

pub fn lire(c: &Connection, reseau: &str, mac: &str) -> Result<Vue> {
    let periodes = |mac: &str| -> Result<Vec<(i64, i64)>> {
        c.prepare_cached("SELECT debut, fin FROM presences WHERE reseau = ?1 AND mac = ?2 AND fin >= ?3 ORDER BY debut")?
            .query_map(params![reseau, mac, maintenant() - HISTOIRE], |l| Ok((l.get(0)?, l.get(1)?)))?
            .collect()
    };
    Ok(Vue { veille: periodes(VEILLE)?, present: if mac.is_empty() { Vec::new() } else { periodes(mac)? } })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn base() -> Connection {
        crate::base::preparer(Connection::open_in_memory().unwrap()).unwrap()
    }

    #[test]
    fn periodes_et_pc_eteint() {
        let (c, t) = (base(), maintenant() - 50_000);
        let voir = |quand: i64, macs: &[&str]| noter(&c, "r", macs.iter().copied(), quand).unwrap();
        voir(t, &["A", "B"]);
        voir(t + 60, &["A"]);
        voir(t + 120, &["A", "B"]); // B dormait une minute : toujours là
        for m in 3..=10 {
            voir(t + 60 * m, &["A"]); // B est parti
        }
        voir(t + 660, &["A", "B"]);
        voir(t + 20_000, &["A"]); // le PC a dormi entre les deux
        assert_eq!(lire(&c, "r", "A").unwrap(), Vue { veille: vec![(t, t + 660), (t + 20_000, t + 20_000)], present: vec![(t, t + 660), (t + 20_000, t + 20_000)] });
        assert_eq!(lire(&c, "r", "B").unwrap().present, [(t, t + 120), (t + 660, t + 660)]);
        assert!(lire(&c, "r", "").unwrap().present.is_empty(), "la veille n'est pas un appareil");
        assert_eq!(lire(&c, "autre", "A").unwrap(), Vue::default(), "chaque réseau a son histoire");
    }

    #[test]
    fn oubli_et_horloge() {
        let (c, t) = (base(), maintenant());
        noter(&c, "r", ["A"].into_iter(), t - HISTOIRE - 10).unwrap();
        noter(&c, "r", ["A"].into_iter(), t + 90_000).unwrap(); // l'horloge avançait d'un jour
        noter(&c, "r", ["A"].into_iter(), t).unwrap();
        noter(&c, "r", ["A"].into_iter(), t).unwrap();
        assert_eq!(c.query_row("SELECT COUNT(*) FROM presences", [], |l| l.get::<_, i64>(0)).unwrap(), 2);
        assert_eq!(lire(&c, "r", "A").unwrap().present, [(t, t)]);
    }
}
