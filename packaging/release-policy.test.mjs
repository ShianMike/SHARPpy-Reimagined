import assert from "node:assert/strict";
import { test } from "node:test";
import { validatePublication } from "./release-policy.mjs";

const stable = (tag_name, other = {}) => ({ tag_name, draft: false, prerelease: false, ...other });
const releases = [stable("v3.4.0"), stable("v3.5.0"), stable("v3.5.1")];

test("rejects unstable or invalid publication tags and allows the first release", () => {
  assert.throws(() => validatePublication(releases, "../unsafe"), /Release tag/);
  assert.throws(() => validatePublication(releases, "v3.6.0-rc.1"), /Release tag/);
  assert.doesNotThrow(() => validatePublication([], "v3.5.2"));
});
test("changed releases require a greater application version", () => {
  assert.throws(() => validatePublication(releases, "v3.5.1"), /cannot be replaced/);
  assert.throws(() => validatePublication(releases, "v3.4.1"), /higher application version/);
  assert.doesNotThrow(() => validatePublication(releases, "v3.5.2"));
});
test("a failed initial upload can resume its draft without touching a published release", () => {
  assert.doesNotThrow(() => validatePublication([...releases, stable("v3.5.2", { draft: true })], "v3.5.2"));
});
test("drafts and prereleases do not set the stable version floor", () => {
  assert.doesNotThrow(() => validatePublication([
    ...releases, stable("v3.6.0", { draft: true }), stable("v3.6.0-beta.1", { prerelease: true }),
  ], "v3.5.2"));
});
