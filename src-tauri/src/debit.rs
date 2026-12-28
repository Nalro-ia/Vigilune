//! Le débit : ce qui passe par ce PC, chaque seconde, et par toute la maison quand la box le dit.
//! Ce sont des lectures de compteurs : aucun test de vitesse, rien n'est téléchargé pour mesurer.

use std::collections::VecDeque;
use std::net::Ipv4Addr;
use std::time::{Duration, Instant};

use serde::Serialize;
use windows::Win32::NetworkManagement::IpHelper::{GetBestInterface, GetIfEntry2, MIB_IF_ROW2};

/// Deux minutes pour ce PC, une heure de minutes pour la box.
const POINTS_PC: usize = 120;
const POINTS_MAISON: usize = 60;
/// Au-delà, le PC a dormi : la moyenne sur ce trou ne voudrait rien dire.
const TROU: Duration = Duration::from_secs(5);
/// Une box qui ne donne plus rien ne doit pas laisser un vieux chiffre à l'écran.
const PERIME: i64 = 200;

/// En bits par seconde, comme les offres des opérateurs.
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct Point {
    pub quand: i64,
    pub recu: u64,
    pub envoye: u64,
}

/// Ce que dit la box.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Mesure {
    pub recu: u64,
    pub envoye: u64,
    /// Le maximum de la ligne, 0 si la box ne le donne pas.
    pub ligne: u64,
    /// Le total d'octets, quand la box ne refait son calcul qu'une fois par minute : le même total, c'est la même mesure.
    pub total: Option<(u64, u64)>,
}

#[derive(Default)]
pub struct Releve {
    pc: VecDeque<(u64, u64)>,
    avant: Option<(u32, Instant, u64, u64)>,
    reseau: String,
    maison: VecDeque<Point>,
    derniere: Mesure,
}

#[derive(Serialize)]
pub struct Vue {
    pub maintenant: i64,
    pub pc: Vec<(u64, u64)>,
    pub maison: Vec<Point>,
    pub ligne: u64,
    /// La box dit-elle ce débit ? Rien tant qu'elle n'est pas reconnue.
    pub suivie: Option<bool>,
    /// La box donne une moyenne par minute, pas l'instant présent.
    pub par_minute: bool,
}

/// La carte réseau qui mène à Internet, et ses deux compteurs d'octets. Simple lecture dans Windows : rien n'est envoyé.
pub fn compteurs() -> Option<(u32, u64, u64)> {
    let mut ligne = MIB_IF_ROW2::default();
    let ailleurs = u32::from_ne_bytes(Ipv4Addr::new(1, 1, 1, 1).octets());
    unsafe {
        if GetBestInterface(ailleurs, &mut ligne.InterfaceIndex) != 0 || GetIfEntry2(&mut ligne).is_err() {
            return None;
        }
    }
    Some((ligne.InterfaceIndex, ligne.InOctets, ligne.OutOctets))
}

impl Releve {
    pub fn noter_pc(&mut self, lu: Option<(u32, u64, u64)>, quand: Instant) {
        let Some((carte, recu, envoye)) = lu else {
            (self.avant, self.pc) = (None, VecDeque::new());
            return;
        };
        if let Some((c, t, r, e)) = self.avant.replace((carte, quand, recu, envoye)) {
            let duree = quand.duration_since(t);
            if c != carte || duree > TROU || recu < r || envoye < e {
                self.pc.clear();
            } else if !duree.is_zero() {
                let debit = |octets: u64| (octets as f64 * 8.0 / duree.as_secs_f64()) as u64;
                self.pc.push_back((debit(recu - r), debit(envoye - e)));
                if self.pc.len() > POINTS_PC {
                    self.pc.pop_front();
                }
            }
        }
    }

    pub fn noter_maison(&mut self, reseau: &str, m: Option<Mesure>, quand: i64) {
        if self.reseau != reseau {
            (self.reseau, self.derniere) = (reseau.into(), Mesure::default());
            self.maison.clear();
        }
        let Some(m) = m else { return };
        if m.total.is_some() && m.total == self.derniere.total {
            return;
        }
        self.derniere = m;
        self.maison.push_back(Point { quand, recu: m.recu, envoye: m.envoye });
        if self.maison.len() > POINTS_MAISON {
            self.maison.pop_front();
        }
    }

    pub fn vue(&self, maintenant: i64) -> Vue {
        let frais = self.maison.back().is_some_and(|p| maintenant - p.quand < PERIME);
        Vue {
            maintenant,
            pc: self.pc.iter().copied().collect(),
            maison: if frais { self.maison.iter().copied().collect() } else { Vec::new() },
            ligne: self.derniere.ligne,
            suivie: None,
            par_minute: self.derniere.total.is_some(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn debit_du_pc() {
        let (mut r, t) = (Releve::default(), Instant::now());
        let a = |s: f32| t + Duration::from_secs_f32(s);
        r.noter_pc(Some((7, 1_000_000, 500)), a(0.0));
        assert!(r.vue(0).pc.is_empty(), "un seul relevé ne donne pas de débit");
        r.noter_pc(Some((7, 2_250_000, 1500)), a(1.0));
        r.noter_pc(Some((7, 4_750_000, 1500)), a(3.0));
        assert_eq!(r.vue(0).pc, [(10_000_000, 8000), (10_000_000, 0)]);
        r.noter_pc(Some((7, 9_000_000_000, 1500)), a(3600.0));
        assert!(r.vue(0).pc.is_empty(), "le PC a dormi : pas de pic inventé");
        r.noter_pc(Some((7, 9_000_000_100, 1500)), a(3601.0));
        r.noter_pc(Some((9, 50, 50)), a(3602.0));
        assert!(r.vue(0).pc.is_empty(), "autre carte réseau : autre compteur");
        for i in 1..200 {
            r.noter_pc(Some((9, 50 + i, 50)), a(3602.0 + i as f32));
        }
        assert_eq!(r.vue(0).pc.len(), POINTS_PC);
    }

    #[test]
    fn debit_de_la_maison() {
        let mut r = Releve::default();
        let m = |recu, total| Some(Mesure { recu, envoye: 1, ligne: 1_000_000_000, total });
        for (i, total) in [(0, 10), (10, 10), (20, 10), (60, 30)] {
            r.noter_maison("maison", m(5, Some((total, 0))), i);
        }
        let v = r.vue(70);
        assert_eq!((v.maison.iter().map(|p| p.quand).collect::<Vec<_>>(), v.par_minute), (vec![0, 60], true), "une mesure répétée ne compte qu'une fois");
        r.noter_maison("maison", None, 80);
        assert_eq!(r.vue(80).maison.len(), 2, "une réponse manquée n'efface rien");
        assert!(r.vue(400).maison.is_empty(), "trop vieux pour être montré");
        r.noter_maison("bureau", m(5, None), 401);
        assert_eq!((r.vue(401).maison.len(), r.vue(401).par_minute), (1, false));
    }

    #[test]
    #[ignore = "lit la vraie carte réseau"]
    fn vraie_carte() {
        println!("{:?}", compteurs().expect("carte réseau"));
    }
}
