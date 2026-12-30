import { useEffect, useLayoutEffect, useRef, type ReactNode } from "react";
import { laBox, nomAppareil, wifi, type Appareil, type Etat } from "./coeur";
import { TRANCHES, type Vue } from "./points";

/** Couleurs de la carte, en rouge, vert, bleu. */
const TEINTES = { connu: "61,214,140", a_identifier: "240,178,74", surveille: "196,150,255", bloque: "255,112,112", absent: "110,124,142", noyau: "96,214,232", reseau: "92,158,255" };
const BLEUS = ["38,84,205", "66,128,255", "120,196,255"].map((b) => `rgb(${b})`);
/** Ce qui reste du nerf d'un appareil parti : un bout coupé. */
const COUPE = 0.28;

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

/** Une étoile floue, dessinée une fois puis recopiée : bien plus léger qu'un flou à chaque image. */
function halo(teinte: string, cote: number) {
  const c = document.createElement("canvas"), m = cote / 2;
  c.width = c.height = cote;
  const x = c.getContext("2d")!;
  const g = x.createRadialGradient(m, m, 0, m, m, m);
  g.addColorStop(0, `rgba(${teinte},1)`);
  g.addColorStop(0.25, `rgba(${teinte},.42)`);
  g.addColorStop(0.6, `rgba(${teinte},.1)`);
  g.addColorStop(1, `rgba(${teinte},0)`);
  x.fillStyle = g;
  x.fillRect(0, 0, cote, cote);
  return c;
}

interface Neurone {
  a: Appareil; teinte: string; enLigne: boolean; cable: boolean; faible: boolean;
  /** En ligne : une place dans la sphère, en angle et en part du rayon. */
  angle: number; loin: number;
  /** Hors ligne : une place dehors, à gauche (-1) ou à droite (1), à cette hauteur de 0 à 1. */
  cote: number; hauteur: number; colonne: number;
  x: number; y: number; phase: number; courbe: number; vitesse: number;
  branches: { t: number; cote: number; long: number }[];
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
}
const rvb = (teinte: string) => teinte.split(",").map(Number);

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
      a, angle: 0, loin: 0, cote: 0, hauteur: 0, colonne: 0, ...place, cable, enLigne: present, teinte: TEINTES[allure(a, present)],
      faible: present && !cable && a.mesure > 0 && wifi(a).note === "faible",
      phase: r() * 6.28, courbe: (r() - 0.5) * 0.5, vitesse: cable ? 0.5 : 0.14 + Math.min(a.debit, 1000) / 3600,
      branches: Array.from({ length: 9 }, (_, i) => ({ t: 0.2 + (i / 9) * 0.68 + r() * 0.06, cote: r() < 0.5 ? -1 : 1, long: 18 + r() * 30 })),
      x: NaN, y: NaN,
      // À l'ouverture, tout est là en moins d'une seconde, les nouveaux en dernier. Ensuite, un arrivant prend son temps.
      vie: {
        attente: ouverture ? Math.min(0.3, rang++ * 0.02) + (a.nouveau ? 0.5 : 0) : 0.4, pousse: 0, duree: ouverture ? (a.nouveau ? 1.2 : 0.6) : 2.8, ouverture,
        touche: false, presence: present ? 1 : 0, couleur: rvb(TEINTES[allure(a, present)]), eclat: 0, voile: 1,
      },
    };
    const v = avant.get(a.mac);
    if (v) {
      [n.x, n.y, n.vie] = [v.x, v.y, v.vie];
      if (present && !v.enLigne) Object.assign(n.vie, { attente: 0, pousse: Math.min(COUPE, v.vie.pousse), duree: 2.8, touche: false });
      else if (present && n.teinte !== v.teinte) n.vie.eclat = 1;
    }
    return n;
  };
  // Au-delà de onze, le grand cercle serait trop serré : les suivants passent près du noyau.
  const wifis = dedans.filter((a) => a.lien !== "câble");
  const grand = wifis.slice(0, 11), petit = [...dedans.filter((a) => a.lien === "câble"), ...wifis.slice(11)];
  const pas = (2 * Math.PI) / Math.max(grand.length, 1), parColonne = 6;
  // Chacun sort du côté où il se trouvait, et n'en change plus tant qu'il est dehors.
  const gauche: Appareil[] = [], droite: Appareil[] = [], libres: Appareil[] = [];
  for (const a of dehors) {
    const v = avant.get(a.mac), cote = v?.cote || (v && Math.abs(Math.cos(v.angle)) > 0.05 ? Math.cos(v.angle) : 0);
    (cote < 0 ? gauche : cote > 0 ? droite : libres).push(a);
  }
  for (const a of libres) (gauche.length <= droite.length ? gauche : droite).push(a);
  return [
    ...grand.map((a, i) => neurone(a, { angle: -Math.PI / 2 + i * pas, loin: 0.79 })),
    // Entre deux nerfs du grand cercle, pour ne pas se trouver sur leur passage.
    ...petit.map((a, i) => neurone(a, { angle: -Math.PI / 2 + (Math.floor((i * Math.max(grand.length, petit.length)) / petit.length) + 0.5) * (grand.length >= petit.length ? pas : (2 * Math.PI) / petit.length), loin: 0.45 })),
    ...[-1, 1].flatMap((cote) => {
      const file = cote < 0 ? gauche : droite;
      return file.map((a, i) => {
        const colonne = Math.floor(i / parColonne);
        return neurone(a, { cote, colonne, hauteur: ((i % parColonne) + 0.5) / Math.min(parColonne, file.length - colonne * parColonne) });
      });
    }),
  ];
}

export function Carte({ etat, enLigne, choisi, choisir, anime, alertes, montres, fiche }: { fiche: ReactNode; montres: Set<string>; etat: Etat; alertes: Set<string>; anime: boolean; enLigne: (a: Appareil) => boolean; choisi: string; choisir: (mac: string) => void }) {
  const cadre = useRef<HTMLDivElement>(null);
  const toile = useRef<HTMLCanvasElement>(null);
  const fond = useRef<HTMLCanvasElement>(null);
  const boutons = useRef(new Map<string, HTMLButtonElement>());
  const neurones = useRef<Neurone[]>([]);
  const vise = useRef("");
  const volet = useRef<HTMLDivElement>(null);
  const poser = useRef(() => {});
  neurones.current = placer(etat, enLigne, new Map(neurones.current.map((n) => [n.a.mac, n])));
  const choix = useRef(choisi);
  choix.current = choisi;
  /** Les appareils que l'on fait briller un moment ; les autres s'effacent. */
  const brillent = useRef(montres);
  brillent.current = montres;
  const cherche = useRef(false);
  cherche.current = etat.scan_en_cours;
  const box = laBox(etat);

  useEffect(() => {
    const c = toile.current!, x = c.getContext("2d")!;
    const calme = !anime;
    // Deux tailles : la petite pour les étincelles, la grande pour les larges lueurs, qui resteraient grossières.
    // Chacune est faite à son premier usage : les faire toutes d'avance retardait l'ouverture.
    const halos = new Map<string, HTMLCanvasElement>();
    const points = new Worker(new URL("./points.worker.ts", import.meta.url), { type: "module" });
    const surfacePoints = fond.current!.transferControlToOffscreen();
    points.postMessage({ toile: surfacePoints }, [surfacePoints]);
    const couleurs = new Float32Array(TRANCHES * 3);
    let l = 0, h = 0, R = 0, k = 1, dpr = 1, image = 0, dernier = 0, avant = 0, radar = 0;
    let ondes: { debut: number; teinte: string; force: number }[] = [];
    const souris = { x: 0, y: 0, dx: 0, dy: 0 };
    const bouger = (e: PointerEvent) => {
      const r = cadre.current!.getBoundingClientRect();
      [souris.x, souris.y] = [(e.clientX - r.left) / r.width - 0.5, (e.clientY - r.top) / r.height - 0.5];
    };
    // Le réseau autour de la box : des synapses reliées à leurs voisines, sur la même sphère.
    const synapses = Array.from({ length: 230 }, (_, i) => {
      const y = 1 - (2 * (i + 0.5)) / 230, r = Math.sqrt(1 - y * y), a = i * 2.399963 + Math.random() * 0.25;
      return { x: Math.cos(a) * r, y, z: Math.sin(a) * r, voisines: [] as number[], eclat: 0, px: 0, py: 0, pz: 0 };
    });
    synapses.forEach((s, i) => {
      s.voisines = synapses.map((v, j) => [Math.hypot(s.x - v.x, s.y - v.y, s.z - v.z), j]).filter(([, j]) => j !== i).sort((a, b) => a[0] - b[0]).slice(0, 4).map(([, j]) => j);
    });
    const messagers = Array.from({ length: 16 }, () => ({ de: 0, vers: synapses[0].voisines[0], u: Math.random(), v: 1.6 + Math.random() * 2.2, reste: 0 }));
    const poussieres = Array.from({ length: 110 }, () => ({ a: Math.random() * 6.2832, r: Math.random(), v: 0.05 + Math.random() * 0.09 }));
    let filantes: { x: number; y: number; a: number; v: number; age: number; duree: number }[] = [], prochaine = 1;
    const etoiles = Array.from({ length: 70 }, () => [Math.random(), Math.random(), Math.random()]);
    const taille = () => {
      const r = cadre.current!.getBoundingClientRect();
      dpr = Math.min(devicePixelRatio, 2);
      [l, h] = [r.width, r.height];
      [c.width, c.height] = [Math.round(l * dpr), Math.round(h * dpr)];
      x.setTransform(dpr, 0, 0, dpr, 0, 0);
      // Une vraie sphère, avec de la place de chaque côté pour ceux qui sortent.
      R = Math.max(120, Math.min(h / 2 - 14, l / 2 - 130));
      k = Math.max(0.68, Math.min(1, R / 370));
      cadre.current!.style.setProperty("--k", k.toFixed(3));
      cadre.current!.style.setProperty("--bord", `${(R * 1.07).toFixed(1)}px`);
    };
    /** La place d'un appareil au repos. */
    const place = (n: Neurone) => {
      const marge = l / 2 - R;
      return n.cote
        ? [l / 2 + n.cote * (R + marge * (n.colonne ? 0.82 : 0.5)), 34 + (h - 90) * n.hauteur]
        : [l / 2 + Math.cos(n.angle) * R * n.loin, h / 2 - 8 * k + Math.sin(n.angle) * R * n.loin];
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
    const luire = (teinte: string, px: number, py: number, r: number, force: number) => {
      x.globalAlpha = Math.max(0, Math.min(1, force));
      const cote = r > 32 ? 256 : 64, cle = teinte + cote;
      let image = halos.get(cle);
      if (!image) halos.set(cle, (image = halo(teinte, cote)));
      x.drawImage(image, px - r, py - r, r * 2, r * 2);
    };

    function dessiner(ms: number) {
      // L'heure d'une image du navigateur peut précéder celle de la première, dessinée sans l'attendre.
      ms = Math.max(ms, avant);
      const t = calme ? 0 : ms / 1000, dt = Math.min(0.1, (ms - avant) / 1000);
      avant = ms;
      const cx = l / 2, cy = h / 2, liste = neurones.current;
      /** Un glissement de même allure, quel que soit le nombre d'images par seconde. */
      const glisser = (part: number) => (calme ? 1 : 1 - Math.pow(1 - part, dt * 33));
      x.globalCompositeOperation = "source-over";
      x.globalAlpha = 1;
      x.clearRect(0, 0, l, h);
      x.globalCompositeOperation = "lighter";

      x.fillStyle = "#b9c8d8";
      for (const [ex, ey, e] of etoiles) {
        x.globalAlpha = 0.12 + 0.3 * e * (0.6 + 0.4 * Math.sin(t * (0.4 + e) + e * 40));
        x.fillRect(ex * l, ey * h, 1 + e, 1 + e);
      }

      // Des poussières avancent vers nous : on est dans le réseau, pas devant.
      x.fillStyle = BLEUS[2];
      for (const p of poussieres) {
        p.r += calme ? 0 : dt * p.v * (0.35 + p.r * 1.8);
        if (p.r > 1) [p.r, p.a] = [0.08, Math.random() * 6.2832];
        x.globalAlpha = Math.sin(p.r * Math.PI) * 0.55;
        x.fillRect(cx + Math.cos(p.a) * p.r * l * 0.6, cy + Math.sin(p.a) * p.r * h * 0.65, 0.8 + p.r * 1.8, 0.8 + p.r * 1.8);
      }

      if (!calme && (prochaine -= dt) < 0) {
        prochaine = 0.5 + Math.random() * 1.7;
        const a = Math.random() * 6.2832;
        filantes.push({ x: cx - Math.cos(a) * l * 0.5 + (Math.random() - 0.5) * l * 0.5, y: cy - Math.sin(a) * h * 0.5 + (Math.random() - 0.5) * h * 0.5, a, v: 380 + Math.random() * 420, age: 0, duree: 0.9 + Math.random() * 0.8 });
      }
      filantes = filantes.filter((f) => (f.age += dt) < f.duree);
      for (const f of filantes) {
        const [ux, uy] = [Math.cos(f.a), Math.sin(f.a)], force = Math.sin((f.age / f.duree) * Math.PI), traine = 150 * force;
        const [fx, fy] = [f.x + ux * f.v * f.age, f.y + uy * f.v * f.age];
        const g = x.createLinearGradient(fx, fy, fx - ux * traine, fy - uy * traine);
        g.addColorStop(0, "rgba(190,225,255,.95)");
        g.addColorStop(1, "rgba(70,130,255,0)");
        x.strokeStyle = g;
        x.lineWidth = 1.5;
        x.globalAlpha = force * 0.85;
        x.beginPath();
        x.moveTo(fx, fy);
        x.lineTo(fx - ux * traine, fy - uy * traine);
        x.stroke();
        luire(TEINTES.reseau, fx, fy, 9, force);
      }

      if (cherche.current && !calme && t - radar > 2.6) {
        radar = t;
        ondes.push({ debut: t, teinte: TEINTES.noyau, force: 0.45 });
      }
      ondes = ondes.filter((o) => t - o.debut < 2.4);
      const fronts = ondes.map((o) => ({ ...o, r: ((t - o.debut) / 2.4) * 1.5, reste: o.force * (1 - (t - o.debut) / 2.4) }));
      /** Lumière apportée par les ondes à cette distance du noyau. */
      const vague = (r: number) => fronts.reduce((s, o) => s + o.reste * Math.max(0, 1 - Math.abs(r - o.r) / 0.13), 0);

      for (const n of liste) {
        const { vie } = n;
        if (calme) Object.assign(vie, { attente: 0, pousse: n.enLigne ? 1 : COUPE, touche: n.enLigne, eclat: 0 });
        else if (vie.attente > 0) vie.attente -= dt;
        else if (!n.enLigne) {
          // Il est parti : le nerf lâche la box et se rétracte jusqu'à lui.
          if (vie.touche) ondes.push({ debut: t, teinte: TEINTES.reseau, force: 0.7 });
          vie.touche = false;
          vie.pousse = vie.pousse > COUPE ? Math.max(COUPE, vie.pousse - dt / 1.5) : Math.min(COUPE, vie.pousse + dt / 2);
        } else if (vie.pousse < 1) vie.pousse = Math.min(1, vie.pousse + dt / vie.duree);
        else if (!vie.touche) {
          // Le nerf vient de toucher la box.
          vie.touche = true;
          if (n.enLigne) ondes.push({ debut: t, teinte: n.teinte, force: vie.duree > 2 ? 1.6 : 0.3 });
          if (n.enLigne && vie.duree > 2) vie.eclat = 1;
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
        const doux = glisser(n.enLigne ? 0.05 : 0.03);
        n.x += (vx - n.x) * doux;
        n.y += (vy - n.y) * doux;
        const b = boutons.current.get(n.a.mac);
        if (b) b.style.opacity = vie.attente > 0 && !vie.touche && !vie.ouverture ? "0" : efface ? "0.18" : "1";
        if (b) b.style.transform = `translate(${n.x.toFixed(1)}px,${n.y.toFixed(1)}px) translate(-50%,-26px) scale(${k.toFixed(3)})`;
      }

      poser.current();
      souris.dx += (souris.x - souris.dx) * glisser(0.05);
      souris.dy += (souris.y - souris.dy) * glisser(0.05);
      const [co, si] = [Math.cos(t * 0.06 + souris.dx * 0.7), Math.sin(t * 0.06 + souris.dx * 0.7)];
      const [cp, sp] = [Math.cos(souris.dy * 0.5), Math.sin(souris.dy * 0.5)];
      /** Tourne un point de la sphère, puis le pose sur l'écran. */
      const tourner = (p: { x: number; y: number; z: number }) => {
        const px = p.x * co - p.z * si, z = p.x * si + p.z * co;
        return [px, p.y * cp - z * sp, p.y * sp + z * cp];
      };
      // Autour des nerfs, la poussière prend la couleur de l'appareil en ligne le plus proche.
      for (let i = 0; i < TRANCHES; i++) {
        const a = ((i + 0.5) / TRANCHES) * 2 * Math.PI;
        let proche: Neurone | undefined, ecart = 9;
        for (const n of liste) {
          const e = n.enLigne ? Math.abs(Math.atan2(Math.sin(a - n.angle), Math.cos(a - n.angle))) : 9;
          if (e < ecart) [ecart, proche] = [e, n];
        }
        for (let j = 0; j < 3; j++) couleurs[i * 3 + j] += ((proche ? proche.vie.couleur[j] / 255 : 0) - couleurs[i * 3 + j]) * glisser(0.08);
      }
      points.postMessage({ l, h, dpr, R, calme, t: t % 3600, tour: [co, si, cp, sp], tourGrains: [Math.cos(-t * 0.05), Math.sin(-t * 0.05)], couleurs, ondes: fronts } satisfies Vue);

      x.lineCap = "round";
      for (const s of synapses) {
        const [px, py, z] = tourner(s);
        [s.px, s.py, s.pz] = [cx + px * R, cy + py * R, z];
        s.eclat *= 1 - glisser(0.07);
      }
      x.strokeStyle = BLEUS[1];
      x.lineWidth = 0.7;
      for (const devant of [false, true]) {
        x.globalAlpha = devant ? 0.13 : 0.06;
        x.beginPath();
        synapses.forEach((s, i) => {
          if (s.pz > 0 !== devant) return;
          for (const j of s.voisines) if (j > i || !synapses[j].voisines.includes(i)) { x.moveTo(s.px, s.py); x.lineTo(synapses[j].px, synapses[j].py); }
        });
        x.stroke();
      }
      // Les messagers filent de synapse en synapse, et chacune s'allume à leur passage.
      for (const m of calme ? [] : messagers) {
        m.u += dt * m.v;
        if (m.u >= 1) {
          synapses[m.vers].eclat = 1;
          const suites = synapses[m.vers].voisines.filter((j) => j !== m.de);
          [m.de, m.vers, m.u] = [m.vers, suites[Math.floor(Math.random() * suites.length)], 0];
          if (--m.reste < 0) {
            m.de = Math.floor(Math.random() * synapses.length);
            m.vers = synapses[m.de].voisines[Math.floor(Math.random() * 4)];
            m.reste = 6 + Math.floor(Math.random() * 14);
          }
        }
        const [s, v] = [synapses[m.de], synapses[m.vers]], fond = s.pz > 0 ? 1 : 0.4, q = Math.max(0, m.u - 0.55);
        const [mx, my] = [s.px + (v.px - s.px) * m.u, s.py + (v.py - s.py) * m.u];
        x.strokeStyle = BLEUS[2];
        x.lineWidth = 1.5;
        x.globalAlpha = 0.75 * fond;
        x.beginPath();
        x.moveTo(s.px + (v.px - s.px) * q, s.py + (v.py - s.py) * q);
        x.lineTo(mx, my);
        x.stroke();
        luire(TEINTES.reseau, mx, my, 7, 0.95 * fond);
      }
      for (const s of synapses) luire(TEINTES.reseau, s.px, s.py, 4 + s.eclat * 9, (s.pz > 0 ? 0.55 : 0.22) + s.eclat * 0.45);

      for (const n of liste) {
        const { vie } = n;
        if (vie.attente > 0 && !vie.touche) continue;
        // Il pousse lentement au départ, puis se précipite vers la box.
        const bout = 1 - vie.pousse * vie.pousse * (3 - 2 * vie.pousse);
        const fort = n.a.mac === vise.current || n.a.mac === choix.current;
        const [dx, dy] = [n.x - cx, n.y - cy], long = Math.hypot(dx, dy) || 1, [nx, ny] = [-dy / long, dx / long];
        const onde = Math.sin(t * 0.7 + n.phase) * (calme ? 0 : 7), pli = n.courbe * long * 0.5;
        const [ax, ay] = [cx + dx * 0.35 + nx * (pli + onde), cy + dy * 0.35 + ny * (pli + onde)];
        const [bx, by] = [cx + dx * 0.7 - nx * (pli * 0.6 - onde), cy + dy * 0.7 - ny * (pli * 0.6 - onde)];
        const sur = (u: number) => {
          const v = 1 - u, [k0, k1, k2, k3] = [v * v * v, 3 * v * v * u, 3 * v * u * u, u * u * u];
          return [k0 * cx + k1 * ax + k2 * bx + k3 * n.x, k0 * cy + k1 * ay + k2 * by + k3 * n.y];
        };
        x.strokeStyle = `rgb(${vie.couleur.map(Math.round)})`;
        x.beginPath();
        x.moveTo(n.x, n.y);
        for (let i = 1; i <= 26; i++) {
          const [px, py] = sur(1 - ((1 - bout) * i) / 26);
          x.lineTo(px, py);
        }
        const force = (0.16 + ((n.faible ? 0.3 : 0.5) - 0.16) * vie.presence + vie.eclat * 0.4) * vie.voile;
        x.globalAlpha = fort ? 0.3 : force * 0.22;
        x.lineWidth = fort ? 11 : n.cable ? 8 : 6;
        x.stroke();
        x.globalAlpha = fort ? 1 : force;
        x.lineWidth = n.cable ? 2.4 : n.faible || !n.enLigne ? 0.8 : 1.4;
        x.stroke();

        // Les petites ramifications qui donnent l'allure d'un nerf.
        x.lineWidth = 0.8;
        x.globalAlpha = force * 0.7;
        x.beginPath();
        for (const b of n.branches) {
          if (b.t < bout) continue;
          const [sx, sy] = sur(b.t), a = Math.atan2(dy, dx) + b.cote * (0.7 + 0.12 * Math.sin(t + b.t * 20)), q = a + b.cote * 0.5;
          const [mx, my] = [sx + Math.cos(a) * b.long * 0.6, sy + Math.sin(a) * b.long * 0.6];
          x.moveTo(sx, sy);
          x.quadraticCurveTo(mx, my, mx + Math.cos(q) * b.long * 0.6, my + Math.sin(q) * b.long * 0.6);
          x.moveTo(mx, my);
          x.lineTo(mx + Math.cos(a - b.cote * 0.4) * b.long * 0.4, my + Math.sin(a - b.cote * 0.4) * b.long * 0.4);
        }
        x.stroke();

        if (vie.pousse < 1 && n.enLigne) {
          // La pointe du nerf qui cherche la box, avec ses étincelles.
          const [px, py] = sur(bout);
          luire(n.teinte, px, py, 26 + 5 * Math.sin(t * 18), 0.95);
          luire(TEINTES.noyau, px, py, 11, 1);
          for (let i = 0; i < 7; i++) {
            const a = i * 0.9 + t * 5 + n.phase, d = 9 + 11 * Math.abs(Math.sin(t * 7 + i * 2));
            luire(n.teinte, px + Math.cos(a) * d, py + Math.sin(a) * d, 4, 0.8);
          }
        } else if (vie.presence > 0.05) {
          for (let i = 0; i < 3; i++) {
            const u = (t * n.vitesse + i / 3 + n.phase) % 1, sens = i === 1 ? 1 - u : u, eclat = Math.sin(u * Math.PI);
            for (let q = 0; q < 5; q++) {
              const v = sens + (i === 1 ? 1 : -1) * q * 0.014;
              if (v > bout && v < 1) { const [px, py] = sur(v); luire(n.teinte, px, py, (n.faible ? 5 : 8) - q, eclat * vie.presence * vie.voile * (0.95 - q * 0.18)); }
            }
          }
        }
        const recu = vague(Math.hypot(dx, dy) / R);
        luire(n.teinte, n.x, n.y, (fort ? 66 : 48) * k + vie.eclat * 60 + recu * 14, (0.14 + 0.28 * vie.presence + (fort ? 0.25 : 0) + vie.presence * 0.08 * Math.sin(t * 2 + n.phase) + vie.eclat * 0.6 + recu * 0.3) * vie.voile);
      }

      const ouvert = attache && liste.find((n) => n.a.mac === choix.current);
      if (attache && ouvert) {
        x.strokeStyle = `rgb(${ouvert.teinte})`;
        for (const [large, force] of [[6, 0.18], [1.5, 0.9]]) {
          x.lineWidth = large;
          x.globalAlpha = force;
          x.beginPath();
          x.moveTo(ouvert.x + Math.sign(attache[0] - ouvert.x) * 30 * k, ouvert.y);
          x.lineTo(...attache);
          x.stroke();
        }
      }

      for (const o of fronts) {
        // Une onde de lumière : un cœur fin dans une lueur large, sans bord dur.
        x.strokeStyle = `rgb(${o.teinte})`;
        x.beginPath();
        x.arc(cx, cy, o.r * R, 0, 6.2832);
        for (const [large, part] of [[34, 0.035], [22, 0.05], [12, 0.08], [5, 0.13], [1.4, 0.3]]) {
          x.lineWidth = large * (0.6 + o.r * 0.5);
          x.globalAlpha = Math.min(1, o.reste) * part;
          x.stroke();
        }
        if (o.force > 1) luire(o.teinte, cx, cy, 230, o.reste * 0.7 * (1 - o.r / 1.5));
      }

      const bat = calme ? 0.5 : 0.5 + 0.5 * Math.sin(t * 1.6);
      luire(TEINTES.noyau, cx, cy, 150 + bat * 14, 0.34 + bat * 0.1);
      luire(TEINTES.noyau, cx, cy, 80, 0.4);
      x.strokeStyle = `rgb(${TEINTES.noyau})`;
      x.lineWidth = 1.2;
      for (let i = 0; i < 2; i++) {
        const u = calme ? 0.3 : (t * 0.22 + i / 2) % 1;
        x.globalAlpha = (1 - u) * 0.35;
        x.beginPath();
        x.arc(cx, cy, 46 + u * 80, 0, 6.2832);
        x.stroke();
      }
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
    const surface = cadre.current!;
    if (!calme) surface.addEventListener("pointermove", bouger);
    return () => {
      surface.removeEventListener("pointermove", bouger);
      cancelAnimationFrame(image);
      mesure.disconnect();
      regard.disconnect();
      points.terminate();
    };
  }, [anime]);
  // Avant même la prochaine image : la fiche n'apparaît jamais au mauvais endroit.
  useLayoutEffect(() => poser.current(), [choisi]);

  return (
    <div className="carte" ref={cadre} onClick={(e) => e.target === e.currentTarget && choisir("")} onKeyDown={(e) => {
      if (e.key !== "Escape" || !choisi) return;
      boutons.current.get(choisi)?.focus();
      choisir("");
    }}>
      <canvas key={String(anime)} ref={fond} aria-hidden="true" />
      <canvas ref={toile} aria-hidden="true" />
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
