import { useEffect, useState } from "react";
import { lirePresence, type Presence as Releve } from "./coeur";

const JOURS = 7;
type Periode = [debut: number, fin: number];

/** Ce qui tombe dans la journée. Deux périodes qui se touchent n'en font qu'une. */
function morceaux(periodes: Periode[], debut: number, fin: number): Periode[] {
  const jour: Periode[] = [];
  for (const [d, f] of periodes) {
    if (d >= fin || (f <= debut && d < debut)) continue;
    const dernier = jour.at(-1);
    if (dernier && d <= dernier[1]) dernier[1] = Math.max(dernier[1], Math.min(f, fin));
    else jour.push([Math.max(d, debut), Math.min(f, fin)]);
  }
  return jour;
}

const heure = (t: number) => new Date(t * 1000).toLocaleTimeString("fr-FR", { hour: "2-digit", minute: "2-digit" });

/** Quand l'appareil était là, jour par jour. Un creux dit « absent », un vide dit « Vigilune ne regardait pas ». */
export function Presence({ mac, maintenant }: { mac: string; maintenant: number }) {
  const [releve, setReleve] = useState<Releve | null>(null);
  const [erreur, setErreur] = useState("");
  const minute = Math.floor(maintenant / 60);
  useEffect(() => {
    let fini = false;
    lirePresence(mac).then((v) => fini || setReleve(v), (e) => fini || setErreur(String(e)));
    return () => { fini = true; };
  }, [mac, minute]);
  if (erreur) return <p role="alert">{erreur}</p>;
  if (!releve) return <p>Lecture en cours…</p>;

  const ici = new Date(maintenant * 1000);
  const minuit = (n: number) => new Date(ici.getFullYear(), ici.getMonth(), ici.getDate() + n).getTime() / 1000;
  const jours = Array.from({ length: JOURS }, (_, i) => {
    const [debut, fin] = [minuit(i - JOURS + 1), minuit(i - JOURS + 2)];
    const date = new Date(debut * 1000);
    return {
      debut, fin, nom: i === JOURS - 1 ? "Auj." : date.toLocaleDateString("fr-FR", { weekday: "short", day: "numeric" }),
      long: i === JOURS - 1 ? "Aujourd'hui" : date.toLocaleDateString("fr-FR", { weekday: "long", day: "numeric", month: "long" }),
      veille: morceaux(releve.veille, debut, fin), present: morceaux(releve.present, debut, fin),
    };
  });
  const dire = (j: (typeof jours)[number]) =>
    `${j.long} : ${!j.veille.length ? "pas de relevé" : !j.present.length ? "pas vu" : `vu ${j.present.map(([d, f]) => (heure(d) === heure(f) ? `à ${heure(d)}` : `de ${heure(d)} à ${f >= j.fin ? "minuit" : heure(f)}`)).join(", ")}`}`;
  return (
    <>
      <div className="presence" role="list">
        {jours.map((j) => {
          // Un jour de changement d'heure dure 23 ou 25 h : la barre s'y adapte.
          const barre = ([d, f]: Periode, classe: string) => <rect key={classe + d} className={classe} x={((d - j.debut) / (j.fin - j.debut)) * 240} width={Math.max(((f - d) / (j.fin - j.debut)) * 240, 1)} height="10" />;
          return (
            <div key={j.debut} role="listitem" aria-label={dire(j)} title={dire(j)}>
              <span aria-hidden="true">{j.nom}</span>
              <svg viewBox="0 0 240 10" preserveAspectRatio="none" aria-hidden="true">{j.veille.map((p) => barre(p, "veille"))}{j.present.map((p) => barre(p, "present"))}</svg>
            </div>
          );
        })}
        <p className="heures" aria-hidden="true"><span>0 h</span><span>6 h</span><span>12 h</span><span>18 h</span><span>24 h</span></p>
      </div>
      <p className="presence-legende"><span className="present">présent</span><span className="veille">absent</span><span>pas de relevé</span></p>
      {jours.filter((j) => j.veille.length).length < 2 && <p>L'historique se remplit au fil des jours, quand ce PC est allumé.</p>}
    </>
  );
}
