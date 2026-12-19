import { FormEvent, useEffect, useState } from "react";
import { api, Settings } from "./api";
import { parsePercent } from "./money";

export function SettingsPage() {
  const [settings, setSettings] = useState<Settings | null>(null);
  const [discount, setDiscount] = useState("2");
  const [printer, setPrinter] = useState("");
  const [message, setMessage] = useState<string | null>(null);

  useEffect(() => {
    api
      .settings()
      .then((s) => {
        setSettings(s);
        setDiscount((s.cashier_discount_bps / 100).toString());
      })
      .catch((e) => setMessage(String(e)));
    api.getPrinter().then((p) => setPrinter(p ?? ""));
  }, []);

  async function save(e: FormEvent) {
    e.preventDefault();
    if (!settings) return;
    const bps = parsePercent(discount);
    if (bps === null || bps > 10000) return setMessage("Discount limit must be 0–100%.");
    try {
      await api.setPrinter(printer);
      const saved = await api.saveSettings({
        cashier_discount_bps: bps,
        receipt_header: settings.receipt_header,
        receipt_footer: settings.receipt_footer,
        receipt_width: settings.receipt_width,
        payment_reminders: settings.payment_reminders,
        reminder_hour: settings.reminder_hour,
      });
      setSettings(saved);
      setMessage("Saved.");
    } catch (err) {
      setMessage(`Printer saved on this computer. Shop settings: ${String(err)}`);
    }
  }

  return (
    <form className="card wide" onSubmit={save}>
      <h2>Settings</h2>
      <label>
        Receipt printer (name, device path or share, e.g. POS80, /dev/usb/lp0, \\localhost\POS80)
        <input value={printer} onChange={(e) => setPrinter(e.target.value)} />
      </label>
      {settings && (
        <>
          <p>Shop-wide settings (owner only):</p>
          <label>
            Cashier discount limit (%)
            <input inputMode="decimal" value={discount} onChange={(e) => setDiscount(e.target.value)} />
          </label>
          <label>
            Receipt header
            <textarea
              rows={3}
              value={settings.receipt_header}
              onChange={(e) => setSettings({ ...settings, receipt_header: e.target.value })}
            />
          </label>
          <label>
            Receipt footer
            <input value={settings.receipt_footer} onChange={(e) => setSettings({ ...settings, receipt_footer: e.target.value })} />
          </label>
          <label>
            Paper width
            <select
              value={settings.receipt_width}
              onChange={(e) => setSettings({ ...settings, receipt_width: Number(e.target.value) })}
            >
              <option value={32}>58 mm (32 characters)</option>
              <option value={42}>80 mm (42 characters)</option>
              <option value={48}>80 mm (48 characters)</option>
            </select>
          </label>
        </>
      )}
      {message && <p role="status">{message}</p>}
      <button type="submit">Save settings</button>
    </form>
  );
}
