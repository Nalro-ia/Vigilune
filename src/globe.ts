/** Le globe de l'accueil, dessiné tout entier par la carte graphique. Trois styles ; seul celui qui est choisi est préparé. */

export const STYLES = ["atmosphere", "terre", "bouclier"] as const;
export type Style = (typeof STYLES)[number];
/** Le style choisi dans « Paramètres » ; la Terre tant que rien n'est choisi. */
export const styleChoisi = (): Style => STYLES.find((s) => s === localStorage.getItem("globe")) ?? "terre";
/** Les points prennent la couleur de l'appareil le plus proche, par tranche de tour. */
export const TRANCHES = 36;
export const ONDES = 5;
/** Nombres par lien (x, y, courbe, phase, pousse, largeur, force, couleur) et par lueur (x, y, taille, force, anneau, couleur). */
export const PAR_LIEN = 10, PAR_LUEUR = 8;

/** Ce que le globe a trouvé sur ce PC : le nom de la carte graphique, si elle sert vraiment, et la finesse retenue (0 : la plus fine). */
export interface Reglage { carte: string; moteur: "carte" | "processeur" | "aucun"; palier: number }
/** Le dernier réglage trouvé, pour « Paramètres ». */
export const reglageTrouve = (): Reglage | null => { try { return JSON.parse(localStorage.getItem("affichage") ?? "null"); } catch { return null; } };
/* Là où vit le fuseau horaire du PC : latitude et longitude de sa ville. Rien n'est demandé à Internet. */
const VILLES: Record<string, [number, number]> = {
  "Europe/Paris": [48.9, 2.3], "Europe/Brussels": [50.8, 4.4], "Europe/Luxembourg": [49.6, 6.1], "Europe/Zurich": [47.4, 8.5], "Europe/Monaco": [43.7, 7.4], "Europe/London": [51.5, -0.1], "Europe/Madrid": [40.4, -3.7], "Europe/Lisbon": [38.7, -9.1], "Europe/Berlin": [52.5, 13.4], "Europe/Rome": [41.9, 12.5],
  "America/Toronto": [45.5, -73.6], "America/Montreal": [45.5, -73.6], "America/Halifax": [44.6, -63.6], "America/Martinique": [14.6, -61.1], "America/Guadeloupe": [16.2, -61.5], "America/Cayenne": [4.9, -52.3], "America/Miquelon": [46.8, -56.2], "America/Port-au-Prince": [18.5, -72.3],
  "Indian/Reunion": [-20.9, 55.5], "Indian/Mayotte": [-12.8, 45.2], "Pacific/Noumea": [-22.3, 166.5], "Pacific/Tahiti": [-17.5, -149.6], "Africa/Casablanca": [33.6, -7.6], "Africa/Algiers": [36.8, 3.1], "Africa/Tunis": [36.8, 10.2], "Africa/Dakar": [14.7, -17.4], "Africa/Abidjan": [5.3, -4.0],
};
/** Ailleurs, le décalage horaire donne la longitude, et l'heure d'été l'hémisphère : une estimation, à une heure près environ. */
export function lieuDuPc(quand = new Date()): [number, number] {
  const connu = VILLES[Intl.DateTimeFormat().resolvedOptions().timeZone];
  if (connu) return connu;
  const [hiver, ete] = [0, 6].map((mois) => -new Date(quand.getFullYear(), mois, 1).getTimezoneOffset() / 60);
  return [hiver === ete ? 0 : ete > hiver ? 45 : -35, Math.min(hiver, ete) * 15];
}
/** 1 en plein jour, 0 la nuit, entre les deux à l'aube et au crépuscule : d'après la hauteur du Soleil à cet endroit. */
export function clarte([latitude, longitude]: [number, number], quand = new Date()) {
  const rad = Math.PI / 180, jour = (quand.getTime() - Date.UTC(quand.getUTCFullYear(), 0, 1)) / 864e5, b = 2 * Math.PI * (jour - 81) / 365;
  const penche = -23.44 * Math.cos(2 * Math.PI * (jour + 10) / 365) * rad, ecart = 9.87 * Math.sin(2 * b) - 7.53 * Math.cos(b) - 1.5 * Math.sin(b);
  const angle = ((jour % 1) * 360 - 180 + longitude + ecart / 4) * rad;
  const hauteur = Math.asin(Math.sin(latitude * rad) * Math.sin(penche) + Math.cos(latitude * rad) * Math.cos(penche) * Math.cos(angle)) / rad;
  const u = Math.max(0, Math.min(1, (hauteur + 6) / 10));
  return u * u * (3 - 2 * u);
}
/** Nombre de pixels au plus, du plus fin au plus léger. */
const PALIERS = [2.4e6, 1e6, 4.5e5, 2.5e5];

/** Tout ce qu'il faut pour une image. Les places sont en pixels depuis la box. */
export interface Vue {
  l: number; h: number; dpr: number; R: number; t: number;
  /** L'animation est coupée : une image identique à la précédente n'est pas redessinée. */
  fige: boolean;
  /** Cosinus et sinus de la rotation, puis de l'inclinaison. */
  tour: number[];
  /** Où en est le balayage d'une recherche, et sa force. */
  balai: number[];
  /** Activité de la maison, de 0 à 1, et chemin parcouru par la lumière. */
  vif: number; flux: number;
  /** Sur la Terre : 1 en plein jour, 0 la nuit. */
  clarte: number;
  couleurs: Float32Array; ondes: Float32Array; teintes: Float32Array;
  filante: number[]; eclat: number;
  liens: Float32Array; lueurs: Float32Array;
}

/* Commun à tout ce qui vit sur la sphère : rotation, ondes nées en un point de la surface, balayage. */
const SPHERE = `
precision highp float;
uniform vec2 ecran; uniform float dpr, rayon, temps; uniform vec4 tour; uniform vec2 balai;
uniform float vif; uniform vec4 ondes[5]; uniform vec4 teintes[5];
/* Les trois sentinelles du bouclier, chacune sur son orbite penchée. */
const vec2 ORBITE = vec2(1.24, 0.36);
vec2 penche(int i) { return i == 0 ? vec2(0.921, 0.389) : i == 1 ? vec2(0.921, -0.389) : vec2(0.998, -0.060); }
float angle(int i) { return i == 0 ? temps*0.30 + 0.4 : i == 1 ? 2.6 - temps*0.26 : temps*0.22 + 4.4; }
vec3 sentinelle(int i) { float o = angle(i); vec2 k = penche(i), e = vec2(cos(o), sin(o))*ORBITE; return vec3(e.x*k.x - e.y*k.y, e.x*k.y + e.y*k.x, sin(o)); }
vec3 tourner(vec3 p) { float z = p.x*tour.y + p.z*tour.x; return vec3(p.x*tour.x - p.z*tour.y, p.y*tour.z - z*tour.w, p.y*tour.w + z*tour.z); }
/* Les ondes glissent sur la surface : c'est ce qui donne le volume. */
vec4 lumiere(vec3 p) {
  vec4 s = vec4(0.0);
  for (int i = 0; i < 5; i++) { float d = acos(clamp(dot(p, ondes[i].xyz), -1.0, 1.0)) - ondes[i].w; float f = teintes[i].a * exp(-d*d*(d > 0.0 ? 90.0 : 14.0)); s += vec4(teintes[i].rgb, 1.0) * f; }
  float a = mod(balai.x - atan(p.x, p.z), 6.2831853);
  s += vec4(0.38, 0.84, 0.95, 1.0) * balai.y * (exp(-a * 1.9) * smoothstep(0.0, 0.35, a) + 0.45*exp(-(a - 0.22)*(a - 0.22)*70.0));
  if (style > 1.5) for (int i = 0; i < 3; i++) s += vec4(0.30, 0.78, 1.0, 0.7) * 0.62 * exp((dot(p, normalize(sentinelle(i))) - 1.0)*34.0);
  return s;
}
vec3 detourner(vec3 p) { float y = p.y*tour.z + p.z*tour.w, z = -p.y*tour.w + p.z*tour.z; return vec3(p.x*tour.x + z*tour.y, y, -p.x*tour.y + z*tour.x); }
vec4 poser(vec3 p, float gonfle) { vec2 q = p.xy * rayon * gonfle * (1.0 + 0.05*p.z) / (ecran*0.5); return vec4(q.x, -q.y, 0.0, 1.0); }
`;
const BRUIT = `
float alea(vec3 p) { return fract(sin(dot(p, vec3(17.1, 113.5, 71.7))) * 43758.5453); }
float bruit(vec3 p) { vec3 i = floor(p), f = fract(p); f = f*f*(3.0-2.0*f);
  return mix(mix(mix(alea(i), alea(i+vec3(1,0,0)), f.x), mix(alea(i+vec3(0,1,0)), alea(i+vec3(1,1,0)), f.x), f.y), mix(mix(alea(i+vec3(0,0,1)), alea(i+vec3(1,0,1)), f.x), mix(alea(i+vec3(0,1,1)), alea(i+vec3(1,1,1)), f.x), f.y), f.z); }
float relief(vec3 q) { q = q*2.0 + vec3(5.3, 1.7, 9.1); return bruit(q)*0.56 + bruit(q*2.3)*0.28 + bruit(q*5.1)*0.16; }
const vec3 SOLEIL = vec3(-0.66, -0.56, -0.50);
`;
const PROGRAMMES: Record<string, [string, string]> = {
  /* Le ciel, l'atmosphère et l'ombre de la sphère : un seul rectangle. */
  fond: [`attribute vec2 a; varying vec2 v; uniform vec2 ecran; uniform float rayon; void main() { v = a * ecran * 0.5 / rayon; v.y = -v.y; gl_Position = vec4(a, 0.0, 1.0); }`,
    SPHERE + BRUIT + `varying vec2 v; uniform sampler2D monde; uniform vec4 filante; uniform float eclat, clarte;
/* Deux calculs de la longitude, pour ne jamais voir la couture de la carte. */
vec3 lire(vec3 q, float flou) { float y = 0.5 + asin(clamp(q.y, -1.0, 1.0))/3.14159265;
  vec3 a = texture2D(monde, vec2(atan(q.x, q.z)/6.2831853 + 0.5, y), flou).rgb, b = texture2D(monde, vec2(atan(-q.x, -q.z)/6.2831853, y), flou).rgb; return q.z > 0.0 ? a : b; }
float villes(vec3 t) { return max(0.0, t.r - 0.82*t.b - 0.02); }
/* Un rideau d'aurore : une ligne qui ondule autour du pôle, et des rayons qui montent. */
vec3 aurore(vec3 q, float sens) {
  float a = atan(q.x, q.z), y = -q.y*sens; vec2 k = vec2(sin(a), cos(a));
  float pli = bruit(vec3(k*1.7, temps*0.09 + sens*7.0))*0.26 + bruit(vec3(k*5.0, temps*0.16))*0.07;
  float d = y - 0.50 - pli, rayons = 0.22 + 0.55*bruit(vec3(k*13.0, temps*0.30)) + 0.55*pow(bruit(vec3(k*38.0, temps*0.5)), 2.0), vive = smoothstep(0.30, 0.75, bruit(vec3(k*1.3, temps*0.07 + 11.0)));
  return (vec3(0.06, 0.95, 0.56)*exp(-max(d, 0.0)*13.0) + vec3(0.62, 0.22, 1.00)*exp(-max(d, 0.0)*4.2)*smoothstep(0.02, 0.24, d)*0.95) * smoothstep(-0.010, 0.018, d) * rayons * (0.35 + vive);
}
void main() {
  float r = length(v); float lever = temps*0.045 - 2.25; vec2 etoile = vec2(cos(lever), sin(lever))*1.015; vec3 c = vec3(0.010, 0.018, 0.040);
  float haut = 0.62 + 0.38 * dot(normalize(v + 0.0001), style < 0.5 ? etoile/1.015 : normalize(vec2(-0.55, -0.83)));
  if (r < 1.0) {
    float z = sqrt(1.0 - r*r); vec3 p = vec3(v, z);
    c = mix(vec3(0.012, 0.030, 0.085), vec3(0.004, 0.012, 0.030), z);
    c += vec3(0.05, 0.17, 0.48) * pow(1.0 - z, 2.6) * haut * 1.15;
    c += vec3(0.25, 0.52, 1.00) * pow(1.0 - z, 9.0) * haut * 0.75;
    if (style > 0.5 && style < 1.5) {
      vec3 q = detourner(p), carte = lire(q, -0.6), flou = lire(q, 3.2);
      float jour = smoothstep(0.12, 0.80, dot(p, SOLEIL)), sol = smoothstep(0.045, 0.16, carte.b);
      // La nuit : océans presque noirs, terres à peine éclairées par la Lune.
      c = vec3(0.004, 0.012, 0.034) + carte.bgr*vec3(0.16, 0.36, 0.0) + vec3(0.0, 0.0, carte.b*0.52) + vec3(0.012, 0.024, 0.034)*sol;
      c += (vec3(0.05, 0.16, 0.34) + sol*vec3(0.10, 0.13, 0.08)) * jour * 1.5;
      float nuage = bruit(q*vec3(3.0, 7.0, 3.0) + vec3(temps*0.02, 0.0, 0.0))*0.6 + bruit(q*vec3(7.0, 15.0, 7.0) - vec3(temps*0.03))*0.4;
      c += vec3(0.10, 0.15, 0.24) * smoothstep(0.56, 0.86, nuage) * (0.16 + 2.0*jour);
      // Les villes : un point vif, et sa lueur dans l'air autour.
      float nuit = 1.0 - jour, vie = 0.82 + 0.45*vif;
      c += vec3(1.0, 0.74, 0.40) * min(1.8, villes(carte)*4.8) * nuit * vie * (0.86 + 0.14*sin(temps*2.2 + alea(floor(q*60.0))*40.0));
      c += vec3(1.0, 0.50, 0.17) * min(0.90, villes(flou)*5.0) * nuit * vie;
      c += vec3(0.06, 0.20, 0.55) * pow(1.0 - z, 3.0) * (0.26 + 1.3*jour) + vec3(0.40, 0.68, 1.00) * pow(1.0 - z, 7.0) * (0.10 + 1.6*jour);
      if (clarte > 0.0) {
        // Le jour : la même photo, où le clair, le chaud et le froid du sol disent désert, forêt ou glace.
        vec3 teint = lire(q, 1.2); float ville = villes(teint), aride = smoothstep(0.09, 0.24, teint.b)*(1.0 - smoothstep(0.02, 0.10, ville)), glace = smoothstep(0.000, 0.030, teint.g - teint.r)*smoothstep(0.17, 0.27, teint.b);
        vec3 terre = mix(vec3(0.075, 0.165, 0.060), vec3(0.430, 0.330, 0.185), aride); terre = mix(terre, vec3(0.62, 0.70, 0.78), glace);
        terre *= 0.80 + 0.40*bruit(q*26.0);
        vec3 mer = mix(vec3(0.010, 0.060, 0.170), vec3(0.016, 0.115, 0.240), smoothstep(0.03, 0.10, lire(q, 4.0).b));
        vec3 soleil = normalize(vec3(-0.52, -0.50, 0.69)); float eclaire = smoothstep(-0.25, 0.95, dot(p, soleil));
        vec3 d = mix(mer, terre, smoothstep(0.075, 0.105, max(carte.b, ville*2.0))) * (0.10 + 1.15*eclaire);
        d += vec3(0.55, 0.62, 0.66) * pow(max(dot(reflect(-soleil, p), vec3(0.0, 0.0, 1.0)), 0.0), 22.0) * (1.0 - sol) * 0.35;
        d = mix(d, vec3(0.66, 0.73, 0.80)*(0.12 + 0.95*eclaire), smoothstep(0.54, 0.84, nuage)*0.62);
        d += vec3(0.10, 0.30, 0.68) * pow(1.0 - z, 2.4) * (0.25 + 0.9*eclaire) + vec3(0.45, 0.72, 1.00) * pow(1.0 - z, 7.0) * (0.15 + 0.8*eclaire);
        c = mix(c, d, clarte);
      }
    }
    if (style < 0.5) {
      vec3 q = detourner(p), w = q*1.5 + vec3(0.0, temps*0.018, 0.0); w += 0.9*vec3(bruit(w*1.6), bruit(w*1.6 + 9.0), bruit(w*1.6 + 21.0));
      float fil = 1.0 - abs(2.0*bruit(w*2.1) - 1.0), masse = bruit(w*0.9 + 4.0);
      float proche = 0.35 + 0.65*max(dot(p, vec3(etoile*0.9, 0.35)), 0.0);
      // La brume, et de la lumière qui la traverse.
      c += vec3(0.012, 0.045, 0.130) * smoothstep(0.45, 0.90, masse) * proche * 1.4;
      c += vec3(0.12, 0.42, 1.00) * pow(fil, 4.0)*0.11 * smoothstep(0.25, 0.75, masse) * proche * (0.75 + 0.5*vif);
      c += (aurore(q, 1.0) + aurore(q, -1.0)*0.8) * (0.62 + 0.26*vif) * smoothstep(0.0, 0.30, z);
      vec3 q2 = detourner(vec3(v, -z)); c += (aurore(q2, 1.0) + aurore(q2, -1.0)) * 0.13;
    }
    if (style > 1.5) {
      // Le champ de force : un bord irisé et une onde d'énergie qui remonte lentement.
      float bande = p.y + 1.25 - 2.5*fract(1.0 - temps*0.075);
      c = c*0.55 + mix(vec3(0.02, 0.30, 0.46), vec3(0.24, 0.12, 0.62), smoothstep(-0.8, 0.8, v.x*0.6 + v.y + 0.3*sin(temps*0.2))) * pow(1.0 - z, 2.6) * 0.75;
      c += vec3(0.05, 0.28, 0.42) * exp(-bande*bande*70.0) * (0.10 + 0.55*(1.0 - z));
    }
    vec4 l = lumiere(p); c += l.rgb * 0.13;
    vec4 d = lumiere(vec3(v, -z)); c += d.rgb * 0.035;
  }
  else { vec2 q = v*34.0, i = floor(q); float n = fract(sin(dot(i, vec2(41.3, 289.1)))*43758.5453);
    if (n > 0.90) { float m = fract(n*733.0); c += vec3(0.62, 0.78, 1.0) * smoothstep(0.075, 0.0, length(fract(q) - 0.25 - 0.5*vec2(m, fract(n*1931.0)))) * (0.18 + 0.55*m) * (0.7 + 0.3*sin(temps*(0.5 + m) + n*90.0)); } }
  if (style > 0.5 && style < 1.5) {
    if (r >= 1.0) { vec2 w = mat2(0.80, 0.60, -0.60, 0.80)*v; w += 0.35*vec2(bruit(vec3(w*1.7, 4.0)), bruit(vec3(w*1.7, 21.0))); float b = relief(vec3(w*0.62, 3.0)), b2 = relief(vec3(w*0.50 + 4.0, 7.0)); c += vec3(0.11, 0.05, 0.22)*smoothstep(0.46, 0.80, b)*0.55 + vec3(0.02, 0.10, 0.20)*smoothstep(0.44, 0.80, b2)*0.55; }
    // La Lune : 27 % de la largeur de la Terre, comme en vrai (seule la distance est raccourcie). Elle passe derrière, puis devant.
    float o = temps*0.11 + 3.6; vec2 s = vec2(v.x/1.52, 0.0); s.y = (v.y - 0.16*s.x)/0.50; float f = length(s);
    float trait = abs(f - 1.0)*f / length(vec2(s.x/1.52 - s.y*0.2105, s.y*2.0)), suit = mod(o - atan(s.y, s.x), 6.2831853);
    if (s.y > 0.0 || r > 1.0) c += vec3(0.30, 0.52, 0.95) * smoothstep(1.6/rayon, 0.3/rayon, trait) * (0.10 + 0.60*exp(-suit*1.1));
    vec3 lune = vec3(cos(o)*1.52, sin(o)*0.50 + cos(o)*0.16, sin(o)); float t = 0.273*(1.0 + 0.05*lune.z), d = length(v - lune.xy)/t;
    if (d < 1.0 && (lune.z > 0.0 || r > 1.0)) {
      vec3 m = vec3((v - lune.xy)/t, sqrt(1.0 - d*d)); float mers = smoothstep(0.40, 0.66, relief(m*0.95 + 2.0)), grain = bruit(m*9.0)*0.5 + bruit(m*21.0)*0.5;
      vec3 sol = mix(vec3(0.62, 0.64, 0.68), vec3(0.27, 0.29, 0.34), mers) * (0.72 + 0.50*grain);
      // Devant la Terre, on la voit surtout du côté de l'ombre : les noms restent lisibles.
      float clair = max(dot(m, normalize(vec3(-0.66, -0.56, mix(0.42, -0.30, smoothstep(-0.2, 0.7, lune.z))))), 0.0);
      c = mix(c, sol*(vec3(0.035, 0.050, 0.085) + 1.05*clair), smoothstep(1.0, 1.0 - 2.5/(t*rayon), d));
    }
  }
  if (style > 1.5) {
    for (int i = 0; i < 3; i++) {
      vec2 k = penche(i), w = vec2(v.x*k.x + v.y*k.y, v.y*k.x - v.x*k.y)/ORBITE; float f = length(w), o = angle(i);
      float trait = abs(f - 1.0)*f / length(w/ORBITE), suit = mod((i == 1 ? -1.0 : 1.0)*(o - atan(w.y, w.x)), 6.2831853);
      if (w.y > 0.0 || r > 1.0) c += vec3(0.22, 0.66, 1.0) * smoothstep(1.8/rayon, 0.3/rayon, trait) * (0.07 + 0.95*exp(-suit*1.7));
      // La sentinelle : un losange de lumière.
      vec3 n = sentinelle(i); vec2 d = v - n.xy;
      if (n.z > 0.0 || r > 1.0) { float t = 1.0 + 0.25*n.z; c += vec3(0.75, 0.95, 1.0)*smoothstep(0.021*t, 0.014*t, abs(d.x)*1.25 + abs(d.y)*0.8) + vec3(0.12, 0.55, 0.95)*exp(-dot(d, d)*620.0)*0.75; }
    }
  }
  if (style < 0.5) {
    // Le lever d'étoile : un noyau, une aigrette et un reflet étiré le long du bord.
    vec2 d = v - etoile, u = etoile/1.015; float a = dot(d, u), b = dot(d, vec2(-u.y, u.x)), dehors = smoothstep(0.985, 1.004, r);
    c += vec3(1.0, 0.97, 0.92) * exp(-dot(d, d)*1500.0) * dehors * 1.3;
    c += vec3(0.40, 0.68, 1.0) * (exp(-length(d)*9.0)*0.62 + exp(-abs(a)*70.0 - abs(b)*4.5)*0.55) * mix(0.30, 1.0, dehors);
    c += vec3(0.30, 0.60, 1.0) * exp(-abs(r - 1.0)*85.0) * exp(-dot(d, d)*1.6) * 0.85;
    // Deux fines couches de haute atmosphère.
    if (r > 1.0) c += vec3(0.10, 0.34, 0.80) * (exp(-pow((r - 1.028)*230.0, 2.0)) + 0.55*exp(-pow((r - 1.058)*230.0, 2.0))) * (0.10 + 0.75*exp(-dot(d, d)*1.1));
  }
  if (eclat > 0.0) {
    vec2 d = filante.zw - filante.xy, w = v - filante.xy; float m = clamp(dot(w, d)/max(dot(d, d), 1e-5), 0.0, 1.0), q = length(w - d*m);
    c += (vec3(0.45, 0.75, 1.0)*exp(-q*170.0) + vec3(1.0)*exp(-q*q*26000.0)*(1.0 - m)) * (1.0 - m)*(1.0 - m) * eclat;
  }
  float e = max(r - 1.0, 0.0);
  c += (vec3(0.16, 0.40, 0.95) * exp(-e*26.0) * 0.42 + vec3(0.06, 0.18, 0.52) * exp(-e*6.5) * 0.30) * haut * step(1.0, r);
  c += vec3(0.10, 0.42, 0.50) * exp(-r*r*18.0) * (0.16 + 0.32*vif + 0.06*sin(temps*1.6));
  c += (fract(sin(dot(gl_FragCoord.xy, vec2(12.9898, 78.233))) * 43758.5453) - 0.5) / 255.0;
  gl_FragColor = vec4(c, 1.0);
}`],
  /* Les points. */
  points: [SPHERE + BRUIT + `attribute vec3 lieu; attribute vec4 genre; varying vec4 teinte; uniform vec3 couleurs[36];
void main() {
  vec3 q = lieu; float voile = 1.0;
  vec3 p = tourner(q); vec3 n = normalize(p);
  float devant = smoothstep(-0.55, 0.75, n.z), bord = 1.0 - abs(n.z);
  vec4 l = lumiere(n);
  vec3 bleu = genre.z < 0.5 ? vec3(0.15, 0.34, 0.85) : genre.z < 1.5 ? vec3(0.27, 0.54, 1.0) : vec3(0.60, 0.85, 1.0);
  vec3 c = bleu; float f = (0.42 + 0.60*bord*bord) * mix(0.30, 1.0, devant) * (0.72 + 0.28*sin(temps*1.3 + genre.y)) * voile;
  if (genre.w > 0.5) { c = couleurs[int(mod(floor((atan(p.y, p.x)/6.2831853 + 1.0)*36.0), 36.0))]; f = (0.34 + 0.55*dot(p.xy, p.xy)) * mix(0.25, 1.0, devant) * (0.7 + 0.3*sin(temps*1.5 + genre.y)) * voile; }
  if (style > 0.5 && style < 1.5) {
    // Les villes viennent de la photo : ici, les points ne servent plus qu'aux ondes.
    f *= genre.w < 0.5 ? 0.0 : 0.13;
  }
  if (style > 1.5) f *= 0.42;
  float e = min(l.a, 1.3);
  f *= 0.55 + vif*0.85;
  teinte = vec4(mix(c, l.rgb / max(l.a, 0.001), min(e, 0.75)), min(1.0, f + e*0.75*mix(0.35, 1.0, devant)));
  gl_Position = poser(p, 1.0 + e*0.028);
  gl_PointSize = (genre.x * mix(0.8, 2.0, devant) + 1.0 + e*1.6) * dpr;
}`, `precision mediump float; varying vec4 teinte; void main() { float a = teinte.a * smoothstep(0.5, 0.15, length(gl_PointCoord - 0.5)); gl_FragColor = vec4(teinte.rgb * a, a); }`],
  /* Le réseau : des arêtes où courent des éclairs. */
  aretes: [SPHERE + `attribute vec3 lieu; attribute vec3 trait; varying vec4 v; varying float u; varying vec3 lum; void main() { vec3 p = tourner(lieu); vec3 n = normalize(p); u = trait.x; v = vec4(trait.yz, smoothstep(-0.4, 0.8, n.z), 1.0 - abs(n.z)); vec4 l = lumiere(n); lum = l.rgb; gl_Position = poser(p, 1.0 + min(l.a, 1.0)*0.028); }`,
    `precision highp float; varying vec4 v; varying float u; varying vec3 lum; uniform float temps;
void main() { float cristal = style > 1.5 ? 1.0 : 0.0;
  float a = (0.045 + 0.13*v.w) * mix(0.30, 1.0, v.z) * (1.0 + 1.5*cristal);
  float x = fract(temps*v.y*0.16 + v.x) * 9.0 - u; float eclair = x > 0.0 && x < 1.0 ? exp(-x*5.0) : 0.0;
  vec3 c = vec3(0.26, 0.50, 1.0)*a + vec3(0.62, 0.86, 1.0)*eclair*mix(0.12, 0.65, v.z)*(0.6 + 0.6*cristal) + lum*mix(0.10, 0.42, v.z);
  gl_FragColor = vec4(mix(c, c*vec3(0.75, 1.25, 1.1), cristal), 1.0); }`],
  /* Les alvéoles du bouclier : chacune s'allume d'un bloc, plus fort sur ses bords. */
  facettes: [SPHERE + `attribute vec3 lieu; attribute vec4 face; attribute float bord; varying vec3 c; varying float b; void main() { vec3 p = tourner(lieu), n = normalize(tourner(face.xyz)); vec4 l = lumiere(n); b = bord;
  float devant = smoothstep(-0.35, 0.7, n.z), reflet = pow(max(dot(n, normalize(vec3(-0.45, -0.62, 0.64))), 0.0), 14.0), vie = pow(0.5 + 0.5*sin(temps*0.5 + face.w*50.0), 24.0), bande = n.y + 1.25 - 2.5*fract(1.0 - temps*0.075);
  vec3 iris = mix(vec3(0.05, 0.42, 0.62), vec3(0.24, 0.20, 0.72), smoothstep(-0.9, 0.9, n.x*0.6 + n.y + 0.3*sin(temps*0.2)));
  c = (iris * (0.40*exp(-bande*bande*60.0) + 0.10 + 0.34*pow(1.0 - abs(n.z), 2.0) + 0.42*vie*(0.5 + vif)) + vec3(0.30, 0.62, 0.90)*reflet*0.10 + l.rgb*0.50) * mix(0.28, 1.0, devant);
  gl_Position = poser(p, 1.0 + min(l.a, 1.0)*0.03); }`, `precision mediump float; varying vec3 c; varying float b; void main() { gl_FragColor = vec4(c * (0.30 + 0.95*b*b*b), 1.0); }`],
  /* Un lien : un voile large et quatre filaments torsadés, calculés par la carte graphique. */
  liens: [`precision highp float; attribute vec3 a; uniform vec2 ecran, de, vers; uniform float temps, courbe, phase, pousse, large; varying vec3 v;
vec2 sur(float u) { vec2 d = vers - de, n = vec2(-d.y, d.x); float s = u*(1.0-u);
  vec2 p = de + d*u + n*(courbe*s*(1.0 - 2.0*u)*2.6 + 0.018*sin(temps*0.7 + phase + u*4.0)*s*4.0);
  if (a.z > 0.5) p += normalize(n) * sin(u*(7.0 + a.z*1.7) + a.z*1.57 + temps*(0.35 + a.z*0.11) + phase) * (2.0 + 5.5*s*4.0) * large * smoothstep(0.0, 0.12, u) * smoothstep(1.0, 0.86, u);
  return p; }
void main() { float u = 1.0 - (1.0 - a.x)*pousse; vec2 p = sur(u), t = normalize(sur(u + 0.004) - sur(u - 0.004)); float l = a.z < 0.5 ? 13.0*large : 2.1*large; p += vec2(-t.y, t.x)*a.y*l; v = vec3(u, a.y, a.z); vec2 q = p/(ecran*0.5); gl_Position = vec4(q.x, -q.y, 0.0, 1.0); }`,
    `precision highp float; varying vec3 v; uniform vec3 couleur; uniform float flux, phase, force, pousse, vif;
void main() { float b = v.y*v.y, profil = v.z < 0.5 ? exp(-b*5.0)*0.10 : exp(-b*3.5)*(v.z < 1.5 ? 0.62 : 0.30);
  float x = fract((v.z > 2.5 ? v.x : 1.0 - v.x)*1.15 + flux*(0.8 + v.z*0.13) + phase + v.z*0.27), comete = (pow(x, 14.0) + pow(x, 60.0)*1.3) * smoothstep(1.0, 0.955, x) * (0.12 + 1.05*vif);
  float y = fract(x + 0.5); comete += (pow(y, 14.0) + pow(y, 60.0)*1.3) * smoothstep(1.0, 0.955, y) * smoothstep(0.55, 1.0, vif) * 0.8;
  float pointe = pousse < 0.995 ? exp(-(v.x - 1.0 + pousse)*22.0)*2.2 : 0.0;
  float a = profil*force*(0.75 + comete*3.2 + pointe) * smoothstep(0.0, 0.05, v.x);
  gl_FragColor = vec4(mix(couleur, vec3(1.0), min(0.65, comete*0.55 + pointe*0.25))*a, 1.0); }`],
  /* Les lueurs des appareils. */
  lueurs: [`precision highp float; attribute vec2 a; uniform vec2 ecran, lieu; uniform float taille; varying vec2 v; void main() { v = a; vec2 q = (lieu + a*taille)/(ecran*0.5); gl_Position = vec4(q.x, -q.y, 0.0, 1.0); }`,
    `precision highp float; varying vec2 v; uniform vec3 couleur; uniform float force, anneau; void main() { float r = length(v), f = exp(-r*r*7.0)*(1.0 - smoothstep(0.75, 1.0, r)); if (anneau >= 0.0) { float d = r - anneau; f = f*0.35 + exp(-d*d*900.0)*(1.0 - anneau)*1.1; } gl_FragColor = vec4(couleur*f*force, 1.0); }`],
};

const surSphere = (i: number, n: number) => { const y = 1 - (2 * (i + 0.5)) / n, r = Math.sqrt(1 - y * y), a = i * 2.399963; return [Math.cos(a) * r, y, Math.sin(a) * r]; };
function semer() {
  const points: number[] = [];
  for (const [n, grain] of [[4200, 0], [3000, 1]]) for (let i = 0; i < n; i++) {
    const f = grain ? 0.88 + Math.random() * 0.1 : 0.985 + Math.random() * 0.03, rare = Math.random();
    points.push(...surSphere(i, n).map((v) => (v + (grain ? 0 : (Math.random() - 0.5) * 0.045)) * f), rare < 0.03 ? 2.6 : rare < 0.2 ? 1.7 : 1.05, Math.random() * 6.28, Math.random() < 0.4 ? 0 : Math.random() < 0.72 ? 1 : 2, grain);
  }
  return points;
}
/** Un filet de points reliés à leurs voisins. */
function reseau(n: number) {
  const s = Array.from({ length: n }, (_, i) => { const p = surSphere(i, n).map((v) => v + (Math.random() - 0.5) * 0.9 / Math.sqrt(n)), l = Math.hypot(...p); return p.map((v) => v / l); });
  const d = (a: number[], b: number[]) => (a[0] - b[0]) ** 2 + (a[1] - b[1]) ** 2 + (a[2] - b[2]) ** 2;
  const voisins = s.map((p, i) => s.map((q, j) => [d(p, q), j]).filter(([, j]) => j !== i).sort((a, b) => a[0] - b[0]).slice(0, 6).map(([, j]) => j));
  const aretes: number[] = [];
  voisins.forEach((v, i) => v.forEach((j) => {
    if (j < i && voisins[j].includes(i)) return;
    const [x, y] = [Math.random(), 0.5 + Math.random()];
    aretes.push(...s[i], 0, x, y, ...s[j], 1, x, y);
  }));
  return aretes;
}
/* Un ballon d'alvéoles : on découpe un icosaèdre, puis on relie les centres de ses triangles. */
function alveoles() {
  const o = (1 + Math.sqrt(5)) / 2, norme = (p: number[]) => { const l = Math.hypot(...p); return p.map((v) => v / l); };
  const s = [[-1, o, 0], [1, o, 0], [-1, -o, 0], [1, -o, 0], [0, -1, o], [0, 1, o], [0, -1, -o], [0, 1, -o], [o, 0, -1], [o, 0, 1], [-o, 0, -1], [-o, 0, 1]].map(norme);
  let f = [[0, 11, 5], [0, 5, 1], [0, 1, 7], [0, 7, 10], [0, 10, 11], [1, 5, 9], [5, 11, 4], [11, 10, 2], [10, 7, 6], [7, 1, 8], [3, 9, 4], [3, 4, 2], [3, 2, 6], [3, 6, 8], [3, 8, 9], [4, 9, 5], [2, 4, 11], [6, 2, 10], [8, 6, 7], [9, 8, 1]];
  for (let tour = 0; tour < 3; tour++) {
    const faits = new Map<number, number>(), milieu = (a: number, b: number) => { const cle = a < b ? a * 1e5 + b : b * 1e5 + a; if (!faits.has(cle)) faits.set(cle, s.push(norme(s[a].map((v, i) => v + s[b][i]))) - 1); return faits.get(cle)!; };
    f = f.flatMap(([a, b, c]) => { const [ab, bc, ca] = [milieu(a, b), milieu(b, c), milieu(c, a)]; return [[a, ab, ca], [b, bc, ab], [c, ca, bc], [ab, bc, ca]]; });
  }
  const centres = f.map((t) => norme([0, 1, 2].map((i) => s[t[0]][i] + s[t[1]][i] + s[t[2]][i]))), cotes = new Map<number, number[]>(), traits: number[] = [], pleins: number[] = [], sort = s.map(() => Math.random());
  f.forEach(([a, b, c], i) => { for (const [d, e] of [[a, b], [b, c], [c, a]]) { const cle = Math.min(d, e) * 1e5 + Math.max(d, e); if (cotes.has(cle)) cotes.get(cle)!.push(i); else cotes.set(cle, [d, e, i]); } });
  for (const [d, e, i, j] of cotes.values()) {
    const [x, y] = [Math.random(), 0.5 + Math.random()];
    traits.push(...centres[i], 0, x, y, ...centres[j], 1, x, y);
    // Un peu plus petites que leur place : un mince joint les sépare.
    for (const c of [d, e]) for (const [p, b] of [[s[c], 0], [centres[i], 1], [centres[j], 1]] as [number[], number][]) pleins.push(...p.map((v, k) => v + (s[c][k] - v) * 0.07), ...s[c], sort[c], b);
  }
  return [traits, pleins];
}
/** Un lien : un voile et quatre filaments, en bandes. */
const ruban: number[] = [];
for (let brin = 0; brin < 5; brin++) for (let i = 0; i <= 44; i++) for (const c of [-1, 1]) {
  const s = [i / 44, c, brin];
  if (i === 0 && c < 0 && brin) ruban.push(...s);
  ruban.push(...s);
  if (i === 44 && c > 0 && brin < 4) ruban.push(...s);
}
const CARRE = [-1, -1, 1, -1, -1, 1, 1, 1];

/** Sans aucune 3D : un cercle pour la maison et un trait par appareil en ligne, pour que la légende reste vraie. */
function dessinerPlat(toile: OffscreenCanvas, pretADessiner: () => void) {
  const c = toile.getContext("2d");
  let avant = "", dernier = 0, pret = false;
  return { dessiner(v: Vue) {
    // Une image fixe, refaite seulement quand un appareil bouge vraiment ou change de couleur.
    const voulu = [v.l, v.h, v.dpr, v.R, ...v.liens.map((x, i) => Math.round([1 / 8, 1 / 8, 20, 0, 20, 2, 2, 10, 10, 10][i % PAR_LIEN] * x))].join();
    if (!c || voulu === avant || performance.now() - dernier < 250) return;
    [avant, dernier] = [voulu, performance.now()];
    const dpr = Math.min(v.dpr, Math.sqrt(1.4e6 / Math.max(1, v.l * v.h)));
    [toile.width, toile.height] = [Math.round(v.l * dpr), Math.round(v.h * dpr)];
    c.fillStyle = "#03060d";
    c.fillRect(0, 0, toile.width, toile.height);
    c.setTransform(dpr, 0, 0, dpr, toile.width / 2, toile.height / 2);
    const fond = c.createRadialGradient(0, 0, 0, 0, 0, v.R);
    fond.addColorStop(0, "#0d2138"); fond.addColorStop(1, "#060d1a");
    c.beginPath(); c.arc(0, 0, v.R, 0, 2 * Math.PI);
    c.fillStyle = fond; c.fill();
    c.strokeStyle = "#3f78d8"; c.lineWidth = 1.5; c.stroke();
    c.lineCap = "round";
    for (let i = 0; i < v.liens.length; i += PAR_LIEN) {
      const [x, y, courbe, , pousse, largeur, force, r, vert, b] = v.liens.subarray(i, i + PAR_LIEN);
      // Le lien part de l'appareil et pousse vers la box, comme sur le globe.
      const [mx, my] = [x / 2 - y * courbe * 0.3, y / 2 + x * courbe * 0.3], de = 1 - pousse;
      c.beginPath();
      for (let k = 0; k <= 20; k++) { const u = de + (1 - de) * k / 20, a = 2 * u * (1 - u); c.lineTo(a * mx + u * u * x, a * my + u * u * y); }
      c.strokeStyle = `rgba(${[r, vert, b].map((n) => Math.round(n * 255))},${Math.min(0.9, 0.35 + force * 0.5)})`;
      c.lineWidth = 2.6 * largeur * largeur;
      c.stroke();
    }
    c.setTransform(1, 0, 0, 1, 0, 0);
    if (!pret) { pret = true; pretADessiner(); }
  } };
}

/** Prépare le globe et renvoie de quoi le dessiner. Sans carte graphique, les appareils restent là, sur un fond uni. */
export function preparerGlobe(toile: OffscreenCanvas, style: Style, pretADessiner: () => void, regler: (r: Reglage) => void) {
  const options = { antialias: false, depth: false, alpha: false, powerPreference: "low-power" } as const;
  // Sans vraie carte graphique, c'est le processeur qui dessine : moins de points et moins d'images.
  const rapide = toile.getContext("webgl", { ...options, failIfMajorPerformanceCaveat: true }), g = rapide ?? toile.getContext("webgl", options);
  if (!g) {
    regler({ carte: "", moteur: "aucun", palier: PALIERS.length - 1 });
    return dessinerPlat(toile, pretADessiner);
  }
  // Windows peut se faire passer pour une carte graphique : son nom le trahit.
  const infos = g.getExtension("WEBGL_debug_renderer_info"), nom = infos ? String(g.getParameter(infos.UNMASKED_RENDERER_WEBGL)) : "";
  const logiciel = !rapide || /basic render|swiftshader|llvmpipe|software/i.test(nom);
  const carte = logiciel ? "" : (/^ANGLE \([^,]+, (.+?)(?: \(0x| Direct3D|, |\)$)/.exec(nom)?.[1] ?? nom);
  let palier = logiciel ? PALIERS.length - 1 : 0, pause = logiciel ? 200 : 0, images = 0, temps: number[] = [], dessin = "";
  const annoncer = () => regler({ carte, moteur: logiciel ? "processeur" : "carte", palier });
  annoncer();
  /** Le nom d'une carte ne dit pas sa vitesse : on chronomètre, et la finesse suit. L'écart entre les deux seuils évite les allers-retours. */
  const juger = (ms: number) => {
    const avant = palier;
    if (!logiciel && ms > 12 && palier < PALIERS.length - 1) palier++;
    else if (!logiciel && ms < 4 && palier > 0) palier--;
    // Le dessin n'occupe jamais plus d'un tiers du temps du processeur, ni la moitié de celui d'une petite carte.
    pause = logiciel ? Math.max(200, ms * 3) : palier > 1 ? ms * 2 : 0;
    if (palier !== avant) { images = 0; dessin = ""; annoncer(); }
  };
  const pixel = new Uint8Array(4), attendre = () => g.readPixels(0, 0, 1, 1, g.RGBA, g.UNSIGNED_BYTE, pixel);
  const noms = ["fond", "points", "liens", "lueurs", ...{ atmosphere: ["aretes"], terre: [], bouclier: ["aretes", "facettes"] }[style]];
  const trait: [string, number][] = [["lieu", 3], ["trait", 3]], [traits, pleins] = style === "bouclier" ? alveoles() : [style === "atmosphere" ? reseau(300) : [], []];
  const donnees: Record<string, [number[], [string, number][]]> = {
    fond: [CARRE, [["a", 2]]], points: [semer(), [["lieu", 3], ["genre", 4]]], liens: [ruban, [["a", 3]]], lueurs: [CARRE, [["a", 2]]],
    aretes: [traits, trait], facettes: [pleins, [["lieu", 3], ["face", 4], ["bord", 1]]],
  };
  interface Piece { p: WebGLProgram; u: Record<string, WebGLUniformLocation | null>; nombre: number; lier: () => void }
  // La carte graphique met jusqu'à une seconde à préparer ces programmes : elle le fait à côté, sans figer la fenêtre.
  const parallele = g.getExtension("KHR_parallel_shader_compile");
  let enCours: [string, WebGLProgram][] = [], pieces: Record<string, Piece> | null = null, dernier = 0;

  const monter = () => {
    pieces = null;
    dessin = "";
    enCours = noms.map((nom) => {
      const p = g.createProgram()!;
      for (const [genre, source] of [[g.VERTEX_SHADER, PROGRAMMES[nom][0]], [g.FRAGMENT_SHADER, PROGRAMMES[nom][1]]] as const) {
        const s = g.createShader(genre)!;
        g.shaderSource(s, `#define style ${STYLES.indexOf(style)}.0\n${source}`);
        g.compileShader(s);
        g.attachShader(p, s);
        g.deleteShader(s);
      }
      g.linkProgram(p);
      return [nom, p];
    });
    if (style === "terre") poserTerre();
  };
  let photo: ImageBitmap | null = null;
  const poserTerre = async () => {
    g.bindTexture(g.TEXTURE_2D, g.createTexture());
    g.texImage2D(g.TEXTURE_2D, 0, g.RGB, 1, 1, 0, g.RGB, g.UNSIGNED_BYTE, new Uint8Array([4, 5, 14]));
    try {
      photo ??= await createImageBitmap(await (await fetch(new URL("./globes/nasa-terre-de-nuit.jpg", import.meta.url))).blob());
      g.texImage2D(g.TEXTURE_2D, 0, g.RGB, g.RGB, g.UNSIGNED_BYTE, photo);
      g.generateMipmap(g.TEXTURE_2D);
      g.texParameteri(g.TEXTURE_2D, g.TEXTURE_MIN_FILTER, g.LINEAR_MIPMAP_LINEAR);
      dessin = "";
    } catch (e) {
      console.error("Carte de la Terre :", e);
    }
  };
  /** Vrai quand tout peut être dessiné. */
  const finir = () => {
    if (pieces) return true;
    if (!enCours.length || g.isContextLost()) return false;
    if (parallele && enCours.some(([, p]) => !g.getProgramParameter(p, parallele.COMPLETION_STATUS_KHR))) return false;
    const faites: Record<string, Piece> = {};
    for (const [nom, p] of enCours) {
      if (!g.getProgramParameter(p, g.LINK_STATUS)) {
        console.error("Globe,", nom, ":", g.getProgramInfoLog(p));
        enCours = [];
        return false;
      }
      const u: Piece["u"] = {}, [valeurs, champs] = donnees[nom], pas = champs.reduce((s, [, n]) => s + n, 0), tampon = g.createBuffer();
      for (let i = 0; i < g.getProgramParameter(p, g.ACTIVE_UNIFORMS); i++) { const n = g.getActiveUniform(p, i)!.name.replace("[0]", ""); u[n] = g.getUniformLocation(p, n); }
      g.bindBuffer(g.ARRAY_BUFFER, tampon);
      g.bufferData(g.ARRAY_BUFFER, new Float32Array(valeurs), g.STATIC_DRAW);
      const lieux = champs.map(([n, taille]) => [g.getAttribLocation(p, n), taille]);
      faites[nom] = { p, u, nombre: valeurs.length / pas, lier() {
        g.useProgram(p);
        g.bindBuffer(g.ARRAY_BUFFER, tampon);
        let debut = 0;
        for (const [lieu, taille] of lieux) {
          if (lieu >= 0) { g.enableVertexAttribArray(lieu); g.vertexAttribPointer(lieu, taille, g.FLOAT, false, pas * 4, debut * 4); }
          debut += taille;
        }
      } };
    }
    enCours = [];
    pieces = faites;
    pretADessiner();
    return true;
  };
  monter();
  toile.addEventListener("webglcontextlost", (e) => { e.preventDefault(); pieces = null; enCours = []; });
  toile.addEventListener("webglcontextrestored", monter);

  return {
    dessiner(v: Vue) {
      if (!finir() || !pieces || performance.now() - dernier < pause) return;
      const voulu = v.fige ? [v.clarte, v.l, v.h, v.dpr, v.R, ...v.tour, ...v.couleurs, ...v.liens, ...v.lueurs].join() : "";
      if (voulu && voulu === dessin) return;
      dessin = voulu;
      dernier = performance.now();
      // Sur un très grand écran, quelques pixels de moins : l'œil ne le voit pas, la carte graphique si.
      const dpr = Math.min(v.dpr, Math.sqrt(PALIERS[palier] / Math.max(1, v.l * v.h)));
      const [large, haut] = [Math.round(v.l * dpr), Math.round(v.h * dpr)];
      if (toile.width !== large || toile.height !== haut) [toile.width, toile.height] = [large, haut];
      // Les toutes premières images préparent encore la carte graphique : elles ne comptent pas.
      const chrono = ++images > 4 && (images < 24 || images % 30 === 0);
      if (chrono) attendre();
      const depart = performance.now();
      const sphere = (nom: string, mode: number) => {
        const { u, nombre, lier } = pieces![nom];
        lier();
        g.uniform2f(u.ecran, v.l, v.h); g.uniform1f(u.dpr, dpr); g.uniform1f(u.rayon, v.R); g.uniform1f(u.temps, v.t); g.uniform1f(u.vif, v.vif);
        g.uniform4fv(u.tour, v.tour); g.uniform2fv(u.balai, v.balai);
        if (u.ondes) g.uniform4fv(u.ondes, v.ondes);
        if (u.teintes) g.uniform4fv(u.teintes, v.teintes);
        if (u.couleurs) g.uniform3fv(u.couleurs, v.couleurs);
        if (u.clarte) g.uniform1f(u.clarte, v.clarte);
        if (u.eclat) { g.uniform4fv(u.filante, v.filante); g.uniform1f(u.eclat, v.eclat); }
        g.drawArrays(mode, 0, nombre);
      };
      g.viewport(0, 0, large, haut);
      g.disable(g.BLEND);
      sphere("fond", g.TRIANGLE_STRIP);
      g.enable(g.BLEND);
      g.blendFunc(g.ONE, g.ONE);
      if (pieces.facettes) sphere("facettes", g.TRIANGLES);
      if (pieces.aretes) sphere("aretes", g.LINES);
      sphere("points", g.POINTS);

      const { u, nombre, lier } = pieces.liens;
      lier();
      g.uniform2f(u.ecran, v.l, v.h); g.uniform1f(u.temps, v.t); g.uniform1f(u.flux, v.flux); g.uniform1f(u.vif, v.vif); g.uniform2f(u.de, 0, 0);
      for (let i = 0; i < v.liens.length; i += PAR_LIEN) {
        const [x, y, courbe, phase, pousse, largeur, force, r, vert, b] = v.liens.subarray(i, i + PAR_LIEN);
        g.uniform2f(u.vers, x, y); g.uniform1f(u.courbe, courbe); g.uniform1f(u.phase, phase); g.uniform1f(u.pousse, pousse);
        g.uniform1f(u.large, largeur); g.uniform1f(u.force, force); g.uniform3f(u.couleur, r, vert, b);
        g.drawArrays(g.TRIANGLE_STRIP, 0, nombre);
      }
      const lueur = pieces.lueurs;
      lueur.lier();
      g.uniform2f(lueur.u.ecran, v.l, v.h);
      for (let i = 0; i < v.lueurs.length; i += PAR_LUEUR) {
        const [x, y, taille, force, anneau, r, vert, b] = v.lueurs.subarray(i, i + PAR_LUEUR);
        g.uniform2f(lueur.u.lieu, x, y); g.uniform1f(lueur.u.taille, taille); g.uniform1f(lueur.u.force, force); g.uniform1f(lueur.u.anneau, anneau); g.uniform3f(lueur.u.couleur, r, vert, b);
        g.drawArrays(g.TRIANGLE_STRIP, 0, 4);
      }
      if (chrono) {
        attendre();
        if (temps.push(performance.now() - depart) === 6) { juger(temps.sort((a, b) => a - b)[3]); temps = []; }
      }
    },
  };
}
