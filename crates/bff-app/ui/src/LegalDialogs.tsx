import { useEffect, useMemo, useRef, useState } from "react";
import { IN_APP_FAQS, PRIVACY, PRIVACY_DATE } from "./legalText";
import { TERMS, TERMS_DATE, TERMS_VERSION } from "./termsText";

export type LegalView = "terms" | "privacy" | "faq";

/** Offline in-app reader for Terms of Service, Privacy Policy, and searchable FAQs. */
export default function LegalDialog({ kind, onClose }: { kind: LegalView; onClose: () => void }) {
  const ref = useRef<HTMLDialogElement>(null);
  const [query, setQuery] = useState("");

  useEffect(() => {
    const d = ref.current;
    if (!d) return;
    if (!d.open) d.showModal();
    return () => { if (d.open) d.close(); };
  }, []);

  const filteredFaqs = useMemo(() => {
    const q = query.trim().toLowerCase();
    if (!q) return IN_APP_FAQS;
    return IN_APP_FAQS.filter((f) =>
      f.q.toLowerCase().includes(q) || f.a.toLowerCase().includes(q) || f.topic.toLowerCase().includes(q),
    );
  }, [query]);

  const title = kind === "terms" ? "Terms of Service" : kind === "privacy" ? "Privacy Policy" : "FAQs & Help";
  const subtitle = kind === "terms"
    ? `Version ${TERMS_VERSION} · Last updated ${TERMS_DATE} · Also at sproutcrew.app/terms`
    : kind === "privacy"
      ? `Last updated ${PRIVACY_DATE} · Also at sproutcrew.app/privacy`
      : "Offline guide · Also at sproutcrew.app/help";

  return (
    <dialog ref={ref} className="dlg dlg-wide legal-dlg" aria-labelledby="legal-dlg-title"
      onCancel={(e) => { e.preventDefault(); onClose(); }}
      onClick={(e) => { if (e.target === ref.current) onClose(); }}>
      <div className="crew-picker-head">
        <div>
          <h2 id="legal-dlg-title" className="dlg-title">{title}</h2>
          <p className="muted small">{subtitle}</p>
        </div>
        <button className="ghost" onClick={onClose}>Close</button>
      </div>
      <div className="legal-scroll" tabIndex={0}>
        {kind === "terms" && (
          <>
            <p className="note"><strong>Use at your own risk · No support obligation.</strong> SproutCrew is provided as-is by Nitish Prasad under Washington law. Bugs may be reported and are fixed on an as-possible basis.</p>
            {TERMS.map((s) => (
              <section key={s.heading} className="legal-section">
                <h3>{s.heading}</h3>
                {s.paragraphs.map((p) => <p key={p.slice(0, 48)}>{p}</p>)}
              </section>
            ))}
          </>
        )}
        {kind === "privacy" && (
          <>
            {PRIVACY.map((s) => (
              <section key={s.heading} className="legal-section">
                <h3>{s.heading}</h3>
                {s.paragraphs.map((p) => <p key={p.slice(0, 48)}>{p}</p>)}
              </section>
            ))}
          </>
        )}
        {kind === "faq" && (
          <>
            <label className="legal-faq-search">
              Search FAQs
              <input type="search" value={query} onChange={(e) => setQuery(e.target.value)} placeholder="Search support, privacy, deliverables, models, costs…" autoFocus />
            </label>
            {filteredFaqs.length === 0 && <p className="muted">No FAQ entries match “{query}”.</p>}
            <div className="legal-faq-list">
              {filteredFaqs.map((f) => (
                <details key={f.id} className="sect" open={!!query.trim() || f.id === "support-policy"}>
                  <summary><span className="sect-title">{f.q}</span><span className="sect-value">{f.topic}</span></summary>
                  <div className="sect-body"><p>{f.a}</p></div>
                </details>
              ))}
            </div>
          </>
        )}
      </div>
      <div className="crew-picker-foot">
        <span className="muted small">SproutCrew is provided as-is without support. Report bugs via Settings → Export a log for a bug report.</span>
        <button className="primary" onClick={onClose}>Done</button>
      </div>
    </dialog>
  );
}
