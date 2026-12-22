import { useCallback, useEffect, useState } from "react";
import { api, IntegrationKey } from "./api";
import { Confirm, FormDialog } from "./fields";
import { friendly, useToast } from "./toast";

/** Keys that let the shop's website read products and stock and send
 *  orders here (owner only). A key is shown once. */
export function WebsiteKeys() {
  const toast = useToast();
  const [keys, setKeys] = useState<IntegrationKey[] | null>(null);
  const [adding, setAdding] = useState(false);
  const [name, setName] = useState("Shop website");
  const [error, setError] = useState<string | null>(null);
  const [shown, setShown] = useState<string | null>(null);
  const [revoking, setRevoking] = useState<IntegrationKey | null>(null);

  const load = useCallback(() => {
    api
      .online<IntegrationKey[]>("GET", "/v1/integrations")
      .then(setKeys)
      .catch(() => setKeys(null));
  }, []);
  useEffect(load, [load]);

  async function create() {
    setError(null);
    if (!name.trim()) return setError("Give the key a name, e.g. Shop website.");
    try {
      const made = await api.online<{ id: string; key: string }>("POST", "/v1/integrations", { name: name.trim() });
      setAdding(false);
      setShown(made.key);
      load();
    } catch (err) {
      setError(friendly(err));
    }
  }

  async function revoke(k: IntegrationKey) {
    try {
      await api.online("POST", `/v1/integrations/${k.id}/revoke`);
      toast("ok", `Key "${k.name}" no longer works.`);
      setRevoking(null);
      load();
    } catch (err) {
      toast("error", friendly(err));
    }
  }

  if (keys === null) return null;
  const live = keys.filter((k) => !k.revoked_at);
  return (
    <fieldset>
      <legend>Website</legend>
      <p className="hint">
        Your website uses a key to show your products, prices and stock and to send its orders to the Orders screen. Customers
        see their bills and payments on the website only after confirming their phone with a WhatsApp code.
      </p>
      {live.length === 0 && <p>No website is connected.</p>}
      <ul>
        {live.map((k) => (
          <li key={k.id}>
            <strong>{k.name}</strong> (…{k.hint}) — last used {k.last_used_at ? k.last_used_at.slice(0, 16).replace("T", " ") : "never"}{" "}
            <button type="button" className="secondary danger-text" onClick={() => setRevoking(k)}>
              Stop this key…
            </button>
          </li>
        ))}
      </ul>
      <button type="button" className="secondary" onClick={() => setAdding(true)}>
        Connect a website
      </button>
      {adding && (
        <FormDialog title="Connect a website" submitLabel="Make key" error={error} onSubmit={() => void create()} onCancel={() => setAdding(false)}>
          <label>
            Name
            <input autoFocus maxLength={60} value={name} onChange={(e) => setName(e.target.value)} />
          </label>
        </FormDialog>
      )}
      {shown && (
        <Confirm title="Copy this key now" confirmLabel="I have copied it" onConfirm={() => setShown(null)} onCancel={() => setShown(null)}>
          <p>Put it in the website's settings as RETAILOS_INTEGRATION_KEY. It will not be shown again; if it is lost, make a new one and stop this one.</p>
          <p className="key-once">{shown}</p>
        </Confirm>
      )}
      {revoking && (
        <Confirm
          title={`Stop key "${revoking.name}"?`}
          confirmLabel="Stop the key"
          danger
          onConfirm={() => void revoke(revoking)}
          onCancel={() => setRevoking(null)}
        >
          <p>The website using it stops getting products and cannot send orders until you give it a new key.</p>
        </Confirm>
      )}
    </fieldset>
  );
}
