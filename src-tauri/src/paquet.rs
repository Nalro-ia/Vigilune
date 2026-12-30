//! Les applications du Microsoft Store : le programme n'est pas signé, c'est son paquet qui l'est.
//! La signature du paquet garantit une liste d'empreintes, et cette liste garantit chaque fichier.
//! Être rangé au bon endroit ne suffit donc jamais : un fichier ajouté ou modifié n'a pas la bonne empreinte.

use std::io::Read;
use std::path::Path;

use windows::Win32::Security::Cryptography::*;

const SIGNATURE: &str = "AppxSignature.p7x";
const LISTE: &str = "AppxBlockMap.xml";
/// La taille des morceaux est fixée par le format.
const MORCEAU: usize = 65536;
/// Au-delà, ce n'est pas une liste d'empreintes normale.
const MAXIMUM: u64 = 64 << 20;

fn sha256(octets: &[u8]) -> Option<[u8; 32]> {
    let mut r = [0u8; 32];
    unsafe { BCryptHash(BCRYPT_SHA256_ALG_HANDLE, None, octets, &mut r) }.is_ok().then_some(r)
}

fn base64(octets: &[u8]) -> String {
    const LETTRES: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    octets
        .chunks(3)
        .flat_map(|t| {
            let n = t.iter().fold(0u32, |n, o| n << 8 | *o as u32) << (8 * (3 - t.len()));
            (0..4).map(move |i| if i <= t.len() { LETTRES[(n >> (18 - 6 * i) & 63) as usize] as char } else { '=' })
        })
        .collect()
}

/// Remplit le tampon autant que possible ; renvoie ce qui a été lu.
fn remplir(f: &mut impl Read, tampon: &mut [u8]) -> Option<usize> {
    let mut lu = 0;
    while lu < tampon.len() {
        match f.read(&mut tampon[lu..]) {
            Ok(0) => break,
            Ok(n) => lu += n,
            Err(_) => return None,
        }
    }
    Some(lu)
}

/// L'empreinte SHA-256 d'un fichier entier, celle qu'attendent les sites d'analyse.
pub fn empreinte(chemin: &str) -> Option<String> {
    let mut f = std::fs::File::open(chemin).ok()?;
    let mut h = BCRYPT_HASH_HANDLE::default();
    unsafe {
        BCryptCreateHash(BCRYPT_SHA256_ALG_HANDLE, &mut h, None, None, 0).ok().ok()?;
        let (mut tampon, mut r, mut bon) = (vec![0u8; 1 << 20], [0u8; 32], true);
        loop {
            match remplir(&mut f, &mut tampon) {
                Some(0) => break,
                Some(n) => bon &= BCryptHashData(h, &tampon[..n], 0).is_ok(),
                None => bon = false,
            }
            if !bon {
                break;
            }
        }
        bon = bon && BCryptFinishHash(h, &mut r, 0).is_ok();
        let _ = BCryptDestroyHash(h);
        bon.then(|| r.iter().map(|o| format!("{o:02x}")).collect())
    }
}

/// Le contenu que la signature protège, et lui seul : le reste du fichier peut être écrit par n'importe qui.
fn contenu_signe(p7x: &[u8]) -> Option<Vec<u8>> {
    let message = p7x.strip_prefix(b"PKCX")?;
    unsafe {
        let m = CryptMsgOpenToDecode((X509_ASN_ENCODING | PKCS_7_ASN_ENCODING).0, 0, 0, None, None, None);
        if m.is_null() {
            return None;
        }
        let mut contenu = Vec::new();
        let mut n = 0u32;
        if CryptMsgUpdate(m, Some(message), true).is_ok() && CryptMsgGetParam(m, CMSG_CONTENT_PARAM, 0, None, &mut n).is_ok() {
            contenu = vec![0u8; n as usize];
            if CryptMsgGetParam(m, CMSG_CONTENT_PARAM, 0, Some(contenu.as_mut_ptr().cast()), &mut n).is_err() {
                contenu.clear();
            }
            contenu.truncate(n as usize);
        }
        let _ = CryptMsgClose(Some(m));
        (!contenu.is_empty()).then_some(contenu)
    }
}

/// L'empreinte de la liste : « APPX », puis des couples nom (4 lettres) et empreinte (32 octets).
fn empreinte_liste(contenu: &[u8]) -> Option<&[u8]> {
    let debut = contenu.windows(8).position(|f| f == b"APPXAXPC")? + 4;
    contenu[debut..].chunks_exact(36).find(|c| c.starts_with(b"AXBM")).map(|c| &c[4..])
}

fn attribut<'a>(balise: &'a str, nom: &str) -> Option<&'a str> {
    balise.split_once(&format!("{nom}=\""))?.1.split('"').next()
}

/// Le fichier est-il dans la liste, morceau par morceau ?
fn conforme(liste: &str, relatif: &str, fichier: &Path) -> Option<bool> {
    if !attribut(liste, "HashMethod")?.ends_with("#sha256") {
        return None;
    }
    let clair = |n: &str| n.replace("&apos;", "'").replace("&amp;", "&");
    let fiche = liste.split("<File ").skip(1).find(|f| attribut(f, "Name").is_some_and(|n| clair(n).eq_ignore_ascii_case(relatif)))?;
    let fiche = fiche.split("</File>").next()?;
    let mut attendues = fiche.split("<Block ").skip(1).map(|b| attribut(b, "Hash"));
    let mut f = std::fs::File::open(fichier).ok()?;
    if attribut(fiche, " Size")?.parse::<u64>().ok()? != f.metadata().ok()?.len() {
        return Some(false);
    }
    let mut tampon = vec![0u8; MORCEAU];
    loop {
        let n = remplir(&mut f, &mut tampon)?;
        if n == 0 {
            return Some(attendues.next().is_none());
        }
        if attendues.next().flatten() != Some(base64(&sha256(&tampon[..n])?).as_str()) {
            return Some(false);
        }
    }
}

/// Le Store signe parfois avec un numéro à la place du nom de l'éditeur.
fn est_numero(nom: &str) -> bool {
    nom.len() == 36 && nom.chars().all(|c| c == '-' || c.is_ascii_hexdigit())
}

fn lire(chemin: &Path) -> Option<Vec<u8>> {
    let mut octets = Vec::new();
    std::fs::File::open(chemin).ok()?.take(MAXIMUM).read_to_end(&mut octets).ok()?;
    Some(octets)
}

/// L'éditeur que le paquet garantit pour ce programme. Rien au moindre doute.
/// `signataire` contrôle un fichier auprès de Windows et donne le nom de qui l'a signé.
pub fn garant(chemin: &str, signataire: impl Fn(&str) -> Option<String>) -> Option<String> {
    let fichier = Path::new(chemin);
    let racine = fichier.ancestors().skip(1).take(8).find(|d| d.join(SIGNATURE).is_file())?;
    let relatif = fichier.strip_prefix(racine).ok()?.to_str()?;
    let signature = racine.join(SIGNATURE);
    let contenu = contenu_signe(&lire(&signature)?)?;
    let liste = lire(&racine.join(LISTE))?;
    if empreinte_liste(&contenu)? != sha256(&liste)? {
        return None;
    }
    let editeur = signataire(signature.to_str()?).filter(|e| !e.is_empty())?;
    let liste = String::from_utf8(liste).ok()?;
    if conforme(&liste, relatif, fichier) != Some(true) {
        return None;
    }
    if !est_numero(&editeur) {
        return Some(editeur);
    }
    let manifeste = racine.join("AppxManifest.xml");
    let nom = (conforme(&liste, "AppxManifest.xml", &manifeste) == Some(true))
        .then(|| lire(&manifeste).map(|m| crate::presentation::balise(&String::from_utf8_lossy(&m), "PublisherDisplayName")))
        .flatten()
        .unwrap_or_default();
    // Ce nom-là est choisi par l'éditeur : il ne doit pas lui permettre de passer pour Microsoft.
    let douteux = nom.is_empty() || nom.starts_with("ms-resource:") || nom.to_lowercase().contains("microsoft");
    Some(if douteux { "un éditeur du Microsoft Store".into() } else { nom.chars().filter(|c| !c.is_control()).take(60).collect() })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empreintes() {
        assert_eq!(["", "f", "fo", "foo"].map(|t| base64(t.as_bytes())), ["", "Zg==", "Zm8=", "Zm9v"]);
        assert_eq!(sha256(b"abc").map(|r| format!("{:02x}{:02x}", r[0], r[31])).unwrap(), "baad");
        let mut contenu = b"debut APPXAXPC".to_vec();
        contenu.extend([1; 32]);
        contenu.extend(b"AXBM");
        contenu.extend([7; 32]);
        assert_eq!(empreinte_liste(&contenu), Some(&[7u8; 32][..]));
        assert_eq!(empreinte_liste(b"AXBM sans en-tete"), None);
        assert!(est_numero("D6816951-877F-493B-B4EE-41AB9419C326") && !est_numero("Microsoft Corporation"));
    }

    #[test]
    fn un_fichier_modifie_ne_passe_pas() {
        let dossier = std::env::temp_dir().join(format!("vigilune-paquet-{}", std::process::id()));
        std::fs::create_dir_all(&dossier).unwrap();
        let f = dossier.join("a & b.exe");
        let octets = vec![5u8; MORCEAU + 10];
        std::fs::write(&f, &octets).unwrap();
        let bloc = |o: &[u8]| format!("<Block Hash=\"{}\"/>", base64(&sha256(o).unwrap()));
        let liste = |blocs: String| format!("<BlockMap HashMethod=\"http://www.w3.org/2001/04/xmlenc#sha256\"><File Name=\"bin\\a &amp; b.exe\" Size=\"{}\" LfhSize=\"4\">{blocs}</File><File Name=\"z\" Size=\"0\"/></BlockMap>", octets.len());
        let bonne = liste(bloc(&octets[..MORCEAU]) + &bloc(&octets[MORCEAU..]));
        assert_eq!(conforme(&bonne, "bin\\A & b.exe", &f), Some(true));
        assert_eq!(conforme(&bonne, "bin\\autre.exe", &f), None, "un fichier ajouté n'est pas dans la liste");
        assert_eq!(conforme(&liste(bloc(&octets[..MORCEAU])), "bin\\a & b.exe", &f), Some(false), "morceau manquant");
        let mut change = octets.clone();
        change[MORCEAU + 3] = 6;
        std::fs::write(&f, &change).unwrap();
        assert_eq!(conforme(&bonne, "bin\\a & b.exe", &f), Some(false), "un seul octet suffit");
        assert_eq!(garant(f.to_str().unwrap(), |_| Some("Microsoft".into())), None, "sans signature de paquet, rien");
        std::fs::remove_dir_all(&dossier).unwrap();
    }
}
