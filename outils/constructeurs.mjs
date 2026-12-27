// Fabrique la liste compacte « préfixe MAC → marque » à partir du paquet oui-data (registre IEEE).
import { readFileSync, writeFileSync } from "node:fs";
const donnees = JSON.parse(readFileSync(new URL("../node_modules/oui-data/index.json", import.meta.url), "utf8"));
const lignes = Object.entries(donnees)
  .map(([prefixe, fiche]) => [prefixe.replace(/[^0-9a-f]/gi, "").toUpperCase(), String(fiche).split("\n")[0].trim()])
  .filter(([p, nom]) => p.length >= 6 && nom && nom !== "Private")
  .sort(([a], [b]) => (a < b ? -1 : 1))
  .map(([p, nom]) => `${p}\t${nom.replace(/\t/g, " ")}`);
writeFileSync(new URL("../src-tauri/src/constructeurs.txt", import.meta.url), lignes.join("\n"));
console.log(`${lignes.length} préfixes`);
