//! Le mot de passe de la box, rangé dans le Gestionnaire d'identification de Windows. Jamais dans un fichier.

use windows::core::{PCWSTR, PWSTR};
use windows::Win32::Security::Credentials::*;

/// Les essais ont leur propre case, pour ne jamais toucher au vrai mot de passe.
const CASE: &str = if cfg!(debug_assertions) { "Vigilune essai" } else { "Vigilune" };
/// Le premier nom du programme : un accès gardé sous ce nom est repris.
const ANCIENNE_CASE: &str = if cfg!(debug_assertions) { "Sentinelle essai" } else { "Sentinelle" };

/// Chaque sorte de box a sa case : le mot de passe de l'une ne part jamais vers une autre.
fn case(nom: &str, box_: &str) -> Vec<u16> {
    large(&format!("{nom}/{box_}"))
}

fn large(t: &str) -> Vec<u16> {
    t.encode_utf16().chain([0]).collect()
}

pub fn garder(box_: &str, secret: &str) -> Result<(), String> {
    let (mut cible, mut compte, mut octets) = (case(CASE, box_), large("administrateur"), secret.as_bytes().to_vec());
    let c = CREDENTIALW {
        Type: CRED_TYPE_GENERIC,
        TargetName: PWSTR(cible.as_mut_ptr()),
        CredentialBlobSize: octets.len() as u32,
        CredentialBlob: octets.as_mut_ptr(),
        Persist: CRED_PERSIST_LOCAL_MACHINE,
        UserName: PWSTR(compte.as_mut_ptr()),
        ..Default::default()
    };
    unsafe { CredWriteW(&c, 0) }.map_err(|e| format!("Windows n'a pas pu garder le mot de passe : {}", e.message()))
}

pub fn lire(box_: &str) -> Option<String> {
    if let Some(s) = lire_case(CASE, box_) {
        return Some(s);
    }
    let ancien = lire_case(ANCIENNE_CASE, box_)?;
    if garder(box_, &ancien).is_ok() {
        effacer(ANCIENNE_CASE, box_);
    }
    Some(ancien)
}

fn lire_case(nom: &str, box_: &str) -> Option<String> {
    let cible = case(nom, box_);
    let mut c: *mut CREDENTIALW = std::ptr::null_mut();
    unsafe {
        CredReadW(PCWSTR(cible.as_ptr()), CRED_TYPE_GENERIC, None, &mut c).ok()?;
        let taille = (*c).CredentialBlobSize as usize;
        let octets = if taille == 0 { Vec::new() } else { std::slice::from_raw_parts((*c).CredentialBlob, taille).to_vec() };
        CredFree(c as *const _);
        String::from_utf8(octets).ok().filter(|s| !s.is_empty())
    }
}

pub fn oublier(box_: &str) {
    effacer(CASE, box_);
    effacer(ANCIENNE_CASE, box_);
}

fn effacer(nom: &str, box_: &str) {
    let cible = case(nom, box_);
    let _ = unsafe { CredDeleteW(PCWSTR(cible.as_ptr()), CRED_TYPE_GENERIC, None) };
}
