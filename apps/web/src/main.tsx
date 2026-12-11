import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import { App } from "./App";
import { redirectLegacyPage } from "./router";
import { applyTheme } from "./theme";
import "./themes.css";
import "./styles.css";
import "./styles/canvas.css";

redirectLegacyPage();
applyTheme();
createRoot(document.getElementById("root")!).render(
  <StrictMode>
    <App />
  </StrictMode>,
);
