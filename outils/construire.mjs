// Construit la version à distribuer (programme et installeur), sans aucun chemin de ce PC dedans, puis le vérifie.
// Les options passent à « tauri build » : `node outils/construire.mjs --no-bundle` ne fait que le programme.
import { execFileSync } from "node:child_process";
import { readFileSync } from "node:fs";
import { homedir, userInfo } from "node:os";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
const ici = fileURLToPath(new URL("..", import.meta.url)).replace(/\\$/, "");
execFileSync(process.execPath, [join(ici, "outils/licences.mjs")], { stdio: "inherit" });
// Rust écrit sinon le dossier personnel de celui qui construit dans ses messages d'erreur.
const options = [`--remap-path-prefix=${homedir()}=.`, `--remap-path-prefix=${ici}=.`, "-Clink-arg=/PDBALTPATH:%_PDB%"];
const jointes = JSON.stringify({ bundle: { resources: { "licences-tierces.txt": "licences-tierces.txt", "../LICENSE.md": "LICENCE.md" } } });
execFileSync(process.execPath, [join(ici, "node_modules/@tauri-apps/cli/tauri.js"), "build", "--config", jointes, ...process.argv.slice(2)], { cwd: ici, stdio: "inherit", env: { ...process.env, CARGO_ENCODED_RUSTFLAGS: options.join("\x1f") } });
const exe = readFileSync(join(ici, "src-tauri/target/release/sentinelle.exe"));
for (const mot of [userInfo().username, homedir(), ici]) {
  for (const forme of [Buffer.from(mot), Buffer.from(mot, "utf16le"), Buffer.from(mot.replaceAll("\\", "/"))]) {
    if (exe.includes(forme)) throw new Error("Le programme contient un chemin de ce PC : à ne pas distribuer.");
  }
}
console.log("Aucun chemin de ce PC dans le programme.");
