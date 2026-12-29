(() => {
  const form = document.getElementById("feedback-form");
  const statusEl = document.getElementById("fb-status");
  const submitBtn = document.getElementById("fb-submit");
  if (!form || !statusEl || !submitBtn) return;

  const loadedAt = Date.now();

  // Optional query pre-selection: /feedback?kind=bug or /feedback?kind=feature
  const params = new URLSearchParams(window.location.search);
  const presetKind = params.get("kind");
  if (presetKind === "bug" || presetKind === "feature") {
    const radio = form.querySelector(`input[name="kind"][value="${presetKind}"]`);
    if (radio) radio.checked = true;
  }

  function showStatus(kind, message) {
    statusEl.hidden = false;
    statusEl.className = `fb-status ${kind}`;
    statusEl.textContent = message;
  }

  form.addEventListener("submit", async (event) => {
    event.preventDefault();
    const data = new FormData(form);
    const title = String(data.get("title") || "").trim();
    const details = String(data.get("details") || "").trim();
    const contactEmail = String(data.get("contact_email") || "").trim();

    if (title.length < 4) {
      showStatus("err", "Please enter a short summary (at least 4 characters).");
      document.getElementById("fb-title")?.focus();
      return;
    }
    if (details.length < 10) {
      showStatus("err", "Please include a few more details (at least 10 characters).");
      document.getElementById("fb-details")?.focus();
      return;
    }
    if (contactEmail && !/^[^\s@]+@[^\s@]+\.[^\s@]+$/.test(contactEmail)) {
      showStatus("err", "That email address does not look valid.");
      document.getElementById("fb-email")?.focus();
      return;
    }

    submitBtn.disabled = true;
    const origLabel = submitBtn.textContent;
    submitBtn.textContent = "Submitting…";
    statusEl.hidden = true;

    try {
      const res = await fetch("/api/feedback", {
        method: "POST",
        headers: { "content-type": "application/json" },
        body: JSON.stringify({
          kind: String(data.get("kind") || "auto"),
          title,
          details,
          app_version: String(data.get("app_version") || "").trim(),
          macos_version: String(data.get("macos_version") || "").trim(),
          contact_email: contactEmail,
          website_hp: String(data.get("website_hp") || ""),
          loaded_at: loadedAt,
        }),
      });
      const json = await res.json().catch(() => ({}));
      if (!res.ok || !json.ok) {
        showStatus(
          "err",
          json.error ||
            "Could not submit feedback right now. Please try again or email hello@sproutcrew.app.",
        );
        return;
      }

      const typeLabel = json.kind === "bug" ? "Bug report" : "Feature request";
      const clsNote = json.classified_by === "auto" ? " (auto-classified)" : "";
      const refNote = json.linear_key
        ? ` Logged in our tracker as ${json.linear_key}.`
        : " Saved to our triage queue.";
      showStatus("ok", `Thanks — received as a ${typeLabel}${clsNote}.${refNote}`);
      form.reset();
      const verInput = document.getElementById("fb-app-version");
      if (verInput) verInput.value = "2.3.2";
    } catch {
      showStatus(
        "err",
        "Network error while submitting. Please try again or email hello@sproutcrew.app.",
      );
    } finally {
      submitBtn.disabled = false;
      submitBtn.textContent = origLabel;
    }
  });
})();
