// Money in the UI is always an integer number of paisa. Rupee text typed by
// the user is parsed as a string, never through floating point.

/** Parse "1,234.5" → 123450 paisa. Returns null for anything invalid. */
export function parseRupees(input: string): number | null {
  const text = input.trim().replace(/,/g, "");
  const match = /^(\d{1,13})(?:\.(\d{0,2}))?$/.exec(text);
  if (!match) return null;
  const rupees = Number(match[1]);
  const paisa = Number((match[2] ?? "").padEnd(2, "0"));
  const total = rupees * 100 + paisa;
  return Number.isSafeInteger(total) ? total : null;
}

/** 123450 → "Rs 1,234.50"; negative values keep a leading minus. */
export function formatPaisa(paisa: number): string {
  if (!Number.isSafeInteger(paisa)) return "—";
  const sign = paisa < 0 ? "-" : "";
  const abs = Math.abs(paisa);
  const rupees = Math.floor(abs / 100)
    .toString()
    .replace(/\B(?=(\d{3})+(?!\d))/g, ",");
  const rest = (abs % 100).toString().padStart(2, "0");
  return `${sign}Rs ${rupees}.${rest}`;
}

/** Percent text "2.5" → 250 basis points. */
export function parsePercent(input: string): number | null {
  const match = /^(\d{1,3})(?:\.(\d{0,2}))?$/.exec(input.trim());
  if (!match) return null;
  const bps = Number(match[1]) * 100 + Number((match[2] ?? "").padEnd(2, "0"));
  return bps <= 100_000 ? bps : null;
}

/** 123450 → "1234.50" for editable inputs (integer maths only). */
export function rupeeText(paisa: number | null): string {
  if (paisa === null || !Number.isSafeInteger(paisa)) return "";
  const sign = paisa < 0 ? "-" : "";
  const abs = Math.abs(paisa);
  return `${sign}${Math.floor(abs / 100)}.${(abs % 100).toString().padStart(2, "0")}`;
}

/** "03001234567" → "0300 1234567"; "+923001234567" → "+92 300 1234567".
 * Grouped digits are easier to read and compare (anything else is unchanged). */
export function formatPhone(phone: string | null | undefined): string {
  if (!phone) return "";
  const d = phone.replace(/[\s-]/g, "");
  if (/^03\d{9}$/.test(d)) return `${d.slice(0, 4)} ${d.slice(4)}`;
  if (/^\+923\d{9}$/.test(d)) return `+92 ${d.slice(3, 6)} ${d.slice(6)}`;
  return phone;
}
