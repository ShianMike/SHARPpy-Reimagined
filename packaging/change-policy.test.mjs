import assert from "node:assert/strict";
import { test } from "node:test";
import { checkChangePolicy, validateReleaseNotes } from "./change-policy.mjs";

const notes = { "3.11.1": { summary: "Adjust the chart range.", highlights: [{ title: "Chart range", description: "Choose the trace top." }] } };
const previous = "## [Unreleased]\n\n## [v3.11.0] - 2026-11-28\n\n- Shipped charts.\n";

test("validates the application entry and every version carried by the updater", () => {
  assert.doesNotThrow(() => validateReleaseNotes(notes, "3.11.1"));
  assert.throws(() => validateReleaseNotes(notes, "3.12.0"), /missing for 3\.12\.0/);
  assert.throws(() => validateReleaseNotes({ ...notes, "v3.11.0": notes["3.11.1"] }, "3.11.1"), /Invalid release-notes version/);
  for (const broken of [{ summary: " ", highlights: [] }, { summary: "History", highlights: [null] },
    { summary: "History", highlights: [{ title: "Charts", description: " " }] }]) {
    assert.throws(() => validateReleaseNotes({ ...notes, "3.11.0": broken }, "3.11.1"), /Release 3\.11\.0 needs/);
  }
});

test("flags new Python sources and changes to any published release section", () => {
  const changed = previous.replace("Shipped charts.", "Different history.");
  const problems = checkChangePolicy([{ path: "sharpmod/providers/new.py", added: true, content: "" }], previous, changed);
  assert.equal(problems.length, 2);
  assert.match(problems[0], /sharpmod\/providers\/new\.py/);
  assert.match(problems[1], /v3\.11\.0/);
  assert.equal(checkChangePolicy([], previous, "## [Unreleased]\n").length, 1);
  assert.equal(checkChangePolicy([], previous, previous + previous).length, 1);
});

test("allows adding Unreleased entries and finalizing a distinct new section", () => {
  const next = previous.replace("## [v3.11.0]", "## [v3.11.1] - 2026-12-07\n\n- New range.\n\n## [v3.11.0]");
  assert.deepEqual(checkChangePolicy([], previous, next), []);
  const unreleased = previous.replace("## [Unreleased]\n", "## [Unreleased]\n\n- New range.\n");
  assert.deepEqual(checkChangePolicy([], previous, unreleased.replaceAll("\n", "\r\n")), []);
});

test("enforces the production Python line limit and the locked legacy ceilings", () => {
  const rule = (path, lines) => checkChangePolicy([
    { path, added: false, content: "value\r\n".repeat(lines - 1) + "value" },
  ], previous, previous);
  assert.deepEqual(rule("sharpmod/io/legacy.py", 999), []);
  assert.match(rule("sharpmod/io/legacy.py", 1000)[0], /1000 lines.*999/);
  assert.deepEqual(rule("sharpmod/rendering/cli.py", 1052), []);
  assert.match(rule("sharpmod/rendering/cli.py", 1053)[0], /1053 lines.*1052/);
  assert.deepEqual(rule("sharpmod/tests/test_existing.py", 1000), []);
});

test("protects unprefixed release sections while allowing Unreleased edits", () => {
  const legacy = previous.replace("v3.11.0", "3.11.0");
  assert.match(checkChangePolicy([], legacy, legacy.replace("Shipped charts.", "Different history."))[0], /3\.11\.0/);
  assert.match(checkChangePolicy([], legacy, "## [Unreleased]\n")[0], /3\.11\.0/);
  assert.deepEqual(checkChangePolicy([], legacy, legacy.replace("## [Unreleased]\n", "## [Unreleased]\n\n- New charts.\n")), []);
});
