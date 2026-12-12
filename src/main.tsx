import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import { App } from "./App";
import { Opening } from "./ui/Opening";
import { Updating } from "./ui/Updating";
import "./styles.css";

createRoot(document.getElementById("root")!).render(<StrictMode><App /><Opening /><Updating /></StrictMode>);
