// Applies a saved theme choice before the first paint (a classic, blocking
// script: app.js is a deferred module, so waiting for it would flash the
// system theme first). Kept separate because the CSP forbids inline scripts.
try {
  const t = localStorage.getItem("auto-theme");
  if (t === "dark" || t === "light") document.documentElement.setAttribute("data-theme", t);
} catch { /* storage blocked: follow the system */ }
