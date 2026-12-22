import { FormEvent, useEffect, useState } from "react";
import { api, Settings } from "./api";
import { DisplayControls } from "./DisplayMenu";
import { parsePercent } from "./money";
import { WebsiteKeys } from "./Website";

export function SettingsPage({ owner = false }: { owner?: boolean }) {
  const [settings, setSettings] = useState<Settings | null>(null);
  const [discount, setDiscount] = useState("2");
  const [printer, setPrinter] = useState("");
  const [places, setPlaces] = useState("");
  const [orderHours, setOrderHours] = useState("2");
  const [message, setMessage] = useState<string | null>(null);

  useEffect(() => {
    api
      .settings()
      .then((s) => {
        setSettings(s);
        setDiscount((s.cashier_discount_bps / 100).toString());
        setPlaces((s.stock_locations ?? []).join("\n"));
        setOrderHours(String(s.order_reminder_hours ?? 2));
      })
      .catch((e) => setMessage(String(e)));
    api.getPrinter().then((p) => setPrinter(p ?? ""));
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
    } catch (err) {
      setMessage(`Printer saved on this computer. Shop settings: ${String(err)}`);
    }
  }

  return (
    <>
      <form className="card wide settings" onSubmit={save}>
        <fieldset>
          <legend>Display (this computer)</legend>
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
              <label>
                Places where stock is kept (one per line)
                <textarea rows={4} placeholder={"Sargodha Dukan\nGodam 1\nGodam 2"} value={places} onChange={(e) => setPlaces(e.target.value)} />
                <small>Shown as choices on Stock in / out.</small>
              </label>
            </fieldset>
            <fieldset>
              <legend>Selling</legend>
              <label>
                Largest discount a cashier may give (%)
                <input inputMode="decimal" value={discount} onChange={(e) => setDiscount(e.target.value)} />
                <small>Bigger discounts need a manager or owner.</small>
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
            </fieldset>
            <p className="hint">Shop settings can be changed by the owner only.</p>
          </>
        )}
        {message && <p role="status">{message}</p>}
        <button type="submit" className="big-button">
          Save settings
        </button>
      </form>
      {owner && (
        <div className="card wide settings">
          <WebsiteKeys />
        </div>
      )}
    </>
  );
}
