import { friendly } from "./toast";
import { L } from "./i18n";
import { FormEvent, useEffect, useState } from "react";
import { api, Settings } from "./api";
import { DisplayControls } from "./DisplayMenu";
import { formatPaisa, parsePercent } from "./money";
import { WebsiteKeys } from "./Website";

/** Words wrapped to the paper width; long words are cut. */
export function wrap(text: string, width: number): string[] {
  const out: string[] = [];
  for (const raw of text.split("\n")) {
    let line = "";
    for (const word of raw.trim().split(/\s+/).filter(Boolean)) {
      const w = word.length > width ? word.slice(0, width) : word;
      if (!line) line = w;
      else if (line.length + 1 + w.length <= width) line += ` ${w}`;
      else {
        out.push(line);
        line = w;
      }
    }
    if (line) out.push(line);
  }
  return out;
}

const center = (t: string, width: number) => " ".repeat(Math.max(0, Math.floor((width - t.length) / 2))) + t;
const row = (left: string, right: string, width: number) => {
  const l = left.slice(0, Math.max(0, width - right.length - 1));
  return l + " ".repeat(Math.max(1, width - l.length - right.length)) + right;
};

/** What a thermal receipt looks like at this width, with a sample bill. */
export function receiptPreview(header: string, footer: string, width: number): string[] {
  const rule = "-".repeat(width);
  return [
    ...wrap(header, width).map((l) => center(l, width)),
    rule,
    row("Bill D01-000123", "24-12-2026 10:30", width),
    rule,
    row("Door hinge 4in 2 x 250", "500.00", width),
    row("Wood screws box 1 x 180", "180.00", width),
    rule,
    row("TOTAL", "Rs 680.00", width),
    row("Paid cash", "Rs 700.00", width),
    row("Change", "Rs 20.00", width),
    rule,
    ...wrap(footer, width).map((l) => center(l, width)),
  ];
}

export function SettingsPage({ owner = false }: { owner?: boolean }) {
  const [settings, setSettings] = useState<Settings | null>(null);
  const [discount, setDiscount] = useState("2");
  const [printer, setPrinter] = useState("");
  const [places, setPlaces] = useState("");
  const [orderHours, setOrderHours] = useState("2");
  const [message, setMessage] = useState<string | null>(null);
  const [saved, setSaved] = useState<string>("");
  const [newPlace, setNewPlace] = useState("");
  const placeList = places.split("\n").map((p) => p.trim()).filter(Boolean);
  const snapshot = JSON.stringify([discount, printer, places.trim(), orderHours, settings?.receipt_header, settings?.receipt_footer, settings?.receipt_width]);
  const dirty = saved !== "" && saved !== snapshot;
  const [baselineReady, setBaselineReady] = useState(false);
  useEffect(() => {
    if (baselineReady) setSaved(snapshot);
    // Only once, right after the first load finished.
  }, [baselineReady]);
  const addPlace = () => {
    const v = newPlace.trim();
    if (!v || placeList.some((p) => p.toLowerCase() === v.toLowerCase())) return;
    setPlaces([...placeList, v].join("\n"));
    setNewPlace("");
  };
  const movePlace = (i: number, by: number) => {
    const next = [...placeList];
    const j = i + by;
    if (j < 0 || j >= next.length) return;
    [next[i], next[j]] = [next[j], next[i]];
    setPlaces(next.join("\n"));
  };

  useEffect(() => {
    api
      .settings()
      .then((s) => {
        setSettings(s);
        setDiscount((s.cashier_discount_bps / 100).toString());
        setPlaces((s.stock_locations ?? []).join("\n"));
        setOrderHours(String(s.order_reminder_hours ?? 2));
      })
      .catch((e) => setMessage(friendly(e)))
      .then(() => api.getPrinter())
      .then((p) => setPrinter(p ?? ""))
      .catch(() => undefined)
      .finally(() => setTimeout(() => setBaselineReady(true), 0));
  }, []);

  async function save(e: FormEvent) {
    e.preventDefault();
    if (!settings) return;
    const bps = parsePercent(discount);
    if (bps === null || bps > 10000) return setMessage("Discount limit must be 0–100%.");
    const hours = Number(orderHours);
    if (!/^\d{1,2}$/.test(orderHours.trim()) || hours > 72) return setMessage("Order reminder must be 0–72 hours.");
    try {
      await api.setPrinter(printer);
      const saved = await api.saveSettings({
        cashier_discount_bps: bps,
        receipt_header: settings.receipt_header,
        receipt_footer: settings.receipt_footer,
        receipt_width: settings.receipt_width,
        payment_reminders: settings.payment_reminders,
        reminder_hour: settings.reminder_hour,
        order_reminder_hours: hours,
        stock_locations: places
          .split("\n")
          .map((p) => p.trim())
          .filter(Boolean),
      });
      setSettings(saved);
      setMessage("Saved.");
      setSaved(
        JSON.stringify([discount, printer, places.trim(), orderHours, saved.receipt_header, saved.receipt_footer, saved.receipt_width]),
      );
    } catch (err) {
      setMessage(`Printer saved on this computer. Shop settings: ${friendly(err)}`);
    }
  }

  return (
    <>
      <form className="card wide settings" onSubmit={save}>
        <fieldset>
          <legend>
            <L>Display (this computer)</L>
          </legend>
          <DisplayControls />
        </fieldset>
        <fieldset>
          <legend>This computer</legend>
          <label>
            Receipt printer
            <input placeholder="e.g. POS80" value={printer} onChange={(e) => setPrinter(e.target.value)} />
            <small>Printer name, device path or share: POS80, /dev/usb/lp0 or \\localhost\POS80</small>
          </label>
        </fieldset>
        {settings && (
          <>
            <fieldset>
              <legend>Shop and godowns</legend>
              <p className="hint small">Places where stock is kept, shown as choices on Stock in / out. The first one is chosen by default.</p>
              <ul className="place-list">
                {placeList.map((p, i) => (
                  <li key={p}>
                    <span className="place-name">
                      {i === 0 && <small className="role-badge">default</small>} {p}
                    </span>
                    <button type="button" className="icon-button" aria-label={`Move ${p} up`} disabled={i === 0} onClick={() => movePlace(i, -1)}>
                      ↑
                    </button>
                    <button type="button" className="icon-button" aria-label={`Move ${p} down`} disabled={i === placeList.length - 1} onClick={() => movePlace(i, 1)}>
                      ↓
                    </button>
                    <button type="button" className="icon-button" aria-label={`Remove ${p}`} onClick={() => setPlaces(placeList.filter((_, j) => j !== i).join("\n"))}>
                      ×
                    </button>
                  </li>
                ))}
                {placeList.length === 0 && <li className="empty">No places yet, e.g. Sargodha Dukan, Godam 1.</li>}
              </ul>
              <span className="pw-row">
                <input
                  aria-label="New place name"
                  placeholder="Add a shop or godown…"
                  maxLength={60}
                  value={newPlace}
                  onChange={(e) => setNewPlace(e.target.value)}
                  onKeyDown={(e) => {
                    if (e.key === "Enter") {
                      e.preventDefault();
                      addPlace();
                    }
                  }}
                />
                <button type="button" className="secondary" onClick={addPlace} disabled={!newPlace.trim()}>
                  Add place
                </button>
              </span>
            </fieldset>
            <fieldset>
              <legend>Selling</legend>
              <label>
                Largest discount a cashier may give (%)
                <span className="slider-row">
                  <input
                    type="range"
                    min={0}
                    max={20}
                    step={0.5}
                    aria-label="Discount limit slider"
                    value={Math.min(20, Number(discount) || 0)}
                    onChange={(e) => setDiscount(e.target.value)}
                  />
                  <input inputMode="decimal" className="short" value={discount} onChange={(e) => setDiscount(e.target.value)} />
                </span>
                <small>
                  On a Rs 10,000 bill a cashier may take off up to <strong>{formatPaisa((parsePercent(discount) ?? 0) * 100)}</strong>. Bigger discounts need a manager or owner.
                </small>
              </label>
            </fieldset>
            <fieldset>
              <legend>Orders</legend>
              <label>
                Remind the shop on WhatsApp when an order is not confirmed after (hours)
                <input inputMode="numeric" maxLength={2} value={orderHours} onChange={(e) => setOrderHours(e.target.value.replace(/\D/g, ""))} />
                <small>0 = never. Goes to the numbers set for "Order waiting" under Messages.</small>
              </label>
            </fieldset>
            <fieldset>
              <legend>Receipt</legend>
              <div className="receipt-setup">
                <div>
                  <label>
                    Top lines (shop name, address, phone)
                    <textarea rows={3} value={settings.receipt_header} onChange={(e) => setSettings({ ...settings, receipt_header: e.target.value })} />
                  </label>
                  <label>
                    Bottom line
                    <input value={settings.receipt_footer} onChange={(e) => setSettings({ ...settings, receipt_footer: e.target.value })} />
                  </label>
                  <label>
                    Paper width
                    <select value={settings.receipt_width} onChange={(e) => setSettings({ ...settings, receipt_width: Number(e.target.value) })}>
                      <option value={32}>58 mm (32 characters)</option>
                      <option value={42}>80 mm (42 characters)</option>
                      <option value={48}>80 mm (48 characters)</option>
                    </select>
                  </label>
                  {/[^\x00-\x7f]/.test(settings.receipt_header + settings.receipt_footer) && (
                    <p className="owes">Urdu letters print as “?” on thermal receipts for now; use English letters here.</p>
                  )}
                </div>
                <figure className="receipt-paper" aria-label="Receipt preview" tabIndex={0}>
                  <pre>{receiptPreview(settings.receipt_header, settings.receipt_footer, settings.receipt_width).join("\n")}</pre>
                  <figcaption>Preview with a sample bill</figcaption>
                </figure>
              </div>
            </fieldset>
            <p className="hint">Shop settings can be changed by the owner only.</p>
          </>
        )}
        {message && <p role="status">{message}</p>}
        <div className={`save-bar ${dirty ? "dirty" : ""}`}>
          {dirty && <span>You have unsaved changes</span>}
          <button type="submit" className="big-button">
            <L>Save settings</L>
          </button>
        </div>
      </form>
      {owner && (
        <div className="card wide settings">
          <WebsiteKeys />
        </div>
      )}
    </>
  );
}
