import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import "@fontsource-variable/figtree";
import App from "./App";
import "./styles.css";

// Nothing can be dropped anywhere. Text and pictures would only get in the way of
// moving the window.
document.addEventListener("dragstart", (event) => event.preventDefault());

createRoot(document.getElementById("root")!).render(
  <StrictMode>
    <App />
  </StrictMode>,
);
