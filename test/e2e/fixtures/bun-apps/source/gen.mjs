// Writes one version of one of the two bun-apps (see ../README.md):
//
//   node gen.mjs <plain|mixed|lazy|library> <1.0.0|1.1.0> <out-dir>
//
// The three apps have the same six ES modules, a local CommonJS
// dependency and the real npm package ms@2.1.3:
//
//   plain — every module imported statically: Bun writes NO lazy-init
//           module at all;
//   mixed — two of the six (archive, codec) reached only through require()
//           from a CommonJS module (loader.cjs): Bun wraps exactly those
//           two in lazy inits, the other four stay eager;
//   lazy  — all six reached only through loader.cjs, and the entry only
//           calls it: every module lazy, a two-statement entry — the
//           shape the module markers describe (Claude Code's).
//   library — the lazy app plus two lazy ES modules, duration and
//           elapsed, each an ES-module copy of three functions of ms@2.1.3
//           (code the committed e2e library index knows). duration holds
//           nothing else, so the index claims it whole and it is filed
//           under vendor/ms/; v1.1.0 adds one statement to it. elapsed also
//           holds a report function of the app in v1.0.0, so it is app
//           code; v1.1.0 moves the report into the loader, and the index
//           then claims the module whole although none of its remaining
//           code changed.
//   chunks — built with `--compile --splitting --format esm` (Claude Code's
//           layout from 2.1.242): units and palette imported statically,
//           the other four loaded through `import()`, each its own chunk;
//           the four lazy modules share a helper module (a shared chunk).
//   assets — the chunks app plus a fifth lazy module, notes, that imports
//           three TEXT files (`with { type: "text" }`) and one `file`
//           asset — the embedded files Claude Code carries from 2.1.246
//           (exp217; built with Bun 1.4.1, ../../bun-chunk-assets).
//   order — a different, smaller code-split app (exp218; Bun 1.4.1,
//           ../../bun-chunk-order) whose entry loads everything through
//           import() and requires nothing, so Bun's runtime chunk (its
//           interop helpers) is itself loaded lazily: alpha default-imports
//           a Node built-in and a CommonJS dependency, beta imports a
//           dependency that ships pre-bundled (its own CommonJS helper
//           declared in one `var` with values that read `Object`, its
//           wrapped modules in a later statement). The two shapes a linker
//           must order exactly as ESM evaluates them.
//   parts — a code-split app whose chunks each hold several source
//           modules as plain module code (../../bun-chunk-parts): main
//           loads panel and desk through import(); panel imports gauge,
//           dial and knob, desk imports lamp. v1.1.0 moves gauge into
//           desk's chunk, adds a constant and a function in the middle of
//           gauge, adds a module (meter) between gauge and lamp, and
//           swaps panel's imports of dial and knob, so their load-time
//           statements change order.
//   rechunk — the parts app's modules, each with a load-time statement
//           that builds a `<TAG>-LOAD` label (../../bun-chunk-rechunk):
//           main loads panel and desk through import(); panel imports
//           gauge, dial and knob, desk imports lamp. In v1.1.0 desk
//           imports dial too, so Bun moves dial out of panel's chunk
//           into a chunk of its own that both load.
//   rehome — the rechunk app (../../bun-chunk-rehome), but in v1.1.0
//           desk imports dial and panel no longer does, so Bun moves
//           dial out of panel's chunk into desk's, a chunk that was
//           there before.
//   lookalike — three ES modules (trays, racks, bins), reached through
//           require() from a CommonJS loader, that each
//           declare a run of `let x = null;` slots, which Bun writes as
//           one `var a = null, b = null, …` per module, and fill them in
//           one function (../../bun-lookalike). Nothing tells one slot
//           from the next but where it stands. In v1.1.0 trays loses its
//           last slot and racks gains one, so both versions hold ten
//           slots; bins does not change.
//
// Deterministic: same arguments, same bytes.
import * as fs from "node:fs";
import * as path from "node:path";

const [app, version, out] = process.argv.slice(2);
if (!["plain", "mixed", "lazy", "library", "chunks", "assets", "order", "parts", "rechunk", "rehome", "lookalike"].includes(app) || !["1.0.0", "1.1.0"].includes(version) || !out) {
  console.error("usage: node gen.mjs <plain|mixed|lazy|library|chunks|assets|order|parts|rechunk|rehome|lookalike> <1.0.0|1.1.0> <out-dir>");
  process.exit(2);
}
const v2 = version === "1.1.0";

// Module name, report tag, seed. Each module is a chain of small functions
// that reference each other and their own table only — no module reads
// another, so the reference graph has a clean seam at every module edge.
const MODULES = [
  ["units", "UNITS", 3],
  ["palette", "PALETTE", 5],
  ["archive", "ARCHIVE", 7],
  ["codec", "CODEC", 11],
  ["ledger", "LEDGER", 13],
  ["router", "ROUTER", 17]
];
const STEPS = 40;
const LAZY = new Set(
  {
    plain: [],
    mixed: ["archive", "codec"],
    lazy: MODULES.map(([name]) => name),
    library: MODULES.map(([name]) => name),
    chunks: ["archive", "codec", "ledger", "router"],
    assets: ["archive", "codec", "ledger", "router"]
  }[app]
);
// The chunks app's lazy modules import a shared helper (its own chunk).
const CHUNKED = app === "chunks" || app === "assets";
const SHARED = CHUNKED;

function moduleSource(name, tag, seed) {
  const table = `${tag}_TABLE`;
  const shared = SHARED && LAZY.has(name);
  const lines = [
    `// ${name}.js — generated by gen.mjs (${app} app, v${version})`,
    ...(shared ? ['import { mix } from "./shared.js";'] : []),
    `const ${table} = [];`,
    "for (let i = 0; i < 8; i++) {",
    shared ? `  ${table}.push(mix(i, ${seed}));` : `  ${table}.push((i * ${seed} + 3) % 17);`,
    "}",
    "",
    `export function ${name}Step0(x) {`,
    `  return (x * ${seed} + ${table}[x % 8]) % 101;`,
    "}"
  ];
  for (let k = 1; k < STEPS; k++) {
    const prev = `${name}Step${k - 1}`;
    const back = `${name}Step${Math.max(0, k - 2)}`;
    lines.push(
      `export function ${name}Step${k}(x) {`,
      `  return (${prev}(x) + ${back}(x + ${k}) * ${(k % 5) + 1}) % 1009;`,
      "}"
    );
  }
  // v1.1.0: palette and archive change their report (a real code change
  // in an eager and in a lazy module).
  const changed = v2 && (name === "palette" || name === "archive");
  lines.push(
    `export function ${name}Report(n) {`,
    changed
      ? `  return "${tag}#" + String(${name}Step${STEPS - 1}(n)).padStart(4, "0");`
      : `  return "${tag}#" + ${name}Step${STEPS - 1}(n);`,
    "}",
    ""
  );
  return lines.join("\n");
}

const CLOCK = `"use strict";
// A local CommonJS dependency (vendor extraction).
var origin = 1000;
function tick(n) {
  return origin + n * 60;
}
${v2 ? "function tock(n) {\n  return origin - n;\n}\n" : ""}
module.exports = { tick${v2 ? ", tock" : ""} };
`;

// The library app's two modules of copied ms code. The three functions
// are ms@2.1.3's own text (its index.js from the "Short format" comment
// to the end of the file).
const LIBRARY = app === "library";
const MS_FUNCTIONS = [
  "/**",
  " * Short format for `ms`.",
  " *",
  " * @param {Number} ms",
  " * @return {String}",
  " * @api private",
  " */",
  "",
  "function fmtShort(ms) {",
  "  var msAbs = Math.abs(ms);",
  "  if (msAbs >= d) {",
  "    return Math.round(ms / d) + 'd';",
  "  }",
  "  if (msAbs >= h) {",
  "    return Math.round(ms / h) + 'h';",
  "  }",
  "  if (msAbs >= m) {",
  "    return Math.round(ms / m) + 'm';",
  "  }",
  "  if (msAbs >= s) {",
  "    return Math.round(ms / s) + 's';",
  "  }",
  "  return ms + 'ms';",
  "}",
  "",
  "/**",
  " * Long format for `ms`.",
  " *",
  " * @param {Number} ms",
  " * @return {String}",
  " * @api private",
  " */",
  "",
  "function fmtLong(ms) {",
  "  var msAbs = Math.abs(ms);",
  "  if (msAbs >= d) {",
  "    return plural(ms, msAbs, d, 'day');",
  "  }",
  "  if (msAbs >= h) {",
  "    return plural(ms, msAbs, h, 'hour');",
  "  }",
  "  if (msAbs >= m) {",
  "    return plural(ms, msAbs, m, 'minute');",
  "  }",
  "  if (msAbs >= s) {",
  "    return plural(ms, msAbs, s, 'second');",
  "  }",
  "  return ms + ' ms';",
  "}",
  "",
  "/**",
  " * Pluralization helper.",
  " */",
  "",
  "function plural(ms, msAbs, n, name) {",
  "  var isPlural = msAbs >= n * 1.5;",
  "  return Math.round(ms / n) + ' ' + name + (isPlural ? 's' : '');",
  "}"
].join("\n");
function copiedMsSource(name, mark) {
  const lines = [
    `// ${name}.js — generated by gen.mjs (${app} app, v${version}): three functions of ms@2.1.3 as an ES module.`,
    "var s = 1000;",
    "var m = s * 60;",
    "var h = m * 60;",
    "var d = h * 24;",
    MS_FUNCTIONS,
    `export const ${mark.replaceAll("-", "_")} = "${mark}";`
  ];
  // duration gains a statement in v1.1.0.
  if (name === "duration" && v2) {
    lines.push('export const DURATION_WEEK_UNIT = "w";');
  }
  // elapsed holds the app's own report in v1.0.0 only.
  if (name === "elapsed" && !v2) {
    lines.push(
      "export function elapsedReport(n) {",
      '  return "ELAPSED#" + fmtShort(n * 1000) + " " + fmtLong(n * 60000);',
      "}"
    );
  }
  lines.push("export { fmtShort, fmtLong };", "");
  return lines.join("\n");
}
function libraryLoaderLines() {
  return [
    "function durationReport(n) {",
    '  const lib = require("./duration.js");',
    `  return lib.DURATION_REGION_MARK.length + " " + lib.fmtShort(n * 1000) + " " + lib.fmtLong(n * 60000)${v2 ? ' + " " + lib.DURATION_WEEK_UNIT' : ""};`,
    "}",
    "function elapsedReport(n) {",
    '  const lib = require("./elapsed.js");',
    v2
      ? '  return lib.ELAPSED_REGION_MARK.length + " ELAPSED#" + lib.fmtShort(n * 1000) + " " + lib.fmtLong(n * 60000);'
      : '  return lib.ELAPSED_REGION_MARK.length + " " + lib.elapsedReport(n);',
    "}"
  ];
}

// A CommonJS module that requires the lazy ES modules: each only
// initializes on its first call, so Bun wraps each in a lazy init.
function loaderSource() {
  const lines = ["// loader.cjs — generated by gen.mjs: requires its modules lazily."];
  for (const name of LAZY) {
    lines.push(
      `function ${name}Report(n) {`,
      `  const { ${name}Report: report } = require("./${name}.js");`,
      "  return report(n);",
      "}"
    );
  }
  const reports = [...LAZY].map((n) => `${n}Report`);
  if (LIBRARY) {
    lines.push(...libraryLoaderLines());
    reports.push("durationReport", "elapsedReport");
  }
  lines.push("", `module.exports = { ${reports.join(", ")} };`, "");
  return lines.join("\n");
}

// The lazy app's entry only calls the loader: its whole report runs in
// the loader's caller, and the bundle's eager tail is two statements.
function lazyMainSource() {
  return [
    `// main.js — generated by gen.mjs (${app} app, v${version})`,
    'import loader from "./loader.cjs";',
    'import { report } from "./report.cjs";',
    "",
    "report(loader);",
    ""
  ].join("\n");
}

const REPORT = `// report.cjs — generated by gen.mjs: prints the lazy app's report.
const ms = require("ms");
const clock = require("./vendor/clock.cjs");
function report(loader) {
  const lines = [
${MODULES.map(([name]) => `    \`${name}: \${loader.${name}Report(${name.length})}\`,`).join("\n")}
${LIBRARY ? "    `duration: ${loader.durationReport(90)}`,\n    `elapsed: ${loader.elapsedReport(45)}`,\n" : ""}    \`ms: \${ms(90000)} \${ms("2h")}\`,
    \`clock: \${clock.tick(3)}\`
  ];
  for (const line of lines) {
    console.log(line);
  }
}
module.exports = { report };
`;

const SHARED_SOURCE = `// shared.js — generated by gen.mjs: the lazy modules' common helper.
export const SALT = [3, 1, 4, 1, 5, 9, 2, 6];
export function mix(i, seed) {
  return (i * seed + SALT[i % 8]) % 17;
}
`;

// The assets app's notes module: three text imports (UTF-16 when not
// ASCII, Bun's storage) and a `file` import whose path it reads.
// v1.1.0 changes the intro (a new content-hash name).
const NOTES = `// notes.js — generated by gen.mjs: reads its embedded files.
import { readFileSync } from "node:fs";
import intro from "./notes/intro.md" with { type: "text" };
import rules from "./notes/rules.txt" with { type: "text" };
import page from "./notes/page.html" with { type: "text" };
import blobPath from "./notes/blob.bin" with { type: "file" };

export function notesReport() {
  const blob = readFileSync(blobPath).toString("hex");
  return ["NOTES#" + JSON.stringify(intro), JSON.stringify(rules), JSON.stringify(page), "blob " + blob].join(" | ");
}
`;
const NOTES_FILES = {
  "intro.md": `# Notes \u2014 caf\u00e9 \u{1f600}\n\n${v2 ? "Second edition.\n" : "First edition.\n"}`,
  "rules.txt": "rule 1: say `hi` and ${not} a template\\n\r\nrule 2: 'quotes' \"too\"\n",
  "page.html": '<p class="x">page</p>\n'
};
const NOTES_BLOB = Buffer.from([0, 1, 2, 250, 255]);

// The chunks app's entry: two modules static, four through import().
function chunksMainSource() {
  const eager = MODULES.filter(([name]) => !LAZY.has(name));
  return [
    `// main.js — generated by gen.mjs (${app} app, v${version})`,
    ...eager.map(([name]) => `import { ${name}Report } from "./${name}.js";`),
    'import ms from "ms";',
    'import clock from "./vendor/clock.cjs";',
    "",
    "async function main() {",
    "  const lines = [",
    ...eager.map(([name]) => `    \`${name}: \${${name}Report(${name.length})}\`,`),
    "  ];",
    ...[...LAZY].map(
      (name) =>
        `  const { ${name}Report } = await import("./${name}.js");\n  lines.push(\`${name}: \${${name}Report(${name.length})}\`);`
    ),
    ...(app === "assets"
      ? ['  const { notesReport } = await import("./notes.js");', "  lines.push(`notes: ${notesReport()}`);"]
      : []),
    "  lines.push(`ms: ${ms(90000)} ${ms(\"2h\")}`, `clock: ${clock.tick(3)}`);",
    "  for (const line of lines) {",
    "    console.log(line);",
    "  }",
    "}",
    "main();",
    ""
  ].join("\n");
}

function mainSource() {
  if (app === "lazy" || LIBRARY) return lazyMainSource();
  if (CHUNKED) return chunksMainSource();
  const imports = [];
  const reports = [];
  for (const [name] of MODULES) {
    if (LAZY.has(name)) continue;
    imports.push(`import { ${name}Report } from "./${name}.js";`);
    reports.push(`  \`${name}: \${${name}Report(${name.length})}\`,`);
    // The loader comes right after palette: units and palette are emitted
    // BEFORE the lazy modules, ledger and router after them.
    if (name === "palette" && LAZY.size > 0) {
      imports.push('import loader from "./loader.cjs";');
      for (const lazy of LAZY) {
        reports.push(`  \`${lazy}: \${loader.${lazy}Report(${lazy.length})}\`,`);
      }
    }
  }
  return [
    `// main.js — generated by gen.mjs (${app} app, v${version})`,
    ...imports,
    'import ms from "ms";',
    'import clock from "./vendor/clock.cjs";',
    "",
    "const lines = [",
    ...reports,
    "  `ms: ${ms(90000)} ${ms(\"2h\")}`,",
    "  `clock: ${clock.tick(3)}`",
    "];",
    "for (const line of lines) {",
    "  console.log(line);",
    "}",
    ""
  ].join("\n");
}

// The order app (exp218): see the header.
const ORDER_MAIN = `// main.js — generated by gen.mjs (order app, v${version})
async function main() {
  const { alphaReport } = await import("./alpha.js");
  console.log(alphaReport(3));
  const { betaReport } = await import("./beta.js");
  console.log(betaReport(4));
}
main();
`;
// A chain of small functions over the module's own table (as
// moduleSource writes), so the linked program has a bundle's worth of
// top-level bindings.
function orderChain(name, seed) {
  const lines = [`const ${name}Table = [];`, "for (let i = 0; i < 8; i++) {", `  ${name}Table.push((i * ${seed} + 3) % 17);`, "}"];
  lines.push(`function ${name}Step0(x) {`, `  return (x * ${seed} + ${name}Table[x % 8]) % 101;`, "}");
  for (let k = 1; k < STEPS; k++) {
    lines.push(
      `function ${name}Step${k}(x) {`,
      `  return (${name}Step${k - 1}(x) + ${name}Step${Math.max(0, k - 2)}(x + ${k}) * ${(k % 5) + 1}) % 1009;`,
      "}"
    );
  }
  return lines.join("\n");
}
const ORDER_ALPHA = `// alpha.js — generated by gen.mjs: a default import of a Node built-in
// and of a CommonJS module (both read through Bun's __toESM).
import os from "node:os";
import clock from "./vendor/clock.cjs";
${orderChain("alpha", 7)}
export function alphaReport(n) {
  return ${v2 ? '"ALPHA#" + String(clock.tick(n)).padStart(6, "0")' : '"ALPHA#" + clock.tick(n)'} + " " + alphaStep${STEPS - 1}(n) + " " + typeof os.platform;
}
`;
const ORDER_BETA = `// beta.js — generated by gen.mjs
import dial from "./vendor/dial.cjs";
import { sep } from "node:path";
import { prebuiltValue } from "./vendor/prebuilt.js";
${orderChain("beta", 11)}
export function betaReport(n) {
  return "BETA#" + dial.turn(n) + sep + prebuiltValue() + " " + betaStep${STEPS - 1}(n);
}
`;
const ORDER_DIAL = `module.exports = { turn(n) { return n * 7; } };
`;
const ORDER_PREBUILT = `// A dependency that ships pre-bundled: its own CommonJS helper, declared
// in one statement with values that read Object; then (after a function
// declaration, so the statements stay apart) its wrapped modules.
var { create: makeObject, getPrototypeOf: protoOf } = Object, hasOwn = Object.prototype.hasOwnProperty, wrapCommonJS = (cb, mod) => () => (mod || cb((mod = { exports: {} }).exports, mod), mod.exports);
function describe(value) {
  return "value " + value;
}
var requireInner = wrapCommonJS((exports) => {
  exports.value = 42;
});
var requireOuter = wrapCommonJS((exports, module) => {
  module.exports = { inner: requireInner().value };
});
export function prebuiltValue() {
  return describe(requireOuter().inner).length + requireOuter().inner + (hasOwn.call({ a: 1 }, "a") ? 1 : 0) + (protoOf(makeObject(null)) === null ? 1 : 0);
}
`;

// The parts app: see the header. Every step function carries its
// module's seed, so no two statements of the app have one shape.
const PARTS_STEPS = 80;
function partsModule(name, seed, tag, imports, reportHead, middle, tail = [], label = false) {
  const lines = [...imports, `const ${name}Table = [];`, "for (let i = 0; i < 8; i++) {", `  ${name}Table.push((i * ${seed} + 3) % 17);`, "}"];
  lines.push(`export const ${name}Limit = ${name}Table.length * ${seed};`);
  // A statement that runs at load and holds a string the e2e looks up.
  if (label) lines.push(`const ${name}Label = ["${tag}-LOAD", String(${name}Limit)].join("=");`);
  lines.push(`function ${name}Step0(x) {`, `  return (x * ${seed} + ${name}Table[x % 8]) % 101;`, "}");
  for (let k = 1; k < PARTS_STEPS; k++) {
    if (k === PARTS_STEPS / 2) lines.push(...middle);
    if (name === "meter") {
      // Another shape than the other modules' steps: a new module is no
      // look-alike of an old one.
      lines.push(`function meterStep${k}(x) {`, `  const base = meterStep${k - 1}(x + 1);`, `  return ((base ^ ${k}) + meterTable[base % 8] + ${seed}) % 1013;`, "}");
      continue;
    }
    lines.push(`function ${name}Step${k}(x) {`, `  return (${name}Step${k - 1}(x) * ${(k % 5) + 2} + ${name}Table[(x + ${k}) % 8] + ${seed}) % 1009;`, "}");
  }
  const labelled = label ? ` + ":" + ${name}Label` : "";
  lines.push(`export function ${name}Report(n) {`, `  return ${reportHead}"${tag}#" + ${name}Step${PARTS_STEPS - 1}(n)${labelled};`, "}", ...tail);
  return `// ${name}.js — generated by gen.mjs (${label ? app : "parts"} app, v${version})\n${lines.join("\n")}\n`;
}
const use = (...names) => names.map((n) => `import { ${n}Report } from "./${n}.js";`);
const PARTS_GAUGE_NEW = [
  "const gaugeScale = gaugeTable.map((v) => v + 1);",
  "export function gaugeTrim(x) {",
  '  return "GAUGE-NEW-MARK:" + gaugeScale[x % 8] + ":";',
  "}"
];
const PARTS = {
  "main.js": `// main.js — generated by gen.mjs (parts app, v${version})
async function main() {
  const { panelReport } = await import("./panel.js");
  console.log(panelReport(3));
  const desk = await import("./desk.js");
  console.log(desk.deskReport(4)${v2 ? " + desk.deskExtras(4)" : ""});
}
main();
`,
  "gauge.js": partsModule("gauge", 7, "GAUGE", [], "", v2 ? PARTS_GAUGE_NEW : []),
  "dial.js": partsModule("dial", 11, "DIAL", [], "", []),
  "knob.js": partsModule("knob", 13, "KNOB", [], "", []),
  "lamp.js": partsModule("lamp", 5, "LAMP", [], "", []),
  "panel.js": v2
    ? partsModule("panel", 3, "PANEL", use("knob", "dial"), "dialReport(n) + knobReport(n) + ", [])
    : partsModule("panel", 3, "PANEL", use("gauge", "dial", "knob"), "gaugeReport(n) + dialReport(n) + knobReport(n) + ", []),
  "desk.js": v2
    ? partsModule("desk", 2, "DESK", [`import { gaugeReport, gaugeTrim } from "./gauge.js";`, ...use("meter", "lamp")], "lampReport(n) + ", [], [
        "export function deskExtras(n) {",
        "  return gaugeReport(n) + gaugeTrim(n) + meterReport(n);",
        "}"
      ])
    : partsModule("desk", 2, "DESK", use("lamp"), "lampReport(n) + ", [])
};
if (v2) PARTS["meter.js"] = partsModule("meter", 17, "METER", [], "", []);

// The rechunk app: see the header.
const rechunkModule = (name, seed, tag, imports, reportHead) => partsModule(name, seed, tag, imports, reportHead, [], [], true);
const RECHUNK = {
  "main.js": `// main.js — generated by gen.mjs (rechunk app, v${version})
async function main() {
  const { panelReport } = await import("./panel.js");
  console.log(panelReport(3));
  const desk = await import("./desk.js");
  console.log(desk.deskReport(4));
}
main();
`,
  "gauge.js": rechunkModule("gauge", 7, "GAUGE", [], ""),
  "dial.js": rechunkModule("dial", 11, "DIAL", [], ""),
  "knob.js": rechunkModule("knob", 13, "KNOB", [], ""),
  "lamp.js": rechunkModule("lamp", 5, "LAMP", [], ""),
  "panel.js": rechunkModule("panel", 3, "PANEL", use("gauge", "dial", "knob"), "gaugeReport(n) + dialReport(n) + knobReport(n) + "),
  "desk.js": v2
    ? rechunkModule("desk", 2, "DESK", use("dial", "lamp"), "dialReport(n) + lampReport(n) + ")
    : rechunkModule("desk", 2, "DESK", use("lamp"), "lampReport(n) + ")
};

// The rehome app: see the header.
const REHOME = {
  ...RECHUNK,
  "main.js": RECHUNK["main.js"].replace("rechunk app", "rehome app"),
  "panel.js": v2
    ? rechunkModule("panel", 3, "PANEL", use("gauge", "knob"), "gaugeReport(n) + knobReport(n) + ")
    : RECHUNK["panel.js"]
};

// The lookalike app. Each module: its slots, eighteen constants (so the
// bundle has a wrapper's worth of module bindings), a function that fills
// every slot on a line that names it (`TRAY-TWO#`), and a report. The
// three modules fill and report in different ways, so no function of one
// looks like a function of another.
const SLOT_WORDS = ["One", "Two", "Three", "Four"];
function slotModule(name, tag, slots, seed, op, list) {
  const title = tag[0] + tag.slice(1).toLowerCase();
  const names = slots.map((w) => `${name}${w}`);
  const lines = [`// ${tag.toLowerCase()}.js — generated by gen.mjs (lookalike app, v${version})`, `import { mark } from "./mark.js";`];
  for (const slot of names) lines.push(`let ${slot} = null;`);
  for (let i = 0; i < 18; i++) lines.push(`export const ${tag}_STEP_${i} = (n) => (n * ${seed + i * 7}) % ${97 + i} + ${i};`);
  lines.push(`export function fill${title}(seed) {`);
  slots.forEach((w, i) => {
    lines.push(`  ${names[i]} = mark("${name.toUpperCase()}-${w.toUpperCase()}#", seed ${op} ${SLOT_WORDS.indexOf(w) + seed});`);
  });
  lines.push("}", `export function ${tag.toLowerCase()}Report(seed) {`, `  fill${title}(seed);`, `  return [${names.join(", ")}]${list}.join(" ");`, "}");
  return `${lines.join("\n")}\n`;
}
const LOOKALIKE = {
  "main.js": `// main.js — generated by gen.mjs (lookalike app, v${version})
const loader = require("./loader.cjs");
console.log(loader.run());
`,
  "loader.cjs": `// loader.cjs — generated by gen.mjs: the only way to the three modules.
module.exports = {
  run() {
    const trays = require("./trays.js");
    const racks = require("./racks.js");
    const bins = require("./bins.js");
    return [trays.traysReport(3), racks.racksReport(4), bins.binsReport(5)].join("\\n");
  }
};
`,
  "mark.js": `// mark.js — generated by gen.mjs
export function mark(label, value) {
  return label + " " + value;
}
`,
  "trays.js": slotModule("tray", "TRAYS", v2 ? SLOT_WORDS.slice(0, 3) : SLOT_WORDS, 11, "+", ""),
  "racks.js": slotModule("rack", "RACKS", v2 ? SLOT_WORDS : SLOT_WORDS.slice(0, 3), 23, "*", ".map(String)"),
  "bins.js": slotModule("bin", "BINS", SLOT_WORDS.slice(0, 3), 37, "-", ".reverse()")
};

const pkg = {
  name: `bun-${app}-fixture`,
  version,
  private: true,
  dependencies: { ms: "2.1.3" }
};

fs.mkdirSync(path.join(out, "src", "vendor"), { recursive: true });
fs.writeFileSync(path.join(out, "package.json"), `${JSON.stringify(pkg, null, 2)}\n`);
if (app === "parts" || app === "rechunk" || app === "rehome") {
  const sources = { parts: PARTS, rechunk: RECHUNK, rehome: REHOME }[app];
  for (const [name, text] of Object.entries(sources)) fs.writeFileSync(path.join(out, "src", name), text);
  process.exit(0);
}
if (app === "lookalike") {
  for (const [name, text] of Object.entries(LOOKALIKE)) fs.writeFileSync(path.join(out, "src", name), text);
  process.exit(0);
}
if (app === "order") {
  fs.writeFileSync(path.join(out, "src", "main.js"), ORDER_MAIN);
  fs.writeFileSync(path.join(out, "src", "alpha.js"), ORDER_ALPHA);
  fs.writeFileSync(path.join(out, "src", "beta.js"), ORDER_BETA);
  fs.writeFileSync(path.join(out, "src", "vendor", "clock.cjs"), CLOCK);
  fs.writeFileSync(path.join(out, "src", "vendor", "dial.cjs"), ORDER_DIAL);
  fs.writeFileSync(path.join(out, "src", "vendor", "prebuilt.js"), ORDER_PREBUILT);
  process.exit(0);
}
for (const [name, tag, seed] of MODULES) {
  fs.writeFileSync(path.join(out, "src", `${name}.js`), moduleSource(name, tag, seed));
}
fs.writeFileSync(path.join(out, "src", "vendor", "clock.cjs"), CLOCK);
if (LAZY.size > 0 && !CHUNKED) fs.writeFileSync(path.join(out, "src", "loader.cjs"), loaderSource());
if (SHARED) fs.writeFileSync(path.join(out, "src", "shared.js"), SHARED_SOURCE);
if (app === "lazy" || LIBRARY) fs.writeFileSync(path.join(out, "src", "report.cjs"), REPORT);
if (LIBRARY) {
  fs.writeFileSync(path.join(out, "src", "duration.js"), copiedMsSource("duration", "DURATION-REGION-MARK"));
  fs.writeFileSync(path.join(out, "src", "elapsed.js"), copiedMsSource("elapsed", "ELAPSED-REGION-MARK"));
}
fs.writeFileSync(path.join(out, "src", "main.js"), mainSource());
if (app === "assets") {
  fs.writeFileSync(path.join(out, "src", "notes.js"), NOTES);
  fs.mkdirSync(path.join(out, "src", "notes"), { recursive: true });
  for (const [name, text] of Object.entries(NOTES_FILES)) {
    fs.writeFileSync(path.join(out, "src", "notes", name), text);
  }
  fs.writeFileSync(path.join(out, "src", "notes", "blob.bin"), NOTES_BLOB);
}
