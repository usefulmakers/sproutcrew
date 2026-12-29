/** The crew rows and the crew picker (DESIGN_SPEC.md §10.2): what they are given by the core, and the words they
 *  show. Who makes a model, where it runs and what pays for it are never worked out here. */

export type Role = "writes" | "checks";
export type ConnState = "ready" | "not_connected" | "signed_out" | "refused" | "not_available";

/** One model on one route, as `crew_options` gives it. */
export type CrewOption = {
  route: string;
  model: string;
  name: string;
  maker: string;
  host: string;
  funding: "api" | "plan" | "local" | "own_service";
  paid_by: string;
  provider: string;
  state: ConnState;
  can_connect: boolean;
  open_weight: boolean;
  curated: boolean;
  /** Listed by OpenRouter in the last few weeks. */
  is_new: boolean;
  /** Where a new crew starts on this route when nothing suggested is connected: 1 writes, 2 checks, 0 neither. */
  start: number;
  suggested: Role[];
  input_per_mtok: number | null;
  output_per_mtok: number | null;
  context_length: number | null;
  why_not: string | null;
};

export type CrewPairChoice = { writes: [string, string]; checks: [string, string] };
export type CrewData = { options: CrewOption[]; pairs: CrewPairChoice[]; /** False when Claude Code or Codex had not answered yet. */ settled?: boolean };

/** What `crew_pair` says about a writer and a reviewer. */
export type Independence = { kind: "independent" | "unknown" | "no_check" } | { kind: "same_maker"; maker: string };

export const ROLE_WORD: Record<Role, string> = { writes: "Writes", checks: "Checks" };

/** A connection state as its glyph, word and tone (DESIGN_SPEC.md §4). The word carries the meaning. */
export const STATE: Record<ConnState, { glyph: string; word: string; tone: "ok" | "quiet" | "bad" }> = {
  ready: { glyph: "✓", word: "Ready", tone: "ok" },
  not_connected: { glyph: "○", word: "Not connected", tone: "quiet" },
  signed_out: { glyph: "×", word: "Signed out", tone: "bad" },
  refused: { glyph: "×", word: "Key refused", tone: "bad" },
  not_available: { glyph: "–", word: "Not available", tone: "quiet" },
};

/** The row's one button: Change when connected, Connect when not, Reconnect when the key was refused. */
export function actionWord(state: ConnState): string {
  return state === "refused" ? "Reconnect" : state === "not_connected" ? "Connect" : "Change";
}

export const sameOption = (o: CrewOption, route: string, model: string) => o.route === route && o.model === model;

/** The option for a chosen route and model. A model the list does not have (one typed by its ID, say) is shown by
 *  its ID with the state of its route, so the row never goes blank. */
export function optionFor(options: CrewOption[], route: string, model: string): CrewOption {
  const exact = options.find((o) => sameOption(o, route, model));
  if (exact) return exact;
  const sibling = options.find((o) => o.route === route);
  return {
    route, model, name: model, maker: "", host: sibling?.host ?? "", funding: sibling?.funding ?? "api", paid_by: sibling?.paid_by ?? "", provider: sibling?.provider ?? "",
    state: sibling?.state ?? "not_connected", can_connect: sibling?.can_connect ?? false, open_weight: false, curated: false, is_new: false, start: 0, suggested: [],
    input_per_mtok: null, output_per_mtok: null, context_length: null, why_not: null,
  };
}

const usable = (o: CrewOption) => o.state !== "not_available";

/** The picker's groups, in order. Before a search only the short list shows; a search reads the whole list, and
 *  every word must be in the model's name, ID or maker. A model appears once. */
export function pickerGroups(options: CrewOption[], role: Role, query: string, chosen?: { route: string; model: string }): { title: string; options: CrewOption[] }[] {
  const words = query.toLowerCase().split(/\s+/).filter(Boolean);
  const hit = (o: CrewOption) => words.every((w) => `${o.name} ${o.model} ${o.maker}`.toLowerCase().includes(w));
  const shown = options.filter((o) => (words.length ? hit(o) : o.curated || (!!chosen && sameOption(o, chosen.route, chosen.model))));
  // The person's own Claude or ChatGPT plan comes first, so it is not lost among the same models on a key.
  const plans = shown.filter((o) => usable(o) && o.funding === "plan");
  const live = shown.filter((o) => usable(o) && o.funding !== "plan");
  const suggested = live.filter((o) => o.suggested.includes(role));
  // Before a search only: a search is about a name, so its results stay grouped by what can be used.
  const fresh = (o: CrewOption) => o.is_new && !words.length;
  const others = live.filter((o) => !o.suggested.includes(role));
  const rest = others.filter((o) => !fresh(o));
  return [
    { title: "Your plans", options: plans },
    { title: `Suggested for ${role === "writes" ? "writing" : "checking"}`, options: suggested },
    { title: "New on OpenRouter", options: others.filter(fresh) },
    { title: "Connected", options: rest.filter((o) => o.state === "ready" && o.funding !== "local") },
    { title: "On this Mac", options: rest.filter((o) => o.funding === "local") },
    { title: "Needs a connection", options: rest.filter((o) => o.state !== "ready" && o.funding !== "local") },
    { title: "Subscriptions", options: shown.filter((o) => !usable(o)) },
  ].filter((g) => g.options.length > 0);
}

const dollars = (v: number) => (v === 0 ? "$0" : v < 0.1 ? `$${v.toFixed(3).replace(/0+$/, "")}` : `$${v.toFixed(2)}`);

/** The price as the core gave it. A price that is not known is said to be unknown, never shown as $0. */
export function priceText(o: CrewOption): string {
  if (o.funding === "local") return "No charge";
  if (o.funding === "own_service") return "Not known here";
  if (o.input_per_mtok === null || o.output_per_mtok === null) return o.route === "R12" ? "Not known yet" : "Counted in tokens, billed by the provider";
  if (o.input_per_mtok === 0 && o.output_per_mtok === 0) return "Free";
  return `${dollars(o.input_per_mtok)} in, ${dollars(o.output_per_mtok)} out per million tokens`;
}

export function readsText(o: CrewOption): string {
  return o.context_length ? `${o.context_length.toLocaleString("en-US")} tokens` : "Not known here";
}

/** The sentence under the crew rows. */
export function verdictLine(i: Independence | null, checker: string): string {
  if (!i || i.kind === "no_check") return "";
  if (i.kind === "independent") return `Second check by ${checker}, a different company from the writer.`;
  if (i.kind === "same_maker") return `Second check by ${i.maker}, the same company as the writer. A check by the same company is more likely to repeat its mistakes.`;
  return "The maker of one of these models is not known, so the second check cannot be called independent.";
}

/** Inside the picker: how the model in view relates to the other role's model. `same` marks it as a warning. */
export function besideLine(view: CrewOption, other: CrewOption, role: Role): { text: string; same: boolean } {
  const whom = role === "writes" ? "second check" : "writer";
  if (!view.maker || !other.maker) return { text: `Its maker is not known, so it cannot be compared with the ${whom} (${other.name}).`, same: false };
  return view.maker === other.maker
    ? { text: `Same company as the ${whom} (${other.name}).`, same: true }
    : { text: `A different company from the ${whom} (${other.name}).`, same: false };
}

/** Why Create project is off because of the crew, or an empty string. Names each provider once and each role. */
export function connectFirst(writes: CrewOption, checks: CrewOption): string {
  const waiting = ([["writing", writes], ["checks", checks]] as const).filter(([, o]) => o.state !== "ready");
  if (!waiting.length) return "";
  const names = (list: CrewOption[]) => [...new Set(list.map((o) => o.provider || "the service"))].join(" and ");
  const connect = names(waiting.map(([, o]) => o).filter((o) => o.state !== "signed_out"));
  const signIn = names(waiting.map(([, o]) => o).filter((o) => o.state === "signed_out"));
  const first = [connect && `connect ${connect}`, signIn && `sign in to ${signIn}`].filter(Boolean).join(" and ");
  return `${first.charAt(0).toUpperCase()}${first.slice(1)} first, or choose a connected model for ${waiting.map(([r]) => r).join(" and ")}.`;
}

/** Where a new crew starts when its default pair is not connected but other models are, such as a Claude or ChatGPT
 *  plan with no API key: a connected writer, suggested for writing where there is one, and a connected checker from
 *  another maker where there is one. Null when the defaults are connected or nothing is. Local models are left out,
 *  since a person sets those up for their own reasons. */
export function startingCrew(options: CrewOption[], writes: [string, string], checks: [string, string]): { writes: [string, string]; checks: [string, string] } | null {
  const ready = (o: CrewOption) => o.state === "ready" && o.funding !== "local" && !!o.model;
  if (ready(optionFor(options, ...writes)) && ready(optionFor(options, ...checks))) return null;
  const live = options.filter(ready);
  // Astra and Fable use the most of a plan, so nobody is started on one they did not choose.
  const usual = (o: CrewOption) => !/astra|fable/.test(o.model);
  const prefer = (role: Role, list: CrewOption[]) => list.find((o) => o.suggested.includes(role)) ?? list.filter((o) => o.start).sort((a, b) => a.start - b.start)[0] ?? list.find(usual);
  const w = prefer("writes", live);
  if (!w) return null;
  const c = prefer("checks", live.filter((o) => o.maker && o.maker !== w.maker)) ?? prefer("checks", live.filter((o) => !sameOption(o, w.route, w.model))) ?? w;
  return { writes: [w.route, w.model], checks: [c.route, c.model] };
}
