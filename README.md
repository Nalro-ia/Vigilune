# Vigilune

<p align="center"><img src="docs/logo.webp" alt="Logo de Vigilune : un croissant de lune autour d'un petit réseau" width="380"></p>

**Le gardien de votre réseau domestique, pour Windows.** Vigilune montre qui est connecté chez vous, surveille les programmes de votre PC, et explique chaque alerte en français simple.

*A home network guardian for Windows (French interface): device map, program monitoring, plain-language alerts.*

![Les appareils de la maison autour de la box, sur la Terre de jour](docs/carte.png)

*Toutes les images viennent du mode démonstration : les noms, adresses et appareils sont inventés.*

[Installer](#installer) · [Avec quelle box ?](#avec-quelle-box-) · [Vie privée](#vie-privée) · [Limites](#limites) · [Développeurs](#pour-les-développeurs) · [Licence](#licence)

## Ce qu'elle fait

### Voir sa maison

- **Carte vivante** : chaque appareil relié à la box, en ligne ou non, et une alerte à chaque nouvel arrivant. Dans une maison très équipée, les noms qui n'ont pas la place se cachent et se lisent au passage de la souris ; ceux des appareils inconnus, en alerte, surveillés ou bloqués restent affichés.
- **Trois globes au choix** : la Terre, un Bouclier ou une Atmosphère. La Terre s'ouvre sur votre région, de jour ou de nuit selon l'heure et le fuseau horaire du PC, sans rien demander à Internet. La lumière court plus vite quand la maison échange davantage avec Internet. Le bouton **Animation** arrête le mouvement.
- **Débit en direct** : ce qui passe par ce PC, chaque seconde, et par toute la maison quand la box le dit. Vigilune lit des compteurs : ce n'est pas un test de vitesse, rien n'est téléchargé.
- **Présence sur 7 jours** : dans la fiche de chaque appareil, les heures où il était là. Un inconnu présent toutes les nuits se voit d'un coup d'œil.
- **« C'est quoi, cet appareil ? »** : marque, nom, indices, et un pas à pas pour le reconnaître. Pour un téléphone, un code à scanner suffit : il dit lui-même qui il est.

### Repérer un problème

- **Examen quotidien** : 40 portes risquées testées sur chaque appareil. Elle frappe, elle n'entre pas, et n'essaie aucun mot de passe.
- **Programmes de ce PC** : lesquels sont joignables, lesquels parlent avec Internet, qui les a lancés, signature vérifiée, conseil pour chacun. Pour une application du Microsoft Store non signée elle-même, Vigilune vérifie la signature de son paquet, puis que le fichier est bien celui d'origine.
- **Portes ouvertes à Internet** : ce que la box laisse entrer, et comment supprimer une règle devenue inutile.
- **Pièges connus** : fausse box (ARP spoofing), second distributeur d'adresses (DHCP), contact avec un réseau dangereux connu.
- **Journal par jour** : aujourd'hui, 7 jours, 30 jours ou tout, avec une recherche et un tri des alertes.

### Agir

- **« Que faire ? » pas à pas** : chaque accès risqué est expliqué dans la fiche de l'appareil, avec les menus à ouvrir, dans l'ordre.
- **Bloquer et débloquer** : un programme par le pare-feu de Windows ; un appareil par la box (Bbox, Freebox ou Livebox). Toujours après votre confirmation.
- **Nouvel appareil = bloqué**, au choix et éteint au départ : la box coupe Internet à chaque nouvel arrivant, jusqu'à ce que vous disiez « C'est à moi ».

### Se faire oublier

- **Fenêtre fermée, la veille continue** près de l'horloge. Elle peut démarrer avec Windows. Réduite dans la barre des tâches, la fenêtre s'endort : le globe n'est plus dessiné.
- **Légère** : fenêtre fermée, la veille prend autour de 1 % d'un cœur du processeur. La carte s'affiche en une à deux secondes ; animée, elle prend 20 à 30 % d'un cœur, moins si vous coupez l'animation (mesuré sur un PC de bureau).
- **Réglée sur votre PC** : Vigilune reconnaît la carte graphique, chronomètre le globe et baisse sa finesse s'il ralentit. Sans carte graphique, le processeur dessine un globe plus léger ; sans aucune 3D, un schéma simple le remplace. Le réglage trouvé se lit dans **Paramètres → Globe de l'accueil**.

<details>
<summary>Ce qui a été mesuré sans carte graphique</summary>

Ces cas sont **simulés** sur un PC de bureau rapide (Core i7-6700K), avec le globe Terre et la maison inventée. Aucun vrai PC modeste n'a encore été essayé : le vôtre peut être plus lent.

| Cas simulé | Processeur, en % d'un cœur | Images par seconde |
|---|---|---|
| Sans carte graphique, un seul cœur | environ 50 % | 3 |
| Sans carte graphique, animation coupée | environ 2 % | image fixe |
| Sans aucune 3D | environ 20 % | schéma simple |

Dans ces trois cas, tous les clics essayés ont ouvert la fiche de l'appareil.

</details>

- **Mises à jour proposées** : au démarrage, puis une fois par jour. Rien ne s'installe sans votre clic, et un installeur qui n'est pas signé avec la clé du projet est refusé.

## En images

| | |
|---|---|
| **Accueil** : ce qui demande votre avis, puis la carte, ici la nuit<br>![Accueil](docs/accueil.png) | **Fiche d'un appareil** : adresse, sécurité, présence<br>![Fiche d'un appareil](docs/fiche.png) |
| **Que faire ?** : les étapes, dans l'ordre<br>![Que faire, pas à pas](docs/conseil.png) | **Appareils** : tout ce qui est branché à la maison<br>![Appareils](docs/appareils.png) |
| **Programmes** : ce que ce PC ouvre ou contacte<br>![Programmes](docs/programmes.png) | **Protection** : ce qui est coupé, ce qui est surveillé<br>![Protection](docs/protection.png) |
| **Ma box** : la porte d'entrée de la maison<br>![Ma box](docs/box.png) | **Journal** : ce qui a changé, jour par jour<br>![Journal](docs/journal.png) |
| **Globe Bouclier**<br>![Le globe Bouclier](docs/bouclier.png) | **Globe Atmosphère**<br>![Le globe Atmosphère](docs/atmosphere.png) |

Le globe se choisit dans **Paramètres → Globe de l'accueil**.

## Installer

1. Téléchargez le fichier **`Vigilune_…_x64-setup.exe`** dans la [dernière version](https://github.com/Nalro-ia/Vigilune/releases/latest).
2. Windows peut afficher « Windows a protégé votre ordinateur » : l'installeur n'est pas signé par un certificat payant. Cliquez sur **Informations complémentaires**, puis **Exécuter quand même**.
3. Le pare-feu de Windows peut demander s'il faut autoriser Vigilune. Chez vous, cochez « Réseaux privés », puis **Autoriser l'accès**. Cela sert à la page « Reconnaître un téléphone », à trouver le nom des appareils et à repérer une fausse box. Si vous annulez, la carte et la surveillance des programmes marchent quand même.
   Windows classe parfois le réseau de la maison en « public » : l'autorisation « privés » n'a alors pas d'effet. Sur un PC fixe, cochez aussi « Réseaux publics ». Sur un portable, passez plutôt votre réseau de maison en « privé » dans les paramètres de Windows.
4. Au premier lancement, répondez à « Êtes-vous chez vous ? ». La première journée est un apprentissage : les appareils trouvés sont ajoutés sans alerte.

Windows 10 ou 11 (64 bits), sans droits d'administrateur. Pour voir une maison inventée, sans rien chercher sur votre réseau, lancez `vigilune.exe --demo`.

### Mettre à jour

- **Depuis la 2.6** : Vigilune propose elle-même la nouvelle version. On peut aussi la chercher dans **Paramètres**.
- **Depuis la 2.5 ou avant** : installez la nouvelle une fois à la main, par-dessus l'ancienne.

Dans les deux cas, votre historique et vos réglages sont gardés. Ce qui change à chaque version est dans la [liste des versions](https://github.com/Nalro-ia/Vigilune/releases).

### Désinstaller

Avant de désinstaller, débloquez ce que vous aviez bloqué : les blocages sont dans la box et dans le pare-feu de Windows, ils resteraient en place.

## Avec quelle box ?

La box se connecte dans **Ma box → Accès de Vigilune à la box**. Sans cet accès, Vigilune fonctionne, mais voit moins de choses et ne peut bloquer aucun appareil.

| | Bbox | Freebox | Livebox 4 et plus | Autres box (SFR…) |
|---|---|---|---|---|
| Appareils, alertes, examen, programmes | oui | oui | oui | oui |
| Portes ouvertes à Internet | toutes | toutes | toutes | celles demandées par UPnP |
| Appareils en veille | oui | oui | oui | non |
| Débit de toute la maison | moyenne par minute | en direct | non | non |
| Qualité du Wi-Fi | oui | non | oui | non |
| Bloquer un appareil | oui | oui | oui | Vigilune explique comment faire |
| Bloquer d'office les nouveaux | oui | oui | oui | non |
| Accès à donner | mot de passe de la box | à accepter sur l'écran de la Freebox | mot de passe de la box | aucun |
| **Essayé sur une vraie box** | **oui** (F@st5688b) | **non**, box simulée | **non**, box simulée | **non** |

Freebox et Livebox sont écrites d'après la [documentation de Free](https://dev.freebox.fr/sdk/os/) et les projets libres [LiveboxMonitor](https://github.com/p-dor/LiveboxMonitor), [livebox](https://github.com/maelvls/livebox) et [sysbus](https://github.com/rene-d/sysbus). Vigilune n'annonce un blocage qu'après l'avoir relu dans la box ; sinon, elle remet tout en place et le dit. Pour les box SFR, aucune façon fiable de bloquer un appareil n'a été trouvée.

Vous avez une de ces box, ou un problème ? Dans Vigilune, ouvrez **Paramètres → Créer un rapport de problème**, puis collez-le dans les [*issues*](https://github.com/Nalro-ia/Vigilune/issues). Ne publiez ni nom, ni adresse MAC, ni mot de passe.

## Vie privée

- Tout reste sur votre PC, dans `%LOCALAPPDATA%\Vigilune`. Aucun compte, aucune statistique envoyée.
- Deux accès à Internet seulement, sans rien envoyer sur vous. La recherche d'une nouvelle version sur GitHub, et le téléchargement quotidien des listes [Spamhaus DROP](https://www.spamhaus.org/drop/) et [Feodo Tracker](https://feodotracker.abuse.ch/). La comparaison se fait sur votre PC.
- Le rapport de problème contient des versions, le modèle de la box, des nombres et les erreurs : ni nom, ni adresse, ni mot de passe, ni liste de vos programmes. Vigilune ne l'envoie pas : vous le relisez, puis vous le partagez vous-même.
- Les heures de présence des appareils disent aussi quand les gens sont là : elles restent sur ce PC et s'effacent après 8 jours.
- L'accès à la box est rangé dans le Gestionnaire d'identification de Windows et ne part que vers elle. La connexion est chiffrée avec une Bbox ou une Freebox ; la Livebox, elle, reçoit son mot de passe sans chiffrement, comme sur sa propre page.
- Sur un réseau inconnu, elle demande d'abord « Êtes-vous chez vous ? ». N'examinez que votre propre réseau.

## Limites

- Ce n'est ni un antivirus, ni une garantie : elle signale, vous décidez.
- « Lancé par » et « Site probable » aident à comprendre une alerte, sans garantir qu'elle est sans danger. Ils manquent parfois : lanceur déjà fermé, ou site que Windows a oublié.
- Elle ne voit pas ce que votre TV ou vos téléphones échangent avec Internet.
- L'empreinte d'un programme sans signature s'affiche pour que vous puissiez la chercher vous-même sur un site d'analyse. Vigilune ne l'envoie pas.
- Une connexion de moins de 2 secondes peut lui échapper.
- L'historique de présence a des trous quand le PC est éteint ou en veille : ils sont montrés comme « pas de relevé », jamais comme une absence. Une absence de moins de 5 minutes n'apparaît pas, et certaines box disent encore présent un appareil parti depuis peu.
- Un téléphone à adresse privée peut revenir comme « nouveau ».
- Un appareil bloqué n'a plus Internet, mais reste joignable dans la maison. S'il change d'adresse MAC, il échappe au blocage.
- Le blocage d'office des nouveaux marche quand le PC est allumé, et un nouvel arrivant garde Internet une minute ou deux, le temps d'être repéré. Un téléphone de la maison qui change d'adresse privée est coupé lui aussi. Après 5 blocages d'office en 24 h, Vigilune prévient sans plus couper. Rien n'est bloqué d'office pendant la première journée, et ce qui a été débloqué n'est jamais recoupé tout seul.
- Les ouvertures IPv6 ne sont pas lues. Un très grand réseau est limité aux 254 adresses voisines du PC.

## Pour les développeurs

Tauri 2, cœur en Rust (`src-tauri/src`), écran en React (`src`), mémoire SQLite.

- Développement : `npm run app`
- Il faut [Node.js](https://nodejs.org), [Rust](https://rustup.rs) et les [outils C++ de Visual Studio](https://v2.tauri.app/start/prerequisites/), puis `npm install`.
- Installeur : `npm run installeur`. Il refuse un programme qui contiendrait un chemin du PC.
- Version à publier : `npm run publication -- "Ce qui change"`. La clé de signature n'est pas dans le dépôt ; une version modifiée doit avoir la sienne, et sa propre adresse dans `tauri.conf.json`.
- Tests : `cargo test` dans `src-tauri`. Avec `-- --ignored`, ils lisent le vrai PC et le vrai réseau.
- Autre dossier de données : variable `VIGILUNE_DATA`.
- Marques des appareils : `npm update oui-data`, puis `node outils/constructeurs.mjs`.

| Fichier | Rôle |
|---|---|
| `appareils.rs`, `presentation.rs` | trouver les appareils (ARP) et leur demander leur nom (UPnP, mDNS) |
| `examen.rs`, `distributeur.rs`, `listes.rs` | portes risquées, DHCP, réseaux dangereux |
| `systeme.rs`, `veille.rs`, `connaissances.rs`, `origine.rs` | programmes du PC, règles d'alerte, explications, qui les a lancés |
| `paquet.rs` | les applications du Store : signature du paquet et empreinte du fichier |
| `maj.rs` | la recherche et l'installation des nouvelles versions |
| `rapport.rs` | le rapport de problème, et le nettoyage de ses messages |
| `main.rs`, `base.rs` | le démarrage, les tâches de fond, la mémoire SQLite |
| `etapes.rs` | les pas à pas de « Que faire ? » |
| `page.rs` | la page qu'un téléphone ouvre pour se présenter |
| `coffre.rs` | l'accès à la box, dans le Gestionnaire d'identification de Windows |
| `boitier.rs` | reconnaît la box et lui parle, quelle que soit sa marque |
| `bbox.rs`, `freebox.rs`, `livebox.rs`, `igd.rs` | la Bbox, la Freebox, la Livebox, les autres (UPnP) |
| `debit.rs` | le débit du PC et de la maison |
| `barrage.rs` | qui bloquer d'office, et les garde-fous |
| `presence.rs` | les heures de présence des appareils |
| `parefeu.rs` | le pare-feu de Windows |
| `demo.rs` | la maison inventée |
| `src/App.tsx`, `src/Journal.tsx`, `src/Debit.tsx`, `src/Presence.tsx` | les pages, le journal, les cadres du débit, l'historique de présence |
| `src/coeur.ts` | les demandes de l'écran au cœur en Rust |
| `src/Carte.tsx`, `src/globe.ts`, `src/globe.worker.ts` | la carte vivante ; le globe (Terre, Bouclier ou Atmosphère) est dessiné à part par la carte graphique, avec une finesse réglée selon sa vitesse, pour ne pas figer la fenêtre |

Pour ajouter une box, `freebox.rs` sert de modèle : lire, prévoir, bloquer, relire pour confirmer, et tout remettre en place.

## Licence

© 2026 Nalro-IA. Le code est visible, mais **Vigilune n'est pas à vendre** : elle est sous licence [PolyForm Noncommercial 1.0.0](LICENSE.md).

- **Permis** : l'utiliser chez soi, lire le code, l'étudier, le modifier et le partager, sans but commercial et en gardant la mention d'auteur.
- **Interdit** : la vendre, l'intégrer à un produit ou à un service payant, s'en servir dans une activité commerciale.

Pour tout autre usage, demandez d'abord l'accord de l'auteur dans les *issues*. Le nom « Vigilune » et son logo ne sont pas cédés. Ce texte est un résumé : seule la licence fait foi.

Données et logiciels de tiers : [TIERS.md](TIERS.md).
