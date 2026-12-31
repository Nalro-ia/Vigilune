import { useEffect, useState } from "react";
import { lireDebit, type Debit } from "./coeur";

const SECONDES = 120, MINUTES = 60, HAUT = 40;

function enClair(bits: number): [string, string] {
  const [n, unite] = bits >= 1e9 ? [bits / 1e9, "Gb/s"] : bits >= 1e6 ? [bits / 1e6, "Mb/s"] : [bits / 1e3, "kb/s"];
  return [n.toLocaleString("fr-FR", { maximumFractionDigits: n >= 100 || unite === "kb/s" ? 0 : 1 }), unite];
}
/** Ce qui passe en ce moment, en bits par seconde, pour animer le globe de l'accueil. */
let actuel = 0;
/** L'activité de la maison, de 0,08 (la nuit) à 1 (un gros téléchargement). L'œil juge en ordres de grandeur, pas en Mb/s. */
export function activite() {
  const ordre = Math.log10(Math.max(actuel, 1)), part = (de: number, a: number) => Math.max(0, Math.min(1, (ordre - de) / (a - de)));
  return 0.08 + 0.37 * part(4.7, 6.9) + 0.55 * part(6.9, 8.5);
}
const court = (bits: number) => enClair(bits).join(" ");

function Panneau({ nom, rythme, aide, points, places, barres, ligne }: {
  nom: string; rythme: string; aide: string; points: [number, number][]; places: number; barres?: boolean; ligne?: number;
}) {
  const dernier = points.at(-1);
  const pic = Math.max(0, ...points.flat());
  // Sous 1 Mb/s, on ne grossit pas : trois fois rien ressemblerait à un gros téléchargement.
  const y = (v: number) => HAUT - (v / Math.max(pic, 1e6)) * (HAUT - 2);
  const x = (i: number) => places - points.length + i;
  const trait = (k: 0 | 1) => points.map((p, i) => `${i ? "L" : "M"}${x(i)} ${y(p[k]).toFixed(1)}`).join("");
  return (
    <div className="debit" title={aide}>
      <p className="debit-tete"><b>{nom}</b> <small>{rythme}</small>{ligne ? <span>ligne {court(ligne)}</span> : pic > 0 && <span>pic {court(pic)}</span>}</p>
      {dernier ? (
        <p className="debit-valeurs">
          {([["recu", "↓", "Reçu"], ["envoye", "↑", "Envoyé"]] as const).map(([c, fleche, mot], k) => {
            const [n, unite] = enClair(dernier[k]);
            return <span key={c} className={c} aria-label={`${mot} : ${n} ${unite}`}>{fleche} <b>{n}</b> {unite}</span>;
          })}
        </p>
      ) : <p className="debit-valeurs">Mesure en cours…</p>}
      <svg viewBox={`0 0 ${barres ? places : places - 1} ${HAUT}`} preserveAspectRatio="none" aria-hidden="true">
        {barres ? points.map((p, i) => (
          <g key={i}>
            <rect className="recu" x={x(i) + .1} width=".8" y={y(p[0])} height={HAUT - y(p[0])} />
            <rect className="envoye" x={x(i) + .3} width=".4" y={y(p[1])} height={HAUT - y(p[1])} />
          </g>
        )) : points.length > 1 && (
          <>
            <path className="aire" d={`${trait(0)}V${HAUT}H${x(0)}Z`} />
            <path className="recu" d={trait(0)} />
            <path className="envoye" d={trait(1)} />
          </>
        )}
      </svg>
    </div>
  );
}

/** Ce qui passe en ce moment. Ce n'est pas un test de vitesse : rien n'est téléchargé pour mesurer. */
export function Debits() {
  const [d, setD] = useState<Debit | null>(null);
  useEffect(() => {
    let fini = false;
    const lire = () => document.hidden || lireDebit().then((v) => {
      if (fini) return;
      const maison = v.maison.at(-1), pc = v.pc.at(-1);
      actuel = Math.max(maison ? maison.recu + maison.envoye : 0, pc ? pc[0] + pc[1] : 0);
      setD(v);
    }, () => {});
    lire();
    const horloge = setInterval(lire, 1000);
    document.addEventListener("visibilitychange", lire);
    return () => {
      fini = true;
      clearInterval(horloge);
      document.removeEventListener("visibilitychange", lire);
    };
  }, []);
  // Les deux cadres sont là dès l'ouverture. Avec une box qui ne donne rien, le second n'apparaît pas, même un instant.
  const suivie = d?.suivie ?? null;
  useEffect(() => {
    if (suivie !== null) localStorage.setItem("debit-maison", suivie ? "oui" : "non");
  }, [suivie]);
  const maison = suivie ?? localStorage.getItem("debit-maison") !== "non";
  return (
    <div className="debits">
      <Panneau nom="Ce PC" rythme="en direct" places={SECONDES} points={d?.pc ?? []}
        aide="Ce qui passe par ce PC, chaque seconde, sur les deux dernières minutes. Les échanges avec les autres appareils de la maison comptent aussi." />
      {maison && (
        <Panneau nom="Toute la maison" rythme={!d?.maison.length ? "" : d.par_minute ? "chaque minute" : "en direct"} places={MINUTES} barres ligne={d?.ligne} points={(d?.maison ?? []).map((p) => [p.recu, p.envoye])}
          aide={`Ce qui passe entre votre box et Internet, tous appareils réunis.${d?.par_minute ? " La box ne donne qu'une moyenne par minute : une barre par minute, sur une heure." : ""} C'est ce que la maison utilise, pas la vitesse maximum de la ligne.`} />
      )}
    </div>
  );
}
