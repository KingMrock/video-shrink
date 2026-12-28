'use strict';
/* global shrink */
const $ = (id) => document.getElementById(id);
const picked = (name) => document.querySelector(`input[name=${name}]:checked`).value;
const LADDER = [2160, 1440, 1080, 720, 540, 480, 360, 240];
const GIF_LADDER = [720, 640, 540, 480, 360, 270, 240, 180];
const CODEC_NAMES = { h264: 'H.264', hevc: 'H.265', h265: 'H.265', av1: 'AV1', vp9: 'VP9', gif: 'GIF', prores: 'ProRes', mpeg4: 'MPEG-4' };
const LOOKS = { good: 'should look good', ok: 'slightly soft', soft: 'noticeably soft', blocky: 'will look blocky' };
const items = []; // { id, info, row, state, plan, result }; state: idle, waiting, working, done
let state = 'idle'; // idle, working, done
let usedOpts = null;
let planRun = 0;
const wasAuto = { res: true, fps: true }; // Auto exists for size limits only; it comes back with them
let hardware = null;

const mb = (bytes) => {
  const n = bytes / 1e6;
  return n >= 1000 ? `${(n / 1000).toFixed(2)} GB` : `${n >= 100 ? n.toFixed(0) : n.toFixed(1)} MB`;
};
const limitText = (bytes) => `${Number((bytes / 1e6).toFixed(1))} MB`;
const clock = (s) => {
  const t = Math.round(s);
  const two = (n) => String(n).padStart(2, '0');
  return t >= 3600 ? `${Math.floor(t / 3600)}:${two(Math.floor(t / 60) % 60)}:${two(t % 60)}` : `${Math.floor(t / 60)}:${two(t % 60)}`;
};
const took = (s) => (s < 60 ? `${s.toFixed(1)} s` : clock(s));
const fpsText = (n) => `${Number(n.toFixed(2))} fps`;
const change = (from, to) => `${to <= from ? '−' : '+'}${Math.abs(Math.round((1 - to / from) * 100))}%`;
const count = (n) => (n === 1 ? 'video' : `${n} videos`);
const sum = (list, fn) => list.reduce((a, x) => a + fn(x), 0);
const shortSide = (info) => Math.min(info.width, info.height);

// "1:23", "83" or "1:02:03.5" to seconds; empty is null, nonsense is NaN.
function seconds(text) {
  const t = text.trim();
  if (!t) return null;
  if (!/^(\d+:){0,2}\d+([.,]\d+)?$/.test(t)) return NaN;
  return t.replace(',', '.').split(':').reduce((a, x) => a * 60 + Number(x), 0);
}

function showError(text) {
  $('error').textContent = text || '';
  $('error').hidden = !text;
}

function fill(select, options, keep) {
  select.replaceChildren(...options.map(([value, label]) => new Option(label, value)));
  if (options.some(([value]) => value === keep)) select.value = keep;
}

function options() {
  const mode = picked('mode');
  const isGif = mode === 'gif';
  const target = picked(isGif ? 'gifTarget' : 'target');
  const customVal = Number($(isGif ? 'gifCustom' : 'custom').value);
  const one = items.length === 1;
  return {
    mode,
    targetBytes: (target === 'custom' ? customVal : Number(target)) * 1e6,
    quality: picked('quality'),
    res: $('res').value,
    fps: $('fps').value,
    codec: isGif ? 'gif' : $('codec').value,
    container: isGif ? 'gif' : $('container').value,
    audio: isGif ? 'none' : $('audio').value,
    gpu: !isGif && $('gpu').checked,
    start: one ? seconds($('start').value) : null,
    end: one ? seconds($('end').value) : null,
  };
}

function updateSummary() {
  const mode = picked('mode');
  const isGif = mode === 'gif';
  const parts = [];
  if (items.length === 1) {
    const s = $('start').value.trim();
    const e = $('end').value.trim();
    if (s || e) parts.push(`Trim ${s || '0:00'}–${e || $('end').placeholder || 'end'}`);
  }
  const res = $('res').value;
  if (res === 'auto') parts.push('Auto');
  else if (res && res !== 'source') parts.push(`${res}p`);
  const fps = $('fps').value;
  if (fps && fps !== 'auto' && fps !== 'source') parts.push(`${fps} fps`);
  if (isGif) {
    parts.push('GIF palette');
  } else {
    parts.push(CODEC_NAMES[$('codec').value] || $('codec').value);
    if ($('audio').value === 'none') parts.push('Muted');
    if (hardware && $('gpu').checked) parts.push('GPU');
  }
  if ($('autoCopy').checked) parts.push('Auto-copy');
  $('optsSummary').textContent = parts.filter(Boolean).join(' · ');
}

function setState(next) {
  state = next;
  for (const id of ['idle', 'working', 'done']) $(id).hidden = id !== state;
  $('form').hidden = state !== 'idle';
  $('clear').hidden = state !== 'idle';
  for (const v of items) v.row.querySelector('.remove').hidden = state === 'working';
}

function about(info) {
  return [mb(info.bytes), `${info.width}×${info.height}`, fpsText(info.fps), clock(info.duration), CODEC_NAMES[info.codec] || info.codec,
    info.hdr && 'HDR', info.audioIndex === null && 'no sound'].filter(Boolean).join(', ');
}

function note(v, text, kind = '') {
  const el = v.row.querySelector('.note');
  el.textContent = text;
  el.className = `note ${kind}`;
}

async function add(files) {
  if (!files?.length) return;
  showError('');
  const r = await shrink.add(files);
  if (!r.ok) { showError(r.error); return; }
  const bad = [];
  for (const { id, info, name, error } of r.value) {
    if (error) { bad.push(`${name}: ${error}`); continue; }
    const row = $('row').content.firstElementChild.cloneNode(true);
    const v = { id, info, row, state: 'idle', plan: null, result: null };
    row.querySelector('strong').textContent = info.name;
    row.querySelector('strong').title = info.file;
    row.querySelector('.about').textContent = about(info);
    row.querySelector('.remove').onclick = () => remove([v]);
    row.querySelector('.copyOne').onclick = (e) => copy([v], e.currentTarget, 'Copy');
    row.ondragstart = (e) => {
      e.preventDefault();
      if (v.result) { draggingOut = true; shrink.dragOut([v.id]); }
    };
    items.push(v);
    $('list').append(row);
    shrink.thumbnail(id).then((t) => { if (t.ok) row.querySelector('img').src = t.value; });
    if (state === 'working' && (await shrink.enqueue(id)).value) {
      v.state = 'waiting';
      note(v, 'Waiting');
    }
  }
  if (items.length) {
    $('drop').hidden = true;
    $('main').hidden = false;
    showError(bad.join('\n'));
    if (state !== 'working') { setState('idle'); listChanged(); } else setState('working');
  } else {
    $('dropText').textContent = bad.length === 1 ? bad[0] : 'None of these files could be read as a video.';
    $('drop').classList.add('bad');
  }
}

function remove(list) {
  shrink.remove(list.map((v) => v.id));
  for (const v of list) {
    v.row.remove();
    items.splice(items.indexOf(v), 1);
  }
  showError('');
  setState('idle');
  if (items.length) { listChanged(); return; }
  $('main').hidden = true;
  $('drop').hidden = false;
  $('drop').classList.remove('bad');
  $('dropText').textContent = 'or click to choose them';
  $('start').value = '';
  $('end').value = '';
}

// The choices depend on what is in the list.
function listChanged() {
  const one = items.length === 1;
  $('startRow').hidden = !one;
  $('endRow').hidden = !one;
  if (one) $('end').placeholder = clock(items[0].info.duration);
  $('list').classList.toggle('many', !one);
  fillAuto();
  refresh();
}

// Resolutions and frame rates that make sense for this list.
function fillAuto() {
  const mode = picked('mode');
  const isGif = mode === 'gif';
  const hasAutoMode = mode === 'size' || isGif;
  const one = items.length === 1;
  const height = Math.max(...items.map((v) => shortSide(v.info)));
  const rate = Math.max(...items.map((v) => v.info.fps));
  const resLadder = isGif ? GIF_LADDER : LADDER;
  const fpsLadder = isGif ? [24, 15, 12, 10, 8] : [60, 30, 24, 15];
  const lists = {
    res: isGif
      ? resLadder.filter((x) => x <= height).map((x) => [String(x), `${x}p`])
      : [['source', one ? `Same (${height}p)` : 'Same as each video'],
        ...resLadder.filter((x) => x < height).map((x) => [String(x), `${x}p`])],
    fps: isGif
      ? fpsLadder.filter((x) => x <= rate + 0.1).map((x) => [String(x), `${x} fps`])
      : [['source', one ? `Same (${fpsText(rate)})` : 'Same as each video'],
        ...fpsLadder.filter((x) => x < rate - 0.1).map((x) => [String(x), `${x} fps`])],
  };
  for (const [id, list] of Object.entries(lists)) {
    const select = $(id);
    const had = [...select.options].some((o) => o.value === 'auto');
    if (had) wasAuto[id] = select.value === 'auto';
    if (hasAutoMode) list.unshift(['auto', 'Auto (best for the size)']);
    fill(select, list, hasAutoMode && (!had || wasAuto[id]) ? 'auto' : select.value);
  }
}

// What will change, in one line: "1080p → 720p, 60 → 30 fps, slightly soft".
function preview({ info, plan: p }) {
  if (p.copy) return 'Already fits: copied as it is, without GPS and other tags';
  const [from, to] = [shortSide(info), Math.min(p.dim.width, p.dim.height)];
  const rate = (n) => Number(n.toFixed(2));
  const dims = from === to ? `${to}p` : `${from}p → ${to}p`;
  const fps = p.fps < info.fps - 0.01 ? `${rate(info.fps)} → ${rate(p.fps)} fps` : fpsText(p.fps);
  if (p.codec === 'gif') return `Animated GIF: ${dims}, ${fps}, ${LOOKS[p.look]}`;
  return [dims, fps, LOOKS[p.look]].join(', ');
}

let lastMode = 'size';
async function refresh() {
  if (!items.length || state === 'working') return;
  const mode = picked('mode');
  const bySize = mode === 'size';
  const isGif = mode === 'gif';
  $('byTarget').hidden = !bySize;
  $('byQuality').hidden = mode !== 'quality';
  $('byGif').hidden = !isGif;
  $('codecRow').hidden = isGif;
  $('containerRow').hidden = isGif;
  $('audioRow').hidden = isGif;
  if (mode !== lastMode) {
    lastMode = mode;
    fillAuto();
  }
  updateSummary();

  const run = ++planRun;
  const opts = options();
  const plans = await shrink.plan({ ids: items.map((v) => v.id), opts });
  if (run !== planRun || state !== 'idle') return;
  if (!plans.ok) { showError(plans.error); return; }

  const badTime = [opts.start, opts.end].some(Number.isNaN);
  items.forEach((v, i) => {
    v.plan = plans.value[i];
    v.state = 'idle';
    v.result = null;
    v.row.draggable = false;
    v.row.querySelector('.copyOne').hidden = true;
    v.row.querySelector('.bar').hidden = true;
    const p = v.plan;
    if (items.length === 1) note(v, '');
    else if (p.error) note(v, p.error, 'bad');
    else note(v, p.warning || (p.copy ? preview(v) : `≈ ${mb(p.estimate)}, ${preview(v)}`), p.warning ? 'bad' : '');
  });
  if (!isGif) {
    const { containers, container } = plans.value[0];
    fill($('container'), containers.map((c) => [c, c.toUpperCase()]), container);
  }

  const one = items.length === 1 ? items[0] : null;
  const todo = items.filter((v) => !v.plan.error);
  const copies = todo.length > 0 && todo.every((v) => v.plan.copy);
  if (isGif || copies || !todo.length) showHardware(null);
  else shrink.hardware(opts.codec).then((r) => {
    if (run === planRun) showHardware(r.ok ? r.value : null);
  });
  const hasLimit = bySize || isGif;
  const limit = hasLimit ? limitText(opts.targetBytes) : '';
  const before = sum(items, (v) => v.info.bytes);
  $('before').textContent = mb(before);
  $('go').disabled = badTime || !todo.length;
  if (isGif) $('go').textContent = `Make ${one ? 'GIF' : `${todo.length} GIFs`}${limit && opts.targetBytes > 0 ? ` under ${limit}${one ? '' : ' each'}` : ''}`;
  else if (copies) $('go').textContent = one ? 'Already fits: copy file' : `Already fit: copy ${todo.length} files`;
  else if (one?.plan.fitsAlready) $('go').textContent = 'Shrink anyway';
  else $('go').textContent = `Shrink${one ? '' : ` ${count(todo.length)}`}${limit && opts.targetBytes > 0 ? ` to under ${limit}${one ? '' : ' each'}` : ''}`;
  let text = '';
  let bad = false;
  if (badTime) { text = 'Write times like 1:23 or 83.'; bad = true; }
  else if (one?.plan.error || one?.plan.warning) { text = one.plan.error || one.plan.warning; bad = true; }
  else if (one) text = preview(one);
  else if (!todo.length) text = 'None of these videos can be made that small.';
  else if (hasLimit) text = `Each ${isGif ? 'GIF' : 'one'} will be under ${limit}.`;
  $('verdict').textContent = text;
  $('verdict').classList.toggle('bad', bad);
  if (badTime || !todo.length) { $('after').textContent = '?'; $('saved').textContent = ''; $('bar').style.width = '0'; return; }
  sizes(before, sum(items, (v) => (v.plan.estimate ?? v.info.bytes)), copies ? '' : '≈ ');
}

function showHardware(found) {
  hardware = found;
  $('gpuRow').hidden = !found;
  if (found) $('gpuText').textContent = found.kind === 'mf'
    ? 'Allow Windows to use hardware acceleration'
    : `Use the ${found.label} graphics chip (much faster)`;
  updateSummary();
}

function sizes(before, after, sign = '') {
  $('before').textContent = mb(before);
  $('after').textContent = sign + mb(after);
  const extra = after - before;
  $('saved').textContent = extra > 0 && extra < 1000000
    ? (extra < 1000 ? `+${extra} B` : `+${Math.round(extra / 1000)} KB`)
    : extra > 0 ? `+${mb(extra)}` : after < before * 0.995 ? change(before, after) : '';
  $('bar').style.width = `${Math.min(100, (after / before) * 100)}%`;
}

async function start() {
  if (state !== 'idle' || $('go').disabled) return;
  showError('');
  $('prog').style.width = '0';
  $('progText').textContent = 'Starting';
  usedOpts = options();
  const todo = items.filter((v) => !v.plan.error);
  for (const v of todo) {
    v.state = 'waiting';
    v.result = null;
    if (todo.length > 1) note(v, 'Waiting');
  }
  setState('working');
  const r = await shrink.start({ ids: todo.map((v) => v.id), opts: usedOpts });
  const made = items.filter((v) => v.result);
  const failed = items.find((v) => v.failed);
  if (made.length) { // also after Cancel: what is ready stays usable
    finish(made);
    // "Copy file" was the button, or Auto-copy is enabled: copy straight to clipboard and only confirm on success.
    if ($('autoCopy').checked || (made.length === todo.length && made.every((v) => v.result.plan.copy))) {
      const ok = await copy(made, $('copy'), copyLabel(made.length));
      if (ok && state === 'done') {
        const time = took(sum(made, (v) => v.result.seconds));
        const many = made.length > 1;
        const hasLimit = usedOpts.mode === 'size' || usedOpts.mode === 'gif';
        const limit = hasLimit ? `Under ${limitText(usedOpts.targetBytes)}${many ? ' each' : ''}, done` : 'Done';
        $('verdict').textContent = `${limit} in ${time}. Copied to clipboard: press Ctrl+V in a chat.`;
      }
    }
  } else { setState('idle'); await refresh(); }
  if (!r.ok) showError(r.error);
  else if (failed && !made.length) showError(failed.failed);
  for (const v of items) {
    if (v.state === 'waiting' || v.state === 'working') { v.state = 'idle'; note(v, 'Not shrunk'); v.row.querySelector('.bar').hidden = true; }
    v.failed = null;
  }
}

function finish(made) {
  setState('done');
  sizes(sum(made, (v) => v.info.bytes), sum(made, (v) => v.result.bytes));
  $('verdict').classList.remove('bad');
  const time = took(sum(made, (v) => v.result.seconds));
  const many = made.length > 1;
  const hasLimit = usedOpts.mode === 'size' || usedOpts.mode === 'gif';
  const limit = hasLimit ? `Under ${limitText(usedOpts.targetBytes)}${many ? ' each' : ''}, done` : 'Done';
  const paste = `Copy ${many ? 'them' : 'it'} and paste in a chat, or drag ${many ? 'them' : 'it'} from the list.`;
  $('verdict').textContent = `${limit} in ${time}. ${paste}`;
  $('copy').textContent = copyLabel(made.length);
  if (usedOpts.gpu && hardware && hardware.kind !== 'mf' && made.some((v) => !v.result.plan.gpu && !v.result.plan.copy)) {
    showError('The graphics chip could not be used for every video, so the processor did that work.');
  }
}
const copyLabel = (n) => (n === 1 ? 'Copy file' : `Copy ${n} files`);

shrink.onEvent((x) => {
  const v = items.find((y) => y.id === x.id);
  if (!v) return;
  const bar = v.row.querySelector('.bar');
  if (x.type === 'start') {
    v.state = 'working';
    bar.firstElementChild.style.width = '0';
    if (items.length > 1) bar.hidden = false;
    v.row.scrollIntoView({ block: 'nearest' });
  } else if (x.type === 'progress') {
    const pct = `${Math.floor(x.fraction * 100)}%`;
    bar.firstElementChild.style.width = pct;
    $('prog').style.width = `${((x.index - 1 + x.fraction) / x.total) * 100}%`;
    $('progText').textContent = [x.total > 1 && `${x.index} of ${x.total}`, pct, x.speed && `${x.speed.toFixed(1)}× speed`,
      x.left !== null && `${clock(x.left)} left${x.total > 1 ? ' for this one' : ''}`, x.attempt > 1 && `attempt ${x.attempt}`].filter(Boolean).join(', ');
    if (items.length > 1) note(v, `${pct} done`);
  } else if (x.type === 'done') {
    v.state = 'done';
    v.result = x;
    bar.hidden = true;
    v.row.draggable = true;
    v.row.querySelector('.copyOne').hidden = items.length === 1;
    const res = `${Math.min(x.plan.dim.width, x.plan.dim.height)}p`;
    const rate = `${Number(x.plan.fps.toFixed(2))} fps`;
    const engine = x.plan.codec === 'gif' ? 'GIF' : (x.plan.gpu || (CODEC_NAMES[x.plan.codec] || x.plan.codec));
    note(v, x.plan.copy ? `Already fitted: clean copy without GPS in ${took(x.seconds)}`
      : `${mb(x.before)} → ${mb(x.bytes)} (${change(x.before, x.bytes)}) · ${res} · ${rate} · ${engine} · no GPS · ${took(x.seconds)}`, 'good');
    v.row.querySelector('.note').title = x.file;
  } else {
    v.state = 'idle';
    bar.hidden = true;
    v.failed = x.error;
    note(v, x.error, 'bad');
  }
});

async function copy(list, button, label) {
  const r = await shrink.copyFiles(list.map((v) => v.id));
  if (!r.ok) { showError(r.error); return false; }
  if (r.value) button.textContent = 'Copied';
  else showError('Only the file path could be copied. Install xclip or wl-clipboard to copy the file itself.');
  setTimeout(() => { button.textContent = label; }, 2500);
  return Boolean(r.value);
}

shrink.onOpen(add);
const pick = async () => {
  const r = await shrink.pick();
  if (r.ok) add(r.value);
};
const made = () => items.filter((v) => v.result);
$('drop').onclick = pick;
$('add').onclick = pick;
$('clear').onclick = () => remove([...items]);
$('again').onclick = () => remove([...items]);
$('back').onclick = () => { showError(''); setState('idle'); refresh(); };
$('go').onclick = start;
$('cancel').onclick = () => { $('progText').textContent = 'Stopping'; shrink.cancel(); };
$('copy').onclick = () => copy(made(), $('copy'), copyLabel(made().length));
$('reveal').onclick = async () => {
  const r = await shrink.reveal(made()[0].id);
  if (!r.ok) showError(r.error);
};

// The choices are remembered for next time.
const REMEMBER = ['mode', 'target', 'gifTarget', 'quality'];
const remember = () => {
  localStorage.setItem('choices', JSON.stringify({
    gpu: $('gpu').checked, autoCopy: $('autoCopy').checked,
    custom: $('custom').value, gifCustom: $('gifCustom').value,
    ...Object.fromEntries(REMEMBER.map((n) => [n, picked(n)])),
  }));
};
try {
  const old = JSON.parse(localStorage.getItem('choices')) || {};
  for (const n of REMEMBER) {
    const el = document.querySelector(`input[name=${n}][value="${old[n]}"]`);
    if (el) el.checked = true;
  }
  if (old.gpu === false) $('gpu').checked = false;
  if (old.autoCopy === true) $('autoCopy').checked = true;
  if (Number(old.custom) > 0) $('custom').value = old.custom;
  if (Number(old.gifCustom) > 0) $('gifCustom').value = old.gifCustom;
} catch { /* first start */ }

$('form').addEventListener('input', () => {
  remember();
  refresh();
});
$('custom').onfocus = () => { document.querySelector('input[name=target][value=custom]').checked = true; remember(); refresh(); };
$('gifCustom').onfocus = () => { document.querySelector('input[name=gifTarget][value=custom]').checked = true; remember(); refresh(); };

// Drops. A file dragged out of the list must not load itself back.
let draggingOut = false;

const veil = (on) => {
  document.body.classList.toggle('dragging', on);
  $('veil').hidden = !on || $('main').hidden;
};
addEventListener('shrink-drag', ({ detail }) => veil(detail && !draggingOut));
addEventListener('mousemove', () => { draggingOut = false; });
