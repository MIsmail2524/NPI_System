import { Component, ErrorInfo, ReactNode } from "react";

/**
 * If a screen breaks, show a calm message with a way back instead of a blank
 * window. Saved work is in the local database, and an unfinished bill is kept
 * as a draft, so nothing is lost by trying again.
 */
export class CrashScreen extends Component<{ children: ReactNode }, { error: Error | null }> {
  state = { error: null as Error | null };

  static getDerivedStateFromError(error: Error) {
    return { error };
  }

  componentDidCatch(error: Error, info: ErrorInfo) {
    console.error("screen failed", error, info.componentStack);
  }

  render() {
    if (!this.state.error) return this.props.children;
    return (
      <main className="login">
        <div className="card login-card" role="alert">
          <h1>Something went wrong on this screen</h1>
          <p>Your saved sales and payments are safe on this computer. An unfinished bill is kept and comes back when you open New sale.</p>
          <div className="actions">
            <button className="big-button" onClick={() => this.setState({ error: null })}>
              Try again
            </button>
          </div>
          <details>
            <summary>Details for support</summary>
            <pre className="hint small">{String(this.state.error)}</pre>
          </details>
        </div>
      </main>
    );
  }
}
