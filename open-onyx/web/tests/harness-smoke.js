(function () {
  "use strict";

  const violations = [];
  document.addEventListener("securitypolicyviolation", function (ev) {
    violations.push({
      directive: ev.violatedDirective || ev.effectiveDirective || "",
      blockedURI: ev.blockedURI || "",
      sample: ev.sample || ""
    });
  });

  const params = new URLSearchParams(window.location.search);
  const sinkMode = params.get("sink") || "";
  const mount = document.getElementById("mount");
  const out = document.getElementById("result");

  // Verify safe DOM construction under the production CSP.
  const badge = document.createElement("span");
  badge.setAttribute("data-smoke", "ok");
  badge.textContent = "safe-dom";
  mount.appendChild(badge);

  let ok = badge.textContent === "safe-dom" && badge.getAttribute("data-smoke") === "ok";
  let sinkBlocked = false;
  let sinkError = "";

  if (sinkMode === "innerHTML") {
    const target = document.createElement("div");
    try {
      target.innerHTML = "<b>blocked-by-trusted-types</b>";
      // If Trusted Types did NOT block the sink, report that explicitly.
      ok = false;
      sinkError = "innerHTML assignment unexpectedly succeeded";
    } catch (err) {
      sinkBlocked = true;
      sinkError = String(err && err.message ? err.message : err);
      ok = false;
    }
  }

  function flush() {
    const payload = {
      ok: ok && violations.length === 0,
      safeDom: badge.textContent === "safe-dom",
      sinkMode: sinkMode,
      sinkBlocked: sinkBlocked,
      sinkError: sinkError,
      cspViolations: violations
    };
    out.textContent = JSON.stringify(payload);
  }

  // Give the browser a macrotask turn so any asynchronous securitypolicyviolation event lands.
  setTimeout(flush, 50);
})();
