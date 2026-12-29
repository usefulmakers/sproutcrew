import { useEffect, useId, useRef, useState } from "react";
import { api, ApiRoute } from "./api";
import { actionWord, besideLine, CrewData, CrewOption, Independence, optionFor, pickerGroups, priceText, readsText, Role, ROLE_WORD, sameOption, STATE, verdictLine } from "./crew";
import { KeyField, KEYS_CHANGED } from "./KeyField";
import { Catalog, modelName } from "./models";
import { EFFORTS, PROVIDERS } from "./ui";

export type Choice = [route: string, model: string, effort: string];
export { KEYS_CHANGED };

/** Default OpenRouter models for new crews. Stronger default writer for knowledge-work quality. */
export const DEFAULT_WRITING = "anthropic/claude-sonnet-5.5";
export const DEFAULT_CHECKING = "mistralai/mistral-small-2603";

let cachedCatalog: Promise<Catalog> | null = null;
/** OpenRouter's model list, read once per launch. */
export function loadCatalog(): Promise<Catalog> {
  cachedCatalog ??= api.call<Catalog>("model_catalog").catch((e) => { cachedCatalog = null; throw e; });
  return cachedCatalog;
}

let refreshing: Promise<void> | null = null;
/** Asks each connected service again for its models, and Claude Code and Codex whether they are signed in. Every
 *  screen that lists models reads the list again if something changed. One ask at a time, however many want it. */
export function refreshModels(): Promise<void> {
  refreshing ??= api.call<boolean>("refresh_models")
    .then((changed) => { if (changed) { cachedCatalog = null; window.dispatchEvent(new Event(KEYS_CHANGED)); } })
    .catch(() => undefined)
    .finally(() => { refreshing = null; });
  return refreshing;
}

/** The model's readable name from the OpenRouter list or the app's defaults. */
export function useModelName(id: string): string {
  const [catalog, setCatalog] = useState<Catalog | null>(null);
  const [failed, setFailed] = useState(false);
  useEffect(() => {
    let live = true;
    loadCatalog().then((c) => live && setCatalog(c)).catch(() => live && setFailed(true));
    return () => { live = false; };
  }, []);
  return modelName(id, catalog, failed);
}

/** Providers a person can pick: ready API routes plus available Claude/ChatGPT plans. */
export function useProviders(): [string, string][] {
  const [ready, setReady] = useState<string[]>([]);
  useEffect(() => {
    const load = () => Promise.all([
      api.call<ApiRoute[]>("api_routes").then((r) => r.filter((x) => x.state === "ready").map((x) => x.route)).catch(() => [] as string[]),
      api.call<string[]>("plan_routes").catch(() => [] as string[]),
    ]).then(([keys, plans]) => setReady([...keys, ...plans]));
    void load();
    window.addEventListener(KEYS_CHANGED, load);
    return () => window.removeEventListener(KEYS_CHANGED, load);
  }, []);
  return PROVIDERS.filter(([id]) => ready.includes(id));
}

/** One compact model + effort selector backed by the unified CrewPicker dialog. */
export function CrewModelPick({ value, onChange, label, role = "writes", other, disabled }: {
  value: Choice; onChange: (c: Choice) => void; label?: string; role?: Role; other?: Choice; disabled?: boolean;
}) {
  const { data } = useCrewData();
  const [picking, setPicking] = useState(false);
  const [route, model, eff] = value;
  const o = data ? optionFor(data.options, route, model) : null;
  const peer = data && other ? optionFor(data.options, other[0], other[1]) : optionFor(data?.options ?? [], "", "");
  return (
    <div className="pick">
      <label>{label || "Model"}
        <button type="button" className="model-button" disabled={disabled || !data} onClick={() => setPicking(true)} aria-haspopup="dialog">
          <span>{o ? o.name : (model || "Choose a model")}</span>
          {o && <span className="meta">{[o.maker, o.paid_by].filter(Boolean).join(" · ")}</span>}
        </button>
      </label>
      <label>Effort
        <select disabled={disabled} value={eff} onChange={(e) => onChange([route, model, e.target.value])}>
          {EFFORTS.map(([id, name]) => <option key={id} value={id}>{name}</option>)}
        </select>
      </label>
      {picking && data && (
        <CrewPicker data={data} role={role} value={value} other={peer}
          onClose={() => setPicking(false)} onUse={(c) => { setPicking(false); onChange(c); }} />
      )}
    </div>
  );
}

/** Everything the crew rows and the picker list, read again whenever a key is saved or removed anywhere. */
export function useCrewData(): { data: CrewData | null; reload: () => Promise<void> } {
  const [data, setData] = useState<CrewData | null>(null);
  const reload = () => api.call<CrewData>("crew_options").then(setData).catch(() => setData({ options: [], pairs: [] }));
  useEffect(() => {
    void reload();
    window.addEventListener(KEYS_CHANGED, reload);
    return () => window.removeEventListener(KEYS_CHANGED, reload);
  }, []);
  // Claude Code or Codex had not answered when the list was read. Ask once more, and read it again.
  const askedAgain = useRef(false);
  useEffect(() => {
    if (data?.settled !== false || askedAgain.current) return;
    askedAgain.current = true;
    void refreshModels().then(reload);
  }, [data]);
  // A person signs in to Claude Code or Codex in Terminal and comes back here. That is when to ask again.
  const signedOut = !!data?.options.some((o) => o.state === "signed_out");
  useEffect(() => {
    if (!signedOut) return;
    const back = () => void refreshModels();
    window.addEventListener("focus", back);
    return () => window.removeEventListener("focus", back);
  }, [signedOut]);
  return { data, reload };
}

export function StateChip({ state }: { state: CrewOption["state"] }) {
  const s = STATE[state];
  return <span className={`chip ${s.tone} conn-state`}><span aria-hidden="true">{s.glyph}</span> {s.word}</span>;
}

/** The two roles, each with its model, maker, what pays and its connection, and one button that opens the picker
 *  (DESIGN_SPEC.md §10.2). The sentence beneath comes from the core. */
export function CrewRows({ data, writes, checks, onChange, onPair, note, disabled, openOn, onOpened }: {
  data: CrewData; writes: Choice; checks: Choice; onChange: (role: Role, c: Choice) => void; disabled?: boolean;
  /** Sets both roles in one change, where two changes one after the other would be two saves. */
  onPair?: (writes: Choice, checks: Choice) => void;
  /** A line under the rows, such as what changing a model does to an approved plan. */
  note?: string;
  /** A role whose picker should open as the rows appear, such as the one that was waiting to connect. */
  openOn?: Role | null; onOpened?: (role: Role | null) => void;
}) {
  const [picking, setPicking] = useState<Role | null>(openOn ?? null);
  const [verdict, setVerdict] = useState<Independence | null>(null);
  const choice: Record<Role, Choice> = { writes, checks };
  const option = (r: Role) => optionFor(data.options, choice[r][0], choice[r][1]);
  useEffect(() => { if (openOn) setPicking(openOn); }, [openOn]);
  useEffect(() => {
    let live = true;
    api.call<{ independence: Independence }>("crew_pair", { writer: writes, reviewer: checks }).then((p) => live && setVerdict(p.independence)).catch(() => live && setVerdict(null));
    return () => { live = false; };
  }, [writes.join("|"), checks.join("|")]);
  const open = (r: Role | null) => { setPicking(r); onOpened?.(r); };
  const usePair = (i: number) => {
    const p = data.pairs[i];
    const [w, c]: [Choice, Choice] = [[p.writes[0], p.writes[1], writes[2]], [p.checks[0], p.checks[1], checks[2]]];
    if (onPair) return onPair(w, c);
    onChange("writes", w);
    onChange("checks", c);
  };
  const named = (route: string, model: string) => optionFor(data.options, route, model).name;
  return (
    <div className="crew-rows">
      {data.pairs.length > 0 && (
        <p className="crew-pairs"><span className="muted">Suggested pairs</span>
          {data.pairs.map((p, i) => <button key={i} className="link" disabled={disabled} onClick={() => usePair(i)}>{named(...p.writes)} + {named(...p.checks)}</button>)}
        </p>
      )}
      {(["writes", "checks"] as const).map((r) => {
        const o = option(r);
        return (
          <div className="crew-role" key={r}>
            <span className="muted">{ROLE_WORD[r]}</span>
            <span className="crew-model"><strong>{o.name}</strong><span className="muted small">{o.maker || "Maker not known"}</span></span>
            <span className="muted crew-paid">{o.paid_by}</span>
            <select className="crew-effort" aria-label={`Effort for the model that ${r}`} title="How long the model thinks before it answers" disabled={disabled}
              value={choice[r][2]} onChange={(e) => onChange(r, [choice[r][0], choice[r][1], e.target.value])}>
              {EFFORTS.map(([id, name]) => <option key={id} value={id}>{name} effort</option>)}
            </select>
            <StateChip state={o.state} />
            <button disabled={disabled} onClick={() => open(r)} aria-label={`${actionWord(o.state)} the model that ${r}`}>{actionWord(o.state)}</button>
          </div>
        );
      })}
      <p className="muted crew-verdict" role="status">{verdictLine(verdict, option("checks").maker || option("checks").name)}</p>
      {note && <p className="muted small crew-note">{note}</p>}
      {picking && (
        <CrewPicker data={data} role={picking} value={choice[picking]} other={option(picking === "writes" ? "checks" : "writes")}
          onClose={() => open(null)} onUse={(c) => { onChange(picking, c); open(null); }} />
      )}
    </div>
  );
}

/** One dialog: the list of models on the left, the chosen model's facts and its provider's key field on the right.
 *  Saving a key leaves the dialog, the model in view and everything behind it as they were. */
export function CrewPicker({ data, role, value, other, onClose, onUse }: { data: CrewData; role: Role; value: Choice; other: CrewOption; onClose: () => void; onUse: (c: Choice) => void }) {
  const ref = useRef<HTMLDialogElement>(null);
  const title = useId();
  const closing = useRef(onClose);
  closing.current = onClose;
  const [view, setView] = useState<{ route: string; model: string }>({ route: value[0], model: value[1] });
  const [query, setQuery] = useState("");
  useEffect(() => {
    const d = ref.current;
    if (d && !d.open) d.showModal();
    // The list shows at once and is brought up to date while it is read, so a model released today is in it.
    void refreshModels();
    return () => { if (d?.open) d.close(); };
  }, []);
  const o = optionFor(data.options, view.route, view.model);
  const groups = pickerGroups(data.options, role, query, { route: value[0], model: value[1] });
  const beside = besideLine(o, other, role);
  const off = o.state === "not_available";
  return (
    <dialog ref={ref} className="dlg dlg-wide crew-picker" aria-labelledby={title} onClose={() => { if (!ref.current?.open) closing.current(); }}>
      <div className="crew-picker-head"><h2 id={title} className="dlg-title">Model that {role}</h2><button onClick={onClose}>Close</button></div>
      <div className="crew-picker-body">
        <div className="crew-pane">
          <input type="search" aria-label="Search models" placeholder="Search by model or maker" value={query} onChange={(e) => setQuery(e.target.value)} autoFocus />
          <div role="listbox" aria-label="Models">
            {groups.length === 0 && <p className="muted crew-group">No model matches “{query}”.</p>}
            {groups.map((g) => (
              <div key={g.title} role="group" aria-label={g.title}>
                <p className="crew-group">{g.title}</p>
                {g.options.map((x) => (
                  <button key={`${x.route} ${x.model}`} role="option" className="crew-option" aria-selected={sameOption(x, view.route, view.model)} aria-disabled={x.state === "not_available" || undefined} onClick={() => setView({ route: x.route, model: x.model })}>
                    <span className="crew-option-name">{x.name}{x.open_weight && <span className="muted small"> open-weight</span>}</span>
                    <span className="muted small crew-option-meta">{[x.maker, x.paid_by].filter(Boolean).join(" · ")}</span>
                    <StateChip state={x.state} />
                  </button>
                ))}
              </div>
            ))}
          </div>
        </div>
        <div className="crew-detail">
          <h3>{o.name}</h3>
          {off ? (
            <><p>{o.why_not}</p>{o.funding === "plan" && <p className="muted small">Settings, Claude and ChatGPT plans, shows whether SproutCrew found it. SproutCrew never signs in for you.</p>}</>
          ) : (
            <>
              <dl>
                <dt>Maker</dt><dd>{o.maker || "Not known"}{o.open_weight ? ", open-weight" : ""}</dd>
                <dt>Runs on</dt><dd className="mono">{o.host || "Not known"}</dd>
                <dt>Paid by</dt><dd>{o.paid_by}</dd>
                <dt>Price</dt><dd>{priceText(o)}</dd>
                <dt>Reads</dt><dd>{readsText(o)}</dd>
                <dt>State</dt><dd><StateChip state={o.state} /></dd>
              </dl>
              <p className={beside.same ? "flag warn crew-beside" : "muted small"}>{beside.same ? `! ${beside.text}` : beside.text}</p>
              {o.state !== "ready" && (o.can_connect ? <KeyField route={o.route} provider={o.provider} refused={o.state === "refused"} /> : <p className="muted small">{o.why_not ?? "Set this service up in Settings, under AI connections."}</p>)}
            </>
          )}
        </div>
      </div>
      <div className="crew-picker-foot">
        <span className="muted small">{o.state === "signed_out" ? "You can choose it now and sign in later. Create project stays off until you have." : !off && o.state !== "ready" ? "You can use it now and connect later. Create project stays off until it is connected." : ""}</span>
        <button className="primary" disabled={off} onClick={() => onUse([o.route, o.model, value[2]])}>Use for {role}</button>
      </div>
    </dialog>
  );
}
