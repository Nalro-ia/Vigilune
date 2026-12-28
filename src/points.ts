/** Les milliers de points de la sphère, dessinés par la carte graphique : ronds, nets, et presque gratuits pour le processeur. */

const BLEUS = 3600;
/** Poussière colorée autour des nerfs. */
const GRAINS = 3400;
/** La poussière prend la couleur de l'appareil le plus proche, par tranche de tour. */
export const TRANCHES = 72;
const ONDES = 8;

const SOMMETS = `
precision highp float;
attribute vec3 lieu;
attribute vec4 genre; // taille, phase, nuance de bleu (0 à 2), 1 pour la poussière
uniform vec2 ecran;
uniform float dpr, rayon, temps, apparition;
uniform vec4 tour; // cos et sin de la rotation, cos et sin de l'inclinaison
uniform vec2 tourGrains;
uniform vec3 couleurs[${TRANCHES}];
uniform vec2 ondes[${ONDES}]; // distance au centre, force
varying vec4 teinte;
void main() {
  vec3 p;
  float grand = 1.0;
  if (genre.w > 0.5) {
    p = vec3(lieu.x * tourGrains.x - lieu.z * tourGrains.y, lieu.y, lieu.x * tourGrains.y + lieu.z * tourGrains.x);
    grand = 0.8;
  } else {
    float z = lieu.x * tour.y + lieu.z * tour.x;
    p = vec3(lieu.x * tour.x - lieu.z * tour.y, lieu.y * tour.z - z * tour.w, lieu.y * tour.w + z * tour.z);
  }
  float r = length(p.xy), e = 0.0;
  for (int i = 0; i < ${ONDES}; i++) e += ondes[i].y * max(0.0, 1.0 - abs(r * grand - ondes[i].x) / 0.16);
  e = min(e, 1.0);
  float devant = smoothstep(-0.15, 0.15, p.z), force;
  vec3 c;
  if (genre.w > 0.5) {
    c = couleurs[int(mod(floor((atan(p.y, p.x) / 6.2831853 + 1.0) * ${TRANCHES}.0), ${TRANCHES}.0))];
    force = (0.42 + 0.5 * r * r) * mix(0.65, 1.0, devant) * (0.7 + 0.3 * sin(temps * 1.5 + genre.y));
  } else {
    c = genre.z < 0.5 ? vec3(0.15, 0.33, 0.8) : genre.z < 1.5 ? vec3(0.26, 0.5, 1.0) : vec3(0.47, 0.77, 1.0);
    force = (0.26 + 0.5 * r * r) * mix(0.55, 1.0, devant) * (0.75 + 0.25 * sin(temps * 1.4 + genre.y));
  }
  teinte = vec4(c, min(1.0, force + e * 0.45) * apparition);
  vec2 pos = p.xy * rayon * grand * (1.0 + e * 0.02) / (ecran * 0.5);
  gl_Position = vec4(pos.x, -pos.y, 0.0, 1.0);
  gl_PointSize = (genre.x * 1.35 + 1.0) * dpr;
}`;
const COULEUR = `
precision mediump float;
varying vec4 teinte;
void main() {
  float a = teinte.a * smoothstep(0.5, 0.2, length(gl_PointCoord - 0.5));
  gl_FragColor = vec4(teinte.rgb * a, a);
}`;

export interface Vue {
  l: number; h: number; dpr: number; R: number; t: number; calme: boolean;
  tour: [number, number, number, number]; tourGrains: [number, number];
  couleurs: Float32Array; ondes: { r: number; reste: number }[];
}

/** Prépare les points et renvoie de quoi les dessiner. Sans carte graphique, la carte vit sans eux. */
export function preparerPoints(toile: OffscreenCanvas) {
  const g = toile.getContext("webgl", { antialias: false, depth: false, powerPreference: "low-power" });
  if (!g) return { dessiner: (_: Vue) => {} };
  // Des points répartis également sur deux sphères.
  const donnees: number[] = [];
  for (const [nombre, grain] of [[BLEUS, 0], [GRAINS, 1]])
    for (let i = 0; i < nombre; i++) {
      const y = 1 - (2 * (i + 0.5)) / nombre, r = Math.sqrt(1 - y * y), a = i * 2.399963, f = grain ? 0.9 + Math.random() * 0.16 : 0.93 + Math.random() * 0.1;
      const taille = grain ? (Math.random() < 0.12 ? 2.6 : 1.6) : Math.random() < 0.04 ? 2.4 : 1.3;
      donnees.push(Math.cos(a) * r * f, y * f, Math.sin(a) * r * f, taille, Math.random() * 6.28, Math.random() < 0.45 ? 0 : Math.random() < 0.75 ? 1 : 2, grain);
    }
  let lieux: Record<string, WebGLUniformLocation | null> = {};
  // La carte graphique met jusqu'à une seconde à préparer ces programmes : elle le fait à côté, sans figer la fenêtre.
  const parallele = g.getExtension("KHR_parallel_shader_compile");
  let enCours: WebGLProgram | null = null, pret = false, debut = 0;
  const monter = () => {
    pret = false;
    const p = (enCours = g.createProgram()!);
    for (const [genre, source] of [[g.VERTEX_SHADER, SOMMETS], [g.FRAGMENT_SHADER, COULEUR]] as const) {
      const s = g.createShader(genre)!;
      g.shaderSource(s, source);
      g.compileShader(s);
      g.attachShader(p, s);
      g.deleteShader(s);
    }
    g.linkProgram(p);
  };
  /** Vrai quand les points peuvent être dessinés. */
  const finir = () => {
    const p = enCours;
    if (pret || !p) return pret;
    if (parallele && !g.isContextLost() && !g.getProgramParameter(p, parallele.COMPLETION_STATUS_KHR)) return false;
    enCours = null;
    if (!g.getProgramParameter(p, g.LINK_STATUS)) {
      if (!g.isContextLost()) console.error("Points de la carte :", g.getProgramInfoLog(p));
      return false;
    }
    g.useProgram(p);
    g.bindBuffer(g.ARRAY_BUFFER, g.createBuffer());
    g.bufferData(g.ARRAY_BUFFER, new Float32Array(donnees), g.STATIC_DRAW);
    for (const [nom, n, debut] of [["lieu", 3, 0], ["genre", 4, 12]] as const) {
      const a = g.getAttribLocation(p, nom);
      g.enableVertexAttribArray(a);
      g.vertexAttribPointer(a, n, g.FLOAT, false, 28, debut);
    }
    g.enable(g.BLEND);
    g.blendFunc(g.ONE, g.ONE);
    lieux = Object.fromEntries(["ecran", "dpr", "rayon", "temps", "apparition", "tour", "tourGrains", "couleurs", "ondes"].map((n) => [n, g.getUniformLocation(p, n)]));
    debut = performance.now();
    return (pret = true);
  };
  monter();
  toile.addEventListener("webglcontextlost", (e) => e.preventDefault());
  toile.addEventListener("webglcontextrestored", monter);
  const ondes = new Float32Array(ONDES * 2);
  return {
    dessiner(v: Vue) {
      if (!finir()) return;
      const [large, haut] = [Math.round(v.l * v.dpr), Math.round(v.h * v.dpr)];
      if (toile.width !== large || toile.height !== haut) [toile.width, toile.height] = [large, haut];
      ondes.fill(0);
      v.ondes.slice(-ONDES).forEach((o, i) => ondes.set([o.r, o.reste], i * 2));
      g.viewport(0, 0, toile.width, toile.height);
      g.clear(g.COLOR_BUFFER_BIT);
      g.uniform2f(lieux.ecran, v.l, v.h);
      g.uniform1f(lieux.dpr, v.dpr);
      g.uniform1f(lieux.rayon, v.R);
      g.uniform1f(lieux.temps, v.t);
      g.uniform1f(lieux.apparition, v.calme ? 1 : Math.min(1, (performance.now() - debut) / 500));
      g.uniform4fv(lieux.tour, v.tour);
      g.uniform2fv(lieux.tourGrains, v.tourGrains);
      g.uniform3fv(lieux.couleurs, v.couleurs);
      g.uniform2fv(lieux.ondes, ondes);
      g.drawArrays(g.POINTS, 0, BLEUS + GRAINS);
    },
  };
}
