import { useEffect, useState } from "react";

const reduced = () => typeof window !== "undefined" && window.matchMedia?.("(prefers-reduced-motion: reduce)").matches;

/** Blade markings: a tick every 10 px, a number every 50 px. */
function bladeTicks() {
  const out = [];
  for (let i = 0; i <= 120; i++) {
    const x = i * 10;
    const big = i % 5 === 0;
    out.push(<rect key={`t${i}`} x={x} y={0} width={big ? 2.4 : 1.4} height={big ? 13 : i % 5 === 2 ? 6 : 8} />);
    if (big && i > 0) {
      out.push(
        <text key={`n${i}`} x={x + 3} y={22} className="tp-num">
          {i / 5}
        </text>,
      );
    }
  }
  return out;
}

/** Loading scene: a close-up of a measuring tape, then the camera flies into
 *  the hole in its centre, and sign-in appears from inside. About 2.6 s; a
 *  click or any key skips it, and it is skipped when the computer asks for
 *  less motion. [onReveal] mounts the app underneath for the last moment. */
export function Splash({ onDone, onReveal }: { onDone: () => void; onReveal?: () => void }) {
  const [leaving, setLeaving] = useState(false);
  useEffect(() => {
    if (reduced()) {
      onReveal?.();
      onDone();
      return;
    }
    const reveal = setTimeout(() => {
      onReveal?.();
      setLeaving(true);
    }, 2300);
    const done = setTimeout(onDone, 2700);
    const skip = () => {
      clearTimeout(reveal);
      clearTimeout(done);
      onReveal?.();
      onDone();
    };
    window.addEventListener("keydown", skip, { once: true });
    window.addEventListener("pointerdown", skip, { once: true });
    return () => {
      clearTimeout(reveal);
      clearTimeout(done);
      window.removeEventListener("keydown", skip);
      window.removeEventListener("pointerdown", skip);
    };
  }, [onDone, onReveal]);

  return (
    <div className={`splash ${leaving ? "leaving" : ""}`} role="status" aria-label="RetailOS is loading">
      <svg viewBox="0 0 800 500" className="splash-art tape-art" aria-hidden="true" preserveAspectRatio="xMidYMid slice">
        <defs>
          <linearGradient id="tpCase" x1="0" y1="0" x2="0" y2="1">
            <stop offset="0" stopColor="#ffd25a" />
            <stop offset=".55" stopColor="#f0b429" />
            <stop offset="1" stopColor="#b87d12" />
          </linearGradient>
          <radialGradient id="tpFace" cx=".42" cy=".38" r=".7">
            <stop offset="0" stopColor="#3a4246" />
            <stop offset="1" stopColor="#14191b" />
          </radialGradient>
          <linearGradient id="tpBlade" x1="0" y1="0" x2="0" y2="1">
            <stop offset="0" stopColor="#fff3b0" />
            <stop offset="1" stopColor="#e9c84e" />
          </linearGradient>
          <linearGradient id="tpShine" x1="0" y1="0" x2="1" y2="0">
            <stop offset="0" stopColor="#fff" stopOpacity="0" />
            <stop offset=".5" stopColor="#fff" stopOpacity=".55" />
            <stop offset="1" stopColor="#fff" stopOpacity="0" />
          </linearGradient>
          <clipPath id="tpCaseClip">
            <rect x="230" y="105" width="300" height="290" rx="56" />
          </clipPath>
          <clipPath id="tpBladeClip">
            <rect x="505" y="318" width="420" height="34" />
          </clipPath>
        </defs>
        {/* the camera: first a slow push-in, then the fly-through into the hole */}
        <g className="tp-camera">
          <ellipse cx="400" cy="420" rx="230" ry="26" className="tp-shadow" />
          {/* blade coming out of the mouth, with its markings sliding back in */}
          <g clipPath="url(#tpBladeClip)">
            <rect x="505" y="320" width="420" height="30" fill="url(#tpBlade)" />
            <g className="tp-ticks" transform="translate(510 320)">
              {bladeTicks()}
            </g>
          </g>
          <path d="M780 312 h14 v46 h-14 z" className="tp-hook" />
          {/* the case */}
          <rect x="230" y="105" width="300" height="290" rx="56" fill="url(#tpCase)" />
          <rect x="230" y="105" width="300" height="290" rx="56" className="tp-edge" />
          <rect x="230" y="300" width="300" height="95" rx="40" className="tp-grip" />
          <rect x="500" y="300" width="36" height="70" rx="10" className="tp-mouth" />
          <rect x="300" y="86" width="80" height="34" rx="10" className="tp-lock" />
          <circle cx="400" cy="250" r="104" fill="url(#tpFace)" />
          <circle cx="400" cy="250" r="104" className="tp-face-ring" />
          {/* screws and label */}
          <circle cx="400" cy="160" r="6" className="tp-screw" />
          <circle cx="400" cy="340" r="6" className="tp-screw" />
          <text x="400" y="214" textAnchor="middle" className="tp-brand">
            RetailOS
          </text>
          <text x="400" y="296" textAnchor="middle" className="tp-size">
            5m / 16ft
          </text>
          {/* the hole the camera flies into */}
          <circle cx="400" cy="250" r="26" className="tp-hole" />
          <circle cx="400" cy="250" r="26" className="tp-hole-rim" />
          <g clipPath="url(#tpCaseClip)">
            <rect x="0" y="80" width="120" height="340" fill="url(#tpShine)" className="tp-sweep" transform="skewX(-18)" />
          </g>
        </g>
      </svg>
      <div className="tape-caption">Measuring up your shop…</div>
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
