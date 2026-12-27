//! Les portes ouvertes à Internet, sur les box qui parlent UPnP (la plupart). Lecture seule, sans mot de passe.
//! Les règles posées à la main dans la box n'y figurent pas toujours : il faut un accès à la box pour les avoir toutes.

use std::net::Ipv4Addr;
use std::time::{Duration, Instant};

use crate::bbox::{Ouverture, Vue};
use crate::presentation::{balise, demander, fiches, separer};

const REDECOUVRIR: Duration = Duration::from_secs(600);
const MAXIMUM: usize = 128;

/// Où poser les questions à la box, retenu dix minutes.
#[derive(Clone)]
pub struct Igd {
    quand: Instant,
    box_: Ipv4Addr,
    nom: String,
    /// Port, chemin, type de service.
    services: Vec<(u16, String, String)>,
}

#[derive(Default)]
pub struct Lecteur(std::sync::Mutex<Option<Igd>>);

impl Lecteur {
    /// Ce que la box dit d'elle-même, et ses portes ouvertes si elle accepte de les donner.
    pub fn lire(&self, moi: Ipv4Addr, box_: Ipv4Addr) -> (Vue, Option<Vec<Ouverture>>) {
        let garde = self.0.lock().unwrap_or_else(|e| e.into_inner()).clone().filter(|i| i.box_ == box_ && i.quand.elapsed() < REDECOUVRIR);
        let Some(igd) = garde.or_else(|| decouvrir(moi, box_)) else {
            return (Vue::default(), None);
        };
        *self.0.lock().unwrap_or_else(|e| e.into_inner()) = Some(igd.clone());
        let portes = igd.services.iter().find_map(|s| lister(box_, s));
        (Vue { presente: true, lisible: portes.is_some(), modele: igd.nom, ..Default::default() }, portes)
    }
}

fn decouvrir(moi: Ipv4Addr, box_: Ipv4Addr) -> Option<Igd> {
    let cibles = ["urn:schemas-upnp-org:device:InternetGatewayDevice:1", "urn:schemas-upnp-org:device:InternetGatewayDevice:2", "upnp:rootdevice"];
    fiches(moi, &cibles, Duration::from_secs(3)).into_iter().filter(|(ip, _)| *ip == box_).find_map(|(ip, lien)| {
        let xml = crate::presentation::page(ip, &lien)?;
        decrire(box_, &lien, &xml)
    })
}

fn decrire(box_: Ipv4Addr, lien: &str, xml: &str) -> Option<Igd> {
    let services: Vec<_> = xml
        .split("<service>")
        .skip(1)
        .filter_map(|s| {
            let genre = balise(s, "serviceType");
            let chemin = balise(s, "controlURL");
            if !(genre.contains(":WANIPConnection:") || genre.contains(":WANPPPConnection:")) || genre.contains(['"', '\r', '\n', '<']) {
                return None;
            }
            let lien = if chemin.starts_with("http://") { chemin } else {
                let (_, hote, _, _) = separer(lien)?;
                format!("http://{hote}/{}", chemin.trim_start_matches('/'))
            };
            // Jamais ailleurs que chez la box, quoi que dise sa fiche.
            separer(&lien).filter(|(ip, ..)| *ip == box_).map(|(_, _, port, chemin)| (port, chemin, genre))
        })
        .collect();
    if services.is_empty() {
        return None;
    }
    let (marque, modele, nom) = (balise(xml, "manufacturer"), balise(xml, "modelName"), balise(xml, "friendlyName"));
    let nom = if modele.is_empty() { nom } else if modele.contains(&marque) { modele } else { format!("{marque} {modele}") };
    Some(Igd { quand: Instant::now(), box_, nom: nom.chars().filter(|c| !c.is_control()).take(60).collect(), services })
}

/// Rien si la box refuse de répondre : une liste illisible ne doit pas passer pour une liste vide.
fn lister(box_: Ipv4Addr, (port, chemin, genre): &(u16, String, String)) -> Option<Vec<Ouverture>> {
    let mut portes = Vec::new();
    for i in 0..MAXIMUM {
        let corps = format!(
            "<?xml version=\"1.0\"?><s:Envelope xmlns:s=\"http://schemas.xmlsoap.org/soap/envelope/\" s:encodingStyle=\"http://schemas.xmlsoap.org/soap/encoding/\"><s:Body><u:GetGenericPortMappingEntry xmlns:u=\"{genre}\"><NewPortMappingIndex>{i}</NewPortMappingIndex></u:GetGenericPortMappingEntry></s:Body></s:Envelope>"
        );
        let r = demander(box_, *port, &format!(
            "POST /{chemin} HTTP/1.0\r\nHost: {box_}:{port}\r\nContent-Type: text/xml; charset=\"utf-8\"\r\nSOAPAction: \"{genre}#GetGenericPortMappingEntry\"\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{corps}",
            corps.len()
        ))?;
        if !r.lines().next().is_some_and(|l| l.contains(" 200")) {
            // 713 et 714 : il n'y a plus rien à lire. Certaines box répondent 402 à la place.
            return ["713", "714", "402"].contains(&balise(&r, "errorCode").as_str()).then_some(portes);
        }
        let (proto, port, ip) = (balise(&r, "NewProtocol").to_lowercase(), balise(&r, "NewExternalPort"), balise(&r, "NewInternalClient"));
        if port.parse::<u16>().is_err() || ip.parse::<Ipv4Addr>().is_err() {
            return None;
        }
        let nom: String = balise(&r, "NewPortMappingDescription").chars().filter(|c| !c.is_control()).take(60).collect();
        let cle = format!("upnp|{proto}|{port}|{ip}");
        // Une box qui répète sans fin la même réponse ne doit pas nous faire tourner en rond.
        if portes.iter().any(|p: &Ouverture| p.cle == cle) {
            break;
        }
        portes.push(Ouverture { cle, source: "upnp".into(), nom, port, ip, proto, active: balise(&r, "NewEnabled") != "0", nouveau: false });
    }
    Some(portes)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};

    const FICHE: &str = "<root><device><friendlyName>Routeur</friendlyName><manufacturer>Exemple</manufacturer><modelName>R1</modelName><serviceList><service><serviceType>urn:schemas-upnp-org:service:WANIPConnection:1</serviceType><controlURL>/ctl/IPConn</controlURL></service></serviceList></device></root>";

    /// Une petite box qui n'ouvre que deux portes.
    fn fausse_box(fin: &'static str) -> u16 {
        let ecoute = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = ecoute.local_addr().unwrap().port();
        std::thread::spawn(move || {
            for c in ecoute.incoming() {
                let (mut c, mut recu, mut t) = (c.unwrap(), String::new(), [0u8; 4096]);
                while !recu.contains("</s:Envelope>") {
                    let n = c.read(&mut t).unwrap();
                    if n == 0 { break; }
                    recu.push_str(&String::from_utf8_lossy(&t[..n]));
                }
                assert!(recu.starts_with("POST /ctl/IPConn "));
                let i = balise(&recu, "NewPortMappingIndex");
                let r = match i.as_str() {
                    "0" | "1" => format!("HTTP/1.1 200 OK\r\n\r\n<NewExternalPort xmlns:dt=\"x\" dt:dt=\"ui2\">300{i}</NewExternalPort><NewProtocol>UDP</NewProtocol><NewInternalClient>192.168.0.2{i}</NewInternalClient><NewEnabled>{}</NewEnabled><NewPortMappingDescription>Jeu</NewPortMappingDescription>", 1 - i.parse::<i32>().unwrap()),
                    _ => format!("HTTP/1.1 500 Internal Server Error\r\n\r\n<errorCode>{fin}</errorCode>"),
                };
                c.write_all(r.as_bytes()).unwrap();
            }
        });
        port
    }

    #[test]
    fn portes_d_une_box_quelconque() {
        let ici = Ipv4Addr::LOCALHOST;
        let lire = |fin| {
            let igd = decrire(ici, &format!("http://127.0.0.1:{}/fiche.xml", fausse_box(fin)), FICHE).unwrap();
            (igd.nom.clone(), lister(ici, &igd.services[0]))
        };
        let (nom, portes) = lire("713");
        let portes = portes.unwrap();
        assert_eq!(nom, "Exemple R1");
        assert_eq!(portes.iter().map(|p| (p.port.as_str(), p.active)).collect::<Vec<_>>(), [("3000", true), ("3001", false)]);
        assert!(lire("606").1.is_none(), "un refus n'est pas une liste vide");
    }

    #[test]
    fn jamais_ailleurs_que_chez_la_box() {
        let piege = FICHE.replace("/ctl/IPConn", "http://203.0.113.9/ctl");
        assert!(decrire(Ipv4Addr::LOCALHOST, "http://127.0.0.1:80/f.xml", &piege).is_none());
    }

    #[test]
    #[ignore = "interroge la vraie box"]
    fn vraie_box_upnp() {
        let r = crate::appareils::reseau().expect("réseau");
        let (v, p) = Lecteur::default().lire(r.ip, r.passerelle);
        println!("présente {}, lisible {}, portes {:?}", v.presente, v.lisible, p.map(|p| p.len()));
        println!("identité trouvée : {}", !r.identite.is_empty());
    }
}
