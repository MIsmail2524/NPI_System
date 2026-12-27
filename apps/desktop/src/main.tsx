import React, { useState } from "react";
import ReactDOM from "react-dom/client";
import App from "./App";
import { applyAppearance, loadAppearance } from "./appearance";
import { applyLang, useLang } from "./i18n";
import { CrashScreen } from "./CrashScreen";
import { ToastProvider } from "./toast";
import { Splash } from "./ToolMotion";

/** The loading scene plays once when the app starts, then the app. */
function Root() {
  const [intro, setIntro] = useState(true);
  const [app, setApp] = useState(false);
  // A new language redraws every screen (open bills are kept in storage).
  const lang = useLang();
  // First the measuring tape; the camera flies into it and sign-in appears.
  return (
    <>
      {app && <App key={lang} />}
      {intro && <Splash onReveal={() => setApp(true)} onDone={() => setIntro(false)} />}
    </>
  );
}

applyAppearance(loadAppearance());
applyLang();

ReactDOM.createRoot(document.getElementById("root") as HTMLElement).render(
  <React.StrictMode>
    <CrashScreen>
      <ToastProvider>
        <Root />
      </ToastProvider>
    </CrashScreen>
  </React.StrictMode>,
);
