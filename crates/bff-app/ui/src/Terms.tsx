import { useId, useState } from "react";
import { api } from "./api";
import LegalDialog from "./LegalDialogs";
import { TERMS, TERMS_DATE } from "./termsText";
import { WindowChrome, text } from "./ui";

/** The terms, before the app is used for the first time and again when they change. It is a page, not a dialog,
 *  so Esc cannot dismiss it: the only ways on are agreeing or quitting. Built from the plan card's parts. */
export default function Terms({ onAgreed }: { onAgreed: () => void }) {
  const [checked, setChecked] = useState(false);
  const [busy, setBusy] = useState(false);
  const [err, setErr] = useState("");
  const [showPrivacy, setShowPrivacy] = useState(false);
  const title = useId();
  const agree = async () => {
    setBusy(true);
    setErr("");
    try { await api.call("agree_terms"); onAgreed(); } catch (e) { setErr(text(e)); setBusy(false); }
  };
  return (
    <>
    <WindowChrome />
    <div className="scrim">
      <div className="gate plan-card" role="dialog" aria-modal="true" aria-labelledby={title}>
        <header>
          <p className="eyebrow">Before you start</p>
          <h2 id={title} className="gate-title">SproutCrew terms</h2>
          <p className="muted small">Last updated {TERMS_DATE}. Also at sproutcrew.app/terms. <button type="button" className="link" onClick={() => setShowPrivacy(true)}>Read Privacy Policy</button></p>
        </header>
        <div className="plan-body" tabIndex={0} aria-label="The terms">
          <p className="plan-sentence">You use SproutCrew entirely at your own risk, with no support obligation (bugs may be reported and are fixed on an as-possible basis). SproutCrew runs your work on AI services you connect, including your own Claude and ChatGPT plans through Claude Code and Codex; checking each provider’s terms is up to you, and SproutCrew and its maker are not liable for any damages.</p>
          {TERMS.map((s) => (
            <section key={s.heading}>
              <h3>{s.heading}</h3>
              {s.paragraphs.map((p) => <p key={p.slice(0, 40)}>{p}</p>)}
            </section>
          ))}
        </div>
        <footer className="board-footer">
          <label><input type="checkbox" checked={checked} onChange={(e) => setChecked(e.target.checked)} /> I am at least 18 years old, have read these terms (including use at my own risk, no support, and checking each AI provider’s terms myself), and agree to them.</label>
          {err && <p className="notice error" role="alert">{err}</p>}
          <div className="actions">
            <button className="ghost" disabled={busy} onClick={() => void api.call("quit_app").catch(() => undefined)}>Quit</button>
            <button className="primary" disabled={!checked || busy} onClick={() => void agree()}>Agree and continue</button>
          </div>
        </footer>
      </div>
    </div>
    {showPrivacy && <LegalDialog kind="privacy" onClose={() => setShowPrivacy(false)} />}
    </>
  );
}
