import test from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { IN_APP_FAQS, PRIVACY, PRIVACY_DATE } from "../src/legalText.ts";

const privacyHtml = readFileSync(new URL("../../../../website/privacy.html", import.meta.url), "utf8");
const stripInline = (html: string) => html
  .replace(/<\/?(?:code|a|em|strong)(?:\s[^>]*)?>/g, "")
  .replace(/&amp;/g, "&").replace(/&lt;/g, "<").replace(/&gt;/g, ">");
const plainPrivacy = stripInline(privacyHtml);

test("the website's privacy page matches the in-app privacy policy word for word", () => {
  assert.ok(plainPrivacy.includes(`Last updated ${PRIVACY_DATE}`), "privacy page shows the same date");
  for (const s of PRIVACY) {
    assert.ok(plainPrivacy.includes(`<h2>${s.heading}</h2>`), `missing privacy heading: ${s.heading}`);
    for (const p of s.paragraphs) {
      assert.ok(plainPrivacy.includes(`<p>${p}</p>`), `missing privacy paragraph: ${p.slice(0, 60)}`);
    }
  }
});

test("in-app privacy policy and FAQs disclose opt-in analytics, deletion rights, and no-support policy", () => {
  const privacyAll = PRIVACY.flatMap((s) => s.paragraphs).join(" ");
  assert.match(privacyAll, /Product analytics are off by default/);
  assert.match(privacyAll, /provided as-is without support/);
  assert.match(privacyAll, /request deletion of emails/);

  assert.ok(IN_APP_FAQS.length >= 8);
  const supportFaq = IN_APP_FAQS.find((f) => f.id === "support-policy");
  assert.ok(supportFaq && /no customer or technical support/i.test(supportFaq.a) && /as-possible/i.test(supportFaq.a));
});
