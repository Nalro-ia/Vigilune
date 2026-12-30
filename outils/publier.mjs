// Prépare une version à publier : installeur, sa signature, et le petit fichier que lisent les Vigilune installées.
// Usage : npm run publication -- "Ce qui change dans cette version"
// La clé privée reste hors du dépôt, dans .tauri\vigilune.key du dossier personnel. Son mot de passe n'est ni affiché ni enregistré.
import { execFileSync } from "node:child_process";
import { copyFileSync, existsSync, mkdirSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { homedir } from "node:os";
import { join } from "node:path";
import { fileURLToPath } from "node:url";

const ici = fileURLToPath(new URL("..", import.meta.url)).replace(/\\$/, "");
const cle = process.env.VIGILUNE_CLE ?? join(homedir(), ".tauri", "vigilune.key");
const reglages = JSON.parse(readFileSync(join(ici, "src-tauri/tauri.conf.json"), "utf8"));
const { version } = reglages, notes = process.argv.slice(2).join(" ").trim();
const arreter = (m) => { console.error(m); process.exit(1); };
if (!notes) arreter('Dites ce qui change : npm run publication -- "Ce qui change"');
if (!existsSync(cle)) arreter(`Clé de signature introuvable : ${cle}`);
const publique = Buffer.from(reglages.plugins.updater.pubkey, "base64").toString("utf8").split("\n")[1] ?? "";
if (!publique) arreter("La clé publique manque dans src-tauri/tauri.conf.json.");

/** Dans beaucoup de terminaux, Ctrl+V envoie ce caractère au lieu de coller : on lit alors nous-mêmes ce qui est copié. */
const CTRL_V = "\x16";
const copie = () => {
  try {
    return execFileSync("powershell", ["-NoProfile", "-Command", "[Console]::OutputEncoding=[Text.Encoding]::UTF8; Get-Clipboard -Raw"], { encoding: "utf8", stdio: ["ignore", "pipe", "ignore"] }).trim();
  } catch {
    return "";
  }
};

/** Collé ou tapé, le mot de passe ne s'affiche pas. */
function demander(question) {
  if (!process.stdin.isTTY) arreter("Lancez cette commande dans un terminal : elle demande le mot de passe de la clé.");
  process.stdout.write(question);
  process.stdin.setRawMode(true).setEncoding("utf8").resume();
  return new Promise((r) => {
    let mot = "";
    const lire = (t) => {
      // Les terminaux récents entourent un texte collé de deux marques.
      for (const c of t.replace(/\x1b\[20[01]~/g, "")) {
        if (c === "\x03") arreter("\nArrêté.");
        if (c === "\r" || c === "\n") {
          process.stdin.off("data", lire).setRawMode(false).pause();
          process.stdout.write("\n");
          return r(mot);
        }
        if (c === CTRL_V) {
          const colle = copie();
          mot += colle;
          process.stdout.write(`[${colle.length} caractères collés] `);
          continue;
        }
        mot = c === "\b" || c === "\x7f" ? mot.slice(0, -1) : c >= " " ? mot + c : mot;
      }
    };
    process.stdin.on("data", lire);
  });
}

const signer = (fichier, mot) => {
  try {
    execFileSync(process.execPath, [join(ici, "node_modules/@tauri-apps/cli/tauri.js"), "signer", "sign", "--app-version", version, fichier],
      { stdio: "pipe", env: { ...process.env, TAURI_SIGNING_PRIVATE_KEY: undefined, TAURI_SIGNING_PRIVATE_KEY_PATH: cle, TAURI_SIGNING_PRIVATE_KEY_PASSWORD: mot } });
    return readFileSync(`${fichier}.sig`, "utf8").trim();
  } catch {
    return null;
  }
};

// Essayé tout de suite sur un petit fichier : une erreur se voit avant la construction, pas après.
const sortie = join(ici, "publication", version);
mkdirSync(sortie, { recursive: true });
const essai = join(sortie, "essai.txt");
writeFileSync(essai, "essai");
const essayer = (m) => {
  const s = signer(essai, m);
  rmSync(`${essai}.sig`, { force: true });
  return s;
};
let mot = process.env.TAURI_SIGNING_PRIVATE_KEY_PASSWORD, signature = null;
if (mot !== undefined) signature = essayer(mot);
else {
  for (let reste = 5; reste > 0 && !signature; reste--) {
    mot = await demander("Mot de passe de la clé de signature (tapez-le, ou Ctrl+V), puis Entrée : ");
    signature = essayer(mot);
    if (!signature) console.log(`Refusé (${mot.length} caractères reçus). Il faut le mot de passe choisi à la création, pas le contenu du fichier vigilune.key.`);
    // Le même Ctrl+V a pu piéger la création de la clé : son mot de passe serait alors ce caractère invisible, ou rien.
    if (reste === 5 && !signature && (essayer(CTRL_V) || essayer(""))) {
      rmSync(essai, { force: true });
      arreter("La clé a été créée sans le vrai mot de passe : Ctrl+V n'avait pas collé. Il faut la recréer.");
    }
  }
}
rmSync(essai, { force: true });
if (!signature) arreter("Mot de passe refusé : rien n'a été construit.");
// Clé publique et signature portent le même numéro de clé, sinon les Vigilune installées refuseraient tout.
const numero = (ligne) => Buffer.from(ligne, "base64").subarray(2, 10).toString("hex");
if (numero(publique) !== numero(Buffer.from(signature, "base64").toString("utf8").split("\n")[1])) arreter("Cette clé n'est pas celle de Vigilune.");
console.log("Clé acceptée.");

const env = { ...process.env };
delete env.TAURI_SIGNING_PRIVATE_KEY_PASSWORD;
execFileSync(process.execPath, [join(ici, "outils/construire.mjs")], { stdio: "inherit", env });
const nom = `Vigilune_${version}_x64-setup.exe`, setup = join(sortie, nom);
copyFileSync(join(ici, "src-tauri/target/release/bundle/nsis", nom), setup);
const finale = signer(setup, mot);
if (!finale || !Buffer.from(finale, "base64").toString("utf8").includes(`version:${version}`)) arreter("La signature n'indique pas la bonne version : ne publiez pas.");
writeFileSync(join(sortie, "latest.json"), JSON.stringify({
  version, notes, pub_date: new Date().toISOString(),
  platforms: { "windows-x86_64": { signature: finale, url: `https://github.com/Nalro-ia/Vigilune/releases/download/v${version}/${nom}` } },
}, null, 2));
console.log(`\nPrêt dans ${sortie}. À joindre tous les trois à la version v${version} sur GitHub : l'installeur, son .sig et latest.json.`);
