import { createRoot } from "react-dom/client";
import App from "./App";
import { attendreTauri } from "./coeur";
import "./styles.css";

attendreTauri().then(() => createRoot(document.getElementById("racine")!).render(<App />));
