import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import { App } from "./App";
import { useStore } from "./lib/store";
import { applyScheme } from "./lib/tint";
import { Opening } from "./ui/Opening";
import { Updating } from "./ui/Updating";
import "./styles.css";

// The colour scheme goes on before anything is drawn, and again whenever it's changed in Settings.
const paint = () => { const p = useStore.getState().prefs; applyScheme(p.scheme, p.schemeBg); };
paint();
useStore.subscribe((s, was) => { if (s.prefs.scheme !== was.prefs.scheme || s.prefs.schemeBg !== was.prefs.schemeBg) paint(); });

createRoot(document.getElementById("root")!).render(<StrictMode><App /><Opening /><Updating /></StrictMode>);
