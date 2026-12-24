// SPDX-License-Identifier: MIT OR Apache-2.0
// Run after assembling both installers. Outputs are safe to publish as release assets.
import { createHash } from 'node:crypto';
import { readFileSync, readdirSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';

const [directory, tag] = process.argv.slice(2);
const { version } = JSON.parse(readFileSync(new URL('../ui/package.json', import.meta.url), 'utf8'));
if (!directory || !/^\d+\.\d+\.\d+(?:-[\w.-]+)?$/.test(version) || ![version, 'v' + version].includes(tag)) {
  throw new Error('Usage: node scripts/release-manifest.mjs <assets-directory> <matching release tag>');
}
const project = process.env.GITHUB_REPOSITORY || 'tiant-gh/DeepCut';
const root = 'https://github.com/' + project;
const release = root + '/releases/download/' + tag + '/';
const name = 'DeepCut-' + version;
const sums = [];
function asset(filename) {
  const data = readFileSync(join(directory, filename));
  if (!data.length) throw new Error('Empty release asset: ' + filename);
  const sha256 = createHash('sha256').update(data).digest('hex');
  sums.push(sha256 + '  ' + filename + '\n');
  return { filename, url: release + filename, bytes: data.length, sha256 };
}
const manifest = {
  schemaVersion: 1,
  name: 'DeepCut',
  version,
  tag,
  instructions: root + '/blob/' + tag + '/INSTALL.md',
  installers: [
    {
      os: 'windows', architectures: ['x64'], minimumVersion: '10',
      type: 'nsis', scope: 'currentUser', executable: 'DeepCut.exe',
      signing: 'unsigned', ...asset(name + '-Windows-x64-Setup.exe'),
    },
    {
      os: 'macos', architectures: ['arm64', 'x64'], minimumVersion: '12.0',
      type: 'dmg', bundle: 'DeepCut.app', bundleIdentifier: 'local.drift.player',
      signing: 'ad-hoc', notarized: false, ...asset(name + '-macOS-universal.dmg'),
    },
  ],
};
const sources = readdirSync(directory).filter(file => /^ffmpeg-[\d.]+\.tar\.xz$/.test(file));
if (sources.length !== 1) throw new Error('Expected exactly one FFmpeg source archive');
asset(sources[0]);
writeFileSync(join(directory, 'install.json'), JSON.stringify(manifest, null, 2) + '\n');
asset('install.json');
writeFileSync(join(directory, 'SHA256SUMS.txt'), sums.join(''));
