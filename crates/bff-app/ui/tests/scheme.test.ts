import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { DEFAULT_SCHEME, SCHEMES, schemeFromStored } from "../src/scheme.ts";

const tokens = JSON.parse(readFileSync(new URL("../src/brand/tokens.json", import.meta.url), "utf8"));

test("Alabaster & Rose is the single default palette", () => {
  assert.equal(DEFAULT_SCHEME, "rose");
  assert.deepEqual(SCHEMES.map((s) => s.id), ["rose"]);
  assert.deepEqual(Object.keys(tokens.schemes ?? {}), []);
});

test("any legacy stored scheme resolves cleanly to rose", () => {
  for (const v of [null, "", "electric", "mono", "pastel", "pop", "lagoon", "classic", "<script>"]) {
    assert.equal(schemeFromStored(v), "rose");
  }
});

test("the single palette swatches match the light semantic tokens", () => {
  const s = SCHEMES[0];
  const light = tokens.semantic.light;
  assert.ok(s.name && s.blurb.endsWith("."));
  assert.deepEqual(s.swatches, [light.base, light.ink, light.accent, light.warn, light.danger, light.live]);
});

test("loadScheme clears legacy scheme keys and works when storage is blocked", async () => {
  const { applyScheme, loadScheme } = await import("../src/scheme.ts");
  const store = new Map<string, string>([["bff-palette", "harbor"], ["sproutcrew-scheme", "pop"]]);
  const dataset: Record<string, string> = {};
  const oldDocument = Object.getOwnPropertyDescriptor(globalThis, "document");
  const oldStorage = Object.getOwnPropertyDescriptor(globalThis, "localStorage");
  const storage = { getItem: (k: string) => store.get(k) ?? null, setItem: (k: string, v: string) => void store.set(k, v), removeItem: (k: string) => void store.delete(k) };
  try {
    Object.defineProperty(globalThis, "document", { configurable: true, value: { documentElement: { dataset } } });
    Object.defineProperty(globalThis, "localStorage", { configurable: true, value: storage });
    assert.equal(loadScheme(), "rose");
    assert.equal(store.has("bff-palette"), false);
    assert.equal(store.has("sproutcrew-scheme"), false);
    applyScheme("rose");
    assert.equal(dataset.scheme, "rose");
    Object.defineProperty(globalThis, "localStorage", { configurable: true, get() { throw new Error("Storage blocked"); } });
    assert.equal(loadScheme(), "rose");
    assert.doesNotThrow(() => applyScheme("rose"));
    assert.equal(dataset.scheme, "rose");
  } finally {
    if (oldDocument) Object.defineProperty(globalThis, "document", oldDocument); else Reflect.deleteProperty(globalThis, "document");
    if (oldStorage) Object.defineProperty(globalThis, "localStorage", oldStorage); else Reflect.deleteProperty(globalThis, "localStorage");
  }
});
