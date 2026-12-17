import assert from 'node:assert/strict';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { after, test } from 'node:test';

import {
  bumpVersionFiles,
  computeNextVersion,
  verifyVersionSync,
} from '../scripts/bump-version.mjs';
import {
  categorizeSubject,
  compareSemver,
} from '../scripts/generate-release-notes.mjs';

const REPO = path.resolve(import.meta.dirname, '..');
const tempRoot = fs.mkdtempSync(path.join(os.tmpdir(), 'gmm-release-test-'));
after(() => {
  fs.rmSync(tempRoot, { recursive: true, force: true });
});

function createTempCargoFixture(versionToml = '2.0.0', versionLock = '2.0.0') {
  const root = fs.mkdtempSync(path.join(tempRoot, 'repo-'));
  fs.mkdirSync(path.join(root, 'rust'), { recursive: true });
  fs.writeFileSync(
    path.join(root, 'rust', 'Cargo.toml'),
    `[package]\nname = "gpu-memory-monitor"\nversion = "${versionToml}"\nedition = "2024"\n`,
    'utf8'
  );
  fs.writeFileSync(
    path.join(root, 'rust', 'Cargo.lock'),
    `version = 4\n\n[[package]]\nname = "gpu-memory-monitor"\nversion = "${versionLock}"\n`,
    'utf8'
  );
  return root;
}

test('repo Cargo.toml and Cargo.lock versions are in sync', () => {
  const { version } = verifyVersionSync(REPO);
  assert.match(version, /^\d+\.\d+\.\d+/);
});

test('computeNextVersion handles patch, minor, major, and explicit semver', () => {
  assert.equal(computeNextVersion('2.0.0', 'patch'), '2.0.1');
  assert.equal(computeNextVersion('2.0.0', 'minor'), '2.1.0');
  assert.equal(computeNextVersion('2.0.0', 'major'), '3.0.0');
  assert.equal(computeNextVersion('2.0.0', 'v2.2.0-rc.1'), '2.2.0-rc.1');
  assert.throws(() => computeNextVersion('2.0.0', 'not-a-version'), /Invalid target/);
});

test('verifyVersionSync detects drift and bumpVersionFiles updates Cargo.toml and Cargo.lock', () => {
  const drifted = createTempCargoFixture('2.0.0', '1.9.0');
  assert.throws(() => verifyVersionSync(drifted), /out of sync/);

  const synced = createTempCargoFixture('2.0.0', '2.0.0');
  const dry = bumpVersionFiles(synced, 'minor', { dryRun: true });
  assert.equal(dry.nextVersion, '2.1.0');
  assert.equal(verifyVersionSync(synced).version, '2.0.0');

  const applied = bumpVersionFiles(synced, 'minor', { dryRun: false });
  assert.equal(applied.currentVersion, '2.0.0');
  assert.equal(applied.nextVersion, '2.1.0');
  assert.equal(verifyVersionSync(synced).version, '2.1.0');
});

test('categorizeSubject maps Conventional Commits and ignores merge commits', () => {
  assert.equal(categorizeSubject('Merge pull request #12 from branch', 'v2.0.0'), null);
  assert.deepEqual(
    categorizeSubject('feat(ui): add per-monitor DPI scaling (v2.0.0)', 'v2.0.0'),
    { section: 'Features', line: '- **ui:** Add per-monitor DPI scaling' }
  );
  assert.deepEqual(
    categorizeSubject('fix: avoid stale PID termination', 'v2.0.0'),
    { section: 'Bug Fixes', line: '- Avoid stale PID termination' }
  );
  assert.deepEqual(
    categorizeSubject('perf(pdh): reuse counter query buffer', 'v2.0.0'),
    { section: 'Improvements', line: '- **pdh:** Reuse counter query buffer' }
  );
  assert.deepEqual(
    categorizeSubject('docs: update release workflow', 'v2.0.0'),
    { section: 'Maintenance', line: '- Update release workflow' }
  );
});

test('compareSemver orders stable and prerelease versions properly', () => {
  const p = (major, minor, patch, pre = []) => ({ major, minor, patch, pre });
  assert.ok(compareSemver(p(2, 0, 0, ['rc', 1]), p(2, 0, 0)) < 0);
  assert.ok(compareSemver(p(2, 0, 1), p(2, 0, 0)) > 0);
  assert.equal(compareSemver(p(2, 0, 0), p(2, 0, 0)), 0);
});
