//! Qui distribue les adresses de la maison ? Normalement la box seule. Un pirate qui prend sa place détourne toutes les connexions.

use std::net::{Ipv4Addr, SocketAddr, UdpSocket};
use std::time::{Duration, Instant};

use rusqlite::{Connection, Result};

use crate::appareils::Reseau;
use crate::base::{self, maintenant, Evenement};

const ECOUTE: Duration = Duration::from_secs(3);
const JOUR: i64 = 86_400;

#[derive(Clone, Debug, PartialEq)]
pub struct Offre {
    pub de: Ipv4Addr,
    /// Par où l'appareil doit passer pour aller sur Internet, et qui traduit les noms de sites.
    pub sortie: Vec<Ipv4Addr>,
    pub dns: Vec<Ipv4Addr>,
}

/// « Qui peut me donner une adresse ? », avec l'identité de ce PC. L'offre n'est jamais acceptée : rien ne change nulle part.
fn question(mac: &[u8], numero: [u8; 4]) -> Vec<u8> {
    let mut q = vec![0u8; 236];
    q[..4].copy_from_slice(&[1, 1, 6, 0]);
    q[4..8].copy_from_slice(&numero);
    q[10] = 0x80; // réponse à tous : c'est la seule que Windows laisse passer
    q[28..28 + mac.len().min(16)].copy_from_slice(&mac[..mac.len().min(16)]);
    q.extend_from_slice(&[0x63, 0x82, 0x53, 0x63, 53, 1, 1, 55, 3, 1, 3, 6, 255]);
    q
}

fn lire(d: &[u8], numero: [u8; 4], source: Ipv4Addr) -> Option<Offre> {
    if d.len() < 241 || d[0] != 2 || d[4..8] != numero || d[236..240] != [0x63, 0x82, 0x53, 0x63] {
        return None;
    }
    let mut o = Offre { de: source, sortie: Vec::new(), dns: Vec::new() };
    let (mut i, mut offre) = (240, false);
    while i < d.len() && d[i] != 255 {
        if d[i] == 0 {
            i += 1;
            continue;
        }
        let n = *d.get(i + 1)? as usize;
        let v = d.get(i + 2..i + 2 + n)?;
        let mut ips: Vec<Ipv4Addr> = v.chunks_exact(4).map(|a| Ipv4Addr::new(a[0], a[1], a[2], a[3])).collect();
        ips.sort();
        match d[i] {
            53 => offre = v == [2],
            3 => o.sortie = ips,
            6 => o.dns = ips,
            _ => {}
        }
        i += 2 + n;
    }
    offre.then_some(o)
}

pub fn demander(r: &Reseau) -> std::io::Result<Vec<Offre>> {
    let mac: Vec<u8> = r.mac_locale.split(':').filter_map(|o| u8::from_str_radix(o, 16).ok()).collect();
    let mut numero = [0u8; 4];
    getrandom::getrandom(&mut numero).map_err(|e| std::io::Error::other(e.to_string()))?;
    let s = UdpSocket::bind((r.ip, 68))?;
    s.set_broadcast(true)?;
    s.send_to(&question(&mac, numero), (Ipv4Addr::BROADCAST, 67))?;
    let fin = Instant::now() + ECOUTE;
    let (mut offres, mut tampon) = (Vec::new(), [0u8; 2000]);
    while let Some(reste) = fin.checked_duration_since(Instant::now()).filter(|t| !t.is_zero()) {
        s.set_read_timeout(Some(reste))?;
        if let Ok((n, SocketAddr::V4(de))) = s.recv_from(&mut tampon) {
            if let Some(o) = lire(&tampon[..n], numero, *de.ip()).filter(|o| !offres.contains(o)) {
                offres.push(o);
            }
        }
    }
    Ok(offres)
}

fn texte(ips: &[Ipv4Addr]) -> String {
    ips.iter().map(|i| i.to_string()).collect::<Vec<_>>().join(", ")
}

/// Compare avec l'habitude de la maison.
pub fn enregistrer(c: &Connection, r: &Reseau, offres: &[Offre]) -> Result<Vec<Evenement>> {
    let mut alertes = Vec::new();
    // Dans certaines maisons, ce n'est pas la box qui distribue (Pi-hole, routeur à part) : on l'apprend le premier jour.
    let cle = format!("distributeur_habituel|{}", r.cle);
    let mut habituel = base::reglage(c, &cle)?;
    if let ([seul], None) = (offres, &habituel) {
        if seul.de != r.passerelle && seul.de != r.ip && maintenant() < crate::veille::fin_apprentissage(c, &r.cle)? {
            base::regler(c, &cle, &seul.de.to_string())?;
            habituel = Some(seul.de.to_string());
            alertes.push(base::noter(c, "attention", "appareil", "Les adresses ne viennent pas de la box", &format!("C'est l'appareil {} qui les distribue. Normal avec un routeur à part ou un filtre comme Pi-hole ; sinon, cherchez cet appareil.", seul.de))?);
        }
    }
    for o in offres {
        if o.de != r.passerelle && habituel != Some(o.de.to_string()) {
            let cle = format!("distributeur|{}|{}", r.cle, o.de);
            let vu = base::reglage(c, &cle)?.and_then(|v| v.parse::<i64>().ok()).unwrap_or(0);
            if maintenant() - vu > JOUR {
                let detail = if o.de == r.ip {
                    format!("C'est ce PC lui-même ({}) qui propose des adresses à la maison. Un programme le fait : partage de connexion, machine virtuelle ou logiciel malveillant. Si vous n'avez rien activé de tel, lancez une analyse antivirus.", o.de)
                } else { format!(
                    "Un autre appareil que la box, {}, propose des adresses à la maison{}. Un pirate fait cela pour détourner les connexions, mais un répéteur ou un routeur mal réglé aussi : cherchez cet appareil, et débranchez-le s'il n'est pas à vous.",
                    o.de,
                    if o.sortie.is_empty() || o.sortie == [r.passerelle] { String::new() } else { format!(" et veut les faire passer par {}", texte(&o.sortie)) },
                ) };
                alertes.push(base::noter(c, "critique", "intrusion", "Un second distributeur d'adresses", &detail)?);
            }
            base::regler(c, &cle, &maintenant().to_string())?;
            continue;
        }
        let cle = format!("consignes|{}", r.cle);
        let consignes = format!("sortie {}, annuaire {}", texte(&o.sortie), texte(&o.dns));
        match base::reglage(c, &cle)? {
            Some(avant) if avant != consignes => {
                let detail = format!("Avant : {avant}. Maintenant : {consignes}. Normal si vous avez changé le DNS de la box ou si elle vient d'être mise à jour ; sinon, quelqu'un a peut-être modifié ses réglages : changez son mot de passe.");
                alertes.push(base::noter(c, "attention", "intrusion", "La box donne de nouvelles consignes aux appareils", &detail)?);
                base::regler(c, &cle, &consignes)?;
            }
            Some(_) => {}
            None => base::regler(c, &cle, &consignes)?,
        }
    }
    Ok(alertes)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn maison() -> Reseau {
        Reseau { cle: "r".into(), ip: Ipv4Addr::new(192, 168, 1, 10), masque: 24, passerelle: Ipv4Addr::new(192, 168, 1, 254), mac_locale: "02:00:00:00:00:10".into(), identite: String::new(), nom: String::new() }
    }

    #[test]
    fn lecture_d_une_offre() {
        let (n, de) = ([1, 2, 3, 4], Ipv4Addr::new(192, 168, 1, 254));
        let mut d = question(&[2, 0, 0, 0, 0, 16], n);
        assert_eq!(lire(&d, n, de), None, "une question n'est pas une offre");
        d[0] = 2;
        d.truncate(240);
        d.extend_from_slice(&[53, 1, 2, 0, 3, 4, 192, 168, 1, 254, 6, 8, 9, 9, 9, 9, 1, 1, 1, 1, 255]);
        let o = lire(&d, n, de).unwrap();
        assert_eq!((texte(&o.sortie), texte(&o.dns)), ("192.168.1.254".into(), "1.1.1.1, 9.9.9.9".into()));
        assert_eq!(lire(&d, [0; 4], de), None, "réponse à quelqu'un d'autre");
        for fin in 0..d.len() {
            lire(&d[..fin], n, de); // un paquet coupé ne fait rien tomber
        }
    }

    #[test]
    fn second_distributeur_et_consignes() {
        let c = base::preparer(Connection::open_in_memory().unwrap()).unwrap();
        let o = |de: [u8; 4], dns: [u8; 4]| Offre { de: de.into(), sortie: vec![de.into()], dns: vec![dns.into()] };
        let voir = |v: &[Offre]| enregistrer(&c, &maison(), v).unwrap();
        let (bonne, autre) = (o([192, 168, 1, 254], [192, 168, 1, 254]), o([192, 168, 1, 66], [6, 6, 6, 6]));
        assert!(voir(std::slice::from_ref(&bonne)).is_empty());
        let a = voir(&[bonne.clone(), autre.clone()]);
        assert_eq!((a.len(), a[0].niveau.as_str()), (1, "critique"));
        assert!(voir(&[bonne, autre]).is_empty(), "une seule alerte par jour");
        assert!(voir(&[o([192, 168, 1, 10], [6, 6, 6, 6])])[0].detail.contains("ce PC"));
        assert_eq!(voir(&[o([192, 168, 1, 254], [6, 6, 6, 6])]).len(), 1, "DNS de la box changé");
    }

    #[test]
    #[ignore = "pose la question sur le vrai réseau"]
    fn vraie_maison() {
        let r = crate::appareils::reseau().unwrap();
        let offres = demander(&r).unwrap();
        println!("{offres:?}");
        assert!(offres.iter().any(|o| o.de == r.passerelle));
    }

    #[test]
    fn distributeur_autre_que_la_box() {
        let c = base::preparer(Connection::open_in_memory().unwrap()).unwrap();
        let r = Reseau { cle: "r".into(), ip: Ipv4Addr::new(192, 168, 1, 10), masque: 24, passerelle: Ipv4Addr::new(192, 168, 1, 1), mac_locale: String::new(), identite: String::new(), nom: String::new() };
        let offre = |n| Offre { de: Ipv4Addr::new(192, 168, 1, n), sortie: vec![r.passerelle], dns: Vec::new() };
        base::regler(&c, "debut|r", &maintenant().to_string()).unwrap();
        assert_eq!(enregistrer(&c, &r, &[offre(5)]).unwrap()[0].niveau, "attention");
        assert!(enregistrer(&c, &r, &[offre(5)]).unwrap().is_empty(), "il est devenu l'habitude de la maison");
        assert_eq!(enregistrer(&c, &r, &[offre(5), offre(9)]).unwrap()[0].niveau, "critique");
    }
}
