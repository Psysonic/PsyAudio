import "@fontsource-variable/inter";
import "@fontsource-variable/space-grotesk";
import "@fontsource-variable/jetbrains-mono";
import "./styles/tokens.css";
import "./styles/base.css";
import "./i18n";
import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import { App } from "./App";
import { describeError, logProblem } from "./ipc/system";

window.addEventListener("error", (e) =>
  logProblem(`error: ${describeError(e.error ?? e.message)}`),
);
window.addEventListener("unhandledrejection", (e) =>
  logProblem(`unhandled: ${describeError(e.reason)}`),
);

const root = document.getElementById("root");
if (root) {
  createRoot(root).render(
    <StrictMode>
      <App />
    </StrictMode>,
  );
}
