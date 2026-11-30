import test from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { TERMS, TERMS_DATE } from "../src/termsText.ts";

const page = readFileSync(new URL("../../../../website/terms.html", import.meta.url), "utf8")
  .replace(/&amp;/g, "&").replace(/&lt;/g, "<").replace(/&gt;/g, ">");

test("the website's terms page has every paragraph the app asks people to agree to, word for word", () => {
  assert.ok(page.includes(`Last updated ${TERMS_DATE}`), "the page shows the same date");
  for (const s of TERMS) {
    assert.ok(page.includes(`<h2>${s.heading}</h2>`), `missing heading: ${s.heading}`);
    for (const p of s.paragraphs) assert.ok(page.includes(`<p>${p}</p>`), `missing paragraph: ${p.slice(0, 60)}`);
  }
});

test("the terms cover own-risk, no support, WA governing law, liability exclusion, and provider responsibility", () => {
  const all = TERMS.flatMap((s) => s.paragraphs).join(" ");
  assert.match(all, /entirely at your own risk/);
  assert.match(all, /no support, maintenance, uptime, or update obligation/);
  assert.match(all, /as-possible, best-effort basis/);
  assert.match(all, /at least 18 years old/);
  assert.match(all, /State of Washington/);
  assert.match(all, /King County, Washington/);
  assert.match(all, /solely responsible for reading them/);
  assert.match(all, /not responsible for any action a provider takes/);
  assert.match(all, /not liable for any damages/);
  assert.match(all, /never sees, stores, or changes your sign-in/);
  assert.match(all, /rust_xlsxwriter/);
  assert.match(all, /resvg/);
});
