import { useEffect, useId, useRef, useState } from "react";
import { api, ApiRoute } from "./api";
import { text } from "./ui";

/** Sent on window after a key is saved or removed, so every provider list reloads. */
export const KEYS_CHANGED = "sproutcrew-keys-changed";

/** The routes whose key can be pasted in a picker (`bff_core::profile::KEY_ROUTES`). */
export const KEY_ROUTES = ["R3", "R5", "R8", "R9", "R12"];

/** Where each provider's keys are made, shown as text beside the key field. */
const KEY_SITE: Record<string, string> = { R12: "openrouter.ai/keys", R3: "platform.claude.com/settings/keys", R5: "platform.openai.com/api-keys", R8: "console.x.ai", R9: "aistudio.google.com/app/apikey" };

/** Each API route's state from `api_routes`, read again whenever a key is saved or removed anywhere. */
export function useRouteStates(): Record<string, ApiRoute["state"]> {
  const [states, setStates] = useState<Record<string, ApiRoute["state"]>>({});
  useEffect(() => {
    const load = () => api.call<ApiRoute[]>("api_routes").then((r) => setStates(Object.fromEntries(r.map((x) => [x.route, x.state])))).catch(() => setStates({}));
    void load();
    window.addEventListener(KEYS_CHANGED, load);
    return () => window.removeEventListener(KEYS_CHANGED, load);
  }, []);
  return states;
}

/** The provider's key field, in every picker where a provider can be chosen. The key goes only to `save_key`, which
 *  checks it with the provider before keeping it in the Keychain; it is cleared from the field as soon as it is
 *  accepted, and every list of providers reloads. */
export function KeyField({ route, provider, refused }: { route: string; provider: string; refused?: boolean }) {
  const [key, setKey] = useState("");
  const [busy, setBusy] = useState(false);
  const [err, setErr] = useState("");
  const id = useId();
  const field = useRef<HTMLInputElement>(null);
  useEffect(() => { setKey(""); setErr(""); }, [route]);
  const save = () => {
    if (!key.trim() || busy) return;
    setBusy(true);
    setErr("");
    api.call("save_key", { route, key })
      .then(() => { setKey(""); window.dispatchEvent(new Event(KEYS_CHANGED)); })
      .catch((e) => { setErr(text(e)); field.current?.focus(); })
      .finally(() => setBusy(false));
  };
  return (
    <div className="crew-key">
      {refused && <p className="notice error">{provider} refused the saved key. It may have been revoked or deleted. Paste a working key to go on.</p>}
      <label className="muted small" htmlFor={id}>{provider} API key. Kept in this Mac’s Keychain and used for every project.</label>
      <div className="crew-key-row">
        <input ref={field} id={id} type="password" autoComplete="off" placeholder="Paste the key" value={key} disabled={busy} onChange={(e) => setKey(e.target.value)} onKeyDown={(e) => { if (e.key === "Enter") { e.preventDefault(); save(); } }} />
        <button disabled={busy || !key.trim()} onClick={save}>{busy ? "Checking the key" : "Check and save"}</button>
      </div>
      {KEY_SITE[route] && <p className="muted small">Make a key at <span className="mono">{KEY_SITE[route]}</span>. Checking it costs nothing.</p>}
      {err && <p className="field-error" role="alert">{err}</p>}
    </div>
  );
}
