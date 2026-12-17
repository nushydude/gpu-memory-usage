"use strict";

const assert = require("node:assert/strict");
const { spawnSync } = require("node:child_process");
const fs = require("node:fs");
const path = require("node:path");
const test = require("node:test");

const repo = path.resolve(__dirname, "..");
const script = path.join(repo, "scripts", "agent-context.ps1");

function run(args) {
  return spawnSync("powershell", ["-NoProfile", "-File", script, ...args], {
    cwd: repo,
    encoding: "utf8",
  });
}

test("agent-context emits sorted compact area names matching docs/agent-context.json", () => {
  const result = run(["-All", "-Json"]);
  assert.equal(result.status, 0, result.stderr || result.stdout);
  const names = JSON.parse(result.stdout);
  const index = JSON.parse(fs.readFileSync(path.join(repo, "docs", "agent-context.json"), "utf8"));
  const expected = Object.keys(index.areas).sort();
  assert.deepEqual(names, expected);
  for (const required of ["rust-app", "rust-monitor", "rust-ui", "deploy", "release", "docs", "scripts"]) {
    assert.ok(names.includes(required), `Missing area ${required}`);
  }
});

test("agent-context emits deterministic sorted area data for rust-ui", () => {
  const result = run(["-Area", "rust-ui", "-Json"]);
  assert.equal(result.status, 0, result.stderr || result.stdout);
  const entry = JSON.parse(result.stdout);
  assert.equal(entry.area, "rust-ui");
  for (const key of ["entryPoints", "canonicalDocs", "nearestTests", "generated", "verify"]) {
    assert.deepEqual(entry[key], [...entry[key]].sort());
  }
});

test("agent-context runs docs area verification cleanly", () => {
  const result = run(["-Verify", "docs"]);
  assert.equal(result.status, 0, result.stderr || result.stdout);
  assert.match(result.stdout, /Verification OK: docs/);
});

test("agent-context rejects unknown areas", () => {
  const result = run(["-Area", "does-not-exist", "-Json"]);
  assert.notEqual(result.status, 0);
  assert.match(result.stderr, /Unknown area/);
});
