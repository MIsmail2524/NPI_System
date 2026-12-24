import React, { useState } from "react";
import ReactDOM from "react-dom/client";
import App from "./App";
import { applyAppearance, loadAppearance } from "./appearance";
import { CrashScreen } from "./CrashScreen";
import { ToastProvider } from "./toast";
import { Splash } from "./ToolMotion";

/** The loading scene plays once when the app starts, then the app. */
function Root() {
  const [intro, setIntro] = useState(true);
  const [app, setApp] = useState(false);
  // First the measuring tape; the camera flies into it and sign-in appears.
  return (
    <>
      {app && <App />}
      {intro && <Splash onReveal={() => setApp(true)} onDone={() => setIntro(false)} />}
    </>
  );
}

applyAppearance(loadAppearance());

ReactDOM.createRoot(document.getElementById("root") as HTMLElement).render(
  <React.StrictMode>
    <CrashScreen>
      <ToastProvider>
        <Root />
      </ToastProvider>
    </CrashScreen>
  </React.StrictMode>,
);
