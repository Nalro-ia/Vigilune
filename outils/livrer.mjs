// Copie Sentinelle.exe dans le dossier au-dessus du dépôt, même pendant que l'ancienne version tourne :
// Windows interdit de l'écraser, mais accepte de la déplacer.
import { copyFileSync, existsSync, renameSync } from "node:fs";
import { fileURLToPath } from "node:url";
const chemin = (c) => fileURLToPath(new URL(c, import.meta.url));
const cible = chemin("../../Sentinelle.exe");
if (existsSync(cible)) renameSync(cible, chemin(`../src-tauri/target/ancienne-${Date.now()}.exe`));
copyFileSync(chemin("../src-tauri/target/release/sentinelle.exe"), cible);
console.log("Sentinelle.exe à jour. Si elle tourne : clic droit sur l'icône, Arrêter la veille, puis relancer.");
