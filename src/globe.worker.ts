/** Dessine le globe hors de la fenêtre : ouvrir la carte graphique prend jusqu'à une seconde, et figerait tout le reste. */
import { preparerGlobe, type Style, type Vue } from "./globe";

let globe: ReturnType<typeof preparerGlobe>, vue: Vue, prevu = false;
onmessage = ({ data }: MessageEvent<{ toile: OffscreenCanvas; style: Style } | Vue>) => {
  if ("toile" in data) {
    globe = preparerGlobe(data.toile, data.style, () => postMessage("pret"), postMessage);
    return;
  }
  // Seule la dernière image demandée compte.
  vue = data;
  if (prevu) return;
  prevu = true;
  requestAnimationFrame(() => {
    prevu = false;
    globe.dessiner(vue);
  });
};
