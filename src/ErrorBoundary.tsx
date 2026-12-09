import { Component, type ReactNode } from "react";

/** Shows render errors instead of a blank window. */
export class ErrorBoundary extends Component<{ children: ReactNode }, { error: Error | null }> {
  state = { error: null as Error | null };
  static getDerivedStateFromError(error: Error) {
    return { error };
  }
  render() {
    if (!this.state.error) return this.props.children;
    return (
      <div style={{ padding: 24, fontFamily: "var(--font-ui)", color: "var(--fg-strong)" }}>
        <h2 style={{ fontSize: 16 }}>HearthIDEA hit an error</h2>
        <pre className="selectable" style={{ whiteSpace: "pre-wrap", fontSize: 12, color: "var(--danger)" }}>
          {this.state.error.message}
          {"\n\n"}
          {this.state.error.stack}
        </pre>
        <button className="btn primary" onClick={() => location.reload()}>Reload</button>
      </div>
    );
  }
}
