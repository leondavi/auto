// Line icons: 24×24, stroke 1.7, round caps and joins, drawn in
// currentColor (the CSS gives them the brand colour where they lead a
// heading). Built with the DOM (the CSP allows no inline markup).

import { s } from "./ui.js";

const P = {
  overview: ["M4 13h6V4H4z", "M14 20h6v-9h-6z", "M14 7h6V4h-6z", "M4 20h6v-3H4z"],
  runs: ["M5 6h14", "M5 12h14", "M5 18h9", "M17.5 16.5l2.5 1.5-2.5 1.5z"],
  flows: ["M6 5a2 2 0 1 0 0 .01", "M18 19a2 2 0 1 0 0 .01", "M6 7v4a4 4 0 0 0 4 4h4a4 4 0 0 1 4 4", "M8 5h6a4 4 0 0 1 4 4v8"],
  agents: ["M8 8h8v8H8z", "M10 4v4", "M14 4v4", "M10 16v4", "M14 16v4", "M4 10h4", "M4 14h4", "M16 10h4", "M16 14h4"],
  handover: ["M4 8h13", "M14 5l3 3-3 3", "M20 16H7", "M10 13l-3 3 3 3"],
  search: ["M10.5 4a6.5 6.5 0 1 0 0 13 6.5 6.5 0 0 0 0-13z", "M15.5 15.5L20 20"],
  copy: ["M9 9h10v10H9z", "M5 15V5h10"],
  download: ["M12 4v11", "M7.5 10.5L12 15l4.5-4.5", "M5 19h14"],
  check: ["M5 12.5l4.5 4.5L19 7.5"],
  x: ["M6 6l12 12", "M18 6L6 18"],
  clock: ["M12 4a8 8 0 1 0 0 16 8 8 0 0 0 0-16z", "M12 8v4.5l3 2"],
  coin: ["M12 4a8 8 0 1 0 0 16 8 8 0 0 0 0-16z", "M14.5 9.5c-.5-1-1.5-1.5-2.5-1.5-1.5 0-2.5.8-2.5 2s1 1.7 2.5 2 2.5.8 2.5 2-1 2-2.5 2c-1 0-2-.5-2.5-1.5", "M12 6.5V8", "M12 16v1.5"],
  tokens: ["M12 4l8 4-8 4-8-4z", "M4 12l8 4 8-4", "M4 16l8 4 8-4"],
  cache: ["M12 4c4.4 0 8 1.3 8 3s-3.6 3-8 3-8-1.3-8-3 3.6-3 8-3z", "M4 7v10c0 1.7 3.6 3 8 3s8-1.3 8-3V7", "M4 12c0 1.7 3.6 3 8 3s8-1.3 8-3"],
  retry: ["M5 12a7 7 0 0 1 12-5l2 2", "M19 4v5h-5", "M19 12a7 7 0 0 1-12 5l-2-2", "M5 20v-5h5"],
  link: ["M10 14a4 4 0 0 0 5.7 0l3-3a4 4 0 0 0-5.7-5.7l-1 1", "M14 10a4 4 0 0 0-5.7 0l-3 3a4 4 0 0 0 5.7 5.7l1-1"],
  thread: ["M5 6h14v9H10l-4 3v-3H5z", "M9 10.5h6"],
  packet: ["M12 3.5l7.5 4v9L12 20.5l-7.5-4v-9z", "M4.5 7.5L12 11.5l7.5-4", "M12 11.5v9", "M8.2 5.5l7.5 4"],
  compare: ["M5 4h5v16H5z", "M14 4h5v16h-5z", "M7.5 8v8", "M16.5 11v5"],
  filter: ["M4 6h16", "M7 12h10", "M10 18h4"],
  sun: ["M12 8a4 4 0 1 0 0 8 4 4 0 0 0 0-8z", "M12 2.5v2", "M12 19.5v2", "M4.6 4.6l1.4 1.4", "M18 18l1.4 1.4", "M2.5 12h2", "M19.5 12h2", "M4.6 19.4L6 18", "M18 6l1.4-1.4"],
  moon: ["M19.5 14.5A8 8 0 0 1 9.5 4.5a8 8 0 1 0 10 10z"],
  auto: ["M12 4a8 8 0 1 0 0 16 8 8 0 0 0 0-16z", "M12 4v16"],
  arrow: ["M5 12h14", "M13 6l6 6-6 6"],
  alert: ["M12 4.5l8.5 15h-17z", "M12 10v4", "M12 17h.01"],
  info: ["M12 4a8 8 0 1 0 0 16 8 8 0 0 0 0-16z", "M12 11v5", "M12 8h.01"],
  keyboard: ["M3.5 7h17v10h-17z", "M7 10h.01", "M10.5 10h.01", "M14 10h.01", "M17.5 10h.01", "M8 14h8"],
  file: ["M7 3.5h7l4 4V20.5H7z", "M14 3.5v4h4"],
  folder: ["M3.5 7V18.5h17V8.5H11l-2-2H3.5z"],
  shield: ["M12 3.5l7 2.5v5.5c0 4.4-3 7.7-7 9-4-1.3-7-4.6-7-9V6z", "M9 12l2 2 4-4"],
  lock: ["M6.5 11h11v9h-11z", "M8.5 11V8a3.5 3.5 0 0 1 7 0v3"],
  eye: ["M2.5 12s3.5-6.5 9.5-6.5 9.5 6.5 9.5 6.5-3.5 6.5-9.5 6.5S2.5 12 2.5 12z", "M12 9.5a2.5 2.5 0 1 0 0 5 2.5 2.5 0 0 0 0-5z"],
  refresh: ["M19 12a7 7 0 1 1-2.1-5", "M19 4v4h-4"],
  spark: ["M12 3.5l1.8 5.2L19 10.5l-5.2 1.8L12 17.5l-1.8-5.2L5 10.5l5.2-1.8z", "M18.5 16.5l.7 1.8 1.8.7-1.8.7-.7 1.8-.7-1.8-1.8-.7 1.8-.7z"],
  gauge: ["M4.5 17a8 8 0 1 1 15 0", "M12 13l4-4"],
  quote: ["M6 17c1.5-1 2.5-2.5 2.5-4.5V8H4.5v4.5h4", "M15.5 17c1.5-1 2.5-2.5 2.5-4.5V8h-4v4.5h4"],
  flag: ["M5.5 21V4", "M5.5 4.5h11l-2 3.5 2 3.5h-11"],
  play: ["M12 4a8 8 0 1 0 0 16 8 8 0 0 0 0-16z", "M10.5 9l4.5 3-4.5 3z"],
  terminal: ["M3.5 5h17v14h-17z", "M7 10l3 2.5L7 15", "M12.5 15H17"],
  layers: ["M12 4l8 4-8 4-8-4z", "M4 12l8 4 8-4"],
  close: ["M6 6l12 12", "M18 6L6 18"],
};

/** An icon: icon("search"), icon("copy", { size: 14, label: "Copy" }). */
export function icon(name, opts = {}) {
  const size = opts.size || 16;
  const paths = P[name] || P.info;
  return s("svg", {
    class: `ic ic-${name}${opts.class ? ` ${opts.class}` : ""}`, viewBox: "0 0 24 24", width: String(size), height: String(size),
    fill: "none", stroke: "currentColor", "stroke-width": "1.7", "stroke-linecap": "round", "stroke-linejoin": "round",
    "aria-hidden": opts.label ? null : "true", role: opts.label ? "img" : null, "aria-label": opts.label || null, focusable: "false",
  }, paths.map((d) => s("path", { d })));
}
