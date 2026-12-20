import React from "react";
import ReactDOM from "react-dom/client";
import App from "./App";
import { applyAppearance, loadAppearance } from "./appearance";
import { CrashScreen } from "./CrashScreen";
import { ToastProvider } from "./toast";

applyAppearance(loadAppearance());

ReactDOM.createRoot(document.getElementById("root") as HTMLElement).render(
  <React.StrictMode>
    <CrashScreen>
      <ToastProvider>
        <App />
      </ToastProvider>
    </CrashScreen>
  </React.StrictMode>,
);
