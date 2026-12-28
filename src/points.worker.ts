/** Dessine les points hors de la fenêtre : ouvrir la carte graphique prend jusqu'à une seconde, et figerait tout le reste. */
import { preparerPoints, type Vue } from "./points";

let points: ReturnType<typeof preparerPoints>, vue: Vue, prevu = false;
onmessage = ({ data }: MessageEvent<{ toile: OffscreenCanvas } | Vue>) => {
  if ("toile" in data) {
    points = preparerPoints(data.toile);
    return;
  }
  // Seule la dernière image demandée compte.
  vue = data;
  if (prevu) return;
  prevu = true;
  requestAnimationFrame(() => {
    prevu = false;
    points.dessiner(vue);
  });
};
