//! D'où vient un programme signalé, et quel site il contacte. Tout est lu sur ce PC : rien n'est demandé à Internet.
//! Ces indications aident à comprendre ; elles ne rassurent jamais à elles seules, et ne changent pas le niveau d'une alerte.

use std::collections::{HashMap, HashSet};
use std::net::IpAddr;
use std::path::Path;

use crate::listes::Contact;
use crate::systeme::{self, Processus, Signature, Signatures};
use crate::veille::{self, Observation};

/// Ils ne font que porter les ordres d'un autre : on cherche qui est derrière.
const PORTEURS: [&str; 16] = [
    "cmd.exe", "powershell.exe", "pwsh.exe", "conhost.exe", "openconsole.exe", "wscript.exe", "cscript.exe", "node.exe", "python.exe",
    "pythonw.exe", "py.exe", "bash.exe", "sh.exe", "git.exe", "env.exe", "npm.exe",
];
/// La mémoire de Windows peut arriver un peu après la connexion.
const ESSAIS: u8 = 3;

/// Les parents d'un programme, du plus proche au plus lointain.
fn ancetres(pid: u32, tous: &HashMap<u32, Processus>) -> Vec<u32> {
    let (mut suite, mut ici) = (Vec::new(), pid);
    while let Some(p) = tous.get(&ici) {
        // Windows réutilise les numéros : un « parent » né après son enfant est un autre programme.
        let vrai = tous.get(&p.parent).is_some_and(|q| q.debut <= p.debut);
        if !vrai || p.parent <= 4 || p.parent == pid || suite.contains(&p.parent) || suite.len() == 10 {
            break;
        }
        suite.push(p.parent);
        ici = p.parent;
    }
    suite
}

fn fichier(chemin: &str) -> &str {
    chemin.rsplit('\\').next().unwrap_or("")
}

/// Un outil livré dans un logiciel (« …\cursor\resources\…\node.exe ») : le logiciel lui-même.
fn logiciel_hote(chemin: &str, existe: impl Fn(&str) -> bool) -> Option<String> {
    let place = chemin.to_ascii_lowercase().find("\\resources\\")?;
    let dossier = &chemin[..place];
    Some(format!("{dossier}\\{}.exe", fichier(dossier))).filter(|c| existe(c))
}

/// La phrase à afficher, ou rien si l'origine n'est pas sûre.
fn lancement(programme: &str, parents: &[String], preciser: bool, existe: impl Fn(&str) -> bool, mut signature: impl FnMut(&str) -> Signature) -> String {
    let mut nommer = |chemin: &str| {
        let s = signature(chemin);
        let nom = fichier(chemin);
        let nom = nom.strip_suffix(".exe").or(nom.strip_suffix(".EXE")).unwrap_or(nom);
        let garantie = if preciser && s.etat == "valide" && !s.editeur.is_empty() { format!(" (signé par {})", s.editeur) } else { String::new() };
        match s.etat.as_str() {
            // Ce qu'un fichier dit de lui-même ne vaut que s'il est signé.
            "valide" if !s.description.is_empty() => s.description.chars().take(60).collect::<String>() + &garantie,
            "valide" | "illisible" => format!("{nom}{garantie}"),
            _ => format!("{nom}, un programme sans signature reconnue"),
        }
    };
    let mut porteur: Option<&str> = None;
    for p in parents.iter().filter(|p| !p.is_empty() && !p.eq_ignore_ascii_case(programme)) {
        let (nom, minuscule) = (fichier(p).to_lowercase(), p.to_lowercase());
        let windows = minuscule.get(1..).is_some_and(|c| c.starts_with(":\\windows\\"));
        if windows && nom == "explorer.exe" {
            return match porteur {
                Some(q) => format!("Lancé par {}, ouvert depuis le Bureau, un dossier ou le menu Démarrer.", nommer(q)),
                None => "Lancé depuis le Bureau, un dossier ou le menu Démarrer.".into(),
            };
        }
        if windows && ["services.exe", "svchost.exe", "wininit.exe", "taskeng.exe"].contains(&nom.as_str()) {
            return match porteur {
                Some(q) => format!("Lancé par {}, démarré tout seul par Windows (service ou tâche planifiée).", nommer(q)),
                None => "Démarré tout seul par Windows (service ou tâche planifiée).".into(),
            };
        }
        if !PORTEURS.contains(&nom.as_str()) {
            return format!("Lancé par {}.", nommer(p));
        }
        if let Some(hote) = logiciel_hote(p, &existe) {
            return format!("Lancé par {}.", nommer(&hote));
        }
        porteur = porteur.or(Some(p));
    }
    porteur.map(|q| format!("Lancé par {}.", nommer(q))).unwrap_or_default()
}

/// Plusieurs sites partagent parfois une même adresse : on le dit au lieu de choisir au hasard.
fn nom_du_site(noms: &[String]) -> String {
    match noms {
        [] => String::new(),
        [a] => a.clone(),
        [a, b] => format!("{a} ou {b}"),
        [a, b, ..] => format!("{a}, {b} ou un autre site à la même adresse"),
    }
}

#[derive(Default)]
pub struct Origines {
    lanceurs: HashMap<(u32, String), String>,
    sites: HashMap<IpAddr, String>,
    essais: HashMap<IpAddr, u8>,
}

impl Origines {
    /// Complète ce qui mérite une alerte ; le reste ne coûte rien.
    pub fn completer(&mut self, toutes: &mut Vec<Observation>, contacts: &mut [Contact], lecteurs: &[(String, String)], signatures: &mut Signatures) {
        let mut vues: Vec<&mut Observation> = toutes.iter_mut().filter(|o| veille::evaluer(o).0 != "info").collect();
        let programmes: HashSet<(u32, String)> =
            vues.iter().map(|o| (o.pid, o.chemin.clone())).chain(contacts.iter().map(|c| (c.pid, c.chemin.clone()))).collect();
        self.lanceurs.retain(|cle, _| programmes.contains(cle));
        if programmes.iter().any(|p| !self.lanceurs.contains_key(p)) {
            let tous = systeme::processus();
            for p in programmes {
                if !self.lanceurs.contains_key(&p) {
                    let parents: Vec<String> = ancetres(p.0, &tous).into_iter().map(|n| systeme::chemin_programme(n, lecteurs)).collect();
                    // Pour un outil de commande, la phrase sert aussi de clé à ce qui a été accepté : elle ne change pas.
                    let preciser = !veille::est_outil(&p.1);
                    let phrase = lancement(&p.1, &parents, preciser, |c| Path::new(c).is_file(), |c| signatures.lire(c));
                    self.lanceurs.insert(p, phrase);
                }
            }
        }

        let adresses: HashSet<IpAddr> =
            vues.iter().filter(|o| o.sortie).filter_map(|o| o.adresse.parse().ok()).chain(contacts.iter().map(|c| c.ip)).collect();
        self.essais.retain(|ip, _| adresses.contains(ip));
        self.sites.retain(|ip, _| adresses.contains(ip));
        let cherchees: Vec<IpAddr> =
            adresses.into_iter().filter(|ip| !self.sites.contains_key(ip) && self.essais.get(ip).is_none_or(|n| *n < ESSAIS)).collect();
        if !cherchees.is_empty() {
            let mut connus = systeme::noms_connus(&cherchees);
            for ip in cherchees {
                *self.essais.entry(ip).or_default() += 1;
                if let Some(mut noms) = connus.remove(&ip) {
                    noms.sort();
                    noms.dedup();
                    self.sites.insert(ip, nom_du_site(&noms));
                }
            }
        }

        let lanceur = |pid: u32, chemin: &String| self.lanceurs.get(&(pid, chemin.clone())).cloned().unwrap_or_default();
        for o in &mut vues {
            o.lanceur = lanceur(o.pid, &o.chemin);
            if o.sortie {
                o.site = o.adresse.parse().ok().and_then(|ip: IpAddr| self.sites.get(&ip).cloned()).unwrap_or_default();
            }
        }
        separer(toutes);
        for c in contacts {
            c.lanceur = lanceur(c.pid, &c.chemin);
            c.site = self.sites.get(&c.ip).cloned().unwrap_or_default();
        }
    }
}

/// Une ligne par lanceur pour les outils de commande : accepter PowerShell lancé par un logiciel connu n'accepte pas les autres.
fn separer(vues: &mut Vec<Observation>) {
    for o in vues.iter_mut().filter(|o| o.sortie && !o.lanceur.is_empty() && veille::est_outil(&o.chemin)) {
        o.cle = format!("{}|par|{}", o.cle, o.lanceur);
    }
    vues.sort_by_key(|o| o.pid);
    let mut deja = HashSet::new();
    vues.retain(|o| deja.insert(o.cle.clone()));
}

#[cfg(test)]
mod tests {
    use super::*;

    fn phrase(parents: &[&str]) -> String {
        let parents: Vec<String> = parents.iter().map(|p| p.to_string()).collect();
        lancement(r"C:\Windows\System32\WindowsPowerShell\v1.0\powershell.exe", &parents, false, |c| c == r"C:\P\cursor\cursor.exe", |c| {
            let (etat, description) = if c.contains("faux") { ("absente", "Microsoft Word") } else if c.contains("cursor") { ("valide", "Cursor") } else { ("valide", "") };
            Signature { etat: etat.into(), description: description.into(), ..Default::default() }
        })
    }

    #[test]
    fn qui_a_lance() {
        let explorateur = r"C:\Windows\explorer.exe";
        assert_eq!(phrase(&[r"C:\P\cursor\resources\app\helpers\node.exe"]), "Lancé par Cursor.");
        assert_eq!(phrase(&[r"C:\Windows\System32\cmd.exe", r"C:\P\jeu\jeu.exe", explorateur]), "Lancé par jeu.");
        assert_eq!(phrase(&[explorateur]), "Lancé depuis le Bureau, un dossier ou le menu Démarrer.");
        assert_eq!(phrase(&[r"C:\Windows\System32\cmd.exe", explorateur]), "Lancé par cmd, ouvert depuis le Bureau, un dossier ou le menu Démarrer.");
        assert_eq!(phrase(&[r"C:\Windows\System32\svchost.exe"]), "Démarré tout seul par Windows (service ou tâche planifiée).");
        assert_eq!(phrase(&[]), "", "parent déjà fermé : on ne devine pas");
        // Les déguisements ne prennent pas.
        assert_eq!(phrase(&[r"C:\Users\a\Downloads\faux.exe"]), "Lancé par faux, un programme sans signature reconnue.");
        assert_eq!(phrase(&[r"C:\Users\a\explorer.exe"]), "Lancé par explorer.");
        assert_eq!(phrase(&[r"C:\Autre\resources\node.exe"]), "Lancé par node.");
    }

    #[test]
    fn la_signature_de_qui_a_lance() {
        let dire = |etat: &str| {
            let s = Signature { etat: etat.into(), editeur: "Valve Corp.".into(), description: "Steam".into(), ..Default::default() };
            lancement(r"C:\Jeux\jeu.exe", &[r"C:\P\steam.exe".into()], true, |_| false, |_| s.clone())
        };
        assert_eq!(dire("valide"), "Lancé par Steam (signé par Valve Corp.).");
        assert_eq!(dire("absente"), "Lancé par steam, un programme sans signature reconnue.");
    }

    #[test]
    fn un_script_ne_se_cache_pas_derriere_un_autre() {
        let vue = |chemin: &str, pid: u32, lanceur: &str| {
            let c = systeme::Connexion { udp: false, local: "192.168.1.10".parse().unwrap(), port: 50000, distant: "203.0.113.9".parse().unwrap(), port_distant: 443, etat: systeme::Etat::Etablie, pid };
            Observation { lanceur: lanceur.into(), ..veille::observation(&c, true, chemin.into(), Signature::default()) }
        };
        let (ps, autre) = (r"C:\Windows\System32\WindowsPowerShell\v1.0\powershell.exe", r"C:\P\x.exe");
        let mut vues = vec![vue(ps, 9, "Lancé par Cursor."), vue(ps, 7, "Lancé par Cursor."), vue(ps, 8, "Lancé par faux."), vue(ps, 6, ""), vue(autre, 5, "Lancé par Cursor.")];
        separer(&mut vues);
        assert_eq!(vues.iter().map(|o| o.pid).collect::<Vec<_>>(), [5, 6, 7, 8]);
        assert_eq!((vues[0].cle.as_str(), vues[1].cle.contains("|par|")), (r"sortie|c:\p\x.exe", false));

        let c = crate::base::preparer(rusqlite::Connection::open_in_memory().unwrap()).unwrap();
        let s = HashMap::new();
        veille::enregistrer_portes(&c, &[], &s).unwrap();
        assert_eq!(veille::enregistrer_portes(&c, &vues[2..3], &s).unwrap().len(), 1);
        c.execute("UPDATE portes SET statut = 'autorise'", []).unwrap();
        assert!(veille::enregistrer_portes(&c, &vues[2..3], &s).unwrap().is_empty(), "accepté : silencieux");
        assert_eq!(veille::enregistrer_portes(&c, &vues[2..], &s).unwrap().len(), 1, "un autre lanceur alerte quand même");
    }

    #[test]
    fn numeros_reutilises() {
        let p = |parent, debut| Processus { parent, debut };
        let tous = HashMap::from([(50, p(40, 9)), (40, p(30, 5)), (30, p(20, 3)), (20, p(8, 7)), (60, p(61, 1)), (61, p(60, 1))]);
        assert_eq!(ancetres(50, &tous), [40, 30], "le n° 20 est né après le 30 : ce n'est pas son parent");
        assert_eq!(ancetres(60, &tous), [61], "pas de boucle sans fin");
        assert!(ancetres(99, &tous).is_empty());
    }

    #[test]
    fn adresse_partagee() {
        let n = |l: &[&str]| nom_du_site(&l.iter().map(|s| s.to_string()).collect::<Vec<_>>());
        assert_eq!((n(&[]), n(&["a.fr"]), n(&["a.fr", "b.fr"])), (String::new(), "a.fr".into(), "a.fr ou b.fr".into()));
        assert_eq!(n(&["a.fr", "b.fr", "c.fr"]), "a.fr, b.fr ou un autre site à la même adresse");
    }

    /// Sur ce PC : un vrai PowerShell qui parle avec un vrai site.
    #[test]
    #[ignore]
    fn powershell_en_vrai() {
        let mut enfant = std::process::Command::new("powershell")
            .args(["-NoProfile", "-Command", "$t = New-Object Net.Sockets.TcpClient('example.com', 443); Start-Sleep 12; $t.Close()"])
            .spawn()
            .unwrap();
        let (lecteurs, mut signatures, mut origines) = (systeme::lecteurs(), Signatures::default(), Origines::default());
        let mut vu = None;
        for _ in 0..20 {
            std::thread::sleep(std::time::Duration::from_millis(500));
            let brut = systeme::connexions().unwrap();
            let miennes: Vec<_> = brut.into_iter().filter(|c| c.pid == enfant.id()).collect();
            let mut vues = veille::observer(&miennes, &lecteurs, &mut signatures);
            let debut = std::time::Instant::now();
            origines.completer(&mut vues, &mut Vec::new(), &lecteurs, &mut signatures);
            if let Some(o) = vues.pop().filter(|o| !o.site.is_empty()) {
                vu = Some((o, debut.elapsed()));
                break;
            }
        }
        let _ = enfant.kill();
        let (o, duree) = vu.expect("connexion ou site introuvable");
        println!("{} | {} | {} | {duree:?}", o.lanceur, o.site, o.adresse);
        assert!(o.site.contains("example.com") && o.lanceur.starts_with("Lancé par"));
    }

    /// La lecture répétée ne doit ni planter, ni grossir en mémoire.
    #[test]
    #[ignore]
    fn memoire_dns_repetee() {
        let ip = ["203.0.113.1".parse().unwrap()];
        let debut = std::time::Instant::now();
        for _ in 0..300 {
            systeme::noms_connus(&ip);
        }
        println!("300 lectures : {:?}, {} programmes en marche", debut.elapsed(), systeme::processus().len());
    }
}
