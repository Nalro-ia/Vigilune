//! La page « C'est moi » : un téléphone scanne un code, dit son nom, et Sentinelle sait lequel c'est.
//! Ouverte à la demande, dix minutes au plus, avec une adresse secrète tirée au hasard.

use std::io::{Read, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

pub const DUREE: Duration = Duration::from_secs(600);
const ESSAIS_RATES: usize = 20;
const SIMULTANES: usize = 16;

/// Appelée quand un appareil se nomme : adresse, nom, type.
type Accueil = dyn Fn(Ipv4Addr, &str, &str) -> Result<(), String> + Send + Sync;

pub struct Page {
    pub adresse: String,
    arret: Arc<AtomicBool>,
}

impl Drop for Page {
    fn drop(&mut self) {
        self.arret.store(true, Ordering::Relaxed);
    }
}

impl Page {
    pub fn ouvrir(ip: Ipv4Addr, accueil: Arc<Accueil>) -> Result<Page, String> {
        let ecoute = TcpListener::bind((ip, 5211)).or_else(|_| TcpListener::bind((ip, 0))).map_err(|e| format!("La page n'a pas pu s'ouvrir : {e}"))?;
        ecoute.set_nonblocking(true).map_err(|e| e.to_string())?;
        let port = ecoute.local_addr().map_err(|e| e.to_string())?.port();
        // Court, car il faut parfois le recopier sur une TV ; les essais ratés ferment la page.
        let mut hasard = [0u8; 8];
        getrandom::getrandom(&mut hasard).map_err(|e| e.to_string())?;
        let jeton: String = hasard.iter().map(|o| b"abcdefghjkmnpqrstuvwxyz23456789"[*o as usize % 31] as char).collect();
        let arret = Arc::new(AtomicBool::new(false));
        let page = Page { adresse: format!("http://{ip}:{port}/{jeton}"), arret: arret.clone() };
        std::thread::spawn(move || {
            let (debut, rates, en_cours) = (Instant::now(), Arc::new(AtomicUsize::new(0)), Arc::new(AtomicUsize::new(0)));
            while !arret.load(Ordering::Relaxed) && debut.elapsed() < DUREE && rates.load(Ordering::Relaxed) < ESSAIS_RATES {
                match ecoute.accept() {
                    Ok((c, SocketAddr::V4(de))) if (de.ip().is_private() || de.ip().is_loopback()) && en_cours.load(Ordering::Relaxed) < SIMULTANES => {
                        let (jeton, accueil, rates, en_cours) = (jeton.clone(), accueil.clone(), rates.clone(), en_cours.clone());
                        en_cours.fetch_add(1, Ordering::Relaxed);
                        std::thread::spawn(move || {
                            if servir(c, *de.ip(), &jeton, &*accueil).is_some_and(|ok| !ok) {
                                rates.fetch_add(1, Ordering::Relaxed);
                            }
                            en_cours.fetch_sub(1, Ordering::Relaxed);
                        });
                    }
                    Ok(_) => {}
                    Err(_) => std::thread::sleep(Duration::from_millis(100)),
                }
            }
            arret.store(true, Ordering::Relaxed);
        });
        Ok(page)
    }

    pub fn ouverte(&self) -> bool {
        !self.arret.load(Ordering::Relaxed)
    }
}

/// Renvoie Some(false) si le secret était faux.
fn servir(mut c: TcpStream, de: Ipv4Addr, jeton: &str, accueil: &Accueil) -> Option<bool> {
    c.set_nonblocking(false).ok()?;
    c.set_read_timeout(Some(Duration::from_secs(2))).ok()?;
    c.set_write_timeout(Some(Duration::from_secs(2))).ok()?;
    let (mut recu, mut morceau, debut) = (Vec::new(), [0u8; 2048], Instant::now());
    let (entete, corps) = loop {
        if let Some(fin) = recu.windows(4).position(|f| f == b"\r\n\r\n") {
            let entete = String::from_utf8_lossy(&recu[..fin]).into_owned();
            let taille = champ(&entete, "content-length").and_then(|v| v.parse::<usize>().ok()).unwrap_or(0);
            if taille > 2048 {
                return None;
            }
            if recu.len() >= fin + 4 + taille {
                break (entete, String::from_utf8_lossy(&recu[fin + 4..fin + 4 + taille]).into_owned());
            }
        }
        if recu.len() > 16_000 || debut.elapsed() > Duration::from_secs(5) {
            return None;
        }
        match c.read(&mut morceau) {
            Ok(n) if n > 0 => recu.extend_from_slice(&morceau[..n]),
            _ => return None,
        }
    };
    let mut mots = entete.split_whitespace();
    let (methode, chemin) = (mots.next()?, mots.next()?);
    if chemin == "/favicon.ico" {
        repondre(&mut c, "404 Not Found", "");
        return Some(true);
    }
    if chemin.trim_start_matches('/') != jeton {
        repondre(&mut c, "404 Not Found", "<h1>Page introuvable</h1><p>Scannez de nouveau le code affiché par Sentinelle.</p>");
        return Some(false);
    }
    if methode == "POST" {
        let lire = |cle: &str| corps.split('&').find_map(|p| p.split_once('=').filter(|(c, _)| *c == cle)).map(|(_, v)| decoder(v)).unwrap_or_default();
        let (nom, genre) = (lire("nom").trim().to_string(), lire("type"));
        if !nom.is_empty() && TYPES.iter().any(|(c, _)| *c == genre) {
            match accueil(de, &nom, &genre) {
                Ok(()) => repondre(&mut c, "200 OK", &format!("<h1>C'est noté</h1><p>Sentinelle connaît maintenant « {} ». Vous pouvez fermer cette page.</p>", proteger(&nom))),
                Err(e) => repondre(&mut c, "200 OK", &format!("<h1>Presque</h1><p>{}</p>", proteger(&e))),
            }
            return Some(true);
        }
    }
    let probable = deviner(&champ(&entete, "user-agent").unwrap_or_default());
    let choix: String = TYPES.iter().map(|(c, t)| format!("<option value=\"{c}\"{}>{t}</option>", if *c == probable { " selected" } else { "" })).collect();
    repondre(
        &mut c,
        "200 OK",
        &format!(
            "<h1>Quel est cet appareil ?</h1><p>Donnez-lui un nom que vous reconnaîtrez dans Sentinelle.</p>
             <form method=\"post\"><label>Nom<input name=\"nom\" required maxlength=\"60\" autofocus placeholder=\"Ex. : Téléphone de Léa\"></label>
             <label>Type<select name=\"type\">{choix}</select></label><button>C'est à moi</button></form>"
        ),
    );
    Some(true)
}

const TYPES: [(&str, &str); 8] = [
    ("telephone", "Téléphone"), ("tablette", "Tablette"), ("ordinateur", "Ordinateur"), ("tv", "TV"),
    ("console", "Console"), ("montre", "Montre"), ("objet", "Objet connecté"), ("autre", "Autre"),
];

fn deviner(agent: &str) -> &'static str {
    let a = agent.to_lowercase();
    let a_un = |mots: &[&str]| mots.iter().any(|m| a.contains(m));
    if a_un(&["playstation", "nintendo", "xbox"]) {
        "console"
    } else if a_un(&["smart-tv", "smarttv", "googletv", "aft", "bravia", "web0s", "tizen"]) {
        "tv"
    } else if a.contains("ipad") || (a.contains("android") && !a.contains("mobile")) {
        "tablette"
    } else if a_un(&["iphone", "android", "mobile"]) {
        "telephone"
    } else if a_un(&["windows", "macintosh", "linux"]) {
        "ordinateur"
    } else {
        "autre"
    }
}

fn champ(entete: &str, nom: &str) -> Option<String> {
    entete.lines().find_map(|l| l.split_once(':').filter(|(c, _)| c.eq_ignore_ascii_case(nom)).map(|(_, v)| v.trim().to_string()))
}

fn decoder(t: &str) -> String {
    let (o, mut sortie, mut i) = (t.as_bytes(), Vec::new(), 0);
    while i < o.len() {
        let hexa = (o[i] == b'%').then(|| t.get(i + 1..i + 3).and_then(|h| u8::from_str_radix(h, 16).ok())).flatten();
        match hexa {
            Some(v) => {
                sortie.push(v);
                i += 3;
            }
            None => {
                sortie.push(if o[i] == b'+' { b' ' } else { o[i] });
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&sortie).into_owned()
}

fn proteger(t: &str) -> String {
    t.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

fn repondre(c: &mut TcpStream, statut: &str, contenu: &str) {
    let html = format!(
        "<!doctype html><html lang=\"fr\"><meta charset=\"utf-8\"><meta name=\"viewport\" content=\"width=device-width,initial-scale=1\"><title>Sentinelle</title>
<style>body{{margin:0;padding:32px 20px;background:#0e1116;color:#f2f4f8;font:18px/1.5 system-ui,sans-serif}}main{{max-width:420px;margin:auto}}h1{{font-size:26px;line-height:1.25;margin:0 0 8px}}p{{color:#a3adb9;margin:0 0 24px}}label{{display:block;margin-bottom:18px;color:#a3adb9;font-size:15px}}input,select,button{{display:block;width:100%;box-sizing:border-box;margin-top:6px;padding:14px;border:1px solid #2b3340;border-radius:10px;background:#161b22;color:#f2f4f8;font:inherit;font-size:18px}}button{{background:#3dd68c;border:0;color:#062117;font-weight:600}}</style>
<main>{contenu}</main></html>"
    );
    let _ = write!(
        c,
        "HTTP/1.1 {statut}\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nCache-Control: no-store\r\nX-Content-Type-Options: nosniff\r\nReferrer-Policy: no-referrer\r\nContent-Security-Policy: default-src 'none'; style-src 'unsafe-inline'; form-action 'self'; frame-ancestors 'none'\r\nConnection: close\r\n\r\n{html}",
        html.len()
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    fn demander(adresse: &str, requete: &str) -> String {
        let mut c = TcpStream::connect(adresse).unwrap();
        c.write_all(requete.as_bytes()).unwrap();
        let mut r = String::new();
        let _ = c.read_to_string(&mut r);
        r
    }

    #[test]
    fn un_telephone_se_nomme() {
        let recus = Arc::new(Mutex::new(Vec::new()));
        let r = recus.clone();
        let page = Page::ouvrir(Ipv4Addr::LOCALHOST, Arc::new(move |ip, nom: &str, genre: &str| {
            r.lock().unwrap().push((ip, nom.to_string(), genre.to_string()));
            Ok(())
        })).unwrap();
        let (hote, jeton) = page.adresse.strip_prefix("http://").unwrap().split_once('/').unwrap();

        let r = demander(hote, &format!("GET /{jeton} HTTP/1.1\r\nUser-Agent: Mozilla/5.0 (iPhone)\r\n\r\n"));
        assert!(r.starts_with("HTTP/1.1 200") && r.contains("value=\"telephone\" selected"));
        assert!(demander(hote, "GET /mauvais HTTP/1.1\r\n\r\n").starts_with("HTTP/1.1 404"));

        let corps = "nom=T%C3%A9l%C3%A9phone+%3Cb%3E&type=telephone";
        let r = demander(hote, &format!("POST /{jeton} HTTP/1.1\r\nContent-Length: {}\r\n\r\n{corps}", corps.len()));
        assert!(r.contains("Téléphone &lt;b&gt;"), "le nom est affiché sans danger");
        assert_eq!(recus.lock().unwrap()[0], (Ipv4Addr::LOCALHOST, "Téléphone <b>".into(), "telephone".into()));

        // Trop d'essais au hasard : la page se ferme.
        for _ in 0..ESSAIS_RATES {
            if let Ok(mut c) = TcpStream::connect(hote) {
                let _ = c.write_all(b"GET /x HTTP/1.1\r\n\r\n");
                let _ = c.read_to_string(&mut String::new());
            }
        }
        std::thread::sleep(Duration::from_millis(400));
        assert!(!page.ouverte());
    }
}
