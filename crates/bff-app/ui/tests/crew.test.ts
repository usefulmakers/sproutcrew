import test from "node:test";
import assert from "node:assert/strict";
import type { CrewOption } from "../src/crew.ts";
import { actionWord, besideLine, connectFirst, optionFor, pickerGroups, priceText, readsText, STATE, verdictLine } from "../src/crew.ts";

const o = (route: string, model: string, over: Partial<CrewOption> = {}): CrewOption => ({
  route, model, name: model, maker: "Anthropic", host: "openrouter.ai", funding: "api", paid_by: "OpenRouter key", provider: "OpenRouter", state: "ready", can_connect: true,
  open_weight: false, curated: true, is_new: false, start: 0, suggested: [], input_per_mtok: 1, output_per_mtok: 5, context_length: 200000, why_not: null, ...over,
});
const list = [
  o("R12", "anthropic/claude-haiku-5.5", { name: "Claude Haiku 5.5", suggested: ["writes"] }),
  o("R12", "mistralai/mistral-small-2603", { name: "Mistral Small 4", maker: "Mistral AI", suggested: ["checks"], open_weight: true }),
  o("R12", "x-ai/grok-4.3", { name: "Grok 4.3", maker: "xAI", curated: false }),
  o("R8", "grok-4.7", { maker: "xAI", paid_by: "xAI key", provider: "xAI", state: "not_connected", host: "api.x.ai", input_per_mtok: null, output_per_mtok: null, context_length: null }),
  o("R3", "claude-sonnet-5-5", { paid_by: "Anthropic key", provider: "Anthropic", state: "refused" }),
  o("R13", "qwen3:8b", { maker: "Alibaba", funding: "local", paid_by: "Runs on this Mac, no charge", provider: "your own AI service", can_connect: false }),
  o("R2", "", { name: "Claude plan", funding: "plan", state: "not_available", can_connect: false, why_not: "The Claude plan connection is not available." }),
];
const titles = (g: { title: string; options: CrewOption[] }[]) => g.map((x) => `${x.title}: ${x.options.map((y) => y.name).join(", ")}`);

test("the picker groups models by what the person can do with them, each model once", () => {
  assert.deepEqual(titles(pickerGroups(list, "checks", "")), [
    "Suggested for checking: Mistral Small 4",
    "Connected: Claude Haiku 5.5",
    "On this Mac: qwen3:8b",
    "Needs a connection: grok-4.7, claude-sonnet-5-5",
    "Subscriptions: Claude plan",
  ]);
  // For the writing role the other model is the suggestion.
  assert.equal(titles(pickerGroups(list, "writes", ""))[0], "Suggested for writing: Claude Haiku 5.5");
});

test("the person's own plans come first, by name, before the same models on a key", () => {
  const plans = [
    o("R12", "anthropic/claude-opus-5.5", { name: "Claude Opus 5.5", curated: true }),
    ...list,
    o("R2", "claude-opus-5-5", { name: "Claude Opus 5.5", funding: "plan", paid_by: "Claude plan, through Claude Code on this Mac", provider: "Claude Code", can_connect: false }),
    o("R1", "gpt-6.1-sol", { name: "GPT-6.1 Sol", maker: "OpenAI", funding: "plan", paid_by: "ChatGPT plan, through Codex on this Mac", provider: "Codex", can_connect: false, state: "not_connected", why_not: "Codex was not found on this Mac." }),
  ];
  const groups = pickerGroups(plans, "writes", "");
  assert.deepEqual(titles(groups)[0], "Your plans: Claude Opus 5.5, GPT-6.1 Sol");
  assert.ok(!titles(groups).slice(1).some((t) => t.includes("GPT-6.1 Sol")), "a plan model shows once");
  // A search for the model finds the plan first.
  assert.deepEqual(titles(pickerGroups(plans, "writes", "opus"))[0], "Your plans: Claude Opus 5.5");
});

test("models new to OpenRouter show under their own heading without a search", () => {
  const fresh = o("R12", "openai/gpt-7-sol", { name: "GPT-7 Sol", maker: "OpenAI", is_new: true });
  const groups = titles(pickerGroups([...list, fresh], "writes", ""));
  assert.deepEqual(groups.slice(0, 2), ["Suggested for writing: Claude Haiku 5.5", "New on OpenRouter: GPT-7 Sol"]);
  assert.ok(!groups.slice(2).some((t) => t.includes("GPT-7 Sol")), "it shows once");
  // One that is suggested too stays with the suggestions.
  assert.ok(!titles(pickerGroups([{ ...list[0], is_new: true }], "writes", "")).some((t) => t.startsWith("New")));
});

test("a signed-out tool says so, and Create stays off with the way on", () => {
  const out = o("R2", "claude-opus-5-5", { funding: "plan", provider: "Claude Code", state: "signed_out", can_connect: false });
  assert.deepEqual([STATE.signed_out.word, STATE.signed_out.glyph, STATE.signed_out.tone], ["Signed out", "×", "bad"]);
  assert.equal(actionWord("signed_out"), "Change");
  assert.equal(connectFirst(list[0], out), "Sign in to Claude Code first, or choose a connected model for checks.");
  assert.equal(connectFirst(list[3], out), "Connect xAI and sign in to Claude Code first, or choose a connected model for writing and checks.");
});

test("a new crew on a plan starts on the usual model and not on the first one the provider lists", async () => {
  const { startingCrew } = await import("../src/crew.ts");
  const plan = (model: string, start = 0) => o("R1", model, { maker: "OpenAI", funding: "plan", start });
  const crew = startingCrew([plan("gpt-7-astra"), plan("gpt-6.1-terra", 2), plan("gpt-6.1-sol", 1)], ["R12", "x/y"], ["R12", "x/z"]);
  // With one plan and nothing else, the checker is the plan's next usual model.
  assert.deepEqual(crew, { writes: ["R1", "gpt-6.1-sol"], checks: ["R1", "gpt-6.1-terra"] });
  // A plan whose list has one usual model and Fable: the writer checks its own work before Fable is chosen unasked.
  const claude = (model: string, start = 0) => o("R2", model, { maker: "Anthropic", funding: "plan", start });
  const alone = startingCrew([claude("claude-fable-5-2"), claude("claude-opus-5-5", 1)], ["R12", "x/y"], ["R12", "x/z"]);
  assert.deepEqual(alone, { writes: ["R2", "claude-opus-5-5"], checks: ["R2", "claude-opus-5-5"] });
  assert.equal(startingCrew([plan("gpt-7-astra")], ["R12", "x/y"], ["R12", "x/z"]), null);
});

test("the rest of the list is found by searching, by name, ID or maker, and a search can find nothing", () => {
  assert.deepEqual(titles(pickerGroups(list, "writes", "xai")), ["Connected: Grok 4.3", "Needs a connection: grok-4.7"]);
  assert.deepEqual(titles(pickerGroups(list, "writes", "GROK 4.3")), ["Connected: Grok 4.3"]);
  assert.deepEqual(pickerGroups(list, "writes", "no such model"), []);
  // A chosen model that is not on the short list still shows before any search.
  assert.ok(titles(pickerGroups(list, "writes", "", { route: "R12", model: "x-ai/grok-4.3" })).some((t) => t.includes("Grok 4.3")));
});

test("each connection state has its word, its glyph and the row's one button", () => {
  assert.deepEqual([STATE.ready.word, STATE.not_connected.word, STATE.refused.word, STATE.not_available.word], ["Ready", "Not connected", "Key refused", "Not available"]);
  assert.deepEqual([STATE.ready.glyph, STATE.not_connected.glyph, STATE.refused.glyph, STATE.not_available.glyph], ["✓", "○", "×", "–"]);
  assert.deepEqual([actionWord("ready"), actionWord("not_connected"), actionWord("refused")], ["Change", "Connect", "Reconnect"]);
});

test("an unknown price is never shown as free, and a local model says no charge", () => {
  assert.equal(priceText(list[0]), "$1.00 in, $5.00 out per million tokens");
  assert.equal(priceText(o("R12", "a/b", { input_per_mtok: 0.05, output_per_mtok: 0.2 })), "$0.05 in, $0.20 out per million tokens");
  assert.equal(priceText(o("R12", "a/b", { input_per_mtok: null, output_per_mtok: null })), "Not known yet");
  assert.equal(priceText(o("R12", "a/b:free", { input_per_mtok: 0, output_per_mtok: 0 })), "Free");
  assert.equal(priceText(list[3]), "Counted in tokens, billed by the provider");
  assert.equal(priceText(list[5]), "No charge");
  assert.equal(readsText(list[0]), "200,000 tokens");
  assert.equal(readsText(list[3]), "Not known here");
});

test("the sentence about the second check says what the core found and nothing more", () => {
  assert.equal(verdictLine({ kind: "independent" }, "Mistral AI"), "Second check by Mistral AI, a different company from the writer.");
  assert.match(verdictLine({ kind: "same_maker", maker: "Anthropic" }, "Anthropic"), /^Second check by Anthropic, the same company as the writer\./);
  assert.match(verdictLine({ kind: "unknown" }, "x"), /cannot be called independent/);
  assert.equal(verdictLine(null, "x"), "");
  assert.deepEqual(besideLine(list[4], list[0], "checks"), { text: "Same company as the writer (Claude Haiku 5.5).", same: true });
  assert.deepEqual(besideLine(list[3], list[0], "checks"), { text: "A different company from the writer (Claude Haiku 5.5).", same: false });
  assert.equal(besideLine(o("R13", "my-finetune", { maker: "" }), list[0], "writes").same, false);
});

test("create stays off with the provider and the role named until both models are connected", () => {
  assert.equal(connectFirst(list[0], list[1]), "");
  assert.equal(connectFirst(list[0], list[3]), "Connect xAI first, or choose a connected model for checks.");
  assert.equal(connectFirst(list[4], list[3]), "Connect Anthropic and xAI first, or choose a connected model for writing and checks.");
  assert.equal(connectFirst(list[3], list[3]), "Connect xAI first, or choose a connected model for writing and checks.");
});

test("a model the list does not have is shown by its ID with its route's connection", () => {
  const typed = optionFor(list, "R8", "grok-9");
  assert.deepEqual([typed.name, typed.state, typed.provider, typed.maker], ["grok-9", "not_connected", "xAI", ""]);
  assert.equal(optionFor(list, "R99", "x").state, "not_connected");
});

test("a new crew starts on the default pair when it is connected, and otherwise on connected models from two makers", async () => {
  const { startingCrew } = await import("../src/crew.ts");
  const w: [string, string] = ["R12", "anthropic/claude-haiku-5.5"], c: [string, string] = ["R12", "mistralai/mistral-small-2603"];
  assert.equal(startingCrew(list, w, c), null, "the defaults are ready, so nothing moves");
  const plansOnly = [
    ...list.map((x) => (x.route === "R12" ? { ...x, state: "not_connected" as const } : x)),
    o("R2", "claude-sonnet-5-5", { maker: "Anthropic", funding: "plan", paid_by: "Claude plan", provider: "Claude Code", suggested: ["writes"] }),
    o("R1", "gpt-6.1-terra", { maker: "OpenAI", funding: "plan", paid_by: "ChatGPT plan", provider: "Codex", suggested: ["checks"] }),
  ];
  assert.deepEqual(startingCrew(plansOnly, w, c), { writes: ["R2", "claude-sonnet-5-5"], checks: ["R1", "gpt-6.1-terra"] });
  const oneOnly = plansOnly.filter((x) => x.route !== "R1");
  assert.deepEqual(startingCrew(oneOnly, w, c), { writes: ["R2", "claude-sonnet-5-5"], checks: ["R2", "claude-sonnet-5-5"] }, "one connected model does both, and the rows say the check is by the same maker");
  const none = plansOnly.filter((x) => x.funding !== "plan");
  assert.equal(startingCrew(none, w, c), null, "with nothing connected the defaults stay, showing Connect");
});
