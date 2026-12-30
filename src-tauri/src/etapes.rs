//! « Que faire ? », pas à pas, pour chaque porte risquée. Écrit pour quelqu'un qui n'a jamais ouvert ces réglages.

/// L'appareil concerné : son type, et ce qu'on sait de sa marque et de son modèle.
pub struct Cible<'a> {
    pub genre: &'a str,
    pub marque: &'a str,
    pub modele: &'a str,
    pub ip: &'a str,
}

/// Les étapes pour refermer la porte, ou pour la garder sans risque.
pub fn etapes(port: u16, a: &Cible) -> Vec<String> {
    let reglages = format!("Ouvrez les réglages de l'appareil : dans son application, ou en tapant {} dans un navigateur.", a.ip);
    let (reglages, amazon) = (reglages.as_str(), a.marque.to_lowercase().contains("amazon") || a.modele.to_lowercase().contains("fire tv"));
    let choix: &[&str] = match port {
        5555 if amazon => &[
            "Sur la télé, ouvrez « Paramètres » (la roue dentée), puis « Ma Fire TV ».",
            "Ouvrez « Options pour les développeurs ».",
            "Mettez « Débogage ADB » sur « Désactivé ».",
        ],
        5555 if matches!(a.genre, "telephone" | "tablette") => &[
            "Sur l'appareil, ouvrez « Paramètres » et cherchez « Options pour les développeurs », souvent rangé dans « Système ».",
            "Désactivez « Débogage sans fil » et « Débogage USB ».",
        ],
        5555 => &[
            "Sur l'appareil, ouvrez « Paramètres », puis « Système » ou « Préférences relatives à l'appareil ».",
            "Ouvrez « Options pour les développeurs ».",
            "Désactivez « Débogage USB », et « Débogage sans fil » ou « Débogage réseau » s'ils sont là.",
        ],
        22 if a.genre == "ordinateur" => &[
            "Sous Windows : cherchez « Services » dans le menu Démarrer, ouvrez « OpenSSH SSH Server », cliquez sur « Arrêter » et choisissez le démarrage « Désactivé ».",
            "Sur un Mac : Réglages Système, « Général », « Partage », puis coupez « Session à distance ».",
            "Vous vous en servez ? Vérifiez que le mot de passe de l'ordinateur est solide, puis cliquez sur « Accepter ».",
        ],
        22 => &[
            reglages,
            "Cherchez « SSH » ou « Accès à distance ». Coupez-le si vous ne vous en servez pas.",
            "Pas de réglage à ce nom ? Remplacez le mot de passe d'usine par le vôtre et installez la dernière mise à jour.",
            "La porte reste ouverte après cela ? C'est fréquent sur un répéteur ou un serveur de fichiers : cliquez sur « Accepter ».",
        ],
        23 => &[
            reglages,
            "Cherchez « Telnet » et coupez-le.",
            "Pas de réglage à ce nom ? Installez la dernière mise à jour, puis redémarrez l'appareil.",
            "La porte reste ouverte ? Débranchez l'appareil, ou remplacez-le.",
        ],
        2323 => &[
            "Débranchez l'appareil : cette porte est fréquente sur un objet infecté.",
            "Remettez-le aux réglages d'usine, souvent avec un petit bouton à maintenir une dizaine de secondes.",
            "Choisissez un nouveau mot de passe et installez la dernière mise à jour.",
            "La porte revient ? Ne le rebranchez plus.",
        ],
        21 => &[
            reglages,
            "Cherchez « FTP » et coupez-le.",
            "Vous vous en servez ? Choisissez plutôt « SFTP » ou « FTPS » si l'appareil le propose : le mot de passe est alors protégé.",
        ],
        139 | 445 => &[
            "Vérifiez d'abord le type de l'appareil avec « Modifier » : sur un ordinateur, une box ou une imprimante, cette porte est normale.",
            reglages,
            "Cherchez « Partage de fichiers », « SMB » ou « Samba ». Coupez-le si vous ne vous en servez pas.",
        ],
        554 | 34567 | 37777 => &[
            reglages,
            "Remplacez le mot de passe d'usine par un mot de passe à vous.",
            "Installez la dernière mise à jour de la caméra.",
            "C'est fait ? Cliquez sur « Accepter » : la caméra peut avoir besoin de cette porte pour montrer son image.",
        ],
        1883 => &[
            "Trouvez ce qui commande vos objets connectés : une centrale domotique, souvent Home Assistant ou Mosquitto.",
            "Dans ses réglages « MQTT », exigez un nom d'utilisateur et un mot de passe.",
            "C'est fait ? Cliquez sur « Accepter » : vos objets ont besoin de cette porte.",
        ],
        2375 => &[
            "Sur l'ordinateur concerné, ouvrez Docker Desktop, puis « Settings » et « General ».",
            "Décochez « Expose daemon on tcp://localhost:2375 without TLS ».",
            "Validez : Docker redémarre et la porte se ferme.",
        ],
        3306 | 5432 | 6379 | 9200 | 27017 => &[
            "Trouvez le programme qui utilise cette base sur l'appareil : un serveur, un site ou un conteneur Docker.",
            "Dans ses réglages, limitez la base à l'adresse 127.0.0.1 : seul l'appareil lui-même pourra la lire. Avec Docker, retirez le port publié.",
            "Un autre appareil en a besoin ? Protégez-la par un mot de passe solide, puis cliquez sur « Accepter ».",
        ],
        3389 => &[
            "Sur l'ordinateur concerné, ouvrez « Paramètres », « Système », puis « Bureau à distance ».",
            "Désactivez « Bureau à distance ».",
            "Vous vous en servez ? Vérifiez que le mot de passe de session est solide, puis cliquez sur « Accepter ».",
        ],
        5900 => &[
            "Sur l'appareil, cherchez un programme de prise en main à distance : VNC, ou « Partage d'écran » sur un Mac.",
            "Vous ne vous en servez pas ? Coupez-le ou désinstallez-le.",
            "Vous vous en servez ? Mettez un mot de passe solide, puis cliquez sur « Accepter ».",
        ],
        5985 => &[
            "Cette fonction ne sert qu'aux administrateurs. Sur l'ordinateur concerné, cherchez « Services » dans le menu Démarrer.",
            "Ouvrez « Gestion à distance de Windows », cliquez sur « Arrêter » et choisissez le démarrage « Désactivé ».",
            "C'est un ordinateur de travail ? Demandez d'abord à votre entreprise.",
        ],
        7547 => &[
            "L'appareil vient de votre opérateur (box, décodeur, répéteur) ? C'est normal : cliquez sur « Accepter ».",
            "Sinon, installez sa dernière mise à jour, depuis son application ou ses réglages.",
            "Cherchez « TR-069 » ou « CWMP » dans ses réglages, et coupez-le.",
        ],
        11434 => &[
            "Sur l'ordinateur concerné, ouvrez les réglages d'Ollama.",
            "Coupez « Expose Ollama to the network ».",
            "Vous voulez la partager avec la maison ? Cliquez sur « Accepter ».",
        ],
        32764 => &[
            reglages,
            "Installez la dernière mise à jour, puis redémarrez l'appareil.",
            "La porte reste ouverte ? Remplacez l'appareil : cette faille ne se corrige pas autrement.",
        ],
        _ => &[
            reglages,
            "Cherchez cette fonction et coupez-la si vous ne vous en servez pas.",
            "Vous vous en servez ? Mettez un mot de passe solide, puis cliquez sur « Accepter ».",
        ],
    };
    choix.iter().map(|e| e.to_string()).collect()
}
