import { execFileSync } from "node:child_process";
import { readFileSync } from "node:fs";
import { resolve } from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";

const root = fileURLToPath(new URL("../", import.meta.url));
const versionKey = /^(?:0|[1-9]\d*)\.(?:0|[1-9]\d*)\.(?:0|[1-9]\d*)(?:-[0-9A-Za-z-]+(?:\.[0-9A-Za-z-]+)*)?(?:\+[0-9A-Za-z-]+(?:\.[0-9A-Za-z-]+)*)?$/;
const nonempty = (value) => typeof value === "string" && value.trim() !== "";
const isPython = (path) => path.toLowerCase().endsWith(".py");
const isProductionPython = (path) => path.startsWith("sharpmod/") && !path.startsWith("sharpmod/tests/");
const pythonLineLimit = 999;
// Existing modules already above the limit. Remove each entry after it reaches the default limit.
const legacyLineLimits = new Map([
  ["sharpmod/providers/hrrr_products.py", 1521],
  ["sharpmod/rendering/cli.py", 1052],
  ["sharpmod/tools/model_extract.py", 1022],
]);

export function validateReleaseNotes(notes, version) {
  if (notes === null || typeof notes !== "object" || Array.isArray(notes)) {
    throw new Error("release-notes.json must be an object keyed by version");
  }
  if (!Object.hasOwn(notes, version)) throw new Error(`Release highlights are missing for ${version}`);
  for (const [key, note] of Object.entries(notes)) {
    if (!versionKey.test(key)) throw new Error(`Invalid release-notes version: ${key}`);
    if (note === null || typeof note !== "object" || !nonempty(note.summary)
      || !Array.isArray(note.highlights) || note.highlights.length === 0
      || note.highlights.some((item) => item === null || !nonempty(item.title) || !nonempty(item.description))) {
      throw new Error(`Release ${key} needs a summary and nonempty highlight titles and descriptions`);
    }
  }
}

function publishedSections(document) {
  const sections = new Map();
  for (const section of document.replaceAll("\r\n", "\n").split(/(?=^## \[)/m)) {
    const tag = /^## \[(v?\d[^\]]*)\]/.exec(section)?.[1];
    if (tag === undefined) continue;
    if (!sections.has(tag)) sections.set(tag, []);
    sections.get(tag).push(section.trimEnd());
  }
  return sections;
}

function lineCount(text) {
  return text === "" ? 0 : text.split(/\r?\n/).length - Number(text.endsWith("\n"));
}

export function checkChangePolicy(pythonChanges, previousChangelog, currentChangelog) {
  const problems = [];
  for (const { path, added, content } of pythonChanges) {
    if (added) {
      problems.push(`Added Python file ${path}. Put new logic or tests in the owning Rust or TypeScript package.`);
    } else if (isProductionPython(path)) {
      const maxLines = legacyLineLimits.get(path) ?? pythonLineLimit;
      const lines = lineCount(content);
      if (lines > maxLines) problems.push(`${path} has ${lines} lines (limit ${maxLines}). Move the new logic to Rust or reduce the module's size.`);
    }
  }
  const current = publishedSections(currentChangelog);
  for (const [tag, sections] of publishedSections(previousChangelog)) {
    const next = current.get(tag);
    if (next?.length !== sections.length || sections.some((body, index) => next[index] !== body)) {
      problems.push(`Released changelog section ${tag} changed. Use Unreleased for new work.`);
    }
  }
  return problems;
}

// Batch by object ID so a path with a newline cannot split a request. Git reports
// byte lengths, so decode each blob only after locating its end in the buffer.
export function readPolicyInputs(git, base) {
  const records = git(["diff", "--raw", "--no-abbrev", "--diff-filter=AMRT", "--find-renames", "-z", base, "HEAD", "--"])
    .split("\0").slice(0, -1);
  const objects = [`${base}:CHANGELOG.md`, "HEAD:CHANGELOG.md"];
  const changes = [];
  for (let index = 0; index < records.length;) {
    const [, , , oid, status] = records[index++].split(" ");
    const previousPath = records[index++];
    const path = status.startsWith("R") ? records[index++] : previousPath;
    if (!isPython(path)) continue;
    const added = status === "A" || !isPython(previousPath);
    if (!added && isProductionPython(path)) objects.push(oid);
    changes.push({ path, added });
  }
  const data = git(["cat-file", "--batch", "--buffer"], {
    input: objects.join("\n") + "\n", encoding: null, maxBuffer: 64 * 1024 * 1024,
  });
  let offset = 0;
  const [previous, current, ...contents] = objects.map((object) => {
    const end = data.indexOf(10, offset);
    const header = data.toString("ascii", offset, end).match(/^[a-f0-9]+ blob (\d+)$/);
    if (!header) throw new Error(`Expected a Git blob for ${object}`);
    const start = end + 1;
    offset = start + Number(header[1]) + 1;
    if (data[offset - 1] !== 10) throw new Error(`Incomplete Git blob for ${object}`);
    return data.toString("utf8", start, offset - 1);
  });
  let next = 0;
  for (const change of changes) {
    if (!change.added && isProductionPython(change.path)) change.content = contents[next++];
  }
  return { changes, previous, current };
}

if (process.argv[1] && import.meta.url === pathToFileURL(resolve(process.argv[1])).href) {
  const [base, source = root] = process.argv.slice(2);
  const json = (path) => JSON.parse(readFileSync(resolve(source, path), "utf8"));
  try {
    validateReleaseNotes(json("frontend/release-notes.json"), json("frontend/package.json").version);
    if (base) {
      const git = (args, options) => execFileSync("git", args, { cwd: source, encoding: "utf8", ...options });
      const commit = git(["rev-parse", "--verify", "--end-of-options", `${base}^{commit}`]).trim();
      const { changes, previous, current } = readPolicyInputs(git, commit);
      const problems = checkChangePolicy(changes, previous, current);
      if (problems.length) throw new Error(problems.join("\n"));
    }
    console.log("Change policy passed");
  } catch (error) {
    console.error(error.message);
    process.exitCode = 1;
  }
}
