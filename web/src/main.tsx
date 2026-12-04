import { createRoot } from "react-dom/client";
import { App } from "./app";
import { loadCaps } from "./caps";
import { embedded } from "./embed";
import { lang } from "./i18n";
import { startTheme } from "./theme";
import "./fonts.css";
import "./tailwind.css";
import "./styles.css";

document.documentElement.lang = lang;
startTheme();
void embedded().then(loadCaps).then(() => createRoot(document.getElementById("root")!).render(<App />));
