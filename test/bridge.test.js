'use strict';
const { test } = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const vm = require('node:vm');

function bridge(installed) {
  const calls = [];
  const handlers = {};
  const elements = { drop: {}, setup: { hidden: true }, setupMessage: {}, setupButton: {} };
  const host = {
    core: { async invoke(command, { request }) {
      assert.equal(command, 'dispatch');
      calls.push(request.op);
      if (request.op === 'ready') return { ready: installed, mb: 92, files: ['initial.mp4'] };
      if (request.op === 'setup') return { ready: true, files: [] };
      if (request.op === 'add') return request.arg.map((path) => ({ needsSetup: path.endsWith('.mkv') }));
      if (request.op === 'thumbnail') throw new Error('unreadable');
      return request.arg;
    } },
    event: { async listen(name, fn) { handlers[name] = fn; } },
  };
  const window = { __TAURI__: host, dispatchEvent() {} };
  const context = { window, draggingOut: false, document: { getElementById: (id) => elements[id] },
    CustomEvent: class {} };
  vm.runInNewContext(fs.readFileSync(require.resolve('../src/tauri-bridge'), 'utf8'), context);
  return { calls, handlers, elements, context, api: window.shrink };
}

test('offline start uses local tools and accepts native OS paths', async () => {
  const { calls, handlers, elements, context, api } = bridge(true);
  const seen = [];
  await api.onOpen((paths) => seen.push(...paths));
  assert.deepEqual(calls, ['ready']);
  assert.equal(elements.drop.disabled, false);
  assert.equal(elements.setup.hidden, true);
  handlers['tauri://drag-drop']({ payload: { paths: ['/local/file name.mp4'] } });
  context.draggingOut = true;
  handlers['tauri://drag-drop']({ payload: { paths: ['ignore.mp4'] } });
  assert.deepEqual(seen, ['initial.mp4', '/local/file name.mp4']);
  const failed = await api.thumbnail(1);
  assert.equal(failed.ok, false);
  assert.match(failed.error, /unreadable/);
});

test('missing tools wait for consent and preserve files dropped during setup', async () => {
  const { calls, handlers, elements, api } = bridge(false);
  const seen = [];
  await api.onOpen((paths) => seen.push(...paths));
  assert.deepEqual(calls, ['ready']);
  assert.equal(elements.setup.hidden, false);
  assert.match(elements.setupMessage.textContent, /92 MB.*SHA-256/);
  handlers['tauri://drag-drop']({ payload: { paths: ['queued.mp4'] } });
  assert.deepEqual(seen, []);
  await elements.setupButton.onclick();
  assert.deepEqual(calls, ['ready', 'setup']);
  assert.deepEqual(seen, ['initial.mp4', 'queued.mp4']);
  assert.equal(elements.setup.hidden, true);
});

test('native mode offers setup only on demand and retries only rejected inputs', async () => {
  const { calls, handlers, elements, api } = bridge(true);
  const seen = [];
  await api.onOpen((paths) => seen.push(...paths));
  await api.add(['supported.mp4']);
  assert.equal(elements.setup.hidden, true);
  await api.add(['supported.mp4', 'other.mkv']);
  assert.equal(elements.setup.hidden, false);
  assert.match(elements.setupMessage.textContent, /FFmpeg.*92 MB.*SHA-256/);
  assert.deepEqual(calls, ['ready', 'add', 'add']);
  await elements.setupButton.onclick();
  assert.deepEqual(seen, ['initial.mp4', 'other.mkv']);
  assert.equal(elements.setup.hidden, true);
  await api.onEvent(() => {});
  handlers.batch({ payload: { type: 'error', needsSetup: true } });
  assert.equal(elements.setup.hidden, false);
});
