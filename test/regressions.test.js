'use strict';
const { test } = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const vm = require('node:vm');
const { execFileSync } = require('node:child_process');
const root = path.resolve(__dirname, '..');

test('a second pass does not assume the previous file was too big', () => {
  const renderer = fs.readFileSync(path.join(root, 'src/renderer.js'), 'utf8');
  const registration = renderer.match(/shrink\.onEvent\([\s\S]*?\n\}\);/)[0];
  const text = {};
  const bar = {firstElementChild: {style: {}}};
  let progress;
  vm.runInNewContext(registration, {
    items: [{id: 1, row: {querySelector: () => bar}}],
    $: id => id === 'progText' ? text : bar.firstElementChild,
    shrink: {onEvent: callback => { progress = callback; }}
  });
  const event = {type: 'progress', id: 1, index: 1, total: 1, left: null, fraction: 0.1};
  progress({...event, attempt: 1});
  assert.doesNotMatch(text.textContent, /attempt|again/i);
  progress({...event, attempt: 2});
  assert.doesNotMatch(text.textContent, /too big|too large/i);
  assert.match(text.textContent, /attempt 2/i);
});

test('a larger clean copy shows its size increase without claiming savings', () => {
  const renderer = fs.readFileSync(path.join(root, 'src/renderer.js'), 'utf8');
  const sizes = renderer.match(/function sizes\([\s\S]*?\n\}/)[0];
  const mb = renderer.match(/const mb = [\s\S]*?\n\};/)[0];
  const change = renderer.match(/const change = .*;/)[0];
  const fields = {before: {}, after: {}, saved: {}, bar: {style: {}}};
  const render = vm.runInNewContext([mb, change, sizes, 'sizes'].join('\n'), {$: id => fields[id]});
  render(9000000, 9004000);
  assert.match(fields.saved.textContent, /^\+4 KB$/);
  render(9000000, 9000000);
  assert.equal(fields.saved.textContent, '');
  render(9000000, 4500000);
  assert.match(fields.saved.textContent, /−50%/);
});

test('relative links in Markdown and HTML point to published files', () => {
  const files = new Set(execFileSync('git', ['ls-files', '-z'], {cwd: root, encoding: 'utf8'}).split('\0').filter(Boolean));
  const missing = [];
  for (const file of files) {
    if (!/\.(md|html)$/i.test(file)) continue;
    const source = fs.readFileSync(path.join(root, file), 'utf8')
      .replace(/<!--[\s\S]*?-->|^```[\s\S]*?^```/gm, '');
    const links = [...source.matchAll(/<[^>]*?\b(?:href|src)\s*=\s*(?:"([^"]+)"|'([^']+)'|([^>\s]+))/gi)];
    if (/\.md$/i.test(file)) {
      links.push(...source.matchAll(/(?:\]\(\s*|^\s*\[[^\]]+\]:\s*)(?:<([^>]+)>|((?:[^\s()]|\([^)]*\))+))/gm));
    }
    for (const match of links) {
      const url = match.slice(1).find(Boolean);
      if (/^(?:[a-z][\w+.-]*:|\/\/|#|\?)/i.test(url)) continue;
      const name = decodeURIComponent(url.split(/[?#]/)[0]);
      const target = path.posix.normalize(name.startsWith('/') ? name.slice(1) : path.posix.join(path.posix.dirname(file), name));
      const exists = key => files.has(key) && fs.existsSync(path.join(root, key));
      if (!exists(target) && !exists(path.posix.join(target, 'index.html'))) missing.push(file + ' → ' + url);
    }
  }
  assert.deepEqual(missing, []);
});
