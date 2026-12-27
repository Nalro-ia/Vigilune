//! Bloquer un programme avec le pare-feu de Windows. Windows demande l'accord de l'utilisateur à chaque fois :
//! une seconde Vigilune, lancée juste pour cela avec les droits d'administrateur, pose ou retire la règle puis se ferme.

use std::collections::HashSet;
use std::os::windows::process::CommandExt;
use std::path::Path;
use std::process::Command;

use windows::core::{w, HRESULT, PCWSTR, PWSTR};
use windows::Win32::Foundation::{CloseHandle, ERROR_CANCELLED, ERROR_SUCCESS};
use windows::Win32::System::Registry::*;
use windows::Win32::System::Threading::{GetExitCodeProcess, WaitForSingleObject, INFINITE};
use windows::Win32::UI::Shell::{ShellExecuteExW, SEE_MASK_NOASYNC, SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW};
use windows::Win32::UI::WindowsAndMessaging::SW_HIDE;

/// Le nom de nos règles : Vigilune ne retire jamais celles des autres.
const NOM: &str = "Vigilune blocage";
/// Le premier nom du programme : ses règles restent reconnues, et se retirent.
const ANCIEN_NOM: &str = "Sentinelle blocage";
pub const OPTION: &str = "--pare-feu";
const SANS_FENETRE: u32 = 0x0800_0000;

fn large(t: &str) -> Vec<u16> {
    t.encode_utf16().chain([0]).collect()
}

/// Couper un morceau de Windows ou Vigilune elle-même casserait le PC ou la protection.
pub fn refuser(chemin: &str) -> Option<&'static str> {
    let c = chemin.to_lowercase();
    let windows = std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".into()).to_lowercase();
    let moi = std::env::current_exe().map(|m| m.display().to_string().to_lowercase()).unwrap_or_default();
    if !Path::new(chemin).is_absolute() || !c.ends_with(".exe") || c.contains(['"', '|', '%', '*', '?']) || c.contains("..") {
        Some("Ce programme n'a pas de fichier connu : le pare-feu ne peut pas le viser.")
    } else if c.starts_with(&format!("{windows}\\")) {
        Some("Ce programme fait partie de Windows : le bloquer pourrait couper Internet à tout le PC.")
    } else if c == moi {
        Some("C'est Vigilune elle-même.")
    } else {
        None
    }
}

/// Le programme visé par une règle de Vigilune, telle que Windows la range dans son registre.
fn lire_regle(regle: &str) -> Option<(String, bool)> {
    let champ = |nom: &str| regle.split('|').find_map(|c| c.strip_prefix(nom));
    ([NOM, ANCIEN_NOM].contains(&champ("Name=")?) && champ("Action=")? == "Block" && champ("Active=")? == "TRUE").then_some(())?;
    Some((champ("App=")?.to_lowercase(), champ("Dir=")? == "In"))
}

/// Les programmes bloqués dans les deux sens, en minuscules. Lisible sans droits particuliers.
pub fn bloques() -> HashSet<String> {
    let (mut entree, mut sortie) = (HashSet::new(), HashSet::new());
    let mut cle = HKEY::default();
    unsafe {
        let chemin = w!(r"SYSTEM\CurrentControlSet\Services\SharedAccess\Parameters\FirewallPolicy\FirewallRules");
        if RegOpenKeyExW(HKEY_LOCAL_MACHINE, chemin, None, KEY_READ, &mut cle) != ERROR_SUCCESS {
            return entree;
        }
        let (mut nom, mut valeur) = (vec![0u16; 16_384], vec![0u8; 65_536]);
        for i in 0.. {
            let (mut n, mut v) = (nom.len() as u32, valeur.len() as u32);
            let code = RegEnumValueW(cle, i, Some(PWSTR(nom.as_mut_ptr())), &mut n, None, None, Some(valeur.as_mut_ptr()), Some(&mut v));
            if code == windows::Win32::Foundation::ERROR_MORE_DATA {
                continue;
            }
            if code != ERROR_SUCCESS {
                break;
            }
            let mots: Vec<u16> = valeur[..v as usize].chunks_exact(2).map(|o| u16::from_le_bytes([o[0], o[1]])).take_while(|m| *m != 0).collect();
            if let Some((programme, entrante)) = lire_regle(&String::from_utf16_lossy(&mots)) {
                if entrante { &mut entree } else { &mut sortie }.insert(programme);
            }
        }
        let _ = RegCloseKey(cle);
    }
    entree.intersection(&sortie).cloned().collect()
}

/// Un pare-feu éteint accepterait la règle sans rien bloquer.
fn allume() -> bool {
    ["StandardProfile", "PublicProfile"].iter().all(|profil| {
        let chemin = large(&format!(r"SYSTEM\CurrentControlSet\Services\SharedAccess\Parameters\FirewallPolicy\{profil}"));
        let (mut valeur, mut taille) = (0u32, 4u32);
        let code = unsafe { RegGetValueW(HKEY_LOCAL_MACHINE, PCWSTR(chemin.as_ptr()), w!("EnableFirewall"), RRF_RT_REG_DWORD, None, Some((&mut valeur as *mut u32).cast()), Some(&mut taille)) };
        code == ERROR_SUCCESS && valeur == 1
    })
}

/// Demande à Windows de lancer l'action avec les droits d'administrateur, et attend la réponse de l'utilisateur.
pub fn demander(chemin: &str, bloquer: bool) -> Result<(), String> {
    if bloquer {
        if let Some(raison) = refuser(chemin) {
            return Err(raison.into());
        }
        if !allume() {
            return Err("Le pare-feu de Windows est éteint : une règle n'aurait aucun effet. Rallumez-le dans Sécurité Windows, puis réessayez.".into());
        }
    }
    let moi = large(&std::env::current_exe().map_err(|e| e.to_string())?.display().to_string());
    let ordre = large(&format!("{OPTION} {} \"{chemin}\"", if bloquer { "bloquer" } else { "debloquer" }));
    let mut info = SHELLEXECUTEINFOW {
        cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_NOCLOSEPROCESS | SEE_MASK_NOASYNC,
        lpVerb: w!("runas"),
        lpFile: PCWSTR(moi.as_ptr()),
        lpParameters: PCWSTR(ordre.as_ptr()),
        nShow: SW_HIDE.0,
        ..Default::default()
    };
    unsafe {
        ShellExecuteExW(&mut info).map_err(|e| {
            if e.code() == HRESULT::from_win32(ERROR_CANCELLED.0) { "Vous avez répondu Non à Windows : rien n'a été changé.".to_string() } else { format!("Windows a refusé : {}", e.message()) }
        })?;
        WaitForSingleObject(info.hProcess, INFINITE);
        let mut code = 1u32;
        let _ = GetExitCodeProcess(info.hProcess, &mut code);
        let _ = CloseHandle(info.hProcess);
    }
    // Seul le registre fait foi.
    if bloques().contains(&chemin.to_lowercase()) == bloquer {
        Ok(())
    } else {
        Err("Windows n'a pas enregistré le changement. Réessayez.".into())
    }
}

/// Le travail de la Vigilune lancée avec les droits d'administrateur. Renvoie le code de fin.
pub fn executer(arguments: &[String]) -> i32 {
    let [action, chemin] = arguments else { return 2 };
    let bloquer = action == "bloquer";
    if (!bloquer && action != "debloquer") || refuser(chemin).is_some_and(|_| bloquer) || chemin.contains('"') {
        return 2;
    }
    let netsh = format!(r"{}\System32\netsh.exe", std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".into()));
    let lancer = |suite: &[String]| {
        Command::new(&netsh).args(["advfirewall", "firewall"]).args(suite).creation_flags(SANS_FENETRE).output().is_ok_and(|r| r.status.success())
    };
    let (nom, programme) = (format!("name={NOM}"), format!("program={chemin}"));
    // « | » et non « || » : les deux noms sont toujours retirés.
    let retire = lancer(&["delete".into(), "rule".into(), nom.clone(), programme.clone()])
        | lancer(&["delete".into(), "rule".into(), format!("name={ANCIEN_NOM}"), programme.clone()]);
    let fait = if bloquer {
        ["in", "out"].iter().all(|sens| {
            lancer(&["add".into(), "rule".into(), nom.clone(), format!("dir={sens}"), "action=block".into(), programme.clone(), "enable=yes".into(), "profile=any".into()])
        })
    } else {
        retire
    };
    i32::from(!fait)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn regles_de_vigilune_seulement() {
        let regle = |nom: &str, action: &str, sens: &str| format!(r"v2.10|Action={action}|Active=TRUE|Dir={sens}|App=C:\Jeux\X.exe|Name={nom}|");
        assert_eq!(lire_regle(&regle(NOM, "Block", "In")), Some((r"c:\jeux\x.exe".into(), true)));
        assert_eq!(lire_regle(&regle(NOM, "Block", "Out")), Some((r"c:\jeux\x.exe".into(), false)));
        assert_eq!(lire_regle(&regle(ANCIEN_NOM, "Block", "In")), Some((r"c:\jeux\x.exe".into(), true)));
        assert_eq!(lire_regle(&regle("Fortnite", "Block", "In")), None);
        assert_eq!(lire_regle(&regle(NOM, "Allow", "In")), None);
        let _ = bloques();
    }

    #[test]
    fn programmes_proteges() {
        assert!(refuser(r"C:\Windows\System32\svchost.exe").is_some());
        assert!(refuser("").is_some() && refuser("Système Windows").is_some());
        assert!(refuser(r"C:\Jeux\..\Windows\System32\svchost.exe").is_some());
        assert!(refuser(&std::env::current_exe().unwrap().display().to_string()).is_some());
        assert!(refuser(r"C:\WindowsApps\x.exe").is_none() && refuser(r"C:\Program Files (x86)\Intel\LMS.exe").is_none());
    }

    #[test]
    fn ordre_malforme() {
        assert_eq!(executer(&[]), 2);
        assert_eq!(executer(&["effacer".into(), r"C:\a.exe".into()]), 2);
        assert_eq!(executer(&["bloquer".into(), r"C:\Windows\explorer.exe".into()]), 2);
    }
}
