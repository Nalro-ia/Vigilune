// Rassemble les licences des bibliothèques livrées dans le programme : leurs auteurs demandent qu'elles l'accompagnent.
import { execFileSync } from "node:child_process";
import { existsSync, readdirSync, readFileSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
const ici = fileURLToPath(new URL("..", import.meta.url));
const m = JSON.parse(execFileSync("cargo", ["metadata", "--format-version", "1", "--filter-platform", "x86_64-pc-windows-msvc"], { cwd: join(ici, "src-tauri"), maxBuffer: 1 << 28 }));
const noeuds = new Map(m.resolve.nodes.map((n) => [n.id, n]));
const livres = new Set(), file = [m.resolve.root];
while (file.length) {
  const id = file.pop();
  if (livres.has(id)) continue;
  livres.add(id);
  for (const d of noeuds.get(id).deps) if (d.dep_kinds.some((k) => k.kind === null)) file.push(d.pkg);
}
livres.delete(m.resolve.root);
const paquets = m.packages.filter((p) => livres.has(p.id)).map((p) => ({ nom: `${p.name} ${p.version}`, licence: p.license ?? "voir le texte", ou: dirname(p.manifest_path) }));
for (const n of ["react", "react-dom", "scheduler", "@tauri-apps/api"]) {
  const ou = join(ici, "node_modules", n);
  if (!existsSync(ou)) continue;
  const p = JSON.parse(readFileSync(join(ou, "package.json"), "utf8"));
  paquets.push({ nom: `${p.name} ${p.version}`, licence: p.license, ou });
}
const textes = new Map();
for (const p of paquets) {
  for (const f of readdirSync(p.ou, { withFileTypes: true }).filter((f) => f.isFile() && /^(licen[cs]e|copying|notice|copyright)/i.test(f.name))) {
    const t = readFileSync(join(p.ou, f.name), "utf8").replace(/\r/g, "").trim();
    textes.set(t, [...(textes.get(t) ?? []), p.nom]);
  }
}
const sortie = [readFileSync(join(ici, "TIERS.md"), "utf8").replace(/\r/g, "").trim(), "Bibliothèques livrées dans Sentinelle\n\n" + paquets.map((p) => `${p.nom} : ${p.licence}`).sort().join("\n"),
  ...[...textes].map(([t, noms]) => `Pour : ${noms.join(", ")}\n\n${t}`)].join(`\n\n${"=".repeat(80)}\n\n`);
writeFileSync(join(ici, "src-tauri/licences-tierces.txt"), "\ufeff" + sortie.replace(/\n/g, "\r\n"));
console.log(`${paquets.length} bibliothèques, ${textes.size} textes de licence.`);
