import { createRoot } from "react-dom/client";
import { App } from "./App";
import { loadCaps } from "./caps";
import { embedded } from "./embed";
import "./tailwind.css";
import "./styles.css";

void embedded().then(loadCaps).then(() => createRoot(document.getElementById("root")!).render(<App />));
