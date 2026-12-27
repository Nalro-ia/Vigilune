//! Le petit dictionnaire : à quoi sert un programme, et que faire. Écrit pour quelqu'un qui ne connaît pas le réseau.

use crate::base::Porte;

struct Fiche {
    noms: &'static [&'static str],
    /// Ce qui prouve que c'est bien lui : début du nom du signataire, ou morceau du chemin.
    preuves: &'static [&'static str],
    quoi: &'static str,
    conseil: &'static str,
}

const NORMAL: &str = "Normal si vous l'utilisez. Vous pouvez l'accepter.";
const WINDOWS: &str = "Fait partie de Windows. Rien à faire.";

const fn f(noms: &'static [&'static str], preuves: &'static [&'static str], quoi: &'static str, conseil: &'static str) -> Fiche {
    Fiche { noms, preuves, quoi, conseil }
}

const FICHES: &[Fiche] = &[
    f(&["cargo", "rustc", "rustup"], &["\\.rustup\\", "\\.cargo\\"], "Outil qui fabrique des programmes écrits en Rust, comme Sentinelle ou vos applications Tauri. Il télécharge des briques de code sur Internet.", "Normal quand vous ou Claude Code fabriquez une application. Vous pouvez l'accepter."),
    f(&["LMS"], &["Intel"], "Service Intel de gestion à distance, prévu pour les ordinateurs d'entreprise. Installé avec les pilotes de la carte mère.", "Inutile à la maison, et une faille sérieuse l'a déjà touché (2017). Ne désinstallez rien : arrêtez et désactivez seulement le service « LMS » dans l'outil Services de Windows, ou bloquez-le ici."),
    f(&["jhi_service"], &["Intel"], "Service de sécurité Intel, installé avec les pilotes de la carte mère.", "Normal. Vous pouvez l'accepter."),
    f(&["QuantumServer", "QuantumENGINE"], &["HARMAN"], "Logiciel de votre casque JBL Quantum (réglage du son et des lumières).", "Normal si vous avez un casque JBL. Sinon, désinstallez JBL QuantumENGINE."),
    f(&["com.docker.backend", "Docker Desktop", "docker"], &["Docker"], "Docker : fait tourner des services isolés, comme les bases de données de vos projets.", "Normal s'il est limité à ce PC. S'il est ouvert au réseau, un de vos projets partage une porte avec toute la maison."),
    f(&["wslrelay", "wslhost", "vmmemWSL"], &["Microsoft"], "Relie Windows à son système Linux intégré, utilisé par Docker.", NORMAL),
    f(&["node"], &["OpenJS", "Node.js", "Anysphere"], "Moteur qui fait tourner des outils et des sites écrits en JavaScript, dont vos projets.", "Normal pendant que vous développez. S'il est ouvert au réseau, vérifiez quel projet tourne."),
    f(&["python", "pythonw"], &["Python Software Foundation", "\\.venv\\", "\\python3", "\\uv\\"], "Moteur qui fait tourner les programmes écrits en Python.", "Normal pendant que vous utilisez un de vos projets. S'il est ouvert au réseau, vérifiez lequel."),
    f(&["ollama", "ollama app"], &["Ollama"], "Ollama : l'intelligence artificielle qui tourne sur ce PC.", NORMAL),
    f(&["LM Studio", "llmster"], &["Element Labs", "LM Studio"], "LM Studio : une intelligence artificielle qui tourne sur ce PC.", NORMAL),
    f(&["claude"], &["Anthropic"], "Claude, l'assistant d'Anthropic (application ou Claude Code).", NORMAL),
    f(&["Cursor"], &["Anysphere"], "Cursor, un éditeur de code avec IA.", NORMAL),
    f(&["Code"], &["Microsoft"], "Visual Studio Code, un éditeur de code.", NORMAL),
    f(&["git", "git-remote-https", "gh"], &["Johannes Schindelin", "GitHub", "\\git\\"], "Git : envoie et récupère le code de vos projets, en général sur GitHub.", NORMAL),
    f(&["curl"], &["Microsoft", "\\git\\"], "Petit outil qui télécharge une page ou un fichier depuis Internet.", "Normal si vous ou un de vos outils venez de télécharger quelque chose."),
    f(&["ffmpeg"], &["\\ffmpeg"], "FFmpeg : convertit et découpe des vidéos.", NORMAL),
    f(&["chrome"], &["Google"], "Le navigateur Google Chrome.", NORMAL),
    f(&["msedge", "msedgewebview2"], &["Microsoft"], "Le navigateur Microsoft Edge, aussi utilisé pour afficher d'autres applications.", NORMAL),
    f(&["firefox"], &["Mozilla"], "Le navigateur Firefox.", NORMAL),
    f(&["Discord"], &["Discord"], "Discord : messagerie et appels.", NORMAL),
    f(&["Spotify"], &["Spotify"], "Spotify : musique.", NORMAL),
    f(&["steam", "steamwebhelper", "steamservice"], &["Valve"], "Steam : boutique et lanceur de jeux.", NORMAL),
    f(&["EpicGamesLauncher", "EpicWebHelper"], &["Epic Games"], "Epic Games : boutique et lanceur de jeux.", NORMAL),
    f(&["Teams", "ms-teams"], &["Microsoft"], "Microsoft Teams : messagerie et réunions.", NORMAL),
    f(&["WhatsApp"], &["WhatsApp", "\\windowsapps\\"], "WhatsApp : messagerie.", NORMAL),
    f(&["OneDrive"], &["Microsoft"], "OneDrive : sauvegarde vos fichiers chez Microsoft.", NORMAL),
    f(&["Obsidian"], &["Dynalist", "Obsidian"], "Obsidian : prise de notes.", NORMAL),
    f(&["NVIDIA Overlay", "NVIDIA App", "NvContainer", "nvcontainer", "NVDisplay.Container"], &["NVIDIA"], "Logiciel de votre carte graphique NVIDIA.", NORMAL),
    f(&["MsMpEng", "NisSrv", "MpDefenderCoreService"], &["Microsoft"], "L'antivirus de Windows.", WINDOWS),
    f(&["svchost"], &["Microsoft"], "Héberge les services de Windows : mises à jour, heure, réseau…", WINDOWS),
    f(&["lsass"], &["Microsoft"], "Gère les mots de passe et les ouvertures de session de Windows.", WINDOWS),
    f(&["services", "wininit"], &["Microsoft"], "Démarre les services de Windows.", WINDOWS),
    f(&["spoolsv"], &["Microsoft"], "Gère les imprimantes.", WINDOWS),
    f(&["vmms", "vmcompute"], &["Microsoft"], "Gère les machines virtuelles de Windows (utilisé par Docker).", WINDOWS),
    f(&["explorer", "SearchHost", "backgroundTaskHost", "StartMenuExperienceHost", "SystemSettings", "smartscreen"], &["Microsoft"], "Le bureau, la recherche ou une tâche de fond de Windows.", WINDOWS),
    f(&["Système Windows"], &["Microsoft"], "Le cœur de Windows : partage de fichiers et d'imprimantes.", WINDOWS),
    f(&["powershell", "pwsh", "cmd", "powershell_ise"], &["Microsoft"], "Fenêtre de commandes de Windows. Elle peut exécuter n'importe quel ordre, c'est pourquoi les pirates s'en servent.", "Normal si vous, Claude Code ou un script venez de l'utiliser. Sinon, ne l'acceptez pas et lancez une analyse antivirus."),
];

/// Un nom de Windows porté par un fichier que Microsoft n'a pas signé : déguisement classique d'un virus.
pub fn deguise_en_windows(programme: &str, editeur: &str) -> bool {
    ["svchost", "lsass", "services", "wininit", "spoolsv", "explorer", "csrss", "winlogon", "smss", "taskhostw", "dllhost", "conhost"]
        .iter()
        .any(|n| n.eq_ignore_ascii_case(programme))
        && !editeur.starts_with("Microsoft")
}

pub fn expliquer(p: &Porte) -> (String, String) {
    let chemin = p.chemin.to_lowercase();
    if let Some(f) = FICHES.iter().find(|f| f.noms.iter().any(|n| n.eq_ignore_ascii_case(&p.programme))) {
        let prouve = p.signature != "alteree"
            && f.preuves.iter().any(|x| if x.starts_with('\\') { chemin.contains(x) } else { p.signature == "valide" && p.editeur.starts_with(x) });
        return if prouve && !crate::veille::dossier_risque(&p.chemin) {
            (f.quoi.into(), f.conseil.into())
        } else {
            (
                "Il porte le nom d'un programme connu, mais ni sa signature ni son dossier ne le confirment.".into(),
                "Ne l'acceptez que si vous savez d'où il vient. Dans le doute, faites analyser le fichier par l'antivirus.".into(),
            )
        };
    }
    let quoi = match (p.description.is_empty(), p.editeur.is_empty()) {
        (false, false) => format!("Se décrit comme « {} », de {}.", p.description, p.editeur),
        (false, true) => format!("Se décrit comme « {} », sans que personne ne le garantisse.", p.description),
        (true, false) => format!("Un programme de {}.", p.editeur),
        (true, true) => "Un programme que Sentinelle ne connaît pas, et qui ne dit pas qui l'a fait.".into(),
    };
    let conseil = if p.signature == "valide" {
        "Son auteur est vérifié. Acceptez-le si vous avez installé ce logiciel."
    } else if ["\\target\\", "\\node_modules\\", "\\.venv\\", "\\venv\\"].iter().any(|d| chemin.contains(d)) {
        "Il est rangé dans un dossier de programmation : sans doute un outil fait maison. Acceptez-le seulement si vous reconnaissez le projet."
    } else {
        "Ne l'acceptez que si vous l'avez installé vous-même. Dans le doute, faites analyser le fichier par l'antivirus."
    };
    (quoi, conseil.into())
}
