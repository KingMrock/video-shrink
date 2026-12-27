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
  assert.deepEqual(links.map((m) => m[2]), ['win-x64.msi', 'win-x64.zip', 'mac-arm64.dmg', 'mac-x64.dmg', 'linux-x64.AppImage'].map((f) => `VideoShrink-${version}-${f}`));
  assert.ok(links.every((m) => m[1] === version));
  assert.match(read('docs/index.html'), /data-os="windows" href="[^"]+\.msi"/, 'the big button offers the MSI installer');
  const inReadme = [...read('README.md').matchAll(/releases\/download\/v([\d.]+)\/([^)]+)\)/g)];
  assert.deepEqual(inReadme.map((m) => m[2]).sort(), links.map((m) => m[2]).sort());
  assert.ok(inReadme.every((m) => m[1] === version));
});

test('the Windows installer uses WiX MSI and bundles required notices', () => {
  const { bundle, build } = require('../src-tauri/tauri.conf.json');
  assert.equal(bundle.windows.wix.language, 'en-US');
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

test('every Discord size matches the free upload limit', () => {
  const app = read('src/index.html');
  const chips = [...app.matchAll(/name="target" value="(\d+)"( checked)?><span>([^<]+)<span>(\d+) MB/g)]
    .map(([, value, checked, name, label]) => ({ value, checked: Boolean(checked), name, label }));
  assert.deepEqual(chips.filter((c) => c.checked), [{ value: '20', checked: true, name: 'Discord', label: '20' }]);
  assert.ok(chips.every((c) => c.value === c.label));
  // Saved choices are restored by value, so two buttons with one value would pick the wrong one.
  assert.equal(new Set(chips.map((c) => c.value)).size, chips.length);
  // Version 1.1.0 saved 10 for Discord. No button may claim it, so those users get the new default.
  assert.ok(!chips.some((c) => c.value === '10'));
  assert.match(read('docs/mobile/index.html'), /data-mb="20" aria-pressed="true">Discord<span>20 MB</);
  // The phone tool must start from the selected button, never from its own copy of the number.
  assert.match(read('docs/mobile/app.js'), /^let limit = Number\(\$\('#presets \[aria-pressed="true"\]'\)\.dataset\.mb\)/m);
  assert.match(read('README.md'), /\| Discord \| 20 MB \|/);
});
