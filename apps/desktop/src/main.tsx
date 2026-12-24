import React, { useState } from "react";
import ReactDOM from "react-dom/client";
import App from "./App";
import { applyAppearance, loadAppearance } from "./appearance";
import { CrashScreen } from "./CrashScreen";
import { ToastProvider } from "./toast";
import { Splash } from "./ToolMotion";

/** The tool opening scene plays once when the app starts, then the app. */
function Root() {
  const [intro, setIntro] = useState(true);
  // First the tools, then the app (sign-in) rises in.
  return intro ? <Splash onDone={() => setIntro(false)} /> : <App />;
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
