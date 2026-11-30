import test from "node:test";
import assert from "node:assert/strict";
import { replaceModel, scopeOf, sideModels } from "../src/modelChange.ts";
import { moveSide, sideChoice } from "../src/modelChange.ts";

const team = [
  { role: "writer", route: "R12", model: "anthropic/claude-haiku-5.5", effort: "low" },
  { role: "editor", route: "R12", model: "anthropic/claude-haiku-5.5", effort: "high" },
  { role: "web_researcher", route: "R12", model: "perplexity/sonar", effort: "low" },
  { role: "reviewer", route: "R12", model: "mistralai/mistral-small-2603", effort: "medium" },
];
const stages = [
  { id: "facts", title: "Check", owner_role: "writer" },
  { id: "web_research", title: "Web", owner_role: "web_researcher" },
  { id: "outline", title: "Shape", owner_role: "writer" },
  { id: "edit", title: "Edit", owner_role: "editor" },
  { id: "review", title: "Check", owner_role: "reviewer" },
];
const writing = (r: string) => r !== "reviewer";
const plan = { team, stages };

test("the writer's steps on the replaced model change, each keeping its own route and effort", () => {
  const out = replaceModel(plan, writing, "anthropic/claude-haiku-5.5", "openai/gpt-6-luna")!;
  const by = Object.fromEntries(out.map((s) => [s.id, s.uses]));
  assert.deepEqual(by.facts, { route: "R12", model: "openai/gpt-6-luna", effort: "low" });
  assert.deepEqual(by.edit, { route: "R12", model: "openai/gpt-6-luna", effort: "high" });
});

test("the web step and the other side are left alone", () => {
  const out = replaceModel(plan, writing, "anthropic/claude-haiku-5.5", "openai/gpt-6-luna")!;
  assert.equal(out.find((s) => s.id === "web_research")!.uses, undefined);
  assert.equal(out.find((s) => s.id === "review")!.uses, undefined);
});

test("a step deliberately on another model is not overwritten", () => {
  const own = stages.map((s) => (s.id === "outline" ? { ...s, uses: { route: "R12", model: "google/gemini-3-flash", effort: "medium" } } : s));
  const out = replaceModel({ team, stages: own }, writing, "anthropic/claude-haiku-5.5", "openai/gpt-6-luna")!;
  assert.equal(out.find((s) => s.id === "outline")!.uses!.model, "google/gemini-3-flash");
  assert.equal(scopeOf({ team, stages: own }, writing, "anthropic/claude-haiku-5.5").steps.length, 2);
});

test("a change is refused when a step it would touch is not on OpenRouter", () => {
  const direct = team.map((t) => (t.role === "editor" ? { ...t, route: "R3", model: "claude-sonnet-5-5" } : t));
  // The writer and the editor are on different models here, so the editor is out of scope and the writer's change goes through.
  assert.ok(replaceModel({ team: direct, stages }, writing, "anthropic/claude-haiku-5.5", "openai/gpt-6-luna"));
  const mixed = team.map((t) => (t.role === "editor" ? { ...t, route: "R3" } : t));
  assert.equal(scopeOf({ team: mixed, stages }, writing, "anthropic/claude-haiku-5.5").onOpenRouter, false);
  assert.equal(replaceModel({ team: mixed, stages }, writing, "anthropic/claude-haiku-5.5", "openai/gpt-6-luna"), null);
});

test("direct-route steps outside the replaced model stay as they are", () => {
  const direct = team.map((t) => (t.role === "editor" ? { ...t, route: "R3", model: "claude-sonnet-5-5" } : t));
  const out = replaceModel({ team: direct, stages }, writing, "anthropic/claude-haiku-5.5", "openai/gpt-6-luna")!;
  assert.equal(out.find((s) => s.id === "edit")!.uses, undefined);
});

test("the most used model comes first, and the web step's model comes last", () => {
  assert.deepEqual(sideModels(plan, writing), ["anthropic/claude-haiku-5.5", "perplexity/sonar"]);
});

test("a side's row shows the provider and model most of its steps run on, and moving it keeps every other choice", () => {
  const checking = (r: string) => r === "reviewer";
  const writing = (r: string) => !checking(r);
  const p = {
    team: [
      { role: "author", route: "R12", model: "anthropic/claude-haiku-5.5", effort: "medium" },
      { role: "editor", route: "R12", model: "anthropic/claude-haiku-5.5", effort: "low" },
      { role: "researcher", route: "R3", model: "claude-sonnet-5-5", effort: "high" },
      { role: "web_researcher", route: "R12", model: "anthropic/claude-haiku-5.5", effort: "medium" },
      { role: "reviewer", route: "R12", model: "mistralai/mistral-small-2603", effort: "high" },
    ],
    stages: [
      { id: "web_research", owner_role: "web_researcher", uses: { route: "R12", model: "anthropic/claude-haiku-5.5", effort: "medium" } },
      { id: "notes", owner_role: "researcher" },
      { id: "draft", owner_role: "author" },
      { id: "edit", owner_role: "editor", uses: { route: "R12", model: "anthropic/claude-haiku-5.5", effort: "high" } },
      { id: "polish", owner_role: "editor", uses: { route: "R5", model: "gpt-6-luna", effort: "low" } },
      { id: "review", owner_role: "reviewer" },
    ],
  };
  assert.deepEqual(sideChoice(p, writing), ["R12", "anthropic/claude-haiku-5.5", "medium"]);
  assert.deepEqual(sideChoice(p, checking), ["R12", "mistralai/mistral-small-2603", "high"]);
  assert.equal(sideChoice({ team: p.team, stages: [] }, writing), null);

  const moved = moveSide(p, writing, { route: "R12", model: "anthropic/claude-haiku-5.5" }, { route: "R8", model: "grok-4.7" });
  // Every writing role on that model moves, with its own effort kept.
  assert.deepEqual(moved.team.map((t) => `${t.role} ${t.route} ${t.model} ${t.effort}`), [
    "author R8 grok-4.7 medium",
    "editor R8 grok-4.7 low",
    "researcher R3 claude-sonnet-5-5 high",
    "web_researcher R12 anthropic/claude-haiku-5.5 medium",
    "reviewer R12 mistralai/mistral-small-2603 high",
  ]);
  // A step with its own model on the old one moves too; one on another model, and the web step, do not.
  assert.deepEqual(moved.stages.map((s) => (s.uses ? `${s.id} ${s.uses.route} ${s.uses.model} ${s.uses.effort}` : s.id)), [
    "web_research R12 anthropic/claude-haiku-5.5 medium",
    "notes",
    "draft",
    "edit R8 grok-4.7 high",
    "polish R5 gpt-6-luna low",
    "review",
  ]);
  // The other side is untouched, and the original plan is not changed in place.
  assert.equal(p.team[0].route, "R12");
  const both = moveSide(moved, checking, { route: "R12", model: "mistralai/mistral-small-2603" }, { route: "R12", model: "qwen/qwen3.8-flash" });
  assert.equal(both.team[4].model, "qwen/qwen3.8-flash");
  assert.equal(both.team[0].model, "grok-4.7");
});

test("an effort set on a crew row reaches every role and own-model step on that side's model, and nothing else", async () => {
  const { setSideEffort } = await import("../src/modelChange.ts");
  const p = { team, stages: [...stages, { id: "polish", title: "Polish", owner_role: "reviewer", uses: { route: "R12", model: "anthropic/claude-haiku-5.5", effort: "low" } }, { id: "tidy", title: "Tidy", owner_role: "writer", uses: { route: "R12", model: "anthropic/claude-haiku-5.5", effort: "low" } }] };
  const out = setSideEffort(p, writing, { route: "R12", model: "anthropic/claude-haiku-5.5" }, "medium");
  const by = Object.fromEntries(out.team.map((t) => [t.role, t.effort]));
  assert.deepEqual(by, { writer: "medium", editor: "medium", web_researcher: "low", reviewer: "medium" });
  const st = Object.fromEntries(out.stages.map((s) => [s.id, s.uses?.effort]));
  assert.equal(st.tidy, "medium");
  assert.equal(st.polish, "low", "a checking step keeps its effort");
});
