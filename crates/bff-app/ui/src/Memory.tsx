import { useEffect, useState } from "react";
import { api, Note } from "./api";
import { Confirm, Section, text } from "./ui";
import { SharedTemplates } from "./Template";

const STARTERS: { label: string; body: string }[] = [
  {
    label: "Product facts",
    body: "Product: [Name & one-line description]. Platform: [macOS / Web / iOS]. Website: [https://...]. Key differentiator: [What sets it apart].",
  },
  {
    label: "Audience & pricing",
    body: "Primary audience: [Who buys and uses it]. Pricing: [Free tier / Paid plan & price]. Stage & goal: [Current traction and next milestone].",
  },
  {
    label: "Voice & formatting",
    body: "Use direct, plain English with US spelling. Lead every memo with the recommendation, keep tables itemized so totals add up, and avoid buzzwords.",
  },
];

/** Memory (DESIGN_SPEC.md §10.1): what SproutCrew remembers for every project, the saved templates, and links to each
 *  project's own instructions (never holding a second copy). Notes for every project are given to every step of every
 *  project on its next run, before that project's own notes, which win where they differ. */
export default function Memory({ project, projects = [], onProject, onOpenProject }: {
  project: string | null;
  projects?: string[];
  onProject: () => void;
  onOpenProject?: (name: string) => void;
}) {
  const [notes, setNotes] = useState<Note[] | null>(null);
  const [draft, setDraft] = useState("");
  const [editing, setEditing] = useState("");
  const [err, setErr] = useState("");
  const [busy, setBusy] = useState(false);
  const [asking, setAsking] = useState<Note | null>(null);
  const load = () => api.call<Note[]>("memory_list").then((n) => { setNotes(n); setErr(""); }).catch((e) => setErr(text(e)));
  useEffect(() => { void load(); }, []);
  const act = async (f: () => Promise<unknown>) => {
    setBusy(true);
    try { await f(); await load(); } catch (e) { setErr(text(e)); } finally { setBusy(false); }
  };
  const save = () => act(async () => { await api.call("memory_save", { text: draft, replaceId: editing || null }); setDraft(""); setEditing(""); });
  return (
    <div className="page-body">
      <div className="page-sections"><div>
        <Section title="Product & workspace notes" value={notes ? `${notes.length} ${notes.length === 1 ? "note" : "notes"}` : "reading"} open>
          <p className="muted">Shared across every project: product facts, pricing, audience, voice, and constraints so your crew never guesses them wrong. They are your instructions, not externally verified facts.</p>
          {notes && notes.length === 0 && <p className="empty-note">Nothing yet. Use a starter below or add the product facts every crew should know.</p>}
          {notes && notes.length > 0 && (
            <ul className="notes">{notes.map((n) => <li key={n.id}>
              <span className="note-text">{n.text}</span>
              <button className="ghost" disabled={busy} onClick={() => { setDraft(n.text); setEditing(n.id); }}>Edit</button>
              <button className="ghost" disabled={busy} aria-label={`Remove: ${n.text.slice(0, 40)}`} onClick={() => setAsking(n)}>Remove</button>
            </li>)}</ul>
          )}
          {!editing && (
            <div className="composer-options" role="group" aria-label="Note starters">
              {STARTERS.map((st) => (
                <button key={st.label} type="button" className="opt-btn" disabled={busy} onClick={() => setDraft(st.body)}>
                  <span className="opt-name">+</span> <span className="opt-value">{st.label}</span>
                </button>
              ))}
            </div>
          )}
          <label>{editing ? "Change this note" : "What should every crew remember?"}<textarea rows={3} maxLength={2000} value={draft} onChange={(e) => setDraft(e.target.value)} placeholder="Product: SproutCrew for Mac. Audience: independent consultants and builders. Use plain English and US spelling." /></label>
          <div className="actions"><button disabled={busy || !draft.trim()} onClick={() => void save()}>{editing ? "Save changes" : "Remember this"}</button>{editing && <button className="ghost" onClick={() => { setDraft(""); setEditing(""); }}>Cancel</button>}</div>
          {err && <p className="field-error" role="alert">{err}</p>}
          <p className="muted">Never add passwords or API keys: notes go to the AI with each step. Removing a note stops it going to future steps; earlier results and their records keep what they were given.</p>
        </Section>
        <SharedTemplates />
        <Section title="By project" value={projects.length ? `${projects.length} ${projects.length === 1 ? "project" : "projects"}` : project ? `${project} is open` : "in each project"}>
          <p className="muted">Each project keeps its own rules and step notes under Sources → Instructions (never copied here).</p>
          {projects.length > 0 && onOpenProject ? (
            <ul className="plain link-box">
              {projects.map((name) => (
                <li key={name}>
                  <span className="mono">{name}</span>
                  <button className="ghost" onClick={() => onOpenProject(name)}>Open instructions</button>
                </li>
              ))}
            </ul>
          ) : project ? (
            <button onClick={onProject}>Open {project}'s instructions</button>
          ) : null}
        </Section>
      </div></div>
      {asking && <Confirm title="Remove this note?" line="Future steps in every project stop getting it. Earlier results keep what they were given." action="Remove"
        onKeep={() => setAsking(null)} onConfirm={() => { const id = asking.id; setAsking(null); void act(async () => { await api.call("memory_remove", { id }); if (editing === id) { setDraft(""); setEditing(""); } }); }} />}
    </div>
  );
}
