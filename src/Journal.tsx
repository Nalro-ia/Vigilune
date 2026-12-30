import { useEffect, useState, type ReactNode } from "react";
import { ilya, lireJournal, quand, type Etat, type Evenement } from "./coeur";

/** Une longue liste montre ses premières lignes ; le reste s'ouvre à la demande. */
export function Lignes<T>({ de, ligne, max = 5 }: { de: readonly T[]; ligne: (x: T) => ReactNode; max?: number }) {
  const [tout, setTout] = useState(false);
  return (
    <>
      <ul className="liste">{(tout ? de : de.slice(0, max)).map(ligne)}</ul>
      {de.length > max && <button className="suite" aria-expanded={tout} onClick={() => setTout(!tout)}>{tout ? "Réduire" : `Voir les ${de.length}`}</button>}
    </>
  );
}

const heure = (t: number) => new Date(t * 1000).toLocaleTimeString("fr-FR", { hour: "2-digit", minute: "2-digit" });
const complet = (t: number) => new Date(t * 1000).toLocaleString("fr-FR", { dateStyle: "full", timeStyle: "medium" });
/** Minuit, il y a `jours` jours, à l'heure de ce PC. */
const minuit = (t: number, jours = 0) => { const d = new Date(t * 1000); return new Date(d.getFullYear(), d.getMonth(), d.getDate() - jours).getTime() / 1000; };

/** `seul` : hors du journal, la ligne n'est pas rangée sous son jour, elle doit donc le dire. */
export function LigneEvenement({ e, maintenant, fois = 1, seul = false }: { e: Evenement; maintenant: number; fois?: number; seul?: boolean }) {
  const [date, depuis] = [seul ? quand(e.quand, maintenant) : heure(e.quand), ilya(e.quand, maintenant)];
  return (
    <li className={e.niveau}>
      <div className="corps">
        <strong>{e.titre}</strong>
        {fois > 1 && <span className="etiquette" title="Le même événement, plusieurs fois de suite">{fois} fois</span>}
        <p>{e.detail}</p>
      </div>
      <time dateTime={new Date(e.quand * 1000).toISOString()} title={complet(e.quand)}><b>{date}</b>{date !== depuis && <span>{depuis}</span>}</time>
    </li>
  );
}

const PERIODES: [string, number][] = [["Aujourd'hui", 0], ["7 jours", 6], ["30 jours", 29], ["Tout", -1]];
type Groupe = { e: Evenement; fois: number };

/** Les événements rangés par jour, le plus récent d'abord. Un même événement répété à la suite ne prend qu'une ligne. */
function parJour(liste: Evenement[]) {
  const jours = new Map<number, { lignes: Groupe[]; nombre: number; alertes: number }>();
  for (const e of liste) {
    const cle = minuit(e.quand);
    let jour = jours.get(cle);
    if (!jour) jours.set(cle, jour = { lignes: [], nombre: 0, alertes: 0 });
    jour.nombre++;
    if (e.niveau !== "info") jour.alertes++;
    const dernier = jour.lignes.at(-1);
    if (dernier && dernier.e.titre === e.titre && dernier.e.detail === e.detail) dernier.fois++;
    else jour.lignes.push({ e, fois: 1 });
  }
  return [...jours];
}

function nomJour(jour: number, maintenant: number) {
  const d = new Date(jour * 1000), an = d.getFullYear() !== new Date(maintenant * 1000).getFullYear();
  const date = d.toLocaleDateString("fr-FR", { weekday: "long", day: "numeric", month: "long", ...(an && { year: "numeric" }) });
  const proche = jour === minuit(maintenant) ? "Aujourd'hui, " : jour === minuit(maintenant, 1) ? "Hier, " : "";
  return proche ? proche + date : date[0].toUpperCase() + date.slice(1);
}

const pluriel = (n: number, mot: string) => `${n} ${mot}${n > 1 ? "s" : ""}`;

export function Journal({ etat }: { etat: Etat }) {
  const { maintenant } = etat;
  const [periode, setPeriode] = useState(1);
  const [alertes, setAlertes] = useState(false);
  const [mot, setMot] = useState("");
  const [liste, setListe] = useState<Evenement[] | null>(null);
  const [erreur, setErreur] = useState("");
  // Les jours ouverts ou fermés à la main ; les autres suivent la règle ci-dessous.
  const [choix, setChoix] = useState<Record<number, boolean>>({});
  const jours = PERIODES[periode][1], depuis = jours < 0 ? 0 : minuit(maintenant, jours), dernier = etat.evenements[0]?.id ?? 0;
  useEffect(() => {
    let fini = false;
    lireJournal(depuis).then((l) => { if (!fini) { setListe(l); setErreur(""); } }, (e) => fini || setErreur(String(e)));
    return () => { fini = true; };
  }, [depuis, dernier]);
  const cherche = mot.trim().toLowerCase();
  const garde = (liste ?? []).filter((e) => e.quand >= depuis && (!alertes || e.niveau !== "info") && (!cherche || `${e.titre} ${e.detail}`.toLowerCase().includes(cherche)));
  const rangs = parJour(garde);
  const trie = alertes || cherche !== "";
  const regler = (faire: () => void) => { faire(); setChoix({}); };
  return (
    <>
      <div className="filtres">
        {PERIODES.map(([nom], i) => <button key={nom} aria-pressed={periode === i} className={periode === i ? "actif" : ""} onClick={() => regler(() => setPeriode(i))}>{nom}</button>)}
        <span className="separe" />
        <button aria-pressed={alertes} className={alertes ? "actif" : ""} onClick={() => regler(() => setAlertes(!alertes))}>Alertes seulement</button>
        <input type="search" aria-label="Rechercher dans le journal" placeholder="Rechercher dans le journal…" value={mot} onChange={(e) => regler(() => setMot(e.target.value))} />
      </div>
      {erreur && <p className="probleme" role="alert">Le journal ne s'est pas ouvert : {erreur}</p>}
      {liste && !rangs.length && <p className="vide">{cherche ? "Aucun événement ne correspond, sur cette période." : alertes ? "Aucune alerte sur cette période." : "Rien de nouveau sur cette période."}</p>}
      {rangs.map(([jour, { lignes, nombre, alertes: graves }], i) => {
        // Le jour le plus récent est ouvert. Quand on trie ou qu'on cherche, tous le sont.
        const ouvert = choix[jour] ?? (trie || i === 0);
        return (
          <section className="jour" key={jour}>
            <h2>
              <button className="deplier" aria-expanded={ouvert} onClick={() => setChoix({ ...choix, [jour]: !ouvert })}>
                <svg viewBox="0 0 24 24" aria-hidden="true"><path d="m9 6 6 6-6 6" /></svg>
                <strong>{nomJour(jour, maintenant)}</strong>
              </button>
              <span className="nombre">{pluriel(nombre, "événement")}{!alertes && graves > 0 && <>, <b>{pluriel(graves, "alerte")}</b></>}</span>
            </h2>
            {ouvert && <Lignes max={30} de={lignes} ligne={({ e, fois }) => <LigneEvenement key={e.id} e={e} fois={fois} maintenant={maintenant} />} />}
          </section>
        );
      })}
      {(liste?.length ?? 0) >= 5000 && <p className="note">Seuls les 5 000 événements les plus récents sont affichés.</p>}
    </>
  );
}
