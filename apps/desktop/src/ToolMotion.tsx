import { useEffect, useState } from "react";

const reduced = () => typeof window !== "undefined" && window.matchMedia?.("(prefers-reduced-motion: reduce)").matches;

/** Opening scene: a wrench tightens a bolt, a hammer drives a nail, a
 *  screwdriver turns, then the name appears. About 2.5 s; a click or any key
 *  skips it, and it is skipped entirely when the computer asks for less motion. */
export function Splash({ onDone }: { onDone: () => void }) {
  const [leaving, setLeaving] = useState(false);
  useEffect(() => {
    if (reduced()) {
      onDone();
      return;
    }
    const out = setTimeout(() => setLeaving(true), 2500);
    const done = setTimeout(onDone, 2850);
    const skip = () => {
      clearTimeout(out);
      clearTimeout(done);
      onDone();
    };
    window.addEventListener("keydown", skip, { once: true });
    window.addEventListener("pointerdown", skip, { once: true });
    return () => {
      clearTimeout(out);
      clearTimeout(done);
      window.removeEventListener("keydown", skip);
      window.removeEventListener("pointerdown", skip);
    };
  }, [onDone]);

  return (
    <div className={`splash ${leaving ? "leaving" : ""}`} role="status" aria-label="RetailOS is starting">
      <svg viewBox="0 0 360 160" className="splash-art" aria-hidden="true">
        {/* bolt + wrench */}
        <g transform="translate(70 80)">
          <polygon className="sp-bolt" points="0,-16 14,-8 14,8 0,16 -14,8 -14,-8" />
          <g className="sp-wrench">
            <circle r="22" className="sp-ring" />
            <rect x="-6" y="20" width="12" height="58" rx="6" />
          </g>
        </g>
        {/* nail + hammer */}
        <g transform="translate(180 104)">
          <rect className="sp-board" x="-38" y="8" width="76" height="14" rx="3" />
          <g className="sp-nail">
            <rect x="-2" y="-30" width="4" height="40" />
            <rect x="-7" y="-33" width="14" height="4" rx="2" />
          </g>
          <g className="sp-hammer">
            <rect x="0" y="-48" width="74" height="8" rx="4" className="sp-handle" />
            <rect x="-16" y="-56" width="30" height="22" rx="4" />
          </g>
          <circle className="sp-spark" cx="0" cy="-34" r="10" />
        </g>
        {/* screw + driver */}
        <g transform="translate(290 80)">
          <circle className="sp-screw" r="14" />
          <rect className="sp-slot" x="-10" y="-2" width="20" height="4" rx="2" />
          <g className="sp-driver">
            <rect x="-3" y="-58" width="6" height="40" />
            <rect x="-9" y="-92" width="18" height="36" rx="7" className="sp-grip" />
          </g>
        </g>
      </svg>
      <div className="splash-name">
        Retail<span>OS</span>
      </div>
      <div className="splash-sub">Shop, credit and recovery in one place</div>
    </div>
  );
}

/** A wrench turning a nut: shown while something loads. */
export function ToolSpinner({ label = "Loading…" }: { label?: string }) {
  return (
    <span className="tool-spinner" role="status">
      <svg viewBox="0 0 48 48" aria-hidden="true">
        <g className="ts-wrench">
          <polygon className="ts-nut" points="24,17 30,20.5 30,27.5 24,31 18,27.5 18,20.5" />
          <circle cx="24" cy="24" r="11" className="ts-ring" />
          <rect x="34" y="21" width="13" height="6" rx="3" />
        </g>
      </svg>
      <span>{label}</span>
    </span>
  );
}
