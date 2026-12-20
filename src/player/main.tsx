import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import "../lib/tokens.css";
import "./player.css";
import { Player } from "./Player";

createRoot(document.getElementById("root")!).render(
  <StrictMode>
    <Player />
  </StrictMode>,
);
