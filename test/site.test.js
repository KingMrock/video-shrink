'use strict';
// The download page offers the right file, and every link matches what the build makes.
const { test } = require('node:test');
const assert = require('node:assert/strict');
const fs = require('fs');
const path = require('path');
const { detect } = require('../docs/os');

const root = path.join(__dirname, '..');
const read = (f) => fs.readFileSync(path.join(root, f), 'utf8');
const { version } = require('../src-tauri/tauri.conf.json');

test('the page recognises the visitor\'s system', () => {
  const mac = 'Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/605.1.15 Version/19.0 Safari/605.1.15';
  assert.equal(detect({ userAgent: 'Mozilla/5.0 (Windows NT 10.0; Win64; x64) Chrome/150.0.0.0', platform: 'Win32' }), 'windows');
  assert.equal(detect({ userAgent: mac, platform: 'MacIntel', maxTouchPoints: 0 }), 'mac');
  assert.equal(detect({ userAgent: mac, platform: 'MacIntel', maxTouchPoints: 5 }), 'phone'); // iPad
  assert.equal(detect({ userAgent: 'Mozilla/5.0 (X11; Linux x86_64; rv:140.0) Gecko/20100101 Firefox/140.0', platform: 'Linux x86_64' }), 'linux');
  assert.equal(detect({ userAgent: 'Mozilla/5.0 (Linux; Android 16; Pixel 9) Chrome/150.0.0.0 Mobile', platform: 'Linux armv8l', maxTouchPoints: 5 }), 'phone');
  assert.equal(detect({ userAgent: 'Mozilla/5.0 (iPhone; CPU iPhone OS 19_0 like Mac OS X)', platform: 'iPhone' }), 'phone');
  assert.equal(detect({ userAgent: 'Mozilla/5.0 (X11; CrOS x86_64 15000.0.0) Chrome/150.0.0.0', platform: 'Linux x86_64' }), 'other');
});

test('download links name the files of this version', () => {
  const links = [...read('docs/index.html').matchAll(/releases\/download\/v([\d.]+)\/([^"]+)"/g)];
  assert.deepEqual(links.map((m) => m[2]), ['win-x64-setup.exe', 'win-x64.zip', 'mac-arm64.dmg', 'mac-x64.dmg', 'linux-x64.AppImage'].map((f) => `VideoShrink-${version}-${f}`));
  assert.ok(links.every((m) => m[1] === version));
  assert.match(read('docs/index.html'), /data-os="windows" href="[^"]+-setup\.exe"/, 'the big button offers the installer');
  const inReadme = [...read('README.md').matchAll(/releases\/download\/v([\d.]+)\/([^)]+)\)/g)];
  assert.deepEqual(inReadme.map((m) => m[2]).sort(), links.map((m) => m[2]).sort());
  assert.ok(inReadme.every((m) => m[1] === version));
});

test('the Windows installer needs no administrator and no questions', () => {
  const { bundle, build } = require('../src-tauri/tauri.conf.json');
  assert.equal(bundle.windows.nsis.installMode, 'currentUser');
  const hooks = read('src-tauri/' + bundle.windows.nsis.installerHooks);
  assert.match(hooks, /StrCpy [$]PassiveMode 1/);
  assert.match(hooks, /NSIS_HOOK_POSTINSTALL/);
  assert.equal(build.frontendDist, '../src');
  assert.deepEqual(Object.values(bundle.resources).sort(), ['LICENSE', 'THIRD_PARTY_NOTICES.txt', 'licenses/GPL-3.0.txt']);
});

test('the page loads nothing from other sites', () => {
  for (const m of read('docs/index.html').matchAll(/<(?:script|img|link)[^>]*(?:src|href)="([^"]+)"/g)) {
    assert.ok(!/^(https?:)?\/\//.test(m[1]), m[1]);
    assert.ok(fs.existsSync(path.join(root, 'docs', m[1])), `${m[1]} is missing`);
  }
  assert.ok(!/url\(|@import/.test(read('docs/style.css')));
});

test('nothing public names a private folder', () => {
  const names = require('node:child_process').execFileSync('git', ['ls-files', '-cz', '--others', '--exclude-standard'], {cwd: root, encoding:'utf8'}).split('\0').filter(Boolean);
  const secret = new RegExp(['users[\\\\/]+m', 'rock|pc_', 'custom|ai', 'videos'].join(''), 'i');
  for (const f of names) {
    const file = path.join(root, f);
    if (fs.existsSync(file)) assert.ok(!secret.test(fs.readFileSync(file, 'latin1')), f);
  }
});
