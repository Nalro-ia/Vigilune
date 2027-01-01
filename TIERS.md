# Données et logiciels de tiers

## Marques des appareils

`src-tauri/src/constructeurs.txt` (marques des appareils) est tiré du paquet [oui-data](https://www.npmjs.com/package/oui-data), lui-même issu du registre public de l'IEEE. Licence de ce paquet :

```
Copyright (c) silverwind
All rights reserved.

Redistribution and use in source and binary forms, with or without
modification, are permitted provided that the following conditions are met:

1. Redistributions of source code must retain the above copyright notice, this
   list of conditions and the following disclaimer.
2. Redistributions in binary form must reproduce the above copyright notice,
   this list of conditions and the following disclaimer in the documentation
   and/or other materials provided with the distribution.

THIS SOFTWARE IS PROVIDED BY THE COPYRIGHT HOLDERS AND CONTRIBUTORS "AS IS" AND
ANY EXPRESS OR IMPLIED WARRANTIES, INCLUDING, BUT NOT LIMITED TO, THE IMPLIED
WARRANTIES OF MERCHANTABILITY AND FITNESS FOR A PARTICULAR PURPOSE ARE
DISCLAIMED. IN NO EVENT SHALL THE COPYRIGHT OWNER OR CONTRIBUTORS BE LIABLE FOR
ANY DIRECT, INDIRECT, INCIDENTAL, SPECIAL, EXEMPLARY, OR CONSEQUENTIAL DAMAGES
(INCLUDING, BUT NOT LIMITED TO, PROCUREMENT OF SUBSTITUTE GOODS OR SERVICES;
LOSS OF USE, DATA, OR PROFITS; OR BUSINESS INTERRUPTION) HOWEVER CAUSED AND
ON ANY THEORY OF LIABILITY, WHETHER IN CONTRACT, STRICT LIABILITY, OR TORT
(INCLUDING NEGLIGENCE OR OTHERWISE) ARISING IN ANY WAY OUT OF THE USE OF THIS
SOFTWARE, EVEN IF ADVISED OF THE POSSIBILITY OF SUCH DAMAGE.

```

## Terre du globe

`src/globes/nasa-terre-de-nuit.jpg` (la Terre de nuit du globe de l'accueil) est une réduction de l'image [Black Marble 2016](https://science.nasa.gov/earth/earth-observatory/earth-at-night/maps/) de la NASA (NASA Earth Observatory). Son aperçu `src/globes/terre.jpg` en est tiré. Les couleurs de jour sont recréées par Vigilune à partir de cette même image : ce n'est pas une photo de jour. La NASA ne soutient ni ce programme ni son auteur.

## Réseaux dangereux connus

Les listes [Spamhaus DROP](https://www.spamhaus.org/drop/) et [Feodo Tracker](https://feodotracker.abuse.ch/) (abuse.ch) ne sont pas dans ce dépôt : Vigilune les télécharge une fois par jour.

## Logiciels

Les licences des composants Rust et JavaScript inclus dans le programme sont réunies à chaque construction par `outils/licences.mjs`, dans le fichier `licences-tierces.txt` installé à côté de Vigilune.
