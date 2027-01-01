import { useEffect, useLayoutEffect, useRef, type ReactNode } from "react";
import { laBox, nomAppareil, wifi, type Appareil, type Etat } from "./coeur";
import { activite } from "./Debit";
import { clarte, lieuDuPc, ONDES, TRANCHES, type Reglage, type Style, type Vue } from "./globe";

/** Couleurs de la carte, en rouge, vert, bleu. */
const TEINTES = { connu: "61,214,140", a_identifier: "240,178,74", surveille: "196,150,255", bloque: "255,112,112", absent: "110,124,142", noyau: "96,214,232", reseau: "90,155,255" };
export const ICONES: Record<string, ReactNode> = {
  telephone: <><rect x="7" y="2.5" width="10" height="19" rx="2" /><path d="M11 18.5h2" /></>,
  tablette: <><rect x="4.5" y="2.5" width="15" height="19" rx="2" /><path d="M11 18.5h2" /></>,
  ordinateur: <><rect x="3" y="4" width="18" height="12" rx="1.5" /><path d="M8.5 20h7M12 16v4" /></>,
  tv: <><rect x="2" y="5" width="20" height="12.5" rx="1.5" /><path d="M7 20.5h10" /></>,
  console: <><path d="M7.5 7h9a5 5 0 0 1 4.9 4.2l.7 4.3a2.4 2.4 0 0 1-4.3 1.8L16 15H8l-1.800 2.300a2.400 2.400 0 0 1-4.300-1.800l.7-4.300A5 5 0 0 1 7.500 7Z" /><path d="M8.500 9.500v3M7 11h3M15.500 11h.01" /></>,
  montre: <><circle cx="12" cy="12" r="5.500" /><path d="M9 7 9.700 2.500h4.600L15 7M9 17l.7 4.500h4.600L15 17M12 9.500V12l1.500 1" /></>,
  imprimante: <><path d="M7 8V3h10v5M7 17H4V8h16v9h-3" /><path d="M7 14h10v7H7z" /></>,
  box: <><path d="M8.500 3h7l2 18h-11Z" /><circle cx="12" cy="15" r="2" /></>,
  objet: <><path d="M9 21h6M10 18h4M8.200 14.500a6 6 0 1 1 7.600 0c-.9.7-1.300 1.700-1.300 3.500h-5c0-1.800-.4-2.800-1.300-3.500Z" /></>,
  autre: <><rect x="4" y="4" width="16" height="16" rx="3" /><path d="M9.700 9.500a2.400 2.400 0 1 1 3.300 2.300c-.7.300-1 .800-1 1.500M12 16.500h.01" /></>,
};

function hasard(graine: string) {
  let h = 2166136261;
  for (const c of graine) h = Math.imul(h ^ c.charCodeAt(0), 16777619);
  return () => {
    h = Math.imul(h ^ (h >>> 15), 2246822507) + 0x6d2b79f5;
    return ((h ^ (h >>> 13)) >>> 0) / 4294967296;
  };
}

/** L'état qui donne sa couleur à un appareil. Un blocage se voit même hors ligne. */
export const allure = (a: Appareil, enLigne: boolean) => (a.bloque ? "bloque" : enLigne ? a.statut : "absent");

interface Neurone {
  a: Appareil; teinte: string; enLigne: boolean; cable: boolean; faible: boolean;
  /** En ligne : une place dans la sphère, en angle et en part du rayon. */
  angle: number; loin: number;
  /** Hors ligne : une place dehors, à gauche (-1) ou à droite (1), et son rang dans cette file. */
  cote: number; rang: number; file: number;
  x: number; y: number; phase: number; courbe: number;
  vie: Vie;
}

/** Ce qui bouge d'une image à l'autre, et survit aux nouvelles lectures de la base. */
interface Vie {
  /** Secondes avant que le nerf commence à pousser, puis sa longueur de 0 à 1. */
  attente: number; pousse: number; duree: number; touche: boolean;
  /** Déjà là quand la carte s'est ouverte : il se montre tout de suite, à sa place. */
  ouverture: boolean;
  /** 1 en ligne, 0 parti : la lumière s'éteint en douceur. */
  presence: number; couleur: number[]; eclat: number;
  /** 1 d'habitude ; presque 0 pendant que d'autres appareils brillent. */
  voile: number;
  /** 1 quand il est survolé ou choisi. */
  clair: number;
  /** Secondes pendant lesquelles une alerte toute neuve le fait battre en rouge. */
  alerte: number;
}
const rvb = (teinte: string) => teinte.split(",").map((v) => +v / 255);
const [CYAN, BLEU, ROUGE] = [TEINTES.noyau, TEINTES.reseau, TEINTES.bloque].map(rvb);

/** Quand la place manque, les noms gardés en premier : ce qui demande un regard, puis les appareils des personnes. */
function importance({ a, enLigne }: Neurone, alerte: boolean, montre: boolean) {
  if (montre) return 0;
  if (alerte) return 1;
  if (a.nouveau || a.bloque || a.statut !== "connu") return 2;
  const genre = ["ordinateur", "telephone", "tablette"].includes(a.type) ? 3 : ["objet", "autre"].includes(a.type) ? 5 : 4;
  return genre + (enLigne ? 0 : 3);
}

/** Des cercles de plus en plus larges, chacun avec sa part d'appareils : les premiers près du noyau. */
function enCercles(appareils: Appareil[]) {
  const cercles = appareils.length > 45 ? [0.34, 0.52, 0.7, 0.88] : [0.44, 0.65, 0.86];
  let debut = 0;
  return cercles.flatMap((loin, c) => {
    const combien = Math.round(((appareils.length - debut) * loin) / cercles.slice(c).reduce((s, v) => s + v, 0));
    const part = appareils.slice(debut, (debut += combien));
    return part.map((a, i) => ({ a, loin, angle: -Math.PI / 2 + ((i + (c % 2) / 2) * 2 * Math.PI) / part.length }));
  });
}

/** Dans la sphère : le Wi-Fi sur le grand cercle, les câbles près du noyau. Dehors : ceux qui sont partis. */
function placer(etat: Etat, enLigne: (a: Appareil) => boolean, avant: Map<string, Neurone>): Neurone[] {
  const ouverture = avant.size === 0;
  let rang = 0;
  // La box est déjà au centre. Une ancienne box, débranchée, n'a plus rien à faire ici.
  const centre = laBox(etat);
  const tous = etat.appareils.filter((a) => a !== centre && (a.type !== "box" || enLigne(a))).sort((a, b) => a.type.localeCompare(b.type) || a.mac.localeCompare(b.mac));
  const dedans = tous.filter(enLigne), dehors = tous.filter((a) => !enLigne(a));
  const neurone = (a: Appareil, place: Partial<Neurone>): Neurone => {
    const r = hasard(a.mac), present = enLigne(a), cable = a.lien === "câble";
    const n: Neurone = {
      a, angle: 0, loin: 0, cote: 0, rang: 0, file: 0, ...place, cable, enLigne: present, teinte: TEINTES[allure(a, present)],
      faible: present && !cable && a.mesure > 0 && wifi(a).note === "faible",
      phase: r() * 6.28, courbe: (r() - 0.5) * 0.5,
      x: NaN, y: NaN,
      // À l'ouverture, tout est là en moins d'une seconde, les nouveaux en dernier. Ensuite, un arrivant prend son temps.
      vie: {
        attente: ouverture ? Math.min(0.3, rang++ * 0.02) + (a.nouveau ? 0.5 : 0) : 0.4, pousse: 0, duree: ouverture ? (a.nouveau ? 1.2 : 0.6) : 2.8, ouverture,
        touche: false, presence: present ? 1 : 0, couleur: rvb(TEINTES[allure(a, present)]), eclat: 0, voile: 1, clair: 0, alerte: 0,
      },
    };
    const v = avant.get(a.mac);
    if (v) {
      [n.x, n.y, n.vie] = [v.x, v.y, v.vie];
      if (present && !v.enLigne) Object.assign(n.vie, { attente: 0, duree: 2.8, touche: false });
      else if (present && n.teinte !== v.teinte) n.vie.eclat = 1;
    }
    return n;
  };
  // Au-delà de onze, le grand cercle serait trop serré : les suivants passent près du noyau.
  const wifis = dedans.filter((a) => a.lien !== "câble");
  const grand = wifis.slice(0, 11), petit = [...dedans.filter((a) => a.lien === "câble"), ...wifis.slice(11)];
  const pas = (2 * Math.PI) / Math.max(grand.length, 1);
  // Chacun sort du côté où il se trouvait, et n'en change plus tant qu'il est dehors.
  const gauche: Appareil[] = [], droite: Appareil[] = [], libres: Appareil[] = [];
  for (const a of dehors) {
    const v = avant.get(a.mac), cote = v?.cote || (v && Math.abs(Math.cos(v.angle)) > 0.05 ? Math.cos(v.angle) : 0);
    (cote < 0 ? gauche : cote > 0 ? droite : libres).push(a);
  }
  for (const a of libres) (gauche.length <= droite.length ? gauche : droite).push(a);
  // Et s'ils sont trop nombreux là aussi, toute la sphère s'organise en cercles.
  const serre = petit.length > 11;
  return [
    ...(serre ? enCercles([...dedans.filter((a) => a.lien === "câble"), ...wifis]).map(({ a, ...ou }) => neurone(a, ou)) : []),
    ...(serre ? [] : grand).map((a, i) => neurone(a, { angle: -Math.PI / 2 + i * pas, loin: 0.79 })),
    // Entre deux nerfs du grand cercle, pour ne pas se trouver sur leur passage.
    ...(serre ? [] : petit).map((a, i) => neurone(a, { angle: -Math.PI / 2 + (Math.floor((i * Math.max(grand.length, petit.length)) / petit.length) + 0.5) * (grand.length >= petit.length ? pas : (2 * Math.PI) / petit.length), loin: 0.45 })),
    ...[-1, 1].flatMap((cote) => {
      const file = cote < 0 ? gauche : droite;
      return file.map((a, rang) => neurone(a, { cote, rang, file: file.length }));
    }),
  ];
}

export function Carte({ style, etat, enLigne, choisi, choisir, anime, alertes, montres, fiche }: { style: Style; fiche: ReactNode; montres: Set<string>; etat: Etat; alertes: Set<string>; anime: boolean; enLigne: (a: Appareil) => boolean; choisi: string; choisir: (mac: string) => void }) {
  const cadre = useRef<HTMLDivElement>(null);
  const toile = useRef<HTMLCanvasElement>(null);
  const trait = useRef<HTMLSpanElement>(null);
  const boutons = useRef(new Map<string, HTMLButtonElement>());
  const neurones = useRef<Neurone[]>([]);
  const vise = useRef("");
  const volet = useRef<HTMLDivElement>(null);
  const poser = useRef(() => {});
  neurones.current = placer(etat, enLigne, new Map(neurones.current.map((n) => [n.a.mac, n])));
  const choix = useRef(choisi);
  choix.current = choisi;
  /** Les noms sont à répartir de nouveau : la liste, les alertes ou la taille ont changé. */
  const aRanger = useRef(true);
  aRanger.current = true;
  const enAlerte = useRef(alertes);
  enAlerte.current = alertes;
  /** Les appareils que l'on fait briller un moment ; les autres s'effacent. */
  const brillent = useRef(montres);
  brillent.current = montres;
  const cherche = useRef(false);
  cherche.current = etat.scan_en_cours;
  // Une alerte qui arrive pendant que la carte est ouverte fait battre son appareil ; celles déjà connues ont leur « ! ».
  const connues = useRef(alertes);
  for (const mac of alertes) if (!connues.current.has(mac)) { const n = neurones.current.find((n) => n.a.mac === mac); if (n) n.vie.alerte = 13; }
  connues.current = alertes;
  const box = laBox(etat);

  useEffect(() => {
    const calme = !anime, surface = toile.current!;
    const globe = new Worker(new URL("./globe.worker.ts", import.meta.url), { type: "module" });
    globe.onmessage = ({ data }: MessageEvent<"pret" | Reglage>) => { if (data === "pret") surface.classList.add("pret"); else localStorage.setItem("affichage", JSON.stringify(data)); };
    const horsFenetre = surface.transferControlToOffscreen();
    globe.postMessage({ toile: horsFenetre, style }, [horsFenetre]);
    // La Terre s'ouvre sur la région du PC, de jour ou de nuit comme dehors.
    const lieu = lieuDuPc(), depart = lieu[1] * Math.PI / 180 + 0.3;
    let jour = clarte(lieu), heure = 0;
    const couleurs = new Float32Array(TRANCHES * 3), debut = performance.now();
    let l = 0, h = 0, R = 0, k = 1, dpr = 1, image = 0, dernier = 0, avant = 0;
    let vif = activite(), flux = 0, balai = -1, battement = 0, passage = 2;
    let filante: { t: number; a: number; sens: number; fini: boolean } | null = null;
    /** Une onde naît en un point de la surface et glisse dessus. */
    let ondes: { t: number; lieu: number[]; teinte: number[]; force: number }[] = [];
    const onde = (t: number, teinte: number[], force: number, x = 0, y = 0) => {
      if (calme) return;
      const r = Math.max(1, Math.hypot(x, y) / 0.92);
      ondes.push({ t, lieu: [x / r, y / r, Math.sqrt(1 - (x * x + y * y) / (r * r))], teinte: [...teinte], force });
    };
    const souris = { x: 0, y: 0, dx: 0, dy: 0 };
    const bouger = (e: PointerEvent) => {
      const r = cadre.current!.getBoundingClientRect();
      [souris.x, souris.y] = [(e.clientX - r.left) / r.width - 0.5, (e.clientY - r.top) / r.height - 0.5];
    };
    const taille = () => {
      const r = cadre.current!.getBoundingClientRect(), [l0, h0, R0] = [l, h, R];
      dpr = Math.min(devicePixelRatio, 2);
      [l, h] = [r.width, r.height];
      // Une vraie sphère, avec de la place de chaque côté pour ceux qui sortent.
      R = Math.max(120, Math.min(h / 2 - 22, l / 2 - 130));
      k = Math.max(0.68, Math.min(1, R / 370));
      // Les appareils suivent la sphère : sans cela, ils sembleraient en sortir puis y rentrer.
      if (R0) for (const n of neurones.current) [n.x, n.y] = [l / 2 + (n.x - l0 / 2) * R / R0, h / 2 + (n.y - h0 / 2) * R / R0];
      cadre.current!.style.setProperty("--k", k.toFixed(3));
      aRanger.current = true;
    };
    /** La place d'un appareil au repos. */
    const place = (n: Neurone) => {
      if (n.cote) {
        // Six par colonne, et davantage quand il y a plus de deux colonnes à remplir.
        const rangs = n.file <= 12 ? 6 : Math.max(6, Math.floor((h - 90) / (76 * k)));
        const colonne = Math.floor(n.rang / rangs), colonnes = Math.ceil(n.file / rangs);
        const part = colonnes < 3 ? [0.5, 0.82][colonne] : 0.3 + (0.52 * colonne) / (colonnes - 1);
        return [l / 2 + n.cote * (R + (l / 2 - R) * part), 34 + (h - 90) * (((n.rang % rangs) + 0.5) / Math.min(rangs, n.file - colonne * rangs))];
      }
      return [l / 2 + Math.cos(n.angle) * R * n.loin, h / 2 - 8 * k + Math.sin(n.angle) * R * n.loin];
    };
    /** Un nom ne s'affiche que s'il ne couvre ni un autre nom ni un appareil. Les autres se lisent au survol.
        Celui d'un appareil à vérifier, inconnu, surveillé ou bloqué reste toujours lisible. */
    const ranger = () => {
      aRanger.current = false;
      const liste = neurones.current.map((n) => ({ n, b: boutons.current.get(n.a.mac), lieu: place(n), rang: importance(n, enAlerte.current.has(n.a.mac), brillent.current.has(n.a.mac)) }));
      const ronds = [...liste.map(({ n, lieu: [x, y] }) => ({ n, x, y, r: 26 * k })), { n: null, x: l / 2, y: h / 2, r: 46 * k }];
      const pris: number[][] = [];
      for (const { n, b, rang, lieu: [x, y] } of liste.sort((p, q) => p.rang - q.rang)) {
        if (!b) continue;
        const demi = ((b.lastElementChild as HTMLElement).offsetWidth / 2 - 6) * k, haut = y + 29 * k, bas = y + 48 * k;
        const couvre = ronds.some((o) => o.n !== n && Math.hypot(o.x - Math.max(x - demi, Math.min(o.x, x + demi)), o.y - Math.max(haut, Math.min(o.y, bas))) < o.r);
        const fort = rang < 3 && couvre, gene = rang > 2 && (couvre || pris.some(([g, t, d, f]) => x - demi < d && x + demi > g && haut < f && bas > t));
        if (!gene) pris.push([x - demi, haut, x + demi, bas]);
        b.toggleAttribute("data-muet", gene);
        b.toggleAttribute("data-fort", fort);
      }
    };
    /** Le bord de la fiche où arrive le trait de l'appareil choisi. */
    let attache: [number, number] | null = null;
    // La fiche se met à côté de son appareil : vers l'extérieur s'il y a la place, sinon vers la box.
    poser.current = () => {
      const f = volet.current, n = neurones.current.find((n) => n.a.mac === choix.current);
      attache = null;
      if (!f || !n) return;
      const [bx, by] = place(n), [fl, fh] = [f.offsetWidth, f.offsetHeight], ecart = 30 * k + 28, dehors = bx > l / 2 ? 1 : -1;
      const essais = [dehors, -dehors].map((s) => [s, s > 0 ? bx + ecart : bx - ecart - fl]);
      const libre = essais.find(([, g]) => g >= 12 && g + fl <= l - 12);
      const gauche = Math.round(libre ? libre[1] : Math.max(12, (l - fl) / 2)), haut = Math.round(Math.max(12, Math.min(by - 58, h - fh - 12)));
      f.style.transform = `translate(${gauche}px,${haut}px)`;
      f.style.visibility = "visible";
      if (libre) attache = [libre[0] > 0 ? gauche : gauche + fl, Math.max(haut + 16, Math.min(by, haut + fh - 16))];
    };
    function dessiner(ms: number) {
      // L'heure d'une image du navigateur peut précéder celle de la première, dessinée sans l'attendre.
      ms = Math.max(ms, avant);
      const t = calme ? 0 : (ms - debut) / 1000, dt = Math.min(0.1, (ms - avant) / 1000);
      avant = ms;
      if (aRanger.current) ranger();
      if (ms - heure > 20_000) [jour, heure] = [clarte(lieu), ms];
      const cx = l / 2, cy = h / 2, liste = neurones.current;
      /** Un glissement de même allure, quel que soit le nombre d'images par seconde. */
      const glisser = (part: number) => (calme ? 1 : 1 - Math.pow(1 - part, dt * 33));
      // Plus la maison échange avec Internet, plus la lumière court ; au maximum, la box bat.
      vif += ((calme ? 0.45 : activite()) - vif) * glisser(0.03);
      flux += calme ? 0 : dt * (0.05 + vif * vif * 1.25);
      if (vif > 0.9 && t > battement) { battement = t + 2.4; onde(t, CYAN, 0.24); }
      if (!calme && balai < 0 && cherche.current) { balai = 0; onde(t, CYAN, 0.16); }
      if (balai >= 0 && (balai += dt / 4.6) > 1.25) balai = -1;
      ondes = ondes.filter((o) => t - o.t < 3).slice(-ONDES);

      for (const n of liste) {
        const { vie } = n;
        if (calme) Object.assign(vie, { attente: 0, pousse: n.enLigne ? 1 : 0, touche: n.enLigne, eclat: 0 });
        else if (vie.attente > 0) vie.attente -= dt;
        else if (!n.enLigne) {
          // Il est parti : son lien lâche la box et se rétracte jusqu'à lui.
          vie.touche = false;
          vie.pousse = Math.max(0, vie.pousse - dt / 0.9);
        } else if (vie.pousse < 1) vie.pousse = Math.min(1, vie.pousse + dt / vie.duree);
        else if (!vie.touche) {
          // Le lien vient de toucher la box.
          vie.touche = true;
          if (vie.duree > 2) onde(t, rvb(n.teinte), 0.5);
          if (vie.duree > 2) vie.eclat = 1;
        }
        const doucement = glisser(0.045);
        vie.presence += ((n.enLigne ? 1 : 0) - vie.presence) * doucement;
        rvb(n.teinte).forEach((v, i) => (vie.couleur[i] += (v - vie.couleur[i]) * doucement));
        vie.eclat *= 1 - glisser(0.035);
        const montre = brillent.current.has(n.a.mac), efface = brillent.current.size > 0 && !montre;
        if (montre) vie.eclat = Math.max(vie.eclat, calme ? 0.6 : 0.55 + 0.35 * Math.sin(t * 5));
        vie.voile += ((efface ? 0.15 : 1) - vie.voile) * glisser(0.12);
        const d = calme ? 0 : 5;
        const [bx, by] = place(n);
        const vx = bx + Math.sin(t * 0.5 + n.phase) * d, vy = by + Math.cos(t * 0.43 + n.phase * 2) * d;
        // Un arrivant entre par le bord de la carte.
        if (Number.isNaN(n.x)) [n.x, n.y] = calme || vie.ouverture ? [vx, vy] : [cx + (vx - cx) * 1.5, cy + (vy - cy) * 1.5];
        const doux = glisser(n.enLigne ? 0.05 : 0.03), avantR = Math.hypot(n.x - cx, n.y - cy);
        n.x += (vx - n.x) * doux;
        n.y += (vy - n.y) * doux;
        // Il traverse la surface : la sphère réagit à cet endroit.
        if ((avantR - R) * (Math.hypot(n.x - cx, n.y - cy) - R) < 0) onde(t, n.enLigne ? rvb(n.teinte) : BLEU, 0.55, (n.x - cx) / R, (n.y - cy) / R);
        const fort = n.a.mac === vise.current || n.a.mac === choix.current;
        vie.clair += ((fort ? 1 : 0) - vie.clair) * glisser(0.15);
        if (vie.alerte > 0) {
          const reste = vie.alerte - dt;
          if (Math.ceil(reste / 2.6) < Math.ceil(vie.alerte / 2.6)) onde(t, ROUGE, 0.6, (n.x - cx) / R, (n.y - cy) / R);
          vie.alerte = calme ? 0 : Math.max(0, reste);
        }
        const b = boutons.current.get(n.a.mac);
        if (b) b.style.opacity = vie.attente > 0 && !vie.touche && !vie.ouverture ? "0" : efface ? "0.18" : "1";
        if (b) b.style.transform = `translate(${n.x.toFixed(1)}px,${n.y.toFixed(1)}px) translate(-50%,-26px) scale(${k.toFixed(3)})`;
      }

      poser.current();
      // Le trait qui relie la fiche ouverte à son appareil.
      const ouvert = attache && liste.find((n) => n.a.mac === choix.current), fil = trait.current!;
      fil.hidden = !ouvert;
      if (attache && ouvert) {
        const x0 = ouvert.x + Math.sign(attache[0] - ouvert.x) * 30 * k, [dx, dy] = [attache[0] - x0, attache[1] - ouvert.y];
        fil.style.cssText = `width:${Math.hypot(dx, dy).toFixed(1)}px;transform:translate(${x0.toFixed(1)}px,${ouvert.y.toFixed(1)}px) rotate(${Math.atan2(dy, dx).toFixed(4)}rad);--teinte:rgb(${ouvert.teinte})`;
      }
      souris.dx += (souris.x - souris.dx) * glisser(0.05);
      souris.dy += (souris.y - souris.dy) * glisser(0.05);
      // La Terre tourne vers l'est et montre d'abord l'Europe.
      const tourne = (style === "terre" ? depart - t * 0.05 : t * 0.07) + souris.dx * 0.8, penche = { atmosphere: -0.42, terre: -0.52, bouclier: 0.28 }[style] + souris.dy * 0.5;
      // Les points prennent la couleur de l'appareil en ligne le plus proche.
      for (let i = 0; i < TRANCHES; i++) {
        const a = ((i + 0.5) / TRANCHES) * 2 * Math.PI;
        let proche: Neurone | undefined, ecart = 9;
        for (const n of liste) {
          const e = n.enLigne ? Math.abs(Math.atan2(Math.sin(a - n.angle), Math.cos(a - n.angle))) : 9;
          if (e < ecart) [ecart, proche] = [e, n];
        }
        for (let j = 0; j < 3; j++) couleurs[i * 3 + j] += ((proche ? proche.vie.couleur[j] : 0) - couleurs[i * 3 + j]) * glisser(0.08);
      }

      // Une étoile filante de temps en temps ; sur le bouclier, elle vient s'éteindre. Toujours bleue : un simple décor, jamais une alerte.
      let eclat = 0, trace = [0, 0, 0, 0];
      if (!calme && style !== "terre") {
        if (t > passage) { filante = { t, a: Math.random() * 6.2832, sens: Math.random() < 0.5 ? 1 : -1, fini: false }; passage = t + 5 + Math.random() * 5; }
        if (filante) {
          const { a, sens } = filante, age = (t - filante.t) / 1.1, [nx, ny] = [Math.cos(a), Math.sin(a)], u = Math.min(1, age), choc = style === "bouclier";
          const sur = (u: number) => { const [p, q] = choc ? [0.96 + 0.75 * (1 - u), 0.55 * (1 - u) * sens] : [1.07, (1.5 * u - 0.8) * sens]; return [nx * p - ny * q, ny * p + nx * q]; };
          trace = [...sur(u), ...sur(Math.max(0, u - 0.32))];
          eclat = 0.85 * Math.max(0, age < 1 ? Math.sin(Math.min(1, age * 1.4) * 1.57) * (choc ? 1 : 1 - age * age) : 1 - (age - 1) * 3);
          if (age >= 1 && !filante.fini) { filante.fini = true; if (choc) onde(t, [0.35, 0.75, 1], 0.45, nx, ny); }
        }
      }

      const liens: number[] = [], lueurs: number[] = [];
      for (const { x, y, courbe, phase, cable, faible, vie } of liste) {
        const [px, py] = [x - cx, y - cy];
        if (vie.pousse > 0.01) liens.push(px, py, courbe, phase, vie.pousse, (cable ? 1.45 : faible ? 0.6 : 1) * (0.8 + 0.2 * k) * (0.72 + 0.62 * vif) * (1 + 0.2 * vie.clair),
          (0.3 + vif * 0.95) * (1 + vie.clair * 0.9 + vie.eclat * 0.6) * (faible ? 0.65 : 1) * (0.35 + 0.65 * vie.presence) * vie.voile, ...vie.couleur);
        lueurs.push(px, py, (78 + vie.clair * 25 + vie.eclat * 30) * k, (0.17 + 0.25 * vie.presence + vie.clair * 0.4 + vie.eclat * 0.5 + 0.05 * vie.presence * Math.sin(t * 2 + phase)) * vie.voile, -1, ...vie.couleur);
        if (vie.alerte > 0) lueurs.push(px, py, 105 * k, 0.9, 0.3 + 0.7 * ((13 - vie.alerte) / 1.3 % 1), ...ROUGE);
      }
      lueurs.push(0, 0, (95 + vif * 135) * k * (1 + 0.05 * Math.sin(t * (1.5 + vif * 2))), 0.28 + vif * 0.42, -1, ...CYAN);
      const lieux = new Float32Array(ONDES * 4), teintes = new Float32Array(ONDES * 4);
      ondes.slice(-ONDES).forEach((o, i) => {
        const age = t - o.t;
        lieux.set([...o.lieu, age * 1.25], i * 4);
        teintes.set([...o.teinte, o.force * Math.max(0, 1 - age / 3) * Math.min(1, age * 6)], i * 4);
      });
      globe.postMessage({
        l, h, dpr, R, fige: calme, t: t % 7200, vif, clarte: jour, flux: flux % 1000, couleurs, ondes: lieux, teintes, filante: trace, eclat, liens: new Float32Array(liens), lueurs: new Float32Array(lueurs),
        tour: [Math.cos(tourne), Math.sin(tourne), Math.cos(penche), Math.sin(penche)],
        balai: [-Math.PI + balai * 2 * Math.PI, balai < 0 ? 0 : 0.8 * Math.min(1, balai * 4) * Math.min(1, (1.25 - balai) * 3)],
      } satisfies Vue);
    }

    const boucle = (ms: number) => {
      image = requestAnimationFrame(boucle);
      // Trente images par seconde suffisent, vingt quand on travaille dans une autre fenêtre : Vigilune doit rester légère.
      if (ms - dernier < (calme ? 500 : document.hasFocus() ? 30 : 45) || document.hidden || !visible) return;
      dernier = ms;
      dessiner(ms);
    };
    // Plus bas dans la page, la sphère n'est plus à l'écran : inutile de la dessiner.
    let visible = true;
    const regard = new IntersectionObserver(([e]) => (visible = e.isIntersecting));
    regard.observe(cadre.current!);
    const mesure = new ResizeObserver(taille);
    mesure.observe(cadre.current!);
    taille();
    // La première image tout de suite : les appareils apparaissent avec la page.
    dessiner(performance.now());
    image = requestAnimationFrame(boucle);
    const zone = cadre.current!;
    if (!calme) zone.addEventListener("pointermove", bouger);
    return () => {
      zone.removeEventListener("pointermove", bouger);
      cancelAnimationFrame(image);
      mesure.disconnect();
      regard.disconnect();
      globe.terminate();
    };
  }, [anime, style]);
  // Avant même la prochaine image : la fiche n'apparaît jamais au mauvais endroit.
  useLayoutEffect(() => poser.current(), [choisi]);

  return (
    <div className="carte" ref={cadre} onClick={(e) => e.target === e.currentTarget && choisir("")} onKeyDown={(e) => {
      if (e.key !== "Escape" || !choisi) return;
      boutons.current.get(choisi)?.focus();
      choisir("");
    }}>
      <canvas key={`${style} ${anime}`} ref={toile} aria-hidden="true" />
      <span className="fil" ref={trait} hidden />
      <div className="noyau">
        <svg viewBox="0 0 24 24" aria-hidden="true">{ICONES.box}</svg>
        <strong>{box ? nomAppareil(box) : "Box"}</strong>
      </div>
      {neurones.current.map((n) => (
        <button
          key={n.a.mac}
          ref={(b) => { if (b) boutons.current.set(n.a.mac, b); else boutons.current.delete(n.a.mac); }}
          className={`neurone ${allure(n.a, n.enLigne)} ${alertes.has(n.a.mac) ? "alerte" : ""}`}
          aria-pressed={choisi === n.a.mac}
          title={nomAppareil(n.a)}
          aria-label={n.a.bloque ? `${nomAppareil(n.a)}, bloqué` : alertes.has(n.a.mac) ? `${nomAppareil(n.a)}, à vérifier` : undefined}
          onClick={() => choisir(choisi === n.a.mac ? "" : n.a.mac)}
          onPointerEnter={() => (vise.current = n.a.mac)}
          onPointerLeave={() => (vise.current = "")}
          onFocus={() => (vise.current = n.a.mac)}
          onBlur={() => (vise.current = "")}
        >
          <span className="rond"><svg viewBox="0 0 24 24" aria-hidden="true">{ICONES[n.a.type] ?? ICONES.autre}</svg></span>
          <span className="nom">{nomAppareil(n.a)}</span>
        </button>
      ))}
      {fiche && <div className="volet" ref={volet} key={choisi}>{fiche}</div>}
    </div>
  );
}
