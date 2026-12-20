import type { Icon as IconName } from "./nav";

// Simple line icons (24×24, stroke = currentColor), decorative only.
const PATHS: Record<IconName, string> = {
  home: "M3 11 12 4l9 7M5 10v10h5v-6h4v6h5V10",
  cart: "M3 4h2l2.4 11h11L21 7H6.2M9 20a1 1 0 1 0 0-.1M18 20a1 1 0 1 0 0-.1",
  users: "M9 11a4 4 0 1 0 0-8 4 4 0 0 0 0 8ZM2 21c0-4 3-6 7-6s7 2 7 6M17 3a4 4 0 0 1 0 8M22 21c0-3-1.5-5-4-5.6",
  box: "M3 7.5 12 3l9 4.5v9L12 21l-9-4.5v-9ZM3 7.5 12 12l9-4.5M12 12v9",
  wallet: "M3 7h16a2 2 0 0 1 2 2v9a2 2 0 0 1-2 2H3V5h14M17 13.5h.01",
  chart: "M4 20V10M10 20V4M16 20v-7M22 20H2",
  megaphone: "M3 10v4h4l8 5V5L7 10H3ZM19 9a4 4 0 0 1 0 6",
  gear: "M12 15a3 3 0 1 0 0-6 3 3 0 0 0 0 6ZM19 12l2-1-1-3-2.2.3-1.6-1.6L16.5 4l-3-1-1 2h-1l-1-2-3 1 .3 2.2-1.6 1.6L4 8 3 11l2 1v1l-2 1 1 3 2.2-.3 1.6 1.6L7.5 20l3 1 1-2h1l1 2 3-1-.3-2.2 1.6-1.6L20 16l1-3-2-1Z",
};

export function Icon({ name }: { name: IconName }) {
  return (
    <svg className="icon" viewBox="0 0 24 24" width="20" height="20" aria-hidden="true" focusable="false">
      <path d={PATHS[name]} fill="none" stroke="currentColor" strokeWidth="1.8" strokeLinecap="round" strokeLinejoin="round" />
    </svg>
  );
}
