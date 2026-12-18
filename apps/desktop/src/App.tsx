import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import "./App.css";

function App() {
  const [coreVersion, setCoreVersion] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    invoke<string>("core_version")
      .then(setCoreVersion)
      .catch((err: unknown) => setError(String(err)));
  }, []);

  return (
    <main className="app-shell">
      <h1>NPI System</h1>
      {error ? (
        <p role="alert">Could not reach the app core: {error}</p>
      ) : (
        <p>Core version: {coreVersion ?? "loading…"}</p>
      )}
    </main>
  );
}

export default App;
