//! Les nouvelles versions de Vigilune, publiées sur GitHub.
//! On lit un petit fichier public, sans rien envoyer. L'installeur n'est accepté que s'il est signé
//! avec la clé du projet, et rien ne s'installe sans un clic.

use std::sync::atomic::Ordering;
use std::time::Duration;

use serde::Serialize;
use serde_json::json;
use tauri::{AppHandle, Emitter, Manager, State};
use tauri_plugin_notification::NotificationExt;
use tauri_plugin_updater::{Update, UpdaterExt};
use windows::core::{w, PCWSTR};
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

use crate::{base, demo, memoire_fenetre, montrer, Partage};
use tauri_plugin_window_state::AppHandleExt;

const TOUS_LES: Duration = Duration::from_secs(24 * 3600);
/// Au démarrage du PC, le Wi-Fi n'est pas toujours prêt.
const REESSAYER: Duration = Duration::from_secs(5 * 60);

#[derive(Clone, Serialize)]
pub struct Nouvelle {
    version: String,
    notes: String,
    /// Installée par l'installeur : elle peut se remplacer. Un simple fichier copié ailleurs, non.
    installee: bool,
}

pub fn installee() -> bool {
    std::env::current_exe().is_ok_and(|c| c.with_file_name("uninstall.exe").is_file())
}

async fn chercher(app: &AppHandle, patience: u64) -> Result<Option<Update>, String> {
    let lecteur = app.updater_builder().timeout(Duration::from_secs(patience)).build().map_err(|e| e.to_string())?;
    lecteur.check().await.map_err(|e| e.to_string())
}

async fn verifier(app: &AppHandle, s: &Partage) -> Result<bool, String> {
    let trouvee = chercher(app, 20).await?.map(|m| Nouvelle {
        version: m.version.clone(),
        notes: m.body.unwrap_or_default().chars().filter(|c| !c.is_control() || *c == '\n').take(600).collect(),
        installee: installee(),
    });
    let existe = trouvee.is_some();
    *s.nouvelle.lock().unwrap_or_else(|e| e.into_inner()) = trouvee;
    let _ = app.emit("maj", ());
    Ok(existe)
}

/// Au démarrage, puis une fois par jour : la veille reste souvent ouverte des semaines.
pub fn boucle(app: AppHandle, s: Partage) {
    std::thread::sleep(Duration::from_secs(2));
    loop {
        let pause = match tauri::async_runtime::block_on(verifier(&app, &s)) {
            Ok(true) => {
                prevenir(&app, &s);
                TOUS_LES
            }
            Ok(false) => TOUS_LES,
            Err(e) => {
                s.retenir(&format!("Recherche de mise à jour : {e}"));
                REESSAYER
            }
        };
        std::thread::sleep(pause);
    }
}

/// Fenêtre fermée, personne ne verrait la proposition : une notification, une seule fois par version.
fn prevenir(app: &AppHandle, s: &Partage) {
    let Some(n) = s.nouvelle.lock().unwrap_or_else(|e| e.into_inner()).clone() else { return };
    let deja = base::reglage(&s.base(), "maj_annoncee").ok().flatten().is_some_and(|v| v == n.version);
    if deja || app.get_webview_window("main").is_some() {
        return;
    }
    let _ = base::regler(&s.base(), "maj_annoncee", &n.version);
    let _ = app.notification().builder().title(format!("Vigilune {} est disponible", n.version)).body("Ouvrez Vigilune pour faire la mise à jour.").show();
}

/// Première ouverture d'une nouvelle version : on le dit, et la fenêtre revient même si la veille était discrète.
fn vient_de_changer(s: &Partage, ici: &str) -> bool {
    let c = s.base();
    let avant = base::reglage(&c, "version").ok().flatten();
    if avant.as_deref() == Some(ici) {
        return false;
    }
    let _ = base::regler(&c, "version", ici);
    if let Some(avant) = avant {
        let _ = base::noter(&c, "info", "vigilune", &format!("Vigilune est passée à la version {ici}"), &format!("Avant : {avant}. Votre historique et vos réglages sont gardés."));
        return true;
    }
    false
}

#[tauri::command]
pub async fn chercher_maj(app: AppHandle, s: State<'_, Partage>) -> Result<bool, String> {
    if s.demo {
        return Err(demo::REFUS.into());
    }
    let s = s.inner().clone();
    verifier(&app, &s).await.map_err(|_| "La recherche n'a pas abouti. Vérifiez votre connexion, puis réessayez.".into())
}

/// Télécharge, vérifie la signature, puis laisse la place à l'installeur, qui relance Vigilune.
#[tauri::command]
pub async fn installer_maj(app: AppHandle, s: State<'_, Partage>) -> Result<(), String> {
    if s.demo {
        return Err(demo::REFUS.into());
    }
    if !installee() {
        return Err("Cette copie n'a pas été installée : téléchargez la nouvelle version depuis GitHub.".into());
    }
    if s.maj_en_cours.swap(true, Ordering::SeqCst) {
        return Err("La mise à jour est déjà en cours.".into());
    }
    let s = s.inner().clone();
    let resultat = telecharger(&app).await;
    // En cas de succès, le programme s'est déjà arrêté pour laisser l'installeur travailler.
    s.maj_en_cours.store(false, Ordering::SeqCst);
    resultat
}

/// Les refus du module de mise à jour sont en anglais : on dit l'essentiel en clair.
fn echec(e: String) -> String {
    let minuscule = e.to_lowercase();
    let pourquoi = if minuscule.contains("sign") {
        "L'installeur reçu ne porte pas la bonne signature : il a été refusé par sécurité."
    } else {
        "Vérifiez votre connexion à Internet, puis réessayez."
    };
    format!("La mise à jour n'a pas pu se faire, et rien n'a changé. {pourquoi}")
}

async fn telecharger(app: &AppHandle) -> Result<(), String> {
    let Some(m) = chercher(app, 900).await.map_err(echec)? else {
        return Err("Vigilune est déjà à jour.".into());
    };
    let (mut recu, mut dernier) = (0u64, 101u64);
    let octets = m
        .download(
            |n, total| {
                recu += n as u64;
                let pour_cent = total.filter(|t| *t > 0).map_or(0, |t| (recu * 100 / t).min(100));
                if pour_cent != dernier {
                    dernier = pour_cent;
                    let _ = app.emit("maj-avancee", json!(pour_cent));
                }
            },
            || {},
        )
        .await
        .map_err(|e| echec(e.to_string()))?;
    let _ = app.save_window_state(memoire_fenetre());
    m.install(octets).map_err(|e| echec(e.to_string()))
}

/// La page des versions, dans le navigateur. L'adresse est fixe : l'interface ne peut pas en choisir une autre.
#[tauri::command]
pub fn page_maj() {
    unsafe {
        ShellExecuteW(None, w!("open"), w!("https://github.com/Nalro-ia/Vigilune/releases/latest"), PCWSTR::null(), PCWSTR::null(), SW_SHOWNORMAL);
    }
}

/// Les pages du projet, dans le navigateur. L'interface choisit un nom, jamais une adresse.
#[tauri::command]
pub fn page_projet(page: &str) {
    let adresse = match page {
        "licence" => w!("https://github.com/Nalro-ia/Vigilune/blob/main/LICENSE.md"),
        "tiers" => w!("https://github.com/Nalro-ia/Vigilune/blob/main/TIERS.md"),
        _ => w!("https://github.com/Nalro-ia/Vigilune"),
    };
    unsafe {
        ShellExecuteW(None, w!("open"), adresse, PCWSTR::null(), PCWSTR::null(), SW_SHOWNORMAL);
    }
}

/// Appelée au démarrage.
pub fn demarrer(app: &AppHandle, s: &Partage) {
    if vient_de_changer(s, &app.package_info().version.to_string()) {
        montrer(app);
    }
    let (a, s) = (app.clone(), s.clone());
    std::thread::spawn(move || boucle(a, s));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn refus_en_clair() {
        assert!(echec("The signature was created with a different key than the one provided".into()).contains("signature"));
        assert!(echec("The update was signed for version 2.6.1 but the update endpoint announced version 9.9.9.".into()).contains("signature"));
        assert!(echec("error sending request".into()).contains("connexion"));
    }
}
