import { useCallback, useEffect, useRef, useState, type ReactNode } from "react";
import { listen } from "@tauri-apps/api/event";
import {
  accepterService, bloquerAppareil, bloquerProgramme, chercherMaj, connecterBox, definirAppareil, definirBarrage, definirFoyer, definirPorte, empreinte, enregistrerRapport, examiner, fermerPage, installerMaj, intrusionsLues, invoke, ip, laBox, lireEtat, lireRapport, nomAppareil, oublierBox, pageMaj, pageProblemes, pageProjet, ouverturesLues, ouvrirPage, piste, prevoirBarrage, prevoirBlocage, quand, estRepeteur, sansInternet, scanner, sonder, TYPES, wifi,
  type Appareil, type Etat, type Ouverture, type Porte, type Service,
} from "./coeur";
import { allure, Carte, ICONES } from "./Carte";
import { reglageTrouve, styleChoisi, type Style } from "./globe";
import imageAtmosphere from "./globes/atmosphere.jpg";
import imageBouclier from "./globes/bouclier.jpg";
import imageTerre from "./globes/terre.jpg";
import { Debits } from "./Debit";
import { Journal, Lignes } from "./Journal";
import { Presence } from "./Presence";

type Page = "accueil" | "appareils" | "programmes" | "protection" | "box" | "journal" | "parametres";
type Agir = (action: Promise<unknown>) => void;
type Onglet = "voir" | "reseau" | "internet" | "local";

const EN_LIGNE = 5 * 60;

const PAGES: [Page, string, ReactNode][] = [
  ["accueil", "Accueil", <path d="m3 11.5 9-8 9 8M5.500 9.500V20h13V9.500M10 20v-6h4v6" />],
  ["appareils", "Appareils", <><rect x="2.500" y="4" width="13" height="10" rx="1.500" /><path d="M6 18.500h6M9 14v4.500" /><rect x="15" y="9.500" width="6.500" height="11" rx="1.500" /></>],
  ["programmes", "Programmes", <><rect x="3" y="4" width="18" height="16" rx="2" /><path d="M3 9h18M7 13l2.500 2L7 17M12 17h4" /></>],
  ["protection", "Protection", <path d="M12 2.800 4.500 5.500v6c0 4.700 3 8 7.500 9.700 4.500-1.700 7.500-5 7.500-9.700v-6ZM8.700 12l2.300 2.300 4.300-4.600" />],
  ["box", "Ma box", <><rect x="3" y="13" width="18" height="7" rx="2" /><path d="M7 16.500h.01M10.500 16.500h.01M8.500 9.500a5 5 0 0 1 7 0M6 6.500a9 9 0 0 1 12 0" /></>],
  ["journal", "Journal", <path d="M8 6h12M8 12h12M8 18h12M4 6h.01M4 12h.01M4 18h.01" />],
  ["parametres", "Paramètres", <path d="M4 7h9M17 7h3M4 17h3M11 17h9M15 4.500v5M9 14.500v5" />],
];

export default function App() {
  const [etat, setEtat] = useState<Etat | null>(null);
  const [page, setPage] = useState<Page>("accueil");
  const [erreur, setErreur] = useState("");
  /** Une lecture ratée s'oublie dès que la suivante réussit. */
  const [lecture, setLecture] = useState("");
  const [onglet, setOnglet] = useState<Onglet | null>(null);
  const [plusTard, setPlusTard] = useState("");
  const contenu = useRef<HTMLElement>(null);
  // Chaque page s'ouvre par le haut.
  useEffect(() => { contenu.current?.scrollTo(0, 0); }, [page]);

  const charger = useCallback(() => {
    lireEtat().then((e) => { setEtat(e); setLecture(""); }, (e) => setLecture(String(e)));
  }, []);
  useEffect(() => {
    charger();
    const horloge = setInterval(() => document.hidden || charger(), 5000);
    document.addEventListener("visibilitychange", charger);
    const arret = listen("maj", charger);
    return () => {
      clearInterval(horloge);
      document.removeEventListener("visibilitychange", charger);
      arret.then((f) => f());
    };
  }, [charger]);

  const agir: Agir = (action) => {
    setErreur("");
    action.then(charger, (e) => setErreur(String(e)));
  };

  if (!etat) return <main className="attente">{lecture || "Vigilune démarre…"}</main>;

  const aVoir = portesAVoir(etat);
  const portesBox = etat.ouvertures.filter((o) => o.nouveau).length;
  const traiter = aTraiter(etat, aVoir), veille = etat.maintenant - etat.dernier_passage < 15;
  /** Ce qui attend l'utilisateur sur chaque page. L'accueil les réunit. */
  const attente: Partial<Record<Page, [number, string]>> = {
    accueil: [traiter.nombre, "à traiter"],
    appareils: [traiter.nouveaux.length + traiter.services.length, "à vérifier"],
    programmes: [traiter.actifs.length, "à vérifier"],
    protection: [Number(etat.barrage && !etat.box.connectee), "blocage en panne"],
    box: [portesBox, "nouvelles portes"],
  };
  const probleme = erreur || lecture || etat.erreur;

  return (
    <div className="cadre">
      <nav aria-label="Pages">
        <div className={`marque ${etat.niveau}`}>
          <Lune />
          <span>Vigilune</span>
        </div>
        {PAGES.map(([cle, nom, icone]) => {
          const [n, quoi] = attente[cle] ?? [0, ""];
          return (
            <button key={cle} className={`${cle} ${page === cle ? "actif" : ""}`} aria-current={page === cle ? "page" : undefined} onClick={() => setPage(cle)}>
              <svg viewBox="0 0 24 24" aria-hidden="true">{icone}</svg>
              <span>{nom}</span>
              {n > 0 && <span className={`pastille ${cle === "accueil" ? etat.niveau : ""}`} title={`${n} ${quoi}`}>{n}</span>}
            </button>
          );
        })}
        <footer className="pied">
          <p className="veille" title="Fermer la fenêtre ne l'arrête pas : Vigilune continue près de l'horloge."><span className={`voyant ${veille ? "allume" : ""}`} /><b>{veille ? "Veille active" : "Veille en attente"}</b></p>
          {etat.demo && <p>Données inventées</p>}
          {etat.nouvelle ? <button className="lien maj" onClick={() => setPlusTard("")}>Version {etat.nouvelle.version} disponible</button> : <p>Version {etat.version}</p>}
          <p>© 2026 Nalro-IA</p>
          <p><button className="lien" onClick={() => agir(pageProjet("licence"))}>Licence</button> · <button className="lien" onClick={() => agir(pageProjet("projet"))}>GitHub</button></p>
        </footer>
      </nav>
      <main ref={contenu}>
        {probleme && <p className="probleme" role="alert">{probleme} {page !== "parametres" && <button className="lien" onClick={() => setPage("parametres")}>Signaler ce problème</button>}</p>}
        {etat.nouvelle && etat.nouvelle.version !== plusTard && <MiseAJour {...etat.nouvelle} plusTard={() => setPlusTard(etat.nouvelle!.version)} />}
        {page === "accueil" && (
          <>
            {etat.ailleurs && <Foyer {...etat.ailleurs} agir={agir} />}
            <Accueil etat={etat} traiter={traiter} agir={agir} aller={setPage} programmes={(o) => { setOnglet(o); setPage("programmes"); }} />
          </>
        )}
        {page === "appareils" && <Appareils etat={etat} agir={agir} />}
        {page === "programmes" && <Programmes etat={etat} aVoir={aVoir} agir={agir} onglet={onglet} setOnglet={setOnglet} />}
        {page === "protection" && <Protection etat={etat} agir={agir} aller={setPage} />}
        {page === "box" && <MaBox etat={etat} agir={agir} />}
        {page === "journal" && <><Titre note="Tout ce qui a changé, jour par jour. Rien n'est oublié quand Vigilune s'arrête.">Journal</Titre><Journal etat={etat} /></>}
        {page === "parametres" && <Parametres etat={etat} setErreur={setErreur} />}
      </main>
    </div>
  );
}

/** Une nouvelle version est publiée. « Plus tard » la cache jusqu'au prochain démarrage. */
function MiseAJour({ version, notes, installee, plusTard }: { version: string; notes: string; installee: boolean; plusTard: () => void }) {
  const [avancee, setAvancee] = useState<number | null>(null);
  const [refus, setRefus] = useState("");
  useEffect(() => {
    const ecoute = listen<number>("maj-avancee", (e) => setAvancee(e.payload));
    return () => void ecoute.then((f) => f());
  }, []);
  const installer = () => {
    setRefus("");
    setAvancee(0);
    installerMaj().catch((e) => { setRefus(String(e)); setAvancee(null); });
  };
  return (
    <section className="foyer nouvelle" aria-label="Mise à jour">
      <div>
        <h2>Vigilune {version} est disponible</h2>
        {notes && <p className="notes">{notes}</p>}
        <p role="status">{avancee !== null ? (avancee < 100 ? `Téléchargement… ${avancee} %` : "Installation… Vigilune va se fermer, puis revenir toute seule.")
          : installee ? "Vigilune se ferme quelques secondes, puis revient. Votre historique et vos réglages sont gardés."
          : "Cette copie n'a pas été installée avec l'installeur : elle ne peut pas se remplacer seule. Téléchargez la nouvelle version sur GitHub."}</p>
        {refus && <p className="probleme" role="alert">{refus}</p>}
      </div>
      {avancee === null && (
        <div className="actions">
          <button onClick={plusTard}>Plus tard</button>
          {installee ? <button className="principal" onClick={installer}>Mettre à jour</button> : <button className="principal" onClick={() => pageMaj()}>Ouvrir la page</button>}
        </div>
      )}
    </section>
  );
}

/** Dans les Paramètres : la version en place, et de quoi chercher tout de suite. */
function Version({ etat }: { etat: Etat }) {
  const [reponse, setReponse] = useState("");
  const [attente, setAttente] = useState(false);
  const chercher = () => {
    setAttente(true);
    setReponse("");
    chercherMaj().then((oui) => setReponse(oui ? "Une nouvelle version est disponible : elle est proposée en haut de la page." : "Vous avez la dernière version."), (e) => setReponse(String(e))).finally(() => setAttente(false));
  };
  return (
    <Bloc dessin={DESSINS.maj} titre="Mises à jour" statut={etat.nouvelle ? `${etat.nouvelle.version} disponible` : `Version ${etat.version}`} note="Au démarrage, puis une fois par jour, Vigilune regarde sur GitHub si une nouvelle version existe.">
      <p>Elle n'envoie rien sur vous, et n'installe rien sans votre clic.</p>
      <button disabled={attente || etat.demo} onClick={chercher}>{attente ? "Recherche…" : "Chercher maintenant"}</button>
      {reponse && <p role="status">{reponse}</p>}
    </Bloc>
  );
}

/** Un rapport à relire puis à partager soi-même : Vigilune n'envoie rien. */
function Rapport() {
  const [releve, setReleve] = useState("");
  const [recit, setRecit] = useState("");
  const [suite, setSuite] = useState("");
  const [refus, setRefus] = useState("");
  const dire = (action: Promise<unknown>, reussi: (r: unknown) => string) => {
    setSuite("");
    setRefus("");
    action.then((r) => setSuite(reussi(r)), (e) => setRefus(String(e)));
  };
  const creer = () => {
    setSuite("");
    setRefus("");
    lireRapport().then(setReleve, (e) => setRefus(String(e)));
  };
  const texte = `Ce qui s'est passé : ${recit.trim() || "(à compléter)"}\n\n${releve}`;
  return (
    <Bloc classe={`rapport ${releve ? "large" : ""}`} dessin={DESSINS.aide} titre="Un problème ?" note="Vigilune prépare un rapport pour aider à le corriger : versions, modèle de la box, nombres et erreurs.">
      <p>Il ne contient ni nom, ni adresse, ni mot de passe, ni liste de vos programmes. Rien n'est envoyé : vous le relisez, puis vous le partagez.</p>
      {!releve ? <button onClick={creer}>Créer un rapport de problème</button> : (
        <>
          <label>Que s'est-il passé ? <small>Évitez les noms de personnes et les mots de passe : ce que vous écrivez ici n'est pas nettoyé.</small>
            <textarea rows={3} maxLength={1500} value={recit} onChange={(e) => setRecit(e.target.value)} placeholder="Exemple : ma box s'affiche avec un mauvais nom." />
          </label>
          <p>Voici exactement ce que vous partagerez :</p>
          <pre tabIndex={0} aria-label="Rapport">{texte}</pre>
          <div className="commandes">
            <button className="principal" onClick={() => dire(navigator.clipboard.writeText(texte).catch(() => { throw "La copie n'a pas marché : enregistrez plutôt le rapport."; }), () => "Rapport copié : collez-le où vous voulez.")}>Copier</button>
            <button onClick={() => dire(enregistrerRapport(texte), (nom) => `Enregistré dans vos téléchargements : ${nom}`)}>Enregistrer</button>
            <button onClick={() => dire(pageProblemes(), () => "Page ouverte dans votre navigateur. Elle est publique et demande un compte GitHub : collez-y le rapport.")}>Ouvrir la page des problèmes</button>
            <button onClick={creer}>Actualiser</button>
          </div>
        </>
      )}
      {suite && <p role="status">{suite}</p>}
      {refus && <p className="probleme" role="alert">{refus}</p>}
    </Bloc>
  );
}

/** Un réseau inconnu n'est jamais fouillé sans un oui : on peut être à l'hôtel ou au travail. */
function Foyer({ nom, refuse, agir }: { nom: string; refuse: boolean; agir: Agir }) {
  const reseau = nom ? `« ${nom} »` : "ce réseau";
  return (
    <section className="foyer">
      <div>
        <h2>{refuse ? "Ce réseau n'est pas surveillé" : "Êtes-vous chez vous ?"}</h2>
        <p>{refuse ? `Vous avez dit que ${reseau} n'est pas le vôtre. Les programmes de ce PC restent surveillés.`
          : `Ce PC est relié à ${reseau}. Si c'est votre réseau, Vigilune va y chercher les appareils et examiner leurs portes. Au travail ou à l'hôtel, répondez non.`}</p>
      </div>
      <div className="actions">
        {!refuse && <button onClick={() => agir(definirFoyer(false))}>Non</button>}
        <button className="principal" onClick={() => agir(definirFoyer(true))}>{refuse ? "Finalement, c'est chez moi" : "Oui, c'est chez moi"}</button>
      </div>
    </section>
  );
}

const ORDRE = { critique: 0, attention: 1, info: 2 };

/** Une ligne par programme : le même peut ouvrir plusieurs portes. */
function portesAVoir(e: Etat): Porte[][] {
  const groupes = new Map<string, Porte[]>();
  for (const p of e.portes) {
    if (p.statut !== "a_verifier" || p.niveau === "info" || p.bloque || !(p.ouverte || p.derniere_vue > e.maintenant - 86400)) continue;
    // Un outil de commande a une ligne par lanceur (voir origine.rs).
    const cle = (p.chemin.toLowerCase() || p.programme) + (p.cle.includes("|par|") ? p.lanceur : "");
    groupes.set(cle, [...(groupes.get(cle) ?? []), p]);
  }
  const rang = (g: Porte[]) => (enAlerte(g) ? ORDRE[g[0].niveau] : 3);
  return [...groupes.values()]
    .map((g) => g.sort((a, b) => ORDRE[a.niveau] - ORDRE[b.niveau] || Number(b.ouverte) - Number(a.ouverte) || a.port - b.port))
    .sort((a, b) => rang(a) - rang(b) || Number(b[0].exposee) - Number(a[0].exposee) || a[0].programme.localeCompare(b[0].programme));
}
/** Un programme arrêté n'est plus un danger, sauf s'il était grave : il a pu agir avant. */
const enAlerte = (g: Porte[]) => g.some((p) => p.ouverte || p.niveau === "critique");

const servicesAVoir = (e: Etat) => e.services
  .filter((s) => !s.accepte && s.niveau !== "info" && !e.appareils.some((a) => a.mac === s.mac && a.bloque))
  .sort((a, b) => ORDRE[a.niveau] - ORDRE[b.niveau]);

/** Tout ce qui attend une décision, quelle que soit la page d'où cela vient. */
function aTraiter(etat: Etat, aVoir: Porte[][]) {
  const actifs = aVoir.filter(enAlerte), graves = actifs.filter((g) => g[0].niveau === "critique");
  const nouveaux = etat.appareils.filter((a) => a.nouveau && (!a.bloque || a.auto));
  const intrusions = etat.evenements.filter((e) => e.categorie === "intrusion" && e.id > etat.intrusions_lues);
  const services = servicesAVoir(etat), portesBox = etat.ouvertures.filter((o) => o.nouveau).length;
  return { actifs, graves, nouveaux, intrusions, services, portesBox, nombre: actifs.length + nouveaux.length + intrusions.length + services.length + portesBox };
}

const present = (e: Etat, a: Appareil) => a.derniere_vue > e.maintenant - EN_LIGNE;

/** Le logo, en plus simple. Son centre prend la couleur du moment : bleu, orange ou rouge. */
function Lune() {
  return (
    <svg className="lune" viewBox="293 135 656 656" aria-hidden="true">
      <defs>
        <linearGradient id="lune" gradientUnits="userSpaceOnUse" x1="400" y1="200" x2="800" y2="740">
          <stop offset="0" stopColor="#a8e6ff" /><stop offset=".55" stopColor="#5a8bff" /><stop offset="1" stopColor="#b65cff" />
        </linearGradient>
      </defs>
      <path d="M828 209A318 318 0 1 0 939 525A264 264 0 1 1 828 209Z" fill="url(#lune)" />
      <path d="M695 458 559 340M695 458 838 359M695 458 713 623" stroke="#4aa8ff" strokeWidth="26" />
      <g fill="#eaf4ff"><circle cx="559" cy="340" r="40" /><circle cx="838" cy="359" r="40" /><circle cx="713" cy="623" r="40" /></g>
      <circle className="coeur" cx="695" cy="458" r="80" />
    </svg>
  );
}

function Titre({ children, note, action }: { children: ReactNode; note?: ReactNode; action?: ReactNode }) {
  return (
    <header className="titre">
      <div>
        <h1>{children}</h1>
        {note && <p>{note}</p>}
      </div>
      {action}
    </header>
  );
}

const DESSINS = {
  globe: <><circle cx="12" cy="12" r="8.5" /><path d="M3.5 12h17M12 3.500c3 2.500 3.500 5.500 3.500 8.500s-.5 6-3.500 8.500c-3-2.500-3.500-5.500-3.500-8.500s.5-6 3.500-8.500Z" /></>,
  arrivee: <><rect x="4" y="3" width="10" height="18" rx="2" /><path d="M8 17.500h2M18.500 8v8M14.800 12h7.400" /></>,
  coupe: <><circle cx="12" cy="12" r="9" /><path d="m5.700 5.700 12.600 12.600" /></>,
  veille: <><path d="M2.500 12S6 5.500 12 5.500 21.500 12 21.500 12 18 18.500 12 18.500 2.500 12 2.500 12Z" /><circle cx="12" cy="12" r="2.800" /></>,
  porte: <path d="M5 21V4.500A1.500 1.500 0 0 1 6.500 3h11A1.500 1.500 0 0 1 19 4.500V21M3 21h18M15 12h.01" />,
  regle: <path d="M9 6h11M9 12h11M9 18h11M4.500 6h.01M4.500 12h.01M4.500 18h.01" />,
  cle: <><circle cx="8" cy="15.500" r="4.500" /><path d="m11.300 12.200 8.200-8.200M16 7.500l3 3" /></>,
  marche: <path d="M12 3v9M6.500 7a8 8 0 1 0 11 0" />,
  maj: <path d="M12 3v12M7 10.500l5 5 5-5M4 20h16" />,
  aide: <><circle cx="12" cy="12" r="9" /><path d="M9.700 9.500a2.400 2.400 0 1 1 3.300 2.300c-.7.300-1 .800-1 1.500M12 16.500h.01" /></>,
  donnees: <><rect x="5" y="10.500" width="14" height="10" rx="2" /><path d="M8 10.500V7.500a4 4 0 0 1 8 0v3M12 14.500v2" /></>,
  propos: <><circle cx="12" cy="12" r="9" /><path d="M12 11v5.500M12 7.500h.01" /></>,
};

/** Un cadre par sujet : ce que c'est, où ça en est, et de quoi agir. `bon` colore l'état. */
function Bloc({ dessin, titre, note, statut, bon = false, action, classe = "", children }: { dessin: ReactNode; titre: ReactNode; note?: ReactNode; statut?: string; bon?: boolean; action?: ReactNode; classe?: string; children?: ReactNode }) {
  return (
    <section className={`bloc ${classe}`}>
      <header>
        <span className="medaillon"><svg viewBox="0 0 24 24" aria-hidden="true">{dessin}</svg></span>
        <div>
          <h2>{titre}{statut && <span className={`etat ${bon ? "bon" : ""}`}>{statut}</span>}</h2>
          {note && <p>{note}</p>}
        </div>
        {action}
      </header>
      {children}
    </section>
  );
}

/** Le nom d'une ligne : un clic montre ou cache ses détails. */
function Deplier({ nom, ouvert, changer }: { nom: string; ouvert: boolean; changer: (o: boolean) => void }) {
  return (
    <button className="deplier" aria-expanded={ouvert} title={ouvert ? "Cacher les détails" : "Voir les détails"} onClick={() => changer(!ouvert)}>
      <svg viewBox="0 0 24 24" aria-hidden="true"><path d="m9 6 6 6-6 6" /></svg>
      <strong>{nom}</strong>
    </button>
  );
}

function BoutonScan({ etat, agir, texte = "Chercher maintenant" }: { etat: Etat; agir: Agir; texte?: string }) {
  return (
    <button className="principal" disabled={etat.scan_en_cours} onClick={() => agir(scanner())}>
      {etat.scan_en_cours ? "Recherche en cours…" : texte}
    </button>
  );
}

function Accueil({ etat, traiter, agir, aller, programmes }: { etat: Etat; traiter: ReturnType<typeof aTraiter>; agir: Agir; aller: (p: Page) => void; programmes: (o: Onglet) => void }) {
  const { actifs, graves, nouveaux, intrusions, services, portesBox } = traiter;
  const autres = actifs.length - graves.length;
  const enLigne = etat.appareils.filter((a) => present(etat, a)), bloques = etat.appareils.filter((a) => a.bloque);
  const aIdentifier = etat.appareils.filter((a) => a.statut === "a_identifier");
  const exposees = etat.portes.filter((p) => p.ouverte && p.exposee && p.sens === "ecoute").length;
  const premiere = (!etat.dernier_passage || (etat.reseau !== "" && !etat.dernier_scan)) && etat.niveau === "calme";
  const compter = (n: number, un: string, plusieurs: string) => (n ? [`${n} ${n > 1 ? plusieurs : un}`] : []);
  const points = [
    ...compter(intrusions.length, "alerte réseau", "alertes réseau"),
    ...compter(nouveaux.length, "nouvel appareil", "nouveaux appareils"),
    ...compter(portesBox, "porte ouverte dans la box", "portes ouvertes dans la box"),
    ...compter(services.length, "porte à vérifier sur vos appareils", "portes à vérifier sur vos appareils"),
    ...compter(actifs.length, "programme à vérifier", "programmes à vérifier"),
  ];
  const [titre, detail] = premiere ? ["Première vérification en cours…", "Le résultat arrive dans quelques secondes."] : {
    calme: ["Tout est calme", "Rien d'inhabituel sur ce PC ni parmi les appareils de la maison."],
    attention: ["Quelques points à regarder", `${points.join(", ")}. Ce n'est pas forcément une intrusion.`],
    critique: ["Alerte importante", `À vérifier maintenant : ${points.join(", ")}.`],
  }[etat.niveau];

  const apprend = etat.fin_apprentissage > etat.maintenant;
  const [choisi, setChoisi] = useState("");
  // Un bouton plutôt que le réglage de Windows : celui-ci est souvent coupé pour alléger le PC, et figerait la carte.
  const [masquees, setMasquees] = useState<string[] | null>(() => {
    try { return JSON.parse(localStorage.getItem("alertes-masquees") ?? "null"); } catch { return null; }
  });
  const [anime, setAnime] = useState(() => localStorage.getItem("anime") !== "non");
  const appareil = etat.appareils.find((a) => a.mac === choisi);
  // Un clic sur un chiffre fait briller ces appareils-là quelques secondes.
  const [montre, setMontre] = useState("");
  useEffect(() => {
    if (!montre) return;
    const fin = setTimeout(() => setMontre(""), 6000);
    return () => clearTimeout(fin);
  }, [montre]);
  const montrer = (quoi: string) => {
    setChoisi("");
    setMontre(montre === quoi ? "" : quoi);
    requestAnimationFrame(() => document.querySelector(".carte")?.scrollIntoView({ block: "nearest", behavior: "smooth" }));
  };
  const chiffre = (quoi: string, liste: Appareil[], nom: string) => (
    <button aria-pressed={montre === quoi} className={montre === quoi ? "actif" : ""} disabled={!liste.length} title="Les faire briller sur la carte" onClick={() => montrer(quoi)}><b>{liste.length}</b> {nom}</button>
  );
  const montres = new Set(({ ligne: enLigne, identifier: aIdentifier, bloques }[montre] ?? []).map((a) => a.mac));
  // Les plus graves d'abord ; rien ne quitte cette liste sans une décision.
  const alertes: [number, string, ReactNode][] = [
    ...intrusions.map((e): [number, string, ReactNode] => [ORDRE[e.niveau], `e${e.id}`, <LigneIntrusion key={`e${e.id}`} e={e} maintenant={etat.maintenant} />]),
    ...graves.map((g): [number, string, ReactNode] => [0, g[0].cle, <LignePorte key={g[0].cle} g={g} etat={etat} agir={agir} court />]),
    ...services.map((s): [number, string, ReactNode] => [ORDRE[s.niveau], `${s.mac}${s.port}`, <LigneService key={`${s.mac}${s.port}`} s={s} etat={etat} agir={agir} />]),
    ...nouveaux.map((a): [number, string, ReactNode] => [1, a.mac, <LigneAppareil key={a.mac} a={a} etat={etat} agir={agir} court />]),
  ];
  alertes.sort((a, b) => a[0] - b[0]);
  // Replié, « À traiter » retient les alertes déjà vues : une nouvelle, ou une qui revient ou s'aggrave, le rouvre.
  const accesVus = services.map((s) => `acces ${s.mac} ${s.port} ${s.niveau}`);
  const vues = [...accesVus, ...intrusions.map((e) => `reseau ${e.id}`), ...graves.map((g) => `programme ${g[0].cle}`), ...nouveaux.map((a) => `appareil ${a.mac}`), ...etat.ouvertures.filter((o) => o.nouveau).map((o) => `box ${o.cle}`)];
  const replie = masquees !== null && vues.every((v) => masquees.includes(v));
  const lue = etat.reseau !== "" && etat.appareils.length > 0;
  useEffect(() => {
    if (masquees === null) return localStorage.removeItem("alertes-masquees");
    const gardees = replie ? masquees.filter((v) => !lue || !v.startsWith("acces ") || accesVus.includes(v)) : null;
    if (gardees?.length !== masquees.length) setMasquees(gardees);
    else localStorage.setItem("alertes-masquees", JSON.stringify(masquees));
  }, [masquees, replie, lue, accesVus.join()]);
  return (
    <>
      <header className={`bilan ${premiere ? "" : etat.niveau}`} id="haut">
        <Lune />
        <div>
          <h1>{titre}</h1>
          <p>{detail}</p>
        </div>
        <Debits />
      </header>
      {(alertes.length > 0 || autres > 0 || portesBox > 0) && (
        <section className="a-traiter">
          <div className="rang">
            <h2>
              <button className="deplier" aria-expanded={!replie} title={replie ? "Montrer les alertes" : "Masquer les alertes"} onClick={() => setMasquees(replie ? null : vues)}>
                <svg viewBox="0 0 24 24" aria-hidden="true"><path d="m9 6 6 6-6 6" /></svg>
                <strong>À traiter</strong> <span className="nombre">{traiter.nombre}</span>
              </button>
              {replie && <small>Masqué. Une nouvelle alerte le rouvrira.</small>}
            </h2>
            {!replie && intrusions.length > 0 && <button onClick={() => agir(intrusionsLues())}>J'ai vérifié {intrusions.length > 1 ? `les ${intrusions.length} alertes réseau` : "l'alerte réseau"}</button>}
          </div>
          {!replie && alertes.length > 0 && <Lignes de={alertes} max={3} ligne={([, , ligne]) => ligne} />}
          {!replie && autres > 0 && <p className="renvoi">{autres} {autres > 1 ? "programmes" : "programme"} de ce PC à vérifier, sans urgence. <button className="lien" onClick={() => programmes("voir")}>Les voir</button></p>}
          {!replie && portesBox > 0 && <p className="renvoi">{portesBox} {portesBox > 1 ? "nouvelles portes ouvertes" : "nouvelle porte ouverte"} à Internet dans la box. <button className="lien" onClick={() => aller("box")}>Voir</button></p>}
        </section>
      )}
      <div className="filtres barre">
        <div className="chiffres">
          {chiffre("ligne", enLigne, "en ligne")}
          {chiffre("identifier", aIdentifier, "à identifier")}
          {bloques.length > 0 && chiffre("bloques", bloques, bloques.length > 1 ? "bloqués" : "bloqué")}
          <button title="Voir ces programmes" onClick={() => programmes("reseau")}><b>{exposees}</b> {exposees > 1 ? "portes ouvertes" : "porte ouverte"} sur ce PC</button>
        </div>
        <div className="commandes">
          <button className={anime ? "actif" : ""} aria-pressed={anime} onClick={() => { localStorage.setItem("anime", anime ? "non" : "oui"); setAnime(!anime); }}>Animation</button>
          <BoutonScan etat={etat} agir={agir} />
        </div>
      </div>
      {etat.appareils.length === 0 && etat.reseau && <p className="vide">La première recherche prend quelques secondes.</p>}
      {etat.appareils.length > 0 && (
        <section className="vue-carte">
          <Carte style={styleChoisi()} etat={etat} anime={anime} alertes={new Set(services.map((s) => s.mac))} montres={montres} enLigne={(a) => present(etat, a)} choisi={choisi} choisir={setChoisi}
            fiche={appareil && <Fiche a={appareil} etat={etat} agir={agir} fermer={() => setChoisi("")} />} />
          <p className="legende">
              <span className="connu">De la maison</span><span className="a_identifier">À identifier</span><span className="surveille">Surveillé</span><span className="bloque">Bloqué</span><span className="absent">Hors ligne</span>
              <small>Dans la sphère : en ligne. Dehors : déconnecté. Trait épais : câble. Trait fin : Wi-Fi faible. Plus la lumière va vite et brille, plus la maison échange avec Internet. Cliquez sur un appareil pour l'ouvrir.{etat.appareils.length > 20 && " Quand la place manque, certains noms se cachent : passez la souris sur l'appareil pour les lire."}</small>
          </p>
        </section>
      )}
      <p className="note recherche">
        {etat.reseau ? (etat.dernier_scan ? `Dernière recherche ${quand(etat.dernier_scan, etat.maintenant)}, puis chaque minute.` : "Première recherche complète en cours, environ 30 secondes.") : etat.ailleurs ? "" : "Aucun réseau domestique trouvé sur ce PC."}
        {apprend && ` Première journée : les appareils découverts jusqu'au ${quand(etat.fin_apprentissage, etat.fin_apprentissage + 9e4)} sont ajoutés sans alerte. Ensuite, chaque nouvel arrivant vous sera signalé.`}
        {aIdentifier.length > 0 && " Donnez un nom aux appareils orange : un inconnu se repérera ensuite au premier coup d'œil."}
      </p>
    </>
  );
}

// À l'accueil, toutes les lignes ont la même forme : un nom, une phrase, des boutons. Le reste s'ouvre d'un clic.
function LigneIntrusion({ e, maintenant }: { e: Etat["evenements"][number]; maintenant: number }) {
  const [ouvert, setOuvert] = useState(false);
  return (
    <li className={e.niveau}>
      <span className="voyant alerte" title="Alerte réseau" />
      <div className="corps">
        <Deplier nom={e.titre} ouvert={ouvert} changer={setOuvert} />
        <p className={ouvert ? "" : "resume"}>{e.detail}</p>
        {ouvert && <p className="technique">Vue {quand(e.quand, maintenant)}</p>}
      </div>
      <div className="actions"><button aria-expanded={ouvert} onClick={() => setOuvert(!ouvert)}>{ouvert ? "Réduire" : "Tout lire"}</button></div>
    </li>
  );
}

function LigneService({ s, etat, agir }: { s: Service; etat: Etat; agir: Agir }) {
  const [ouvert, setOuvert] = useState(false);
  const a = etat.appareils.find((a) => a.mac === s.mac), enLigne = !!a && present(etat, a);
  return (
    <li className={s.accepte ? "" : s.niveau}>
      <span className={`voyant ${enLigne ? "allume" : ""}`} title={enLigne ? "En ligne" : "Hors ligne"} />
      <div className="corps">
        <Deplier nom={a ? nomAppareil(a) : s.mac} ouvert={ouvert} changer={setOuvert} />
        <span className="etiquette">{s.nom}</span>
        <p className={ouvert ? "" : "resume"}>{s.quoi}</p>
        {ouvert && (
          <div className="details">
            <p><b>Que faire ?</b> {s.conseil}</p>
            <Etapes s={s} />
            <p className="technique">Porte {s.port} ouverte{a && ` · ${a.ip}`} · vue {quand(s.premiere_vue, etat.maintenant)}</p>
          </div>
        )}
      </div>
      <div className="actions">
        <button aria-expanded={ouvert} onClick={() => setOuvert(!ouvert)}>Que faire ?</button>
        {a && <button className="principal" title="Vigilune regarde de nouveau. Porte refermée : l'alerte disparaît." disabled={examine(etat, a)} onClick={() => agir(examiner(s.mac))}>{examine(etat, a) ? "Vérification…" : "C'est réglé, revérifier"}</button>}
        <button title="Vous savez pourquoi cette porte est ouverte. Plus d'alerte pour elle." onClick={() => agir(accepterService(s, true))}>Accepter</button>
      </div>
    </li>
  );
}

function Etapes({ s }: { s: Service }) {
  return (
    <>
      <ol className="etapes">{s.etapes.map((e) => <li key={e}>{e.replaceAll("« ", "«\u00a0").replaceAll(" »", "\u00a0»")}</li>)}</ol>
      <p className="technique">Le nom des menus peut changer un peu d'un modèle à l'autre.</p>
    </>
  );
}

/** Une porte à vérifier, expliquée dans la fiche : ce que c'est, quoi faire, et les deux réponses possibles. */
function Risque({ s, agir }: { s: Service; agir: Agir }) {
  return (
    <div className={`risque ${s.niveau}`}>
      <p><b>{s.nom}</b></p>
      <p>{s.quoi}</p>
      <p><b>Que faire ?</b></p>
      <Etapes s={s} />
      <div className="reponses">
        <button className="principal" title="Vigilune regarde de nouveau. Porte refermée : l'alerte disparaît." onClick={() => agir(examiner(s.mac))}>C'est réglé, revérifier</button>
        <button title="Vous savez pourquoi cette porte est ouverte. Plus d'alerte pour elle." onClick={() => agir(accepterService(s, true))}>Accepter</button>
      </div>
      <p className="technique">Porte {s.port}. « Accepter » : vous la gardez ouverte, et l'alerte s'arrête.</p>
    </div>
  );
}

const examine = (e: Etat, a: Appareil) => e.examen_en_cours === a.mac || e.examens_demandes.includes(a.mac);

type Tri = "tous" | "ligne" | "a_identifier" | "surveille" | "bloques" | "wifi";

/** Tous les appareils de la maison, un par ligne. */
function Appareils({ etat, agir }: { etat: Etat; agir: Agir }) {
  const [choix, setChoix] = useState<Tri>("tous");
  const [mot, setMot] = useState("");
  const [telephone, setTelephone] = useState(false);
  const rang = (a: Appareil) => (a.nouveau ? 0 : a.statut === "a_identifier" ? 1 : 2);
  const tous = [...etat.appareils].sort((a, b) => Number(present(etat, b)) - Number(present(etat, a)) || rang(a) - rang(b) || ip(a.ip) - ip(b.ip));
  const vues: Record<Tri, [string, Appareil[]]> = {
    tous: ["Tous", tous],
    ligne: ["En ligne", tous.filter((a) => present(etat, a))],
    a_identifier: ["À identifier", tous.filter((a) => a.statut === "a_identifier")],
    surveille: ["Surveillés", tous.filter((a) => a.statut === "surveille")],
    bloques: ["Bloqués", tous.filter((a) => a.bloque)],
    wifi: ["Qualité du Wi-Fi", tous.filter((a) => a.mesure && a.lien === "Wi-Fi")],
  };
  // Un filtre vide disparaît : celui qu'on regardait laisse alors la place à la liste complète.
  const vue = vues[choix][1].length ? choix : "tous";
  const cherche = mot.trim().toLowerCase();
  const liste = cherche ? tous.filter((a) => `${nomAppareil(a)} ${TYPES[a.type] ?? ""} ${a.marque} ${a.modele} ${a.nom_reseau} ${a.ip} ${a.mac}`.toLowerCase().includes(cherche)) : vues[vue][1];
  return (
    <>
      <Titre note="Tout ce qui est branché à la maison. Cliquez sur un nom pour ses détails et ses heures de présence."
        action={<div className="commandes"><button aria-expanded={telephone} onClick={() => setTelephone(!telephone)}>Reconnaître un téléphone</button><BoutonScan etat={etat} agir={agir} /></div>}>Appareils</Titre>
      {telephone && <PageTelephone fermer={() => setTelephone(false)} />}
      <div className="filtres">
        {(Object.keys(vues) as Tri[]).filter((c) => c === "tous" || vues[c][1].length > 0).map((c) => {
          const actif = vue === c && !cherche;
          return <button key={c} aria-pressed={actif} className={actif ? "actif" : ""} onClick={() => { setChoix(c); setMot(""); }}>{vues[c][0]} <span className="nombre">{vues[c][1].length}</span></button>;
        })}
        <input type="search" aria-label="Rechercher un appareil" placeholder="Rechercher un appareil…" value={mot} onChange={(e) => setMot(e.target.value)} />
      </div>
      {vue === "wifi" && !cherche ? <MesureWifi etat={etat} agir={agir} />
        : liste.length ? <ul className="liste">{liste.map((a) => <LigneAppareil key={a.mac} a={a} etat={etat} agir={agir} />)}</ul>
        : <p className="vide">{cherche ? "Aucun appareil ne correspond." : etat.reseau ? "La première recherche prend quelques secondes." : "Aucun réseau surveillé pour l'instant."}</p>}
    </>
  );
}

/** Le résultat de l'examen, dans la fiche de l'appareil. */
function Examen({ a, etat, agir }: { a: Appareil; etat: Etat; agir: Agir }) {
  const siens = etat.services.filter((s) => s.mac === a.mac);
  const nommer = (l: Service[]) => l.map((s) => `${s.nom} (${s.port})`).join(", ");
  const risques = siens.filter((s) => s.niveau !== "info" && !s.accepte), acceptes = siens.filter((s) => s.niveau !== "info" && s.accepte), normales = siens.filter((s) => s.niveau === "info");
  if (examine(etat, a)) return <p role="status">Examen en cours, quelques secondes…</p>;
  if (!a.examen) return <p>{a.derniere_vue > etat.maintenant - EN_LIGNE ? "Pas encore examiné : il est connecté mais ne répond pas, sans doute en veille. Allumez son écran, puis cliquez sur « Examiner »." : "Pas encore examiné : Vigilune le fera quand il sera en ligne."}</p>;
  return (
    <>
      {risques.length > 0 && <p className="a-voir"><b>{risques.length > 1 ? `${risques.length} accès à vérifier` : "Un accès à vérifier"}</b></p>}
      {[...risques].sort((x, y) => ORDRE[x.niveau] - ORDRE[y.niveau]).map((s) => <Risque key={s.port} s={s} agir={agir} />)}
      {normales.length > 0 && (
        <details className="comment">
          <summary>{normales.length > 1 ? `${normales.length} accès normaux` : "1 accès normal"}, rien à faire</summary>
          <ul>{normales.map((s) => <li key={s.port}><b>{s.nom}</b> (porte {s.port}) : {s.quoi}</li>)}</ul>
        </details>
      )}
      {acceptes.map((s) => <p key={s.port}><b>Acceptée :</b> {nommer([s])} <button className="lien" onClick={() => agir(accepterService(s, false))}>Ne plus accepter</button></p>)}
      <p className="technique">{siens.length === 0 && "Aucun accès ouvert, c'est parfait. "}{etat.portes_testees} portes connues testées, sans entrer. Dernier examen : {quand(a.examen, etat.maintenant)}.</p>
    </>
  );
}

/** Les réglages d'un appareil : son nom et son type. */
function Edition({ a, agir, fermer }: { a: Appareil; agir: Agir; fermer: () => void }) {
  const [nom, setNom] = useState(a.nom || a.nom_clair || a.presente || a.nom_reseau);
  const [genre, setGenre] = useState(a.type);
  // Coupé d'office : le reconnaître lui rend Internet. La box est lente, et peut refuser : on attend sa réponse ici.
  const [rendre] = useState(a.auto && a.bloque > 0);
  const [attente, setAttente] = useState(false);
  const [refus, setRefus] = useState("");
  const enregistrer = () => {
    const fait = definirAppareil(a, { nom, type: genre, statut: "connu" });
    if (!rendre) { agir(fait); fermer(); return; }
    setAttente(true);
    setRefus("");
    fait.then(() => { agir(Promise.resolve()); fermer(); }, (e) => { setRefus(String(e)); setAttente(false); });
  };
  return (
    <form className="edition" onSubmit={(e) => { e.preventDefault(); enregistrer(); }}>
      <label>Nom<input autoFocus value={nom} maxLength={60} placeholder="Ex. : TV du salon" onChange={(e) => setNom(e.target.value)} /></label>
      <label>Type<select value={genre} onChange={(e) => setGenre(e.target.value)}>{Object.entries(TYPES).map(([c, t]) => <option key={c} value={c}>{t}</option>)}</select></label>
      <button className="principal" type="submit" disabled={attente}>{attente ? "La box répond…" : rendre ? "Enregistrer et débloquer" : "Enregistrer"}</button>
      <button type="button" disabled={attente} onClick={fermer}>Annuler</button>
      {refus && <p className="probleme" role="alert">{refus}</p>}
    </form>
  );
}

const STATUTS = { connu: "De la maison", a_identifier: "À identifier", surveille: "Surveillé" };

/** Une question claire avant toute coupure. Le résultat s'affiche ici : on ne ferme que si c'est vraiment fait. */
function Confirmer({ titre, children, oui, faire, fermer }: { titre: string; children: ReactNode; oui?: string; faire: () => Promise<unknown>; fermer: () => void }) {
  const boite = useRef<HTMLDialogElement>(null);
  const [attente, setAttente] = useState(false);
  const [refus, setRefus] = useState("");
  useEffect(() => boite.current?.showModal(), []);
  const valider = () => {
    setAttente(true);
    setRefus("");
    faire().then(fermer, (e) => { setRefus(String(e)); setAttente(false); });
  };
  return (
    <dialog ref={boite} aria-label={titre} onClick={(e) => e.stopPropagation()} onKeyDown={(e) => e.stopPropagation()} onCancel={(e) => { e.preventDefault(); if (!attente) fermer(); }}>
      <h2>{titre}</h2>
      {children}
      {refus && <p className="probleme" role="alert">{refus}</p>}
      <div className="actions">
        <button autoFocus disabled={attente} onClick={fermer}>{oui ? "Annuler" : "Fermer"}</button>
        {oui && <button className="danger" disabled={attente} onClick={valider}>{attente ? "En cours…" : oui}</button>}
      </div>
    </dialog>
  );
}

/** Coupe ou rend Internet à un appareil, par la box. */
function BlocageAppareil(p: { a: Appareil; etat: Etat; agir: Agir; fermer: () => void }) {
  return p.etat.box.pilotable || p.a.bloque ? <BlocageBox {...p} /> : <BlocageGuide {...p} />;
}

/** Certaines box ne se commandent pas depuis Vigilune : on explique comment faire. */
function BlocageGuide({ a, etat, fermer }: { a: Appareil; etat: Etat; fermer: () => void }) {
  return (
    <Confirmer titre={`Bloquer ${nomAppareil(a)}`} faire={() => Promise.resolve()} fermer={fermer}>
      <p>Vigilune ne sait pas commander cette box. Cela se fait dans sa page de réglages :</p>
      <ul>
        <li>Ouvrez <code>http://{etat.passerelle}</code> dans un navigateur, ou l'application de votre opérateur.</li>
        <li>Cherchez « Contrôle parental », « Planification Wi-Fi » ou « Filtrage MAC ».</li>
        <li>Choisissez l'appareil qui a l'identifiant <code>{a.mac}</code>.</li>
      </ul>
      <p>Si c'est un intrus, changez surtout le mot de passe du Wi-Fi : c'est ce qui le met vraiment dehors.</p>
    </Confirmer>
  );
}

function BlocageBox({ a, etat, agir, fermer }: { a: Appareil; etat: Etat; agir: Agir; fermer: () => void }) {
  const [autres, setAutres] = useState<number | null>(null);
  const [refus, setRefus] = useState("");
  // La décision affichée ne change pas pendant que la box répond.
  const [bloquer] = useState(!a.bloque);
  useEffect(() => { if (bloquer) prevoirBlocage(a.mac).then(setAutres, (e) => setRefus(String(e))); }, [a.mac, bloquer]);
  const pret = !bloquer || autres !== null;
  const risques = servicesAVoir(etat).filter((s) => s.mac === a.mac);
  return (
    <Confirmer titre={`${bloquer ? "Bloquer" : "Débloquer"} ${nomAppareil(a)} ?`} oui={pret ? (bloquer ? "Bloquer" : "Débloquer") : undefined} fermer={fermer}
      faire={async () => { await bloquerAppareil(a.mac, bloquer); agir(Promise.resolve()); }}>
      {!bloquer ? <p>La box lui rend Internet tout de suite.</p> : refus ? <p className="probleme" role="alert">{refus}</p> : (
        <>
          <ul>
            <li><b>Ce qui s'arrête :</b> Internet, pour cet appareil, jour et nuit. {sansInternet(a)}</li>
            <li><b>Ce qui ne change pas :</b> il reste {a.lien === "câble" ? "branché à la box" : "sur votre Wi-Fi"}. Lui et vos autres appareils peuvent toujours se voir dans la maison.</li>
            {estRepeteur(a) && <li><b>Attention, c'est un répéteur :</b> les appareils qui passent par lui pour avoir du Wi-Fi risquent de perdre Internet eux aussi.</li>}
            {risques.length > 0 && <li><b>Cela ne règle pas l'alerte :</b> {risques.map((s) => `« ${s.nom} »`).join(" et ")} {risques.length > 1 ? "resteront ouverts" : "restera ouvert"} dans la maison. Suivez plutôt les étapes « Que faire ? » de sa fiche.</li>}
            <li><b>Pour revenir en arrière :</b> « Débloquer » remplace « Bloquer » sur l'appareil. Cliquez dessus quand vous voulez.</li>
            {!!autres && <li>{autres > 1 ? `${autres} autres appareils sont inscrits` : "Un autre appareil est inscrit"} aux « Pauses Internet » de la box, sans pause en service. Vigilune les en retire pour ne pas les couper aussi, et les remettra au déblocage.</li>}
          </ul>
          {a.statut !== "connu" && <p>Si c'est un intrus, changez aussi le mot de passe du Wi-Fi : un appareil peut changer d'identité et revenir.</p>}
          {!pret && <p role="status">Je vérifie auprès de la box…</p>}
          {pret && <p>La box peut mettre jusqu'à une minute pour l'appliquer.</p>}
        </>
      )}
    </Confirmer>
  );
}

/** Pas à pas, quand on ne reconnaît pas un appareil. Chaque choix dit ce qu'il va faire. */
function Inconnu({ a, etat, agir, aMoi, bloquer, fermer, direct, setDirect }: { a: Appareil; etat: Etat; agir: Agir; aMoi: () => void; bloquer: () => void; fermer: () => void; direct: boolean | null; setDirect: (p: boolean | null) => void }) {
  const [test, setTest] = useState(false);
  return (
    <div className="inconnu">
      <h4>1. Ce que c'est sans doute</h4>
      <p>{piste(a)}{a.lien === "câble" ? " Il est branché par câble : suivez le câble depuis la box." : a.mesure > 0 && wifi(a).note === "bon" ? " Il capte bien : il est sans doute près de la box." : a.mesure > 0 && wifi(a).note === "faible" ? " Il capte mal : il est loin de la box, peut-être hors de chez vous." : ""}</p>
      <h4>2. Vérifiez</h4>
      <p>Pensez aux objets qu'on oublie : montre, TV, prise, ampoule, enceinte, aspirateur, console, et au téléphone d'un invité.</p>
      {test ? <Reperer a={a} present={direct} setPresent={setDirect} /> : <button onClick={() => setTest(true)}>Tester : est-ce celui-ci ?</button>}
      <h4>3. Décidez</h4>
      <button className="choix" onClick={aMoi}><b>C'est à moi</b><span>Vous lui donnez un nom. Il passe en vert.</span></button>
      <button className="choix" onClick={() => { agir(definirAppareil(a, { statut: "surveille" })); fermer(); }}><b>Surveiller</b><span>Rien n'est coupé. Vigilune vous prévient à chacun de ses retours, après 30 minutes d'absence.</span></button>
      <button className="choix danger" onClick={bloquer}><b>Bloquer</b><span>{etat.box.pilotable ? "La box lui coupe Internet. Une confirmation vous est demandée, et vous pourrez le débloquer." : "Vigilune vous montre comment le faire dans votre box."}</span></button>
      <button className="lien" onClick={fermer}>Décider plus tard</button>
    </div>
  );
}

const PLUS = "Je ne le connais pas";

/** La fiche qui s'ouvre sur la carte, à côté de l'appareil. */
function Fiche({ a, etat, agir, fermer }: { a: Appareil; etat: Etat; agir: Agir; fermer: () => void }) {
  const [edition, setEdition] = useState(false);
  const [aide, setAide] = useState(false);
  const [blocage, setBlocage] = useState(false);
  const [direct, setDirect] = useState<boolean | null>(null);
  const cadre = useRef<HTMLElement>(null);
  useEffect(() => cadre.current?.focus({ preventScroll: true }), []);
  const enLigne = direct ?? a.derniere_vue > etat.maintenant - EN_LIGNE;
  const moi = etat.ce_pc === a.mac, box = a.mac === laBox(etat)?.mac;
  const signal = a.lien !== "câble" && a.mesure > 0 ? wifi(a) : null;
  const inconnu = <Inconnu a={a} etat={etat} agir={agir} direct={direct} setDirect={setDirect} aMoi={() => { setAide(false); setEdition(true); }} bloquer={() => setBlocage(true)} fermer={() => setAide(false)} />;
  // Un accès à vérifier passe avant tout le reste : ses étapes et ses boutons se voient sans défiler.
  const urgent = !moi && servicesAVoir(etat).some((s) => s.mac === a.mac);
  const securite = (
    <section>
      <h4>Sécurité</h4>
      {moi ? <p>Surveillé de l'intérieur, programme par programme, dans l'onglet « Programmes ».</p> : <Examen a={a} etat={etat} agir={agir} />}
    </section>
  );
  return (
    <article className={`fiche ${allure(a, enLigne)}`} ref={cadre} tabIndex={-1} aria-label={nomAppareil(a)}>
      <header>
        <span className="medaillon"><svg viewBox="0 0 24 24" aria-hidden="true">{ICONES[a.type] ?? ICONES.autre}</svg></span>
        <div>
          <h3>{nomAppareil(a)}</h3>
          <p>{TYPES[a.type] ?? "Autre"} · <b>{moi ? "Ce PC" : a.bloque ? "Bloqué" : STATUTS[a.statut]}</b></p>
        </div>
        <button className="fermer" aria-label="Fermer la fiche" onClick={fermer}><svg viewBox="0 0 24 24" aria-hidden="true"><path d="m6 6 12 12M18 6 6 18" /></svg></button>
      </header>
      <div className="corps">
        {edition ? <Edition a={a} agir={agir} fermer={() => setEdition(false)} /> : aide ? inconnu : (
          <>
            {a.bloque > 0 && <p className="a-voir"><b>Internet coupé</b> {quand(a.bloque, etat.maintenant)}, {a.auto ? "d'office, car c'était un nouvel appareil." : "à votre demande."}</p>}
            {urgent && securite}
            {!a.nom && <p>{piste(a)}</p>}
            <dl>
              <div><dt>État</dt><dd><span className={`voyant ${enLigne ? "allume" : ""}`} />{enLigne ? "En ligne" : `Vu ${quand(a.derniere_vue, etat.maintenant)}`}</dd></div>
              <div><dt>Liaison</dt><dd>{signal && <Barres {...signal} />}{a.lien === "câble" ? "Câble" : signal ? `Wi-Fi ${a.bande} GHz` : a.lien || "Inconnue"}</dd></div>
              <div><dt>Adresse</dt><dd>{a.ip}</dd></div>
              <div><dt>Découvert</dt><dd>{quand(a.premiere_vue, etat.maintenant)}</dd></div>
            </dl>
            {signal?.note === "faible" && <p>{signal.conseil}</p>}
            {!urgent && securite}
            <section>
              <h4>Présence sur 7 jours</h4>
              <Presence mac={a.mac} maintenant={etat.maintenant} />
            </section>
            <p className="technique">{a.modele && `${a.modele} · `}{(a.marque || !box) && `${a.marque || "marque masquée"} · `}{a.mac}</p>
          </>
        )}
      </div>
      {blocage && <BlocageAppareil a={a} etat={etat} agir={agir} fermer={() => { setBlocage(false); setAide(false); }} />}
      {!edition && !aide && (
        <footer>
          {!box && <button className={a.statut === "connu" ? "" : "principal"} onClick={() => setEdition(true)}>{a.statut === "connu" ? "Modifier" : "C'est à moi"}</button>}
          {!moi && enLigne && <button disabled={examine(etat, a)} onClick={() => agir(examiner(a.mac))}>Examiner</button>}
          {a.statut !== "connu" && !a.bloque && !box && <button onClick={() => setAide(true)}>{PLUS}</button>}
          {a.nouveau && a.auto && a.bloque > 0 && <button onClick={() => agir(definirAppareil(a, {}))}>Garder bloqué</button>}
        {!moi && !box && (a.bloque > 0 || a.statut !== "a_identifier") && <button className={a.bloque ? "" : "danger"} onClick={() => setBlocage(true)}>{a.bloque ? "Débloquer" : "Bloquer"}</button>}
        </footer>
      )}
    </article>
  );
}

/** `court` : à l'accueil, une seule phrase tant que la ligne est repliée. */
function LigneAppareil({ a, etat, agir, court = false }: { a: Appareil; etat: Etat; agir: Agir; court?: boolean }) {
  const [ouvert, setOuvert] = useState(false);
  const [edition, setEdition] = useState(false);
  const [aide, setAide] = useState(false);
  const [blocage, setBlocage] = useState(false);
  // Pendant le test « C'est lequel ? », la réponse en direct prime sur la dernière recherche.
  const [direct, setDirect] = useState<boolean | null>(null);
  const enLigne = direct ?? a.derniere_vue > etat.maintenant - EN_LIGNE;
  // Ce PC est déjà surveillé de l'intérieur, programme par programme.
  const moi = etat.ce_pc === a.mac, box = a.mac === laBox(etat)?.mac;
  const risques = servicesAVoir(etat).filter((s) => s.mac === a.mac).length;

  if (edition) {
    return (
      <li>
        <Edition a={a} agir={agir} fermer={() => setEdition(false)} />
      </li>
    );
  }
  return (
    <li className={a.bloque ? "critique" : a.nouveau ? "attention" : ""}>
      <span className={`voyant ${enLigne ? "allume" : ""}`} title={enLigne ? "En ligne" : "Hors ligne"} />
      <div className="corps">
        <Deplier nom={nomAppareil(a)} ouvert={ouvert} changer={setOuvert} />
        <span className="etiquette">{TYPES[a.type] ?? "Autre"}</span>
        {a.statut === "surveille" && <span className="etiquette">Surveillé</span>}
        {a.bloque > 0 && <span className="etiquette">Bloqué</span>}
        {risques > 0 && <span className="etiquette alerte">{risques > 1 ? `${risques} portes à vérifier` : "1 porte à vérifier"}</span>}
        {!(court && !ouvert && a.auto && a.bloque > 0) && <p className={ouvert ? "" : "resume"}>
          {a.nom ? a.modele || a.marque || "Marque masquée" : piste(a)}
          {" · "}{enLigne ? `${moi ? "ce PC, " : ""}en ligne${a.lien ? (a.lien === "câble" ? " par câble" : " en Wi-Fi") : ""}` : `vu ${quand(a.derniere_vue, etat.maintenant)}`}
        </p>}
        {a.auto && a.bloque > 0 && <p className={`a-voir ${court && !ouvert ? "resume" : ""}`}><b>Internet coupé d'office</b> {quand(a.bloque, etat.maintenant)}, car c'est un nouvel appareil. S'il est à vous, « C'est à moi » le lui rend.</p>}
        {ouvert && (
          <div className={`details ${allure(a, enLigne)}`}>
            <p className="technique">{a.ip} · {a.mac}{(a.marque || !box) && ` · ${a.marque || "marque masquée"}`} · découvert {quand(a.premiere_vue, etat.maintenant)}</p>
            {moi ? <p>Surveillé de l'intérieur, programme par programme, dans l'onglet « Programmes ».</p> : <Examen a={a} etat={etat} agir={agir} />}
            <h4>Présence sur 7 jours</h4>
            <Presence mac={a.mac} maintenant={etat.maintenant} />
          </div>
        )}
        {aide && <Inconnu a={a} etat={etat} agir={agir} direct={direct} setDirect={setDirect} aMoi={() => { setAide(false); setEdition(true); }} bloquer={() => setBlocage(true)} fermer={() => setAide(false)} />}
        {blocage && <BlocageAppareil a={a} etat={etat} agir={agir} fermer={() => { setBlocage(false); setAide(false); }} />}
      </div>
      <div className="actions">
        {!box && <button className={a.statut === "connu" ? "" : "principal"} onClick={() => setEdition(true)}>{a.statut === "connu" ? "Modifier" : "C'est à moi"}</button>}
        {!moi && enLigne && <button disabled={examine(etat, a)} onClick={() => agir(examiner(a.mac))}>Examiner</button>}
        {a.statut !== "connu" && !a.bloque && !box && <button aria-expanded={aide} onClick={() => setAide(!aide)}>{PLUS}</button>}
        {a.nouveau && a.auto && a.bloque > 0 && <button onClick={() => agir(definirAppareil(a, {}))}>Garder bloqué</button>}
        {!moi && !box && (a.bloque > 0 || a.statut !== "a_identifier") && <button className={a.bloque ? "" : "danger"} onClick={() => setBlocage(true)}>{a.bloque ? "Débloquer" : "Bloquer"}</button>}
      </div>
    </li>
  );
}

/** Le test le plus simple : on éteint l'appareil auquel on pense, et on regarde si celui-ci disparaît. */
function Reperer({ a, present, setPresent }: { a: Appareil; present: boolean | null; setPresent: (p: boolean | null) => void }) {
  const [passages, setPassages] = useState<string[]>([]);
  const dernier = useRef<boolean | null>(null);
  const rates = useRef(0);
  useEffect(() => {
    let actif = true;
    const voir = async () => {
      const reponse = await sonder(a.mac).catch(() => false);
      if (!actif) return;
      // Une réponse peut se perdre : il faut trois silences de suite pour conclure.
      rates.current = reponse ? 0 : rates.current + 1;
      const vu = reponse || rates.current < 3;
      if (reponse || rates.current >= 3) {
        if (dernier.current !== null && dernier.current !== vu) {
          const heure = new Date().toLocaleTimeString("fr-FR");
          setPassages((p) => [`${vu ? "Revenu" : "Disparu"} à ${heure}`, ...p].slice(0, 4));
        }
        dernier.current = vu;
        setPresent(vu);
      }
      setTimeout(() => actif && voir(), 1500);
    };
    voir();
    return () => {
      actif = false;
      setPresent(null);
    };
  }, [a.mac, setPresent]);
  return (
    <div className="reperer">
      <p className="direct" role="status">
        <span className={`voyant ${present ? "allume" : ""}`} />
        {present === null ? "Je l'appelle…" : present ? "Il répond en ce moment" : "Il ne répond plus"}
      </p>
      <ol>
        <li>Prenez un appareil auquel vous pensez et <b>allumez son écran</b> : en veille, il répond mal.</li>
        <li><b>Éteignez-le, ou coupez son Wi-Fi</b>.</li>
        <li>Attendez 30 secondes. Si la ligne ci-dessus passe à « Il ne répond plus », c'est sûrement lui.</li>
        <li>Rallumez-le : s'il revient, c'est confirmé. Cliquez sur « C'est à moi ».</li>
      </ol>
      {passages.length > 0 && <p className="technique">{passages.join(" · ")}</p>}
      <p>Un téléphone en veille peut aussi se taire tout seul : recommencez une fois en cas de doute. Si aucun de vos appareils ne correspond, surveillez-le ou bloquez-le, et changez le mot de passe du Wi-Fi.</p>
    </div>
  );
}

/** Le téléphone scanne le code et se présente lui-même. */
function PageTelephone({ fermer }: { fermer: () => void }) {
  const [code, setCode] = useState<Awaited<ReturnType<typeof ouvrirPage>> | null>(null);
  const [erreur, setErreur] = useState("");
  const [reconnus, setReconnus] = useState<string[]>([]);
  useEffect(() => {
    ouvrirPage().then(setCode, (e) => setErreur(String(e)));
    const ecoute = listen<string>("reconnu", (e) => setReconnus((r) => [...r, e.payload]));
    return () => {
      fermerPage();
      ecoute.then((f) => f());
    };
  }, []);
  const n = code?.largeur ?? 0;
  const trace = code?.points.map((p, i) => (p ? `M${(i % n) + 4} ${Math.floor(i / n) + 4}h1v1h-1z` : "")).join("") ?? "";
  return (
    <section className="page-telephone">
      {erreur ? <p className="probleme">{erreur}</p> : code ? (
        <svg className="code" viewBox={`0 0 ${n + 8} ${n + 8}`} role="img" aria-label="Code à scanner" shapeRendering="crispEdges"><rect width="100%" height="100%" fill="#fff" /><path d={trace} fill="#000" /></svg>
      ) : <div className="code" />}
      <div>
        <h2>Le téléphone dit lui-même qui il est</h2>
        <ol>
          <li>Vérifiez que le téléphone ou la tablette est sur le Wi-Fi de la maison, pas en 4G/5G.</li>
          <li>Scannez ce code avec son appareil photo.</li>
          <li>Donnez-lui un nom sur la page qui s'ouvre. Il sera reconnu ici aussitôt.</li>
        </ol>
        {code && <p>Sans appareil photo, tapez dans le navigateur : <code>{code.adresse}</code></p>}
        <p>La première fois, Windows demande une autorisation : cochez <b>toutes les cases de réseau</b>, puis « Autoriser l'accès ». La page se ferme seule après 10 minutes.</p>
        {reconnus.length > 0 && <p className="reussi" role="status">Reconnu : {reconnus.join(", ")}</p>}
        <button onClick={fermer}>Terminer</button>
      </div>
    </section>
  );
}

function Programmes({ etat, aVoir, agir, onglet, setOnglet }: { etat: Etat; aVoir: Porte[][]; agir: Agir; onglet: Onglet | null; setOnglet: (o: Onglet) => void }) {
  const [mot, setMot] = useState("");
  const seul = (liste: Porte[]) => liste.map((p) => [p]);
  const vues: Record<Onglet, [string, Porte[][], number]> = {
    voir: ["À vérifier", aVoir, aVoir.length],
    reseau: ["Ouverts au réseau", seul(etat.portes.filter((p) => p.sens === "ecoute" && p.exposee && p.ouverte)), 0],
    internet: ["Parlent avec Internet", seul(etat.portes.filter((p) => p.sens === "sortie")), 0],
    local: ["Limités à ce PC", seul(etat.portes.filter((p) => p.sens === "ecoute" && !p.exposee && p.ouverte)), 0],
  };
  const vue = onglet ? onglet : aVoir.length ? "voir" : "reseau";
  const cherche = mot.trim().toLowerCase();
  // La recherche fouille tous les onglets, y compris les portes refermées.
  const liste = cherche ? seul(etat.portes.filter((p) => `${p.programme} ${p.port} ${p.editeur} ${p.service} ${p.chemin}`.toLowerCase().includes(cherche))) : vues[vue][1];
  return (
    <>
      <Titre note="Ce que les programmes de ce PC ouvrent ou contactent, vérifié toutes les 2 secondes. Cliquez sur un nom pour ses détails.">Programmes</Titre>
      <div className="filtres">
        {(Object.keys(vues) as Onglet[]).map((c) => {
          const actif = vue === c && !cherche;
          return <button key={c} aria-pressed={actif} className={actif ? "actif" : ""} onClick={() => { setOnglet(c); setMot(""); }}>{vues[c][0]} <span className="nombre">{vues[c][2] || vues[c][1].length}</span></button>;
        })}
        <input type="search" aria-label="Rechercher dans tous les programmes" placeholder="Rechercher partout…" value={mot} onChange={(e) => setMot(e.target.value)} />
      </div>
      {cherche && <p className="note" role="status">{liste.length ? `${liste.length} ${liste.length > 1 ? "résultats" : "résultat"} dans tous les programmes.` : "Aucun résultat, dans aucun onglet."}</p>}
      {!cherche && liste.length === 0 && <p className="vide">Rien ici pour le moment.</p>}
      {liste.length > 0 && <Lignes max={12} key={cherche ? "recherche" : vue} de={liste} ligne={(g) => <LignePorte key={g[0].cle} g={g} etat={etat} agir={agir} />} />}
    </>
  );
}

/** Coupe ou rend le réseau à un programme, par le pare-feu de Windows. */
function BoutonProgramme({ chemin, nom, bloque, agir }: { chemin: string; nom: string; bloque: boolean; agir: Agir }) {
  const [ouvert, setOuvert] = useState<"bloquer" | "debloquer" | null>(null);
  const bloquer = ouvert === "bloquer";
  return (
    <>
      <button className={bloque ? "" : "danger"} onClick={() => setOuvert(bloque ? "debloquer" : "bloquer")}>{bloque ? "Débloquer" : "Bloquer"}</button>
      {ouvert && (
        <Confirmer titre={`${bloquer ? "Bloquer" : "Débloquer"} ${nom} ?`} oui={bloquer ? "Bloquer" : "Débloquer"} fermer={() => setOuvert(null)}
          faire={async () => { await bloquerProgramme(chemin, bloquer); agir(Promise.resolve()); }}>
          {bloquer ? (
            <ul>
              <li>Le pare-feu de Windows lui coupe Internet et le réseau de la maison.</li>
              <li>Il n'est ni arrêté, ni désinstallé : vous pourrez le débloquer ici.</li>
              {/^(node|python|pythonw|java|cargo|git|git-remote-https|curl|claude|ollama)$/i.test(nom) && <li><b>Attention :</b> tous vos projets et outils qui passent par ce fichier perdront Internet eux aussi.</li>}
            </ul>
          ) : <p>Il retrouve Internet et le réseau de la maison.</p>}
          <p>Windows va vous demander de confirmer pour « Vigilune.exe », d'un éditeur inconnu : c'est normal, elle n'a pas de signature payante. Répondez Oui.</p>
          <p className="technique">{chemin}</p>
        </Confirmer>
      )}
    </>
  );
}

/** Pour un programme que personne ne garantit : de quoi demander l'avis des antivirus, si l'utilisateur le veut. */
function Empreinte({ chemin }: { chemin: string }) {
  const [valeur, setValeur] = useState("");
  const [erreur, setErreur] = useState("");
  const [copie, setCopie] = useState(false);
  if (!valeur) return <>{erreur ? <p className="probleme" role="alert">{erreur}</p> : <button className="lien" onClick={() => empreinte(chemin).then(setValeur, (e) => setErreur(String(e)))}>Voir son empreinte</button>}</>;
  return (
    <div className="empreinte">
      <p><code>{valeur}</code> <button onClick={() => navigator.clipboard.writeText(valeur).then(() => setCopie(true), () => setErreur("Copie impossible"))}>{copie ? "Copiée" : "Copier"}</button></p>
      <p>Collez-la dans la recherche de <code>virustotal.com</code> : vous verrez ce qu'en disent des dizaines d'antivirus. « Aucun résultat » veut dire inconnu, pas dangereux. Vigilune n'envoie rien.</p>
    </div>
  );
}

/** Un programme, avec une ou plusieurs de ses portes. */
function LignePorte({ g, etat, agir, court = false }: { g: Porte[]; etat: Etat; agir: Agir; court?: boolean }) {
  const [p] = g;
  // Un danger en cours montre tout de suite quoi faire ; le reste tient en trois lignes.
  const [ouvert, setOuvert] = useState(!court && p.niveau === "critique" && p.statut === "a_verifier" && !p.bloque);
  const accepte = p.statut === "autorise", risque = p.niveau !== "info" && !p.bloque;
  const arrete = !g.some((x) => x.ouverte), calme = arrete && !enAlerte(g);
  const arretee = risque && p.statut === "a_verifier" && arrete;
  const lieu = (x: Porte) => (x.sens === "sortie" ? `Dernier contact : ${x.site ? `${x.site} (${x.adresse})` : x.adresse}, porte ${x.port}` : `Porte ${x.port} (${x.proto}), ${x.exposee ? "ouverte au réseau" : "limitée à ce PC"}`);
  const decider = (statut: Porte["statut"]) => agir(Promise.all(g.map((x) => definirPorte(x.cle, statut))));
  return (
    <li className={accepte || calme || p.bloque ? "" : p.niveau}>
      {court && <span className={`voyant ${arrete ? "" : "allume"}`} title={arrete ? "Arrêté" : "En marche"} />}
      <div className="corps">
        <Deplier nom={p.programme} ouvert={ouvert} changer={setOuvert} />
        {p.service && <span className="etiquette" title={p.service}>{p.service.split(", ")[0]}</span>}
        {p.bloque ? <span className="etiquette">Bloqué</span> : accepte ? <span className="etiquette">Accepté</span> : p.statut === "regle" && arrete ? <span className="etiquette">Réglé</span> : null}
        {arretee && <p className={`arrete ${court && !ouvert ? "resume" : ""}`}>{calme ? "Arrêté, plus de danger pour l'instant." : "Arrêté, mais il était risqué et a pu agir avant : à vérifier."}</p>}
        {(ouvert || (!arretee && !risque)) && <p className="quoi">{p.quoi}</p>}
        {(ouvert || (!arretee && risque)) && [...new Set(g.map((x) => x.raison))].slice(0, ouvert ? undefined : 1).map((r) => <p key={r} className={court && !ouvert ? "resume" : ""}>{r}</p>)}
        {ouvert ? (
          <>
            {risque && [...new Set(g.map((x) => x.lanceur))].filter(Boolean).map((l) => <p key={l}><b>{l}</b></p>)}
            {risque && !accepte && !calme && <p><b>Que faire ?</b> {p.conseil}</p>}
            <p className="technique">{g.map((x) => <span className="ligne" key={x.cle}>{lieu(x)} · {x.ouverte ? "actif" : `vu ${quand(x.derniere_vue, etat.maintenant)}`}</span>)}{p.chemin}</p>
            {risque && p.signature !== "valide" && /^[a-z]:\\/i.test(p.chemin) && <Empreinte chemin={p.chemin} />}
          </>
        ) : !court && <p className="technique resume" title={p.chemin}>{risque && p.chemin ? p.chemin : lieu(p)}</p>}
      </div>
      <div className="actions">
        {court && <button aria-expanded={ouvert} onClick={() => setOuvert(!ouvert)}>Que faire ?</button>}
        {risque && p.statut === "a_verifier" && arrete && <button className="principal" title="Enlève cette ligne. Nouvelle alerte si le programme revient." onClick={() => decider("regle")}>C'est réglé</button>}
        {risque && p.statut !== "regle" && <button title={accepte ? "Il sera de nouveau signalé." : p.cle.includes("|par|") ? "Plus d'alerte pour lui, seulement quand il est lancé de cette façon." : "Vous connaissez ce programme. Plus d'alerte pour lui."} onClick={() => decider(accepte ? "a_verifier" : "autorise")}>{accepte ? "Ne plus accepter" : "Accepter"}</button>}
        {(p.bloque || (risque && !accepte && p.chemin && !/^[a-z]:\\windows\\/i.test(p.chemin))) && <BoutonProgramme chemin={p.chemin} nom={p.programme} bloque={p.bloque} agir={agir} />}
      </div>
    </li>
  );
}

/** Les box écrites d'après leur documentation, sans vraie box sous la main. */
const ESSAI = ["freebox", "livebox"];

function nomBox({ genre, modele }: Etat["box"]) {
  const marque = { bbox: "Bbox", freebox: "Freebox", livebox: "Livebox", demo: "Box", "": "" }[genre];
  return modele.toLowerCase().startsWith(marque.toLowerCase()) ? modele || "Box Internet" : `${marque} ${modele}`;
}

function MaBox({ etat, agir }: { etat: Etat; agir: Agir }) {
  const { box, ouvertures } = etat;
  const boitier = laBox(etat);
  const [secret, setSecret] = useState("");
  const [attente, setAttente] = useState(false);
  const [refus, setRefus] = useState("");
  if (!box.presente) {
    return (
      <>
        <Titre>Ma box</Titre>
        <p className="vide">{!etat.reseau ? "Aucun réseau surveillé pour l'instant." : etat.dernier_scan ? <>Votre box ne répond pas aux questions de Vigilune : l'UPnP y est sans doute coupé, ce qui est plutôt une bonne chose. Ses réglages sont à l'adresse <code>http://{etat.passerelle}</code>.</> : "Recherche de la box en cours…"}</p>
      </>
    );
  }
  const connecter = async () => {
    setAttente(true);
    setRefus("");
    const erreur = await connecterBox(secret).then(() => "", String);
    // Le mot de passe ne reste pas dans la fenêtre.
    setSecret("");
    setAttente(false);
    if (erreur) setRefus(erreur);
    else agir(Promise.resolve());
  };
  const actives = ouvertures.filter((o) => o.active);
  const eteintes = ouvertures.filter((o) => !o.active);
  const page = box.genre === "bbox" ? "https://mabbox.bytel.fr" : `http://${etat.passerelle}`;
  return (
    <>
      <Titre note="La porte d'entrée de votre maison sur Internet.">Ma box</Titre>
      <Bloc dessin={ICONES.box} titre={box.pilotable ? nomBox(box) : box.modele || (boitier ? nomAppareil(boitier) : "Box Internet")} statut={box.connectee ? "Connectée à Vigilune" : box.pilotable ? "Pas connectée" : "Lecture seule"} bon={box.connectee}
        note={box.pilotable ? "Vigilune lit ses informations. Elle n'y change rien, sauf quand vous bloquez un appareil." : "Vigilune lit ses informations, sans rien y changer."}>
        <dl className="tuiles">
          <div><dt>Sa page de réglages</dt><dd>{page}</dd></div>
          <div><dt>Adresse dans la maison</dt><dd>{etat.passerelle}</dd></div>
          {box.version && <div><dt>Version de la box</dt><dd>{box.version}</dd></div>}
          <div><dt>Appareils en ligne</dt><dd>{etat.appareils.filter((a) => present(etat, a)).length} sur {etat.appareils.length} connus</dd></div>
        </dl>
      </Bloc>
      <Bloc dessin={DESSINS.porte} titre="Portes ouvertes à Internet" statut={!box.lisible ? "Inconnu" : actives.length ? String(actives.length) : "Aucune"} bon={box.lisible && box.complete && !actives.length}
        note="Une porte ouverte laisse quelqu'un d'Internet joindre un appareil de la maison. C'est utile pour certains jeux ou un serveur. Moins il y en a, mieux c'est."
        action={ouvertures.some((o) => o.nouveau) && <button onClick={() => agir(ouverturesLues())}>J'ai vérifié</button>}>
        {!box.lisible ? <p className="encart">{box.connectee || !box.complete ? "Votre box ne donne pas cette liste." : "La liste n'a pas pu être lue cette fois."}</p> : actives.length === 0 ? <p className="encart">{box.complete ? "Personne ne peut entrer depuis Internet par une redirection de la box." : "Aucun appareil n'a ouvert de porte tout seul."}</p>
          : <ul className="liste">{actives.map((o) => <LigneOuverture key={o.cle} o={o} etat={etat} />)}</ul>}
        {!box.complete && <p>Seulement celles que les appareils ont demandées (UPnP). {box.pilotable ? "Pour voir aussi les règles ajoutées à la main, connectez Vigilune à la box ci-dessous." : <>Les règles ajoutées à la main se voient dans la box : <code>{page}</code>.</>}</p>}
      </Bloc>
      {eteintes.length > 0 && (
        <Bloc dessin={DESSINS.regle} titre="Anciennes règles désactivées" statut={String(eteintes.length)} note="Elles n'ouvrent rien aujourd'hui, mais quelqu'un pourrait les rallumer d'un clic. Autant supprimer celles qui ne servent plus.">
          <ul className="liste">{eteintes.map((o) => <LigneOuverture key={o.cle} o={o} etat={etat} />)}</ul>
          <details className="comment">
            <summary>Comment supprimer une règle</summary>
            <ol>
              <li>Ouvrez <code>{page}</code> dans un navigateur et connectez-vous avec le mot de passe de la box.</li>
              <li>Cherchez « Redirection de ports », parfois rangé sous « NAT » ou « Pare-feu ».</li>
              <li>Supprimez la règle qui porte le même nom. Elle disparaît d'ici à la recherche suivante.</li>
            </ol>
          </details>
        </Bloc>
      )}
      {box.pilotable && (
        <Bloc dessin={DESSINS.cle} titre="Accès de Vigilune à la box" statut={box.connectee ? "Autorisé" : "Pas encore"} bon={box.connectee}
          note={box.connectee ? "Vigilune se connecte à la box à votre place, avec l'accès que vous lui avez donné." : "Sans cet accès, Vigilune fonctionne, mais elle voit moins de choses et ne peut bloquer aucun appareil."}>
          <div className="tuiles">
            <div><b>Ce que cela permet</b><ul><li>Voir aussi les appareils en veille.</li>{box.genre !== "freebox" && <li>Savoir s'ils sont en Wi-Fi ou par câble.</li>}<li>Lire toutes les portes ouvertes à Internet.</li><li>Bloquer un appareil, quand vous le demandez.</li></ul></div>
            <div><b>{box.genre === "freebox" ? "Où est gardé cet accès" : "Où est gardé le mot de passe"}</b><p>Dans le coffre de Windows, sur ce PC. Il n'est envoyé qu'à votre box.</p>
              {box.connectee && <><p>L'oublier coupe cet accès. Vigilune continue avec ce qu'elle voit toute seule.{(etat.barrage || etat.appareils.some((a) => a.bloque)) && " Attention : ce qui est bloqué le restera, et il faudra vous reconnecter pour le débloquer."}</p>
                <button onClick={() => agir(oublierBox())}>{box.genre === "freebox" ? "Oublier cet accès" : "Oublier le mot de passe"}</button></>}</div>
          </div>
          {!box.connectee && (
            <>
              {box.genre === "freebox" ? <p>Aucun mot de passe à donner : cliquez, puis acceptez « Vigilune » sur l'écran de la Freebox. Vigilune verra aussi les appareils en veille et toutes les portes ouvertes. Pour bloquer un appareil, il faudra en plus lui donner le droit de modifier les réglages, dans Freebox OS.</p>
                : <p>Avec le mot de passe administrateur, celui de <code>{box.genre === "livebox" ? `http://${etat.passerelle}` : "https://mabbox.bytel.fr"}</code>, Vigilune voit aussi les appareils en veille et mesure leur Wi-Fi. Il est rangé dans le coffre de Windows et n'est envoyé qu'à votre box.{box.genre === "livebox" && " Comme sur la page de la Livebox, il circule sans chiffrement dans la maison."}</p>}
              {ESSAI.includes(box.genre) && <p className="note">Cette box n'a pas encore été essayée en vrai, seulement simulée. Après un blocage, vérifiez que l'appareil n'a plus Internet.</p>}
              {(refus || box.message) && <p className="probleme" role="alert">{refus || box.message}</p>}
              <form className="edition" onSubmit={(e) => { e.preventDefault(); connecter(); }}>
                {box.genre !== "freebox" && <label>Mot de passe administrateur<input type="password" autoComplete="off" value={secret} onChange={(e) => setSecret(e.target.value)} /></label>}
                <button className="principal" type="submit" disabled={(!secret && box.genre !== "freebox") || attente}>{!attente ? (box.genre === "freebox" ? "Demander l'accès" : "Connecter") : box.genre === "freebox" ? "Acceptez sur l'écran de la Freebox…" : "Connexion…"}</button>
              </form>
            </>
          )}
        </Bloc>
      )}
    </>
  );
}

/** Ce que Vigilune coupe, et ce qu'elle surveille. */
function Protection({ etat, agir, aller }: { etat: Etat; agir: Agir; aller: (p: Page) => void }) {
  const { box, distributeurs, listes, maintenant } = etat;
  const appareils = etat.appareils.filter((a) => a.bloque);
  const programmes = etat.bloques.map((c): [string, Porte | undefined] => [c, etat.portes.find((p) => p.chemin.toLowerCase() === c)]);
  const intrusions = etat.evenements.filter((e) => e.categorie === "intrusion" && e.id > etat.intrusions_lues).length;
  const examines = etat.appareils.filter((a) => a.examen).length;
  const chezMoi = etat.reseau !== "", cherche = chezMoi && etat.dernier_scan > maintenant - EN_LIGNE;
  const seule = distributeurs.liste.length === 1 && distributeurs.liste[0] === laBox(etat)?.ip;
  const attend = chezMoi ? "Première recherche en cours." : "En attente : aucun réseau surveillé.";
  // [nom, ce dont elle protège, elle tourne, où elle en est]. Ce qu'elle a trouvé se traite à l'accueil.
  const veilles: [string, string, boolean, string][] = [
    ["Programmes de ce PC", "Pour repérer un logiciel qui ouvre une porte ou parle à Internet sans vous le dire.", maintenant - etat.dernier_passage < 15, maintenant - etat.dernier_passage < 15 ? "Vérifiés toutes les 2 secondes." : "En attente d'une vérification."],
    ["Nouveaux appareils", "Pour repérer un voisin ou un intrus sur votre Wi-Fi.", cherche, !cherche ? attend : etat.fin_apprentissage > maintenant ? `Première journée : ajoutés sans alerte jusqu'au ${quand(etat.fin_apprentissage, etat.fin_apprentissage + 9e4)}.` : `Recherchés chaque minute, la dernière fois ${quand(etat.dernier_scan, maintenant)}.`],
    ["Fausse box", "Pour repérer un pirate qui se ferait passer pour votre box.", cherche, cherche ? "Vérifiée à chaque recherche." : attend],
    ["Distributeurs d'adresses", "Pour repérer un appareil qui détournerait les connexions de la maison.", distributeurs.quand > 0, !distributeurs.quand ? "Pas encore vérifiés." : seule ? "Seule votre box en distribue : c'est normal." : distributeurs.liste.length === 0 ? "Personne n'a répondu. Vigilune repose la question toutes les cinq minutes." : `Adresses distribuées par ${distributeurs.liste.join(" et ")}.`],
    ["Réseaux dangereux connus", "Pour savoir si ce PC contacte une adresse tenue par des pirates.", listes.nombre > 0, listes.nombre > 0 ? `${listes.nombre.toLocaleString("fr-FR")} réseaux comparés. Liste téléchargée ${quand(listes.quand, maintenant)}.` : "Liste pas encore téléchargée."],
    ["Examen des appareils", "Pour trouver une TV, une caméra ou un répéteur qui laisse un accès ouvert.", examines > 0, examines ? `Une fois par jour, ${etat.portes_testees} portes testées. ${examines} ${examines > 1 ? "appareils examinés" : "appareil examiné"} sur ${etat.appareils.length}${etat.examen_en_cours ? ", un examen est en cours" : ""}.` : "Commence quand un appareil est en ligne."],
    ["Portes ouvertes dans la box", "Pour savoir par où on pourrait entrer chez vous depuis Internet.", box.lisible, box.lisible ? (box.complete ? "Toutes sont lues à chaque recherche." : "Seulement celles demandées par les appareils (UPnP).") : "La box ne les donne pas."],
  ];
  const nombre = appareils.length + programmes.length, actives = veilles.filter((v) => v[2]).length;
  return (
    <>
      <Titre note="Ce que Vigilune coupe, et ce qu'elle surveille pour vous.">Protection</Titre>
      <Barrage etat={etat} agir={agir} aller={aller} />
      <Bloc dessin={DESSINS.coupe} titre="Bloqués en ce moment" statut={nombre ? String(nombre) : "Aucun"} note="Tout ce qui est coupé se retrouve ici, avec son bouton « Débloquer ».">
        {nombre > 0 && (
          <ul className="liste">
            {appareils.map((a) => <LigneAppareil key={a.mac} a={a} etat={etat} agir={agir} />)}
            {programmes.map(([c, p]) => p ? <LignePorte key={c} g={[p]} etat={etat} agir={agir} />
              : <li key={c}><div className="corps"><strong>{c.split("\\").pop()}</strong><p className="technique">{c}</p></div><div className="actions"><BoutonProgramme chemin={c} nom={c.split("\\").pop()!} bloque agir={agir} /></div></li>)}
          </ul>
        )}
        <div className="tuiles">
          <div><b>Bloquer un appareil</b><p>La box lui coupe Internet. Il reste sur le réseau de la maison. {!box.pilotable && box.presente && "Avec votre box, cela se fait dans sa page de réglages : Vigilune vous guide."}</p><button onClick={() => aller("appareils")}>Choisir un appareil</button></div>
          <div><b>Bloquer un programme</b><p>Le pare-feu de Windows lui coupe Internet et le réseau, sur ce PC. Il n'est pas désinstallé.</p><button onClick={() => aller("programmes")}>Choisir un programme</button></div>
        </div>
      </Bloc>
      <Bloc dessin={DESSINS.veille} titre="Surveillances" statut={`${actives} sur ${veilles.length} en marche`} bon={actives === veilles.length} note="Un point vert veut dire que la surveillance tourne. Si Vigilune trouve quelque chose, elle vous prévient et l'affiche à l'accueil.">
        {intrusions > 0 && <p className="probleme" role="alert">{intrusions > 1 ? `${intrusions} alertes réseau attendent` : "Une alerte réseau attend"} votre avis. <button className="lien" onClick={() => aller("accueil")}>Voir</button></p>}
        <ul className="tuiles veilles">
          {veilles.map(([nom, danger, bon, texte]) => (
            <li key={nom}><b><span className={`voyant ${bon ? "allume" : ""}`} title={bon ? "En marche" : "En attente"} />{nom}</b><p>{danger}</p><p className="technique">{texte}</p></li>
          ))}
        </ul>
      </Bloc>
    </>
  );
}

/** « Nouvel appareil = bloqué ». Éteint au départ, et expliqué avant d'être allumé. */
function Barrage({ etat, agir, aller }: { etat: Etat; agir: Agir; aller: (p: Page) => void }) {
  const { box } = etat, possible = box.pilotable && (box.connectee || etat.barrage);
  const [demande, setDemande] = useState(false);
  const [autres, setAutres] = useState<number | null>(null);
  const [refus, setRefus] = useState("");
  const ouvrir = () => {
    setAutres(null);
    setRefus("");
    setDemande(true);
    prevoirBarrage().then(setAutres, (e) => setRefus(String(e)));
  };
  const apprend = etat.fin_apprentissage > etat.maintenant;
  return (
    <Bloc dessin={DESSINS.arrivee} titre="Bloquer les nouveaux appareils" statut={etat.barrage ? "Allumé" : "Éteint"} bon={etat.barrage}
      note="Une fois allumé, un inconnu qui rejoint votre réseau n'a pas Internet tant que vous ne l'avez pas accepté."
      action={possible && <input type="checkbox" role="switch" aria-label="Bloquer les nouveaux appareils" checked={etat.barrage} onChange={(e) => (e.target.checked ? ouvrir() : agir(definirBarrage(false)))} />}>
      <ol className="chemin">
        <li><b>Un appareil jamais vu arrive</b>Un téléphone, une TV, un objet… Vigilune le repère en une minute ou deux.</li>
        <li><b>La box lui coupe Internet</b>Il reste sur le réseau de la maison, mais ne peut rien envoyer ni recevoir de l'extérieur.</li>
        <li><b>Vous décidez</b>« C'est à moi » lui rend Internet. « Garder bloqué » le laisse coupé.</li>
      </ol>
      {possible ? !etat.barrage && <p>Éteint, Vigilune vous prévient de chaque nouvel arrivant, sans rien couper. Vos appareils déjà connus ne sont jamais concernés.</p>
        : <p className="encart">{box.pilotable ? <>Pour cela, Vigilune doit être connectée à la box. <button className="lien" onClick={() => aller("box")}>La connecter</button></> : box.presente ? "Vigilune ne sait pas commander cette box : elle vous prévient de chaque nouvel arrivant, sans le couper." : "Disponible quand Vigilune aura trouvé votre box."}</p>}
      {etat.barrage && !etat.box.connectee && <p className="probleme" role="alert">En panne : Vigilune n'est plus connectée à la box. Les nouveaux appareils ne sont pas bloqués.</p>}
      {etat.barrage && apprend && <p className="note">Commence après la première journée, {quand(etat.fin_apprentissage, etat.fin_apprentissage + 9e4)}.</p>}
      {demande && (
        <Confirmer titre="Bloquer les nouveaux appareils ?" oui={autres !== null ? "Activer" : undefined} fermer={() => setDemande(false)}
          faire={async () => { await definirBarrage(true); agir(Promise.resolve()); }}>
          {refus ? <p className="probleme" role="alert">{refus}</p> : (
            <>
              <ul>
                <li>Un invité, une nouvelle TV ou un téléphone qui change d'adresse privée n'aura pas Internet tant que vous ne l'aurez pas accepté <b>sur ce PC</b>.</li>
                <li>Les appareils déjà vus ne changent pas, même ceux à identifier.</li>
                <li>Cela marche quand ce PC est allumé. Un nouvel arrivant garde Internet une minute ou deux, le temps d'être repéré.</li>
                <li>Après 5 blocages d'office en 24 h, Vigilune prévient sans plus couper.</li>
                {!!autres && <li>{autres > 1 ? `${autres} appareils sont inscrits` : "Un appareil est inscrit"} aux « Pauses Internet » de la box, sans pause en service. Au premier blocage, Vigilune les en retirera pour ne pas les couper aussi, et les remettra au dernier déblocage.</li>}
              </ul>
              {ESSAI.includes(etat.box.genre) && <p>Cette box n'a pas encore été essayée en vrai, seulement simulée.</p>}
              {autres === null && <p role="status">Je vérifie auprès de la box…</p>}
            </>
          )}
        </Confirmer>
      )}
    </Bloc>
  );
}

function MesureWifi({ etat, agir }: { etat: Etat; agir: Agir }) {
  const liste = etat.appareils.filter((a) => a.mesure && a.lien === "Wi-Fi").sort((a, b) => a.signal - b.signal);
  const presents = liste.filter((a) => a.mesure > etat.maintenant - EN_LIGNE);
  const absents = liste.filter((a) => !presents.includes(a));
  const faibles = presents.filter((a) => wifi(a).note === "faible").length;
  const bilan = faibles ? `${faibles} ${faibles > 1 ? "appareils captent" : "appareil capte"} mal, sur ${presents.length} en ce moment.`
    : presents.length ? "Aucun appareil ne capte mal en ce moment." : "Aucun appareil en Wi-Fi mesuré en ce moment.";
  return (
    <section>
      <div className="rang">
        <h2>Qualité du Wi-Fi <span className="nombre">{presents.length}</span></h2>
        <BoutonScan etat={etat} agir={agir} texte="Mesurer maintenant" />
      </div>
      <p className="encart">{bilan} La mesure se refait chaque minute : déplacez la box ou un appareil, puis regardez si le signal monte.</p>
      {liste.length > 0 && <ul className="liste">{[...presents, ...absents].map((a) => <LigneWifi key={a.mac} a={a} etat={etat} present={presents.includes(a)} />)}</ul>}
    </section>
  );
}

function Barres({ note, barres }: { note: string; barres: number }) {
  return (
    <svg className={`barres ${note}`} viewBox="0 0 18 16" aria-hidden="true">
      {[0, 1, 2].map((i) => <rect key={i} x={i * 7} y={10 - i * 5} width="4" height={6 + i * 5} rx="1" className={i < barres ? "plein" : ""} />)}
    </svg>
  );
}

function LigneWifi({ a, etat, present }: { a: Appareil; etat: Etat; present: boolean }) {
  const { note, barres, conseil } = wifi(a);
  return (
    <li className={present && note === "faible" ? "attention" : ""}>
      <Barres note={present ? note : ""} barres={barres} />
      <div className="corps">
        <strong>{nomAppareil(a)}</strong>
        <span className="etiquette">Signal {note}</span>
        {present && <p>{conseil}</p>}
        <p className="technique">
          {a.bande} GHz · {a.signal.toString().replace("-", "−")} dBm{a.debit > 0 && ` · liaison à ${a.debit.toLocaleString("fr-FR")} Mb/s`}
          {!present && ` · dernière mesure ${quand(a.mesure, etat.maintenant)}`}
        </p>
      </div>
    </li>
  );
}

function LigneOuverture({ o, etat }: { o: Ouverture; etat: Etat }) {
  const a = etat.appareils.find((a) => a.ip === o.ip);
  const vers = a ? `${nomAppareil(a)} (${o.ip})` : `${o.ip}, où aucun appareil n'est connu`;
  const jeu = /fivem|cfx|gta|minecraft|steam/i.test(o.nom) ? " C'est celle d'un serveur de jeu." : "";
  const texte = !o.active ? `Elle n'ouvre rien aujourd'hui.${jeu} Si vous ne vous en servez plus, supprimez-la dans le panneau de la box.`
    : o.source === "dmz" ? "Toutes les connexions venues d'Internet arrivent sur cet appareil. À désactiver, sauf besoin précis."
    : o.source === "upnp" ? "Ouverte automatiquement par cet appareil, comme le font les consoles et les jeux en ligne."
    : `Règle ajoutée à la main : n'importe qui sur Internet peut joindre cet appareil par cette porte.${jeu} Si vous ne vous en servez plus, supprimez-la.`;
  return (
    <li className={o.active && (o.nouveau || o.source === "dmz") ? "attention" : ""}>
      <div className="corps">
        <strong>{o.nom || "Sans nom"}</strong>
        <span className="etiquette">{o.active ? "Ouverte" : "Désactivée"}</span>
        <p>{texte}</p>
        <p className="technique">{o.source === "dmz" ? "Toutes les portes" : `Porte ${o.port}`} · vers {vers}</p>
      </div>
    </li>
  );
}

const GLOBES: [Style, string, string, string][] = [
  ["terre", "Terre", "La vraie Terre et la Lune : de jour, puis de nuit avec ses villes allumées, à l'heure de votre PC.", imageTerre],
  ["bouclier", "Bouclier", "Un champ de force, et trois sentinelles qui en font le tour.", imageBouclier],
  ["atmosphere", "Atmosphère", "Une planète d'énergie, ses aurores et son lever d'étoile.", imageAtmosphere],
];
const FINESSES = ["la plus fine", "fine", "moyenne", "légère"];
function ChoixGlobe() {
  const [style, setStyle] = useState(styleChoisi);
  const reglage = reglageTrouve();
  return (
    <Bloc classe="large" dessin={DESSINS.globe} titre="Globe de l'accueil" statut={GLOBES.find(([s]) => s === style)![1]} note="Il montre les mêmes appareils et les mêmes couleurs. Seul le décor change.">
      <div className="globes" role="radiogroup" aria-label="Globe de l'accueil">
        {GLOBES.map(([s, nom, note, image]) => (
          <label key={s}>
            <input type="radio" name="globe" checked={s === style} onChange={() => { localStorage.setItem("globe", s); setStyle(s); }} />
            <img src={image} alt="" />
            <span><b>{nom}</b>{note}</span>
          </label>
        ))}
      </div>
      {reglage && <p>{reglage.moteur === "carte" ? <>Réglé tout seul pour ce PC : <b>{reglage.carte || "carte graphique"}</b>, finesse <b>{FINESSES[reglage.palier]}</b>. Si le globe ralentit, Vigilune l'allège d'elle-même.</>
        : reglage.moteur === "processeur" ? "Réglé tout seul pour ce PC : sans carte graphique utilisable, le processeur dessine un globe plus léger et moins animé."
        : "Ce PC ne peut pas afficher le globe en 3D : un schéma simple, avec les mêmes appareils et les mêmes liens, le remplace."}</p>}
      <p><small>Terre : photo de nuit de la NASA (Earth Observatory). Ses couleurs de jour sont recréées par Vigilune.</small></p>
    </Bloc>
  );
}

function Parametres({ etat, setErreur }: { etat: Etat; setErreur: (e: string) => void }) {
  const [auto, setAuto] = useState<boolean | null>(null);
  useEffect(() => {
    invoke<boolean>("plugin:autostart|is_enabled").then(setAuto, (e) => setErreur(String(e)));
  }, [setErreur]);
  const changer = async (actif: boolean) => {
    try {
      await invoke(actif ? "plugin:autostart|enable" : "plugin:autostart|disable");
      setAuto(actif);
    } catch (e) {
      setErreur(String(e));
    }
  };
  return (
    <>
      <Titre>Paramètres</Titre>
      <div className="grille">
        <Bloc dessin={DESSINS.marche} titre="Démarrer avec Windows" statut={auto === null ? undefined : auto ? "Allumé" : "Éteint"} bon={auto ?? false} note="La veille se lance avec le PC, sans ouvrir de fenêtre."
          action={<input type="checkbox" role="switch" aria-label="Démarrer avec Windows" checked={auto ?? false} disabled={auto === null} onChange={(e) => changer(e.target.checked)} />}>
          {auto === false && <p>Éteint, plus rien n'est surveillé après un redémarrage du PC, tant que vous n'ouvrez pas Vigilune.</p>}
          <p>Fermer la fenêtre n'arrête pas la veille : Vigilune se range près de l'horloge. Pour l'arrêter vraiment, faites un clic droit sur son icône.</p>
        </Bloc>
        <Version etat={etat} />
        <ChoixGlobe />
        <Bloc dessin={DESSINS.veille} titre="Ce que Vigilune voit" note="Et ce qu'elle ne peut pas voir, pour savoir sur quoi compter.">
          <h3>Elle voit</h3>
          <ul>
            <li>Les programmes de ce PC qui ouvrent une porte ou parlent avec Internet.</li>
            <li>La présence de chaque appareil de la maison, et {etat.portes_testees} portes testées sur chacun, une fois par jour.</li>
            <li>{etat.listes.nombre > 0 ? `Les connexions de ce PC vers ${etat.listes.nombre.toLocaleString("fr-FR")} réseaux dangereux connus.` : "Les connexions de ce PC vers des réseaux dangereux connus, dès que la liste sera téléchargée."}</li>
          </ul>
          <h3>Elle ne voit pas</h3>
          <ul>
            <li>Ce que votre TV ou vos téléphones échangent avec Internet.</li>
            <li>Une connexion de ce PC qui dure moins de 2 secondes peut lui échapper.</li>
          </ul>
          <h3>Elle ne fait jamais</h3>
          <ul>
            <li>Entrer dans un appareil ou essayer un mot de passe : elle frappe à la porte, c'est tout.</li>
            <li>{etat.barrage ? "Bloquer sans votre accord, sauf les nouveaux appareils, comme vous l'avez demandé dans « Protection »." : "Bloquer quoi que ce soit sans votre accord."}</li>
          </ul>
        </Bloc>
        <Bloc dessin={DESSINS.donnees} titre="Vos données" statut="Sur ce PC" bon note="Rien de ce que Vigilune voit n'est envoyé sur Internet.">
          <h3>Où elles sont</h3>
          <p><code>{etat.dossier}</code></p>
          <h3>Mot de passe de la box</h3>
          <p>À part, dans le coffre de Windows. Il n'est envoyé qu'à votre box.</p>
          <h3>Heures de présence</h3>
          <p>Elles disent aussi quand vos proches sont là : elles s'effacent d'elles-mêmes après 8 jours.</p>
          <h3>Liste des réseaux dangereux</h3>
          <p>Elle vient de <b>Spamhaus DROP</b> et d'<b>abuse.ch</b>, téléchargée une fois par jour{etat.listes.quand > 0 && `, la dernière ${quand(etat.listes.quand, etat.maintenant)}`}. La comparaison se fait sur ce PC.</p>
        </Bloc>
        <Rapport />
        <Bloc dessin={DESSINS.propos} titre="À propos" statut={`Version ${etat.version}`} note="Vigilune, le gardien du réseau de la maison.">
          <p>© 2026 Nalro-IA. Gratuite chez vous, sans but commercial : licence PolyForm Noncommercial 1.0.0. Le code est visible par tous.</p>
          <div className="commandes">
            <button onClick={() => pageProjet("projet").catch((e) => setErreur(String(e)))}>Page du projet</button>
            <button onClick={() => pageProjet("licence").catch((e) => setErreur(String(e)))}>Licence</button>
            <button onClick={() => pageProjet("tiers").catch((e) => setErreur(String(e)))}>Logiciels utilisés</button>
          </div>
        </Bloc>
      </div>
    </>
  );
}
