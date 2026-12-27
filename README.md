# Sentinelle

**Le gardien de votre réseau domestique, pour Windows.** Sentinelle montre qui est connecté chez vous, surveille les programmes de votre PC, et explique chaque alerte en français simple.

*A home network guardian for Windows (French interface): device map, program monitoring, plain-language alerts.*

![Les appareils de la maison autour de la box](docs/carte.png)

*Toutes les images viennent du mode démonstration : les noms, adresses et appareils sont inventés.*

## Ce qu'elle fait

- **Carte vivante** : chaque appareil relié à la box, en ligne ou non, et une alerte à chaque nouvel arrivant.
- **« C'est quoi, cet appareil ? »** : marque, nom, indices, et un pas à pas pour le reconnaître.
- **Examen quotidien** : 40 portes risquées testées sur chaque appareil. Elle frappe, elle n'entre pas, et n'essaie aucun mot de passe.
- **Programmes de ce PC** : lesquels sont joignables, lesquels parlent avec Internet, signature vérifiée, conseil pour chacun.
- **Pièges connus** : fausse box (ARP spoofing), second distributeur d'adresses (DHCP), contact avec un réseau dangereux connu.
- **Bloquer et débloquer** : un programme par le pare-feu de Windows ; un appareil par la box (Bbox seulement). Toujours après votre confirmation.

| | |
|---|---|
| ![Accueil](docs/accueil.png) | ![Fiche d'un appareil](docs/fiche.png) |
| ![Programmes](docs/programmes.png) | ![Ma box](docs/box.png) |

## Avec quelle box ?

| | Bbox (Bouygues) | Autres box |
|---|---|---|
| Appareils, alertes, examen, programmes | oui | oui |
| Portes ouvertes à Internet | toutes | celles demandées par UPnP, si la box l'accepte |
| Appareils en veille, qualité du Wi-Fi | oui, avec le mot de passe de la box | non |
| Bloquer un appareil | en un clic | Sentinelle explique comment faire dans la box |

Testé en vrai sur une seule box, la Bbox F@st5688b. Le mode « autres box » a été essayé sur cette même box et sur une box simulée. Une Freebox, une Livebox ou une box SFR à tester ? Vos retours sont bienvenus dans les *issues* : ne publiez ni nom, ni adresse MAC, ni mot de passe.

## Vie privée

- Tout reste sur votre PC, dans `%LOCALAPPDATA%\Sentinelle`. Aucun compte, aucune statistique envoyée.
- Seul accès à Internet : le téléchargement quotidien des listes [Spamhaus DROP](https://www.spamhaus.org/drop/) et [Feodo Tracker](https://feodotracker.abuse.ch/). La comparaison se fait sur votre PC.
- Le mot de passe de la box est rangé dans le Gestionnaire d'identification de Windows et ne part que vers elle.
- Sur un réseau inconnu, elle demande d'abord « Êtes-vous chez vous ? ». N'examinez que votre propre réseau.

## Essayer

Il n'y a pas encore d'installeur : il faut la construire. Il vous faut Windows 10 ou 11, [Node.js](https://nodejs.org), [Rust](https://rustup.rs) et les [outils C++ de Visual Studio](https://v2.tauri.app/start/prerequisites/).

```powershell
npm install
npx tauri build --no-bundle
.\src-tauri\target\release\sentinelle.exe
```

Pour voir une maison inventée, sans rien chercher sur votre réseau :

```powershell
.\src-tauri\target\release\sentinelle.exe --demo
```

La première journée est un apprentissage : les appareils trouvés sont ajoutés sans alerte.

## Limites

- Ce n'est ni un antivirus, ni une garantie : elle signale, vous décidez.
- Elle ne voit pas ce que votre TV ou vos téléphones échangent avec Internet.
- Une connexion de moins de 2 secondes peut lui échapper.
- Un téléphone à adresse privée peut revenir comme « nouveau ».
- Un appareil bloqué n'a plus Internet, mais reste joignable dans la maison. S'il change d'adresse MAC, il échappe au blocage.
- Les ouvertures IPv6 ne sont pas lues. Un très grand réseau est limité aux 254 adresses voisines du PC.

## Pour les développeurs

Tauri 2, cœur en Rust (`src-tauri/src`), écran en React (`src`), mémoire SQLite.

- Développement : `npm run app`
- Tests : `cargo test` dans `src-tauri`. Avec `-- --ignored`, ils lisent le vrai PC et le vrai réseau.
- Autre dossier de données : variable `SENTINELLE_DATA`.
- Marques des appareils : `npm update oui-data`, puis `node outils/constructeurs.mjs`.

| Fichier | Rôle |
|---|---|
| `appareils.rs`, `presentation.rs` | trouver les appareils (ARP) et leur demander leur nom (UPnP, mDNS) |
| `examen.rs`, `distributeur.rs`, `listes.rs` | portes risquées, DHCP, réseaux dangereux |
| `systeme.rs`, `veille.rs`, `connaissances.rs` | programmes du PC, règles d'alerte, explications |
| `bbox.rs`, `igd.rs`, `parefeu.rs` | la Bbox, les autres box, le pare-feu de Windows |
| `demo.rs` | la maison inventée |

Pour ajouter une box, `bbox.rs` sert de modèle : lire, prévoir, bloquer, relire pour confirmer, et tout remettre en place.

## Licence

© 2026 Nalro-IA. Le code est visible, mais **Sentinelle n'est pas à vendre** : elle est sous licence [PolyForm Noncommercial 1.0.0](LICENSE.md).

- **Permis** : l'utiliser chez soi, lire le code, l'étudier, le modifier et le partager, sans but commercial et en gardant la mention d'auteur.
- **Interdit** : la vendre, l'intégrer à un produit ou à un service payant, s'en servir dans une activité commerciale.

Pour tout autre usage, demandez d'abord l'accord de l'auteur dans les *issues*. Le nom « Sentinelle » et son logo ne sont pas cédés. Ce texte est un résumé : seule la licence fait foi.

Données de tiers : [TIERS.md](TIERS.md).
