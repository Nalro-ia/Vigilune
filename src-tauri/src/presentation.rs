//! Demande aux appareils de la maison de se présenter (UPnP, mDNS, PlayStation).
//! Ces noms sont déclarés par l'appareil lui-même : une aide pour le reconnaître, jamais une preuve.

use std::collections::HashMap;
use std::io::{Read, Write};
use std::net::{IpAddr, Ipv4Addr, SocketAddr, TcpStream, UdpSocket};
use std::os::windows::io::AsRawSocket;
use std::time::{Duration, Instant};

use windows::Win32::Networking::WinSock::{setsockopt, IPPROTO_IP, IP_MULTICAST_IF, SOCKET};

const ECOUTE: Duration = Duration::from_secs(4);

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Carte {
    pub nom: String,
    pub modele: String,
    pub genre: String,
    /// Plus c'est haut, plus le nom est parlant.
    confiance: u8,
}

type Cartes = HashMap<Ipv4Addr, Carte>;

fn ajouter(cartes: &mut Cartes, ip: Ipv4Addr, confiance: u8, nom: &str, modele: &str, genre: &str) {
    let c = cartes.entry(ip).or_default();
    let (nom, modele) = (propre(nom), propre(modele));
    if !nom.is_empty() && confiance > c.confiance {
        c.nom = nom;
        c.confiance = confiance;
    }
    if c.modele.is_empty() {
        c.modele = modele;
    }
    if c.genre.is_empty() {
        c.genre = genre.into();
    }
}

/// Texte venu du réseau : sans caractères de contrôle, espaces resserrés, longueur limitée.
fn propre(t: &str) -> String {
    let t: String = t.chars().map(|c| if c.is_control() || c == '_' { ' ' } else { c }).collect();
    t.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(60).collect()
}

pub fn presenter(moi: Ipv4Addr) -> Cartes {
    let mut cartes = Cartes::new();
    std::thread::scope(|s| {
        let recherches = [s.spawn(move || mdns(moi)), s.spawn(move || upnp(moi)), s.spawn(move || playstation(moi))];
        for r in recherches {
            for (ip, c) in r.join().unwrap_or_default() {
                ajouter(&mut cartes, ip, c.confiance, &c.nom, &c.modele, &c.genre);
            }
        }
    });
    cartes.remove(&moi);
    cartes
}

fn prise(moi: Ipv4Addr) -> std::io::Result<UdpSocket> {
    let s = UdpSocket::bind((moi, 0))?;
    s.set_broadcast(true)?;
    // Sans cela, Windows peut envoyer la question vers une carte virtuelle (Docker, Hyper-V).
    unsafe { setsockopt(SOCKET(s.as_raw_socket() as usize), IPPROTO_IP.0, IP_MULTICAST_IF, Some(&moi.octets())) };
    Ok(s)
}

fn reponses(s: &UdpSocket, duree: Duration, mut lire: impl FnMut(Ipv4Addr, &[u8])) {
    let fin = Instant::now() + duree;
    let mut tampon = [0u8; 9000];
    while let Some(reste) = fin.checked_duration_since(Instant::now()).filter(|r| !r.is_zero()) {
        if s.set_read_timeout(Some(reste)).is_err() {
            return;
        }
        if let Ok((n, SocketAddr::V4(de))) = s.recv_from(&mut tampon) {
            if de.ip().is_private() {
                lire(*de.ip(), &tampon[..n]);
            }
        }
    }
}

// ---------------------------------------------------------------- UPnP

fn upnp(moi: Ipv4Addr) -> Cartes {
    let mut cartes = Cartes::new();
    let fiches = fiches(moi, &["ssdp:all", "upnp:rootdevice", "urn:dial-multiscreen-org:service:dial:1"], ECOUTE);
    let lues: Vec<_> = std::thread::scope(|s| {
        let taches: Vec<_> = fiches.iter().map(|(ip, lien)| s.spawn(move || (*ip, page(*ip, lien)))).collect();
        taches.into_iter().filter_map(|t| t.join().ok()).collect()
    });
    for (ip, xml) in lues {
        let Some(xml) = xml else { continue };
        let (nom, marque, modele) = (balise(&xml, "friendlyName"), balise(&xml, "manufacturer"), balise(&xml, "modelName"));
        if nom.is_empty() || nom == "WPS Access Point" {
            continue;
        }
        let tout = format!("{nom} {marque} {modele} {}", balise(&xml, "deviceType")).to_lowercase();
        let genre = if tout.contains("internetgatewaydevice") {
            "box"
        } else if tout.contains("printer") {
            "imprimante"
        } else if ["tv", "aft", "mediarenderer", "dial"].iter().any(|m| tout.contains(m)) {
            "tv"
        } else {
            ""
        };
        ajouter(&mut cartes, ip, 3, nom.split(&format!("({ip}")).next().unwrap_or(&nom), &format!("{marque} {modele}"), genre);
    }
    cartes
}

/// Où chaque appareil range sa fiche, d'après lui.
pub fn fiches(moi: Ipv4Addr, cibles: &[&str], duree: Duration) -> Vec<(Ipv4Addr, String)> {
    let mut fiches: Vec<(Ipv4Addr, String)> = Vec::new();
    let Ok(s) = prise(moi) else { return fiches };
    for cible in cibles {
        let q = format!("M-SEARCH * HTTP/1.1\r\nHOST: 239.255.255.250:1900\r\nMAN: \"ssdp:discover\"\r\nMX: 2\r\nST: {cible}\r\n\r\n");
        let _ = s.send_to(q.as_bytes(), "239.255.255.250:1900");
    }
    reponses(&s, duree, |ip, d| {
        let t = String::from_utf8_lossy(d);
        let lien = t.lines().find_map(|l| l.split_once(':').filter(|(c, _)| c.eq_ignore_ascii_case("location")).map(|(_, v)| v.trim().to_string()));
        if let Some(lien) = lien {
            if fiches.iter().filter(|(i, _)| *i == ip).count() < 4 && !fiches.contains(&(ip, lien.clone())) {
                fiches.push((ip, lien));
            }
        }
    });
    fiches
}

/// Découpe « http://adresse:port/chemin » : adresse, hôte tel qu'écrit, port, chemin.
pub fn separer(lien: &str) -> Option<(Ipv4Addr, String, u16, String)> {
    let reste = lien.strip_prefix("http://")?;
    let (hote, chemin) = reste.split_once('/').unwrap_or((reste, ""));
    let (h, port) = hote.split_once(':').unwrap_or((hote, "80"));
    (!chemin.contains(['\r', '\n', ' '])).then_some((h.parse().ok()?, hote.into(), port.parse().ok()?, chemin.into()))
}

/// Lit la fiche d'un appareil, uniquement chez l'appareil qui a répondu (jamais ailleurs).
pub fn page(ip: Ipv4Addr, lien: &str) -> Option<String> {
    let (_, hote, port, chemin) = separer(lien).filter(|l| l.0 == ip)?;
    demander(ip, port, &format!("GET /{chemin} HTTP/1.0\r\nHost: {hote}\r\nConnection: close\r\n\r\n"))
}

/// Une question web toute simple à un appareil de la maison, avec une réponse limitée en taille et en durée.
pub fn demander(ip: Ipv4Addr, port: u16, question: &str) -> Option<String> {
    let attente = Duration::from_secs(2);
    let mut c = TcpStream::connect_timeout(&SocketAddr::new(IpAddr::V4(ip), port), attente).ok()?;
    c.set_read_timeout(Some(attente)).ok()?;
    c.set_write_timeout(Some(attente)).ok()?;
    c.write_all(question.as_bytes()).ok()?;
    let (mut recu, mut morceau, debut) = (Vec::new(), [0u8; 4096], Instant::now());
    while recu.len() < 64_000 && debut.elapsed() < Duration::from_secs(4) {
        match c.read(&mut morceau) {
            Ok(n) if n > 0 => recu.extend_from_slice(&morceau[..n]),
            _ => break,
        }
    }
    Some(String::from_utf8_lossy(&recu).into_owned())
}

pub fn balise(xml: &str, nom: &str) -> String {
    let debut = format!("<{nom}");
    // Certaines box ajoutent des précisions dans la balise : <Nom type="…">.
    let brut = xml
        .match_indices(&debut)
        .map(|(i, _)| &xml[i + debut.len()..])
        .find(|r| r.starts_with(['>', ' ']))
        .and_then(|r| r.split_once('>'))
        .and_then(|(_, r)| r.split_once("</"))
        .map_or("", |(v, _)| v);
    brut.replace("&lt;", "<").replace("&gt;", ">").replace("&quot;", "\"").replace("&#39;", "'").replace("&apos;", "'").replace("&amp;", "&")
}

// ---------------------------------------------------------------- PlayStation

fn playstation(moi: Ipv4Addr) -> Cartes {
    let mut cartes = Cartes::new();
    let Ok(s) = prise(moi) else { return cartes };
    for (port, version) in [(987, "00020020"), (9302, "00030010")] {
        let q = format!("SRCH * HTTP/1.1\ndevice-discovery-protocol-version:{version}\n");
        let _ = s.send_to(q.as_bytes(), (Ipv4Addr::BROADCAST, port));
    }
    reponses(&s, Duration::from_secs(3), |ip, d| {
        let t = String::from_utf8_lossy(d);
        let champ = |n: &str| t.lines().find_map(|l| l.strip_prefix(n)).unwrap_or("").trim().to_string();
        let modele = champ("host-type:");
        if !modele.is_empty() {
            ajouter(&mut cartes, ip, 5, &champ("host-name:"), &format!("PlayStation {}", modele.trim_start_matches("PS")), "console");
        }
    });
    cartes
}

// ---------------------------------------------------------------- mDNS

const SERVICES: [&str; 9] = [
    "_googlecast._tcp.local", "_androidtvremote2._tcp.local", "_airplay._tcp.local", "_amzn-wplay._tcp.local", "_amzn-alexa._tcp.local",
    "_ipp._tcp.local", "_hap._tcp.local", "_sonos._tcp.local", "_companion-link._tcp.local",
];

fn mdns(moi: Ipv4Addr) -> Cartes {
    let mut cartes = Cartes::new();
    let Ok(s) = prise(moi) else { return cartes };
    for service in SERVICES {
        let mut q = vec![0, 0, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0];
        for mot in service.split('.') {
            q.push(mot.len() as u8);
            q.extend_from_slice(mot.as_bytes());
        }
        q.extend_from_slice(&[0, 0, 12, 0x80, 1]); // type PTR, réponse directe demandée
        let _ = s.send_to(&q, "224.0.0.251:5353");
    }
    reponses(&s, ECOUTE, |ip, d| {
        for (quoi, nom, valeur) in enregistrements(d) {
            lire_mdns(&mut cartes, ip, quoi, &nom, &valeur);
        }
    });
    cartes
}

fn lire_mdns(cartes: &mut Cartes, ip: Ipv4Addr, quoi: u16, nom: &str, valeur: &[String]) {
    let champ = |c: &str| valeur.iter().find_map(|v| v.strip_prefix(c)).unwrap_or("");
    let instance = |v: &str| v.split("._").next().unwrap_or("").to_string();
    match quoi {
        16 if nom.contains("_googlecast._tcp") => {
            let modele = champ("md=");
            let enceinte = ["home", "nest", "mini", "speaker"].iter().any(|m| modele.to_lowercase().contains(m));
            ajouter(cartes, ip, 4, champ("fn="), modele, if enceinte { "objet" } else { "tv" });
        }
        16 if nom.contains("_airplay._tcp") => {
            let genre = if ["AudioAccessory", "Mac", "iMac"].iter().any(|m| champ("model=").starts_with(m)) { "" } else { "tv" };
            ajouter(cartes, ip, 2, &instance(nom), &format!("{} {}", champ("manufacturer="), champ("model=")), genre);
        }
        12 if !valeur.is_empty() => {
            let n = instance(&valeur[0]);
            match nom {
                "_androidtvremote2._tcp.local" => ajouter(cartes, ip, 3, &n, "", "tv"),
                "_amzn-wplay._tcp.local" => ajouter(cartes, ip, 1, "", "Amazon Fire TV", "tv"),
                "_amzn-alexa._tcp.local" => ajouter(cartes, ip, 1, "", "Amazon Alexa", "objet"),
                "_ipp._tcp.local" => ajouter(cartes, ip, 2, &n, "", "imprimante"),
                "_hap._tcp.local" | "_sonos._tcp.local" => ajouter(cartes, ip, 2, &n, "", "objet"),
                "_companion-link._tcp.local" => ajouter(cartes, ip, 2, &n, "Apple", ""),
                _ => {}
            }
        }
        _ => {}
    }
}

/// Lit un nom DNS ; renvoie aussi la position suivante. Protégé contre les paquets mal formés.
fn nom_dns(d: &[u8], mut i: usize) -> Option<(String, usize)> {
    let (mut mots, mut suite) = (Vec::new(), None);
    for _ in 0..64 {
        let n = *d.get(i)? as usize;
        if n == 0 {
            return Some((mots.join("."), suite.unwrap_or(i + 1)));
        }
        if n & 0xC0 == 0xC0 {
            suite.get_or_insert(i + 2);
            i = (n & 0x3F) << 8 | *d.get(i + 1)? as usize;
        } else {
            mots.push(String::from_utf8_lossy(d.get(i + 1..i + 1 + n)?).into_owned());
            i += n + 1;
        }
    }
    None
}

pub fn enregistrements(d: &[u8]) -> Vec<(u16, String, Vec<String>)> {
    let mut liste = Vec::new();
    let mot = |i: usize| Some(u16::from_be_bytes([*d.get(i)?, *d.get(i + 1)?]));
    let mut lire = || -> Option<()> {
        let mut i = 12;
        for _ in 0..mot(4)? {
            i = nom_dns(d, i)?.1 + 4;
        }
        for _ in 0..mot(6)? as u32 + mot(8)? as u32 + mot(10)? as u32 {
            let (nom, j) = nom_dns(d, i)?;
            let (quoi, taille) = (mot(j)?, mot(j + 8)? as usize);
            let debut = j + 10;
            let brut = d.get(debut..debut + taille)?;
            let valeur = match quoi {
                12 => vec![nom_dns(d, debut)?.0],
                16 => {
                    let (mut textes, mut k) = (Vec::new(), 0);
                    while let Some(n) = brut.get(k) {
                        textes.push(String::from_utf8_lossy(brut.get(k + 1..k + 1 + *n as usize)?).into_owned());
                        k += *n as usize + 1;
                    }
                    textes
                }
                _ => Vec::new(),
            };
            liste.push((quoi, nom, valeur));
            i = debut + taille;
        }
        Some(())
    };
    let _ = lire();
    liste
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paquets_mal_formes_sans_plantage() {
        assert!(enregistrements(&[]).is_empty());
        assert!(enregistrements(&[0xff; 40]).is_empty());
        // Nom qui se renvoie à lui-même : la lecture doit s'arrêter.
        assert!(nom_dns(&[0xC0, 0x00], 0).is_none());
        for n in 0..200usize {
            enregistrements(&(0..n).map(|i| (i * 37 % 251) as u8).collect::<Vec<_>>());
        }
    }

    #[test]
    fn fiche_lue_seulement_chez_l_appareil() {
        assert!(page(Ipv4Addr::new(192, 168, 1, 5), "http://192.168.1.6/x").is_none());
        assert!(page(Ipv4Addr::new(192, 168, 1, 5), "http://exemple.fr/x").is_none());
        assert_eq!(propre("TV  du - salon\n"), "TV du - salon");
        assert_eq!(balise("<a><friendlyName>T &amp; V</friendlyName></a>", "friendlyName"), "T & V");
    }

    #[test]
    #[ignore = "interroge le vrai réseau"]
    fn vraie_maison() {
        let r = crate::appareils::reseau().unwrap();
        let mut c: Vec<_> = presenter(r.ip).into_iter().collect();
        c.sort_by_key(|(ip, _)| *ip);
        for (ip, c) in &c {
            println!("  {ip:<15} {:<30} {:<28} {}", c.nom, c.modele, c.genre);
        }
        assert!(!c.is_empty());
        for ip in [r.passerelle, Ipv4Addr::new(192, 168, 1, 77)] {
            let d = Instant::now();
            let vu = crate::appareils::question_arp(ip).is_some();
            println!("  {ip} répond : {vu} ({:.1} ms)", d.elapsed().as_secs_f32() * 1000.0);
        }
    }
}
