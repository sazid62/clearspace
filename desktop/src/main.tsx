import React from "react";
import ReactDOM from "react-dom/client";
import "./styles.css";
import { invoke } from "@tauri-apps/api/core";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { initPlatform } from "./platform";

// The platform (keyboard conventions, title bar) and home folder are known before anything renders.
initPlatform().then(async () => {
  // The clipboard popup is its own small window running only its own page.
  if (getCurrentWindow().label === "clipboard") {
    document.documentElement.classList.add("popup-window");
    const { ClipboardPopup } = await import("./clipboard/Popup");
    ReactDOM.createRoot(document.getElementById("root") as HTMLElement).render(
      <React.StrictMode>
        <ClipboardPopup />
      </React.StrictMode>,
    );
    return;
  }
  const { App } = await import("./App");
  ReactDOM.createRoot(document.getElementById("root") as HTMLElement).render(
    <React.StrictMode>
      <App />
    </React.StrictMode>,
  );
  const scenario = await invoke<string | null>("selftest_mode");
  if (scenario) void import("./selftest").then((t) => t.run(scenario));
});
