// Boundary check (DESIGN-tooling T7), run by `npm run lint` after ESLint.
// Prints every violation as <file>:<line>: [rule] message and exits 1 if any.
//
// 1 colour literals, 2 pixel literals, 3 IPC boundary, 4 glass,
// 5 science-term scan, 6 file size.
import { readdirSync, readFileSync, statSync } from "node:fs";
import { dirname, join, relative, resolve, sep } from "node:path";
import { fileURLToPath } from "node:url";

const frontendRoot = resolve(dirname(fileURLToPath(import.meta.url)), "..");
const repoRoot = resolve(frontendRoot, "..");
const srcRoot = join(frontendRoot, "src");
const SKIP_DIRS = new Set(["node_modules", "dist", "dist-browser", "dist-fixture", "test-results", "playwright-report", "target"]);

/** Repo-relative path with forward slashes. */
function rel(file) {
  return relative(repoRoot, file).split(sep).join("/");
}

function walk(dir, accept, out = []) {
  let entries;
  try {
    entries = readdirSync(dir, { withFileTypes: true });
  } catch {
    return out;
  }
  for (const entry of entries) {
    const full = join(dir, entry.name);
    if (entry.isDirectory()) {
      if (!SKIP_DIRS.has(entry.name) && !entry.name.startsWith(".")) {
        walk(full, accept, out);
      }
    } else if (entry.isFile() && accept(full)) {
      out.push(full);
    }
  }
  return out;
}

const violations = [];
function report(file, line, rule, message) {
  violations.push(`${rel(file)}:${String(line)}: [rule ${String(rule)}] ${message}`);
}

const isTest = (file) => /\.test\.tsx?$/.test(file);
const isTs = (file) => /\.tsx?$/.test(file);
const isCss = (file) => file.endsWith(".css");
const hasTsLimit = (file) => isTs(file) && !file.endsWith(".d.ts");
const frontendFiles = walk(frontendRoot, (file) => {
  if (file.startsWith(srcRoot + sep)) return isTs(file) || isCss(file);
  return hasTsLimit(file) || file.endsWith(".module.css");
});

function linesOf(file) {
  return readFileSync(file, "utf8").split(/\r?\n/);
}

// Rules 1 and 2: colour and pixel literals outside tokens.css and tests.
const COLOUR = /#(?:[0-9a-fA-F]{8}|[0-9a-fA-F]{6}|[0-9a-fA-F]{3,4})(?![0-9a-zA-Z_-])|\b(?:rgba?|hsla?)\(/g;
const PIXEL = /(?<![\w.-])(?:\d+\.?\d*|\.\d+)px\b/g;
const AT_CONDITION = /^\s*@(?:media|container)\b[^{]*/;
function checkLiterals(file, lines) {
  lines.forEach((text, index) => {
    for (const match of text.matchAll(COLOUR)) {
      report(file, index + 1, 1, `colour literal ${match[0]} (use a token from styles/tokens.css)`);
    }
    // @media and @container conditions cannot use variables, so they are exempt.
    const scanned = isCss(file) ? text.replace(AT_CONDITION, "") : text;
    for (const match of scanned.matchAll(PIXEL)) {
      report(file, index + 1, 2, `pixel literal ${match[0]} (use a token from styles/tokens.css)`);
    }
  });
}

// Rule 3: only tauriTransport.ts touches @tauri-apps/api or calls invoke(.
function checkIpc(file, lines) {
  lines.forEach((text, index) => {
    if (text.includes("@tauri-apps/api")) {
      report(file, index + 1, 3, "@tauri-apps/api is imported only by src/lib/backend/tauriTransport.ts");
    }
    if (/\binvoke\(/.test(text)) {
      report(file, index + 1, 3, "invoke( is called only by src/lib/backend/tauriTransport.ts");
    }
  });
}

// Rule 4: backdrop-filter and the .glass selector live in styles/glass.css;
// the glass class names are applied only by components/GlassSurface.tsx.
const GLASS_SELECTOR = /(?<![\w$)\]-])\.glass(?:--[\w-]+)?(?![\w-])/g;
const STRING = /(["'`])((?:\\.|(?!\1)[^\\])*)\1/g;
function checkGlass(file, name, lines) {
  lines.forEach((text, index) => {
    if (name !== "styles/glass.css" && text.includes("backdrop-filter")) {
      report(file, index + 1, 4, "backdrop-filter appears only in src/styles/glass.css");
    }
    if (name !== "styles/glass.css" && isCss(file) && GLASS_SELECTOR.test(text)) {
      report(file, index + 1, 4, "the .glass selector appears only in src/styles/glass.css");
    }
    GLASS_SELECTOR.lastIndex = 0;
    if (text.includes("glass") && isTs(file) && name !== "components/GlassSurface.tsx" && !isTest(file)) {
      for (const match of text.matchAll(STRING)) {
        const tokens = (match[2] ?? "").split(/\s+/);
        if (tokens.some((token) => token === "glass" || /^glass--[\w-]+$/.test(token) || /^\.glass(--[\w-]+)?$/.test(token))) {
          report(file, index + 1, 4, "glass classes are applied only by src/components/GlassSurface.tsx");
        }
      }
    }
  });
}

// Rule 5: keep meteorological calculations out of TypeScript.
const SCIENCE_TERMS = [
  "cape", "mlcape", "mucape", "sbcape", "cin", "srh", "helicity", "shear", "lapse", "dewpoint",
  "theta", "parcel", "lifted", "lcl", "lfc", "bunkers", "storm motion", "stp", "scp", "ehi",
  "precipitable", "mixing ratio", "wet bulb", "virtual temperature", "vorticity",
];
const SCIENCE = new RegExp(`\\b(?:${SCIENCE_TERMS.map((t) => t.replace(/ /g, "\\s+")).join("|")})\\b`, "gi");
// "src/relative/path.ts:term" -> reason. Allow display text and contract values
// for diagnostics that sharpmod computes, plus their test assertions.
const SCIENCE_ALLOWLIST = new Map([
  [
    "features/sounding/AscentPicker.tsx:parcel",
    "the visible name of sharpmod.rendering.cli's PARCEL_TYPES choice; sharpmod draws the image",
  ],
  [
    "map/controls/SurfacePlotControls.tsx:dewpoint",
    "the visible legend for sharpmod.bridge.surface_plots' lower_text; sharpmod formats the provider's reading",
  ],
  [
    "map/hover/ReportPopup.tsx:dewpoint",
    "the visible label for sharpmod.bridge.surface_plots' numeric reading; only display units change",
  ],
  ...["dewpoint", "wet bulb"]
    .flatMap(term => [
      [`features/sounding/levelReadings.ts:${term}`, "display native temperature labels"],
      [`features/sounding/beta/display.test.ts:${term}`, "verify units for native readings"],
    ]),
  ["features/settings/UnitSettings.tsx:dewpoint", "explain which Beta readings use the temperature setting"],
  ["features/sounding/beta/winter.ts:wet bulb", "precipitation source temperature label from Rust"],
  ["features/settings/UnitSettings.tsx:lapse", "explain fixed gradient units in the display picker"],
  ["features/sounding/beta/layers.ts:cape", "label the native energy value inside the hail growth zone"],
  ["features/sounding/beta/tables.ts:ehi", "index labels for native data"],
  ...["cin", "cape"]
    .map(term => [`features/sounding/beta/heightCharts.ts:${term}`, "labels for the precomputed stepwise height traces"]),
  ...["ehi", "cin", "cape", "stp", "scp", "lapse", "storm motion"]
    .map(term => [`features/sounding/beta/heightCharts.test.ts:${term}`, "assert the displayed index list and chart titles"]),
  ...["dewpoint"]
    .map(term => [`features/sounding/beta/inspection.ts:${term}`, "visible labels for Rust sounding data"]),
  ...["dewpoint", "wet bulb", "shear", "srh", "cape", "cin", "lcl", "lfc", "parcel", "lapse", "storm motion", "stp", "scp", "lifted"]
    .map(term => [`features/sounding/beta/tables.ts:${term}`, "visible labels for Rust sounding data"]),
  ...["lapse", "lcl", "lfc"]
    .map(term => [`features/sounding/beta/skew.test.ts:${term}`, "assert placement of native annotations"]),
  ["features/sounding/beta/winter.test.ts:wet bulb", "assert the native level label during inspection"],
  ...["lcl", "lfc"]
    .map(term => [`features/sounding/beta/thermal.ts:${term}`, "visible labels for Rust sounding data"]),
  ...["cape", "cin", "lcl", "lfc", "parcel"]
    .map(term => [`lib/contracts/soundingPlot.ts:${term}`, "field names in the native sounding response"]),
  ...["cape", "cin", "lcl", "lfc", "parcel", "virtual temperature", "stp", "scp", "theta"]
    .map(term => [`types/soundingPlot.ts:${term}`, "field names in the native sounding response"]),
  ["features/sounding/SoundingImage.tsx:parcel", "the label of the native sounding table control"],
  ["features/sounding/SoundingImage.tsx:cape", "the native table mode value for the first option"],
  ["features/sounding/SoundingImage.tsx:lfc", "the visible label for the native table's height columns"],
  ["features/sounding/SoundingLayout.test.tsx:parcel", "assertions for the native sounding table control"],
  ["features/sounding/SoundingLayout.test.tsx:cape", "assertions for the first table mode label"],
  ["features/sounding/SoundingLayout.test.tsx:lfc", "assertions for the height table mode label"],
  ...["cape", "theta", "stp"].map(term => [`stores/soundingPreferences.ts:${term}`, "validate stored Classic chart and table keys accepted by the native renderer"]),
  ["types/soundingView.ts:cape", "the parcelColumns request contract value"],
]);
function checkScience(file, name, lines) {
  lines.forEach((text, index) => {
    for (const match of text.matchAll(SCIENCE)) {
      if (!SCIENCE_ALLOWLIST.has(`${name}:${match[0].toLowerCase()}`)) {
        report(file, index + 1, 5, `meteorological term "${match[0]}" in TypeScript (no science in the frontend)`);
      }
    }
  });
}

// Rule 6: file size ceilings.
function checkSize(file, lines, limit, what) {
  const count = lines.at(-1) === "" ? lines.length - 1 : lines.length;
  if (count > limit) {
    report(file, limit + 1, 6, `${what} has ${String(count)} lines (limit ${String(limit)})`);
  }
}

// Share one file's lines between rules, then release them before reading the next file.
let sourceCount = 0;
for (const file of frontendFiles) {
  const lines = linesOf(file);
  if (file.startsWith(srcRoot + sep)) {
    sourceCount++;
    const name = relative(srcRoot, file).split(sep).join("/");
    if (name !== "styles/tokens.css" && !isTest(file)) checkLiterals(file, lines);
    if (name !== "lib/backend/tauriTransport.ts") checkIpc(file, lines);
    checkGlass(file, name, lines);
    if (isTs(file)) checkScience(file, name, lines);
    if (name === "styles/tokens.css") checkSize(file, lines, 400, "tokens.css");
  }
  if (hasTsLimit(file)) checkSize(file, lines, 300, "TypeScript file");
  if (file.endsWith(".module.css")) checkSize(file, lines, 300, "CSS module");
}
const rustDir = join(repoRoot, "src-tauri", "src");
for (const file of walk(rustDir, (path) => path.endsWith(".rs"))) {
  checkSize(file, linesOf(file), 400, "Rust file");
}
const bridgeDir = join(repoRoot, "sharpmod", "bridge");
for (const file of walk(bridgeDir, (path) => path.endsWith(".py"))) {
  checkSize(file, linesOf(file), 300, "Python bridge file");
}

for (const required of [rustDir, bridgeDir, srcRoot]) {
  if (!statSync(required, { throwIfNoEntry: false })?.isDirectory()) {
    violations.push(`${rel(required)}: [setup] expected directory is missing`);
  }
}
if (sourceCount === 0) violations.push("frontend/src: [setup] no source files found");

if (violations.length > 0) {
  for (const line of violations) {
    console.error(line);
  }
  console.error(`check-boundaries: ${String(violations.length)} violation(s)`);
  process.exit(1);
}
console.log(`check-boundaries: ${String(sourceCount)} source files checked, no violations`);
