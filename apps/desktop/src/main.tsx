import React, { useState } from "react";
import ReactDOM from "react-dom/client";
import App from "./App";
import { applyAppearance, loadAppearance } from "./appearance";
import { CrashScreen } from "./CrashScreen";
import { ToastProvider } from "./toast";
import { Splash } from "./ToolMotion";

/** The app, with the tool opening scene played once on top while it starts. */
function Root() {
  const [intro, setIntro] = useState(true);
  return (
    <>
      <App />
      {intro && <Splash onDone={() => setIntro(false)} />}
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
