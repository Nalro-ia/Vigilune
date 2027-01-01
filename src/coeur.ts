import { invoke as appeler } from "@tauri-apps/api/core";

/** Les derniers refus, pour le rapport de problème : le message seul, jamais ce qui a été demandé. */
const refus: string[] = [];
export const invoke = <T = unknown>(commande: string, donnees?: Record<string, unknown>): Promise<T> =>
  appeler<T>(commande, donnees).catch((e) => {
    const texte = String(e);
    if (!refus.includes(texte)) refus.unshift(texte);
    refus.length = Math.min(refus.length, 8);
    throw e;
  });
/** La page peut s'ouvrir un instant avant que Tauri ne la connaisse : il refuse alors tout, sans rien exécuter. On attend qu'il réponde, 10 secondes au plus. */
export async function attendreTauri() {
  for (const fin = Date.now() + 10_000; Date.now() < fin; await new Promise((r) => setTimeout(r, 50))) {
    const refuse = await appeler("etat").then(() => false, (e) => String(e).includes("failed to acquire webview reference"));
    if (!refuse) return;
  }
}
export const lireRapport = () => appeler<string>("rapport", { erreurs: refus });
export const enregistrerRapport = (texte: string) => appeler<string>("enregistrer_rapport", { texte });
export const pageProblemes = () => appeler("page_problemes");
export const pageProjet = (page: "projet" | "licence" | "tiers") => appeler("page_projet", { page });

export type Niveau = "info" | "attention" | "critique";

export interface Appareil {
  mac: string; ip: string; nom_reseau: string; nom: string; marque: string; type: string;
  statut: "connu" | "a_identifier" | "surveille"; nouveau: boolean;
  premiere_vue: number; derniere_vue: number; mac_aleatoire: boolean;
  presente: string; modele: string; lien: string;
  /** Un nom compréhensible quand le sien est technique, sinon vide. */
  nom_clair: string;
  bande: string; signal: number; debit: number; mesure: number; examen: number;
  /** Depuis quand la box lui coupe Internet (0 : non). */
  bloque: number;
  /** Coupé d'office à son arrivée : personne ne l'a encore demandé pour lui. */
  auto: boolean;
}
/** Une porte ouverte sur un appareil de la maison. */
export interface Service { mac: string; port: number; nom: string; quoi: string; niveau: Niveau; conseil: string; etapes: string[]; accepte: boolean; premiere_vue: number }
export interface Porte {
  cle: string; sens: "ecoute" | "sortie"; programme: string; chemin: string; service: string;
  signature: string; editeur: string; proto: string; port: number; adresse: string; exposee: boolean;
  niveau: Niveau; raison: string; statut: "a_verifier" | "autorise" | "regle"; ouverte: boolean; bloque: boolean;
  premiere_vue: number; derniere_vue: number;
  description: string; lanceur: string; site: string; quoi: string; conseil: string;
}
export interface Evenement { id: number; quand: number; niveau: Niveau; categorie: string; titre: string; detail: string }
export interface Ouverture {
  cle: string; source: "regle" | "upnp" | "dmz"; nom: string; port: string; ip: string; proto: string; active: boolean; nouveau: boolean;
}
export interface Etat {
  demo: boolean; passerelle: string; version: string;
  /** Une version plus récente est publiée. */
  nouvelle: { version: string; notes: string; installee: boolean } | null;
  /** Un réseau pas (encore) surveillé : l'utilisateur doit dire s'il est chez lui. */
  ailleurs: { nom: string; refuse: boolean } | null;
  box: { presente: boolean; genre: "" | "bbox" | "freebox" | "livebox" | "demo"; pilotable: boolean; complete: boolean; lisible: boolean; modele: string; version: string; connectee: boolean; message: string }; ouvertures: Ouverture[];
  /** Les nouveaux appareils sont bloqués d'office. */
  barrage: boolean;
  niveau: "calme" | "attention" | "critique"; reseau: string; ce_pc: string; maintenant: number;
  dernier_passage: number; dernier_scan: number; scan_en_cours: boolean; fin_apprentissage: number;
  services: Service[]; portes_testees: number; examen_en_cours: string; examens_demandes: string[]; distributeurs: { quand: number; liste: string[] }; listes: { quand: number; nombre: number };
  bloques: string[];
  intrusions_lues: number; appareils: Appareil[]; portes: Porte[]; evenements: Evenement[];
  erreur: string; dossier: string;
}

/** En bits par seconde : reçu, envoyé. */
export interface Debit { maintenant: number; pc: [number, number][]; maison: { quand: number; recu: number; envoye: number }[]; ligne: number; suivie: boolean | null; par_minute: boolean }
export const lireDebit = () => invoke<Debit>("debit");
/** Des périodes [début, fin]. `veille` : quand Vigilune regardait ; en dehors, elle ne sait pas. */
export interface Presence { veille: [number, number][]; present: [number, number][] }
export const lirePresence = (mac: string) => invoke<Presence>("presence", { mac });
export const lireJournal = (depuis: number) => invoke<Evenement[]>("journal", { depuis });
export const chercherMaj = () => invoke<boolean>("chercher_maj");
export const installerMaj = () => invoke("installer_maj");
export const pageMaj = () => invoke("page_maj");
export const lireEtat = () => invoke<Etat>("etat");
export const sonder = (mac: string) => invoke<boolean>("sonder", { mac });
export const ouvrirPage = () => invoke<{ adresse: string; largeur: number; points: boolean[] }>("ouvrir_page");
export const fermerPage = () => invoke("fermer_page");
export const connecterBox = (secret: string) => invoke("connecter_box", { secret });
export const oublierBox = () => invoke("oublier_box");
export const ouverturesLues = () => invoke("ouvertures_lues");
export const examiner = (mac: string) => invoke("examiner", { mac });
export const accepterService = (s: Service, accepte: boolean) => invoke("accepter_service", { mac: s.mac, port: s.port, accepte });
export const definirFoyer = (oui: boolean) => invoke("definir_foyer", { oui });
export const scanner = () => invoke("scanner");
export const intrusionsLues = () => invoke("intrusions_lues");
export const definirPorte = (cle: string, statut: Porte["statut"]) => invoke("definir_porte", { cle, statut });
export const definirAppareil = (a: Appareil, m: Partial<Pick<Appareil, "nom" | "type" | "statut">>) =>
  invoke("definir_appareil", { mac: a.mac, nom: m.nom ?? a.nom, genre: m.type ?? a.type, statut: m.statut ?? a.statut });

export const prevoirBarrage = () => invoke<number>("prevoir_barrage");
export const definirBarrage = (oui: boolean) => invoke("definir_barrage", { oui });
export const prevoirBlocage = (mac: string) => invoke<number>("prevoir_blocage", { mac });
export const bloquerAppareil = (mac: string, oui: boolean) => invoke(oui ? "bloquer_appareil" : "debloquer_appareil", { mac });
export const bloquerProgramme = (chemin: string, bloquer: boolean) => invoke("bloquer_programme", { chemin, bloquer });

/** L'empreinte SHA-256 d'un programme. Rien n'est envoyé. */
export const empreinte = (chemin: string) => invoke<string>("empreinte", { chemin });

export const TYPES: Record<string, string> = {
  telephone: "Téléphone", tablette: "Tablette", ordinateur: "Ordinateur", tv: "TV", console: "Console",
  montre: "Montre", imprimante: "Imprimante", objet: "Objet connecté", box: "Box", autre: "Autre",
};

export const nomAppareil = (a: Appareil) =>
  a.nom || a.nom_clair || a.presente || a.nom_reseau || (a.type === "box" ? "Box Internet" : a.marque ? `Appareil ${a.marque.split(/[ ,]/)[0]}` : "Appareil sans nom");

/** La box de la maison : celle qui mène à Internet, même si un autre appareil se dit « box ». */
export const laBox = (etat: Etat) => {
  const box = etat.appareils.filter((a) => a.type === "box" || a.ip === etat.passerelle).sort((a, b) => b.derniere_vue - a.derniere_vue);
  return box.find((a) => a.ip === etat.passerelle) ?? box[0];
};

/** Une piste en clair quand l'appareil ne dit pas lui-même ce qu'il est. */
export function piste(a: Appareil): string {
  const m = a.marque.toLowerCase();
  if (a.presente || a.modele) {
    // Certains appareils répètent leur nom dans leur modèle : une seule fois suffit.
    const [nom, modele] = [a.presente.toLowerCase(), a.modele.toLowerCase()];
    const dit = nom.includes(modele) ? a.presente : modele.includes(nom) ? a.modele : `${a.presente}, ${a.modele}`;
    return `Il se présente lui-même comme « ${dit} ».`;
  }
  if (a.type !== "box" && a.nom_reseau) {
    const marques: [RegExp, string][] = [[/redmi|xiaomi|poco|^mi-/i, "Xiaomi"], [/galaxy|^sm-/i, "Samsung"], [/iphone|ipad/i, "Apple"], [/pixel/i, "Google"]];
    const marque = marques.find(([m]) => m.test(a.nom_reseau))?.[1];
    const genre = { telephone: "un téléphone", tablette: "une tablette", montre: "une montre" }[a.type];
    return `Votre box le connaît sous le nom « ${a.nom_reseau} »${genre ? ` : sans doute ${genre}${marque ? ` ${marque}` : ""}` : ""}.`;
  }
  if (a.type === "box") return a.nom_reseau ? `C'est votre box Internet. Son nom technique est « ${a.nom_reseau} ».` : "C'est votre box Internet.";
  if (m.includes("nintendo")) return "C'est une console Nintendo, sans doute une Switch.";
  if (m.includes("sony interactive")) return "C'est une PlayStation.";
  if (m.includes("amazon")) return "C'est un appareil Amazon : enceinte Echo (Alexa), clé Fire TV, liseuse Kindle ou sonnette Ring.";
  if (m.includes("apple")) return "C'est un appareil Apple : iPhone, iPad, montre, Mac ou Apple TV.";
  if (a.mac_aleatoire) return "Il cache sa marque, comme le font les téléphones, tablettes et montres récents. C'est sans doute l'un d'eux.";
  if (a.marque) return `Sa puce réseau est fabriquée par ${a.marque}, ce qui n'est pas toujours la marque écrite sur l'appareil.`;
  return "Il ne donne aucune information sur lui.";
}

/** Un répéteur Wi-Fi n'a pas de type à lui : son nom ou son modèle le dit. */
const seDit = (a: Appareil, mots: RegExp) => mots.test(`${nomAppareil(a)} ${a.modele} ${a.nom_reseau}`);
export const estRepeteur = (a: Appareil) => seDit(a, /r[ée]p[ée]teur|repeater|extender|\bRE\d{3}/i);

/** Ce que l'on perd en coupant Internet à cet appareil, en exemples de tous les jours. */
export function sansInternet(a: Appareil): string {
  if (estRepeteur(a)) return "Il ne reçoit plus ses mises à jour.";
  if (a.type === "tv" && seDit(a, /d[ée]codeur|bbox ?tv|freebox|player/i)) return "Plus de replay, ni de chaînes reçues par Internet.";
  if (a.type === "tv" && seDit(a, /fire ?tv|chromecast|stick|cl[ée] tv/i)) return "Plus de Netflix, de YouTube ni d'autres applications sur cette clé. La télé, elle, marche toujours.";
  return {
    telephone: "Plus de sites, de messages ni de vidéos avec le Wi-Fi de la maison. En 4G ou 5G, il garde Internet.",
    tablette: "Plus de sites, de messages ni de vidéos avec le Wi-Fi de la maison.",
    ordinateur: "Plus de sites, de mails ni de mises à jour.",
    tv: "Plus de Netflix, de YouTube ni d'autres applications. Les chaînes reçues par une antenne marchent toujours.",
    console: "Plus de jeu en ligne ni de téléchargement. Les jeux installés marchent encore, sauf ceux qui exigent Internet.",
    montre: "Plus de notifications ni de synchronisation par le Wi-Fi.",
    imprimante: "Vous pouvez toujours imprimer depuis la maison, mais plus de l'extérieur.",
    objet: "Son application risque de ne plus le commander, même à la maison : beaucoup d'objets connectés passent par Internet.",
  }[a.type] ?? "Ses applications et ses mises à jour ne marchent plus.";
}

/** Ce que vaut le Wi-Fi d'un appareil. Seuils habituels des box. */
export function wifi(a: Appareil): { note: "bon" | "moyen" | "faible"; barres: number; conseil: string } {
  const fixe = a.type === "tv" || a.type === "console" || a.type === "ordinateur";
  const cable = fixe ? " Le mieux pour un appareil qui ne bouge pas : un câble jusqu'à la box." : "";
  if (a.signal <= -75) return { note: "faible", barres: 1, conseil: `Trop loin de la box, ou trop de murs entre les deux. Rapprochez-le, dégagez la box, ou ajoutez un répéteur.${cable}` };
  if (a.signal <= -60) return { note: "moyen", barres: 2, conseil: `Suffisant pour une vidéo ou Internet. Si c'est lent, rapprochez-le de la box.${cable}` };
  if (a.bande === "2,4") return { note: "bon", barres: 3, conseil: "Il capte bien, mais sur la bande 2,4 GHz, la plus lente. S'il accepte le 5 GHz, il ira plus vite dessus." };
  return { note: "bon", barres: 3, conseil: "Rien à faire." };
}

export function quand(t: number, maintenant: number): string {
  if (!t) return "jamais";
  const s = Math.max(0, maintenant - t);
  if (s < 90) return "à l'instant";
  if (s < 3600) return `il y a ${Math.round(s / 60)} min`;
  const d = new Date(t * 1000);
  const heure = d.toLocaleTimeString("fr-FR", { hour: "2-digit", minute: "2-digit" });
  if (d.toDateString() === new Date(maintenant * 1000).toDateString()) return `aujourd'hui à ${heure}`;
  return `${d.toLocaleDateString("fr-FR", { day: "numeric", month: "short" })} à ${heure}`;
}

/** Depuis combien de temps, sans date. */
export function ilya(t: number, maintenant: number): string {
  const s = Math.max(0, maintenant - t), jours = Math.round(s / 86_400);
  if (s < 90) return "à l'instant";
  if (s < 3600) return `il y a ${Math.round(s / 60)} min`;
  if (s < 86_400) return `il y a ${Math.floor(s / 3600)} h`;
  if (jours < 60) return `il y a ${jours} jour${jours > 1 ? "s" : ""}`;
  return `il y a ${Math.floor(jours / 30.4)} mois`;
}

export const ip = (texte: string) => texte.split(".").reduce((n, p) => n * 256 + Number(p), 0);
