'use strict';
// Keep the renderer independent of the window host. Only native drops supply file paths.
(() => {
  const { core, event } = window.__TAURI__;
  const call = (op) => async (arg) => {
    try { return { ok: true, value: await core.invoke('dispatch', { request: { op, arg } }) }; }
    catch (error) { return { ok: false, error: String(error) }; }
  };
  const ops = ['pick', 'add', 'remove', 'thumbnail', 'plan', 'hardware', 'start', 'enqueue',
    'cancel', 'reveal', 'copyFiles', 'dragOut'];
  let ready = false;
  const waiting = [];
  const setup = document.getElementById('setup');
  const message = document.getElementById('setupMessage');
  const button = document.getElementById('setupButton');
  const drop = document.getElementById('drop');
  drop.disabled = true;
  window.shrink = {
    ...Object.fromEntries(ops.map((op) => [op, call(op)])),
    pathOf: (file) => typeof file === 'string' ? file : '',
    onEvent: (fn) => event.listen('batch', ({ payload }) => fn(payload)),
    async onOpen(fn) {
      const open = (paths) => ready ? fn(paths) : waiting.push(...paths);
      const veil = (active) => window.dispatchEvent(new CustomEvent('shrink-drag', { detail: active }));
      await Promise.all([
        event.listen('open', ({ payload }) => open(payload)),
        event.listen('tauri://drag-enter', () => veil(true)),
        event.listen('tauri://drag-leave', () => veil(false)),
        event.listen('tauri://drag-drop', ({ payload }) => {
          veil(false);
          if (!draggingOut) open(payload.paths);
          draggingOut = false;
        }),
      ]);
      async function init(op) {
        button.disabled = true;
        if (op === 'setup') message.textContent = 'Downloading and verifying the video engine…';
        const result = await call(op)();
        if (result.ok) {
          const { files, mb } = result.value;
          waiting.push(...files);
          if (result.value.ready) {
            ready = true;
            setup.hidden = true;
            drop.disabled = false;
            if (waiting.length) fn(waiting.splice(0));
            return;
          }
          message.textContent = `One-time video engine setup (~${mb} MB, SHA-256 verified). Offline after setup.`;
        } else {
          message.textContent = result.error;
          button.textContent = 'Retry setup';
        }
        setup.hidden = false;
        button.disabled = false;
      }
      button.onclick = () => init('setup');
      await init('ready');
    },
  };
})();
