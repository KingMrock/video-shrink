import { shrink } from './engine.js';

const $ = selector => document.querySelector(selector);
const files = [], urls = [];
let limit = Number($('#presets [aria-pressed="true"]').dataset.mb), controller, installPrompt;
const mb = bytes => (bytes / 1e6).toLocaleString('en', { maximumFractionDigits: bytes < 1e6 ? 3 : 2 }) + ' MB';

function message(text = '') {
  $('#message').textContent = text;
  $('#message').hidden = !text;
}

function view(state) {
  for (const id of ['setup', 'working', 'done']) $('#' + id).hidden = id !== state;
  const locked = state !== 'setup';
  $('#source').classList.toggle('locked', locked);
  $('#picker').disabled = locked;
  if (!locked) refresh();
}

function refresh() {
  $('#source').classList.toggle('loaded', !!files.length);
  $('#pick-label').textContent = files.length ? 'Add videos' : 'Pick videos';
  $('#pick-note').textContent = 'Runs on your phone · Videos never leave your device';
  $('#go span').textContent = files.length > 1 ? 'Shrink ' + files.length + ' videos' : 'Shrink';
  $('#queue').replaceChildren(...files.map((file, i) => {
    const row = document.createElement('li');
    row.innerHTML = '<svg aria-hidden="true"><use href="#film"/></svg><div><span></span><small></small></div><button><svg aria-hidden="true"><use href="#cross"/></svg></button>';
    row.querySelector('span').textContent = file.name;
    row.querySelector('small').textContent = mb(file.size);
    const remove = row.querySelector('button');
    remove.setAttribute('aria-label', 'Remove ' + file.name);
    remove.onclick = () => { files.splice(i, 1); refresh(); };
    return row;
  }));
}

function add(list) {
  if ($('#setup').hidden) return;
  message();
  for (const file of list) {
    if (files.length === 10) { message('Choose up to 10 videos at a time.'); break; }
    files.push(file);
  }
  refresh();
}

$('#picker').onclick = () => $('#files').click();
$('#files').onchange = e => { add(e.target.files); e.target.value = ''; };
document.ondragover = e => {
  e.preventDefault();
  if (!$('#setup').hidden) $('#source').classList.add('dragging');
};
document.ondragleave = () => $('#source').classList.remove('dragging');
document.ondrop = e => {
  e.preventDefault();
  $('#source').classList.remove('dragging');
  add(e.dataTransfer.files);
};

for (const button of document.querySelectorAll('#presets button')) {
  button.onclick = () => {
    limit = Number(button.dataset.mb) || 0;
    for (const other of document.querySelectorAll('#presets button')) {
      other.setAttribute('aria-pressed', String(other === button));
    }
    $('#custom').hidden = !limit;
    $('#custom-box').hidden = !!limit;
    if (!limit) { $('#mb').focus(); $('#mb').select(); }
    message();
  };
}

function showResult(file, result, error) {
  const item = $('#result').content.firstElementChild.cloneNode(true);
  const title = item.querySelector('h3');
  title.textContent = file.name;
  title.hidden = files.length === 1;
  if (error) {
    const reason = document.createElement('p');
    reason.className = 'error';
    reason.textContent = error.message || 'Could not read the file. Try another camera MP4 or MOV.';
    item.replaceChildren(title, reason);
  } else {
    const { blob, width, height, fps, attempts, audio } = result;
    const name = file.name.replace(/\.[^.]*$/, '') + '-small.mp4';
    const output = new File([blob], name, { type: blob.type });
    const data = { files: [output] };
    const download = item.querySelector('.download'), share = item.querySelector('.share');
    download.href = URL.createObjectURL(output);
    urls.push(download.href);
    download.download = name;
    item.querySelector('.sizes span').textContent = mb(file.size);
    item.querySelector('.sizes strong').textContent = mb(blob.size);
    item.querySelector('.bar div').style.width = Math.min(100, 100 * blob.size / file.size) + '%';
    item.querySelector('.format').textContent = ['MP4', width + ' × ' + height, Math.round(fps) + ' fps',
      audio ? 'AAC' : 'Silent', attempts ? '' : 'No re-encode'].filter(Boolean).join(' · ');
    if (navigator.share && navigator.canShare?.(data)) {
      share.onclick = async () => {
        try { await navigator.share(data); }
        catch (e) {
          if (e.name !== 'AbortError') message('Sharing is unavailable. Use Download MP4 instead.');
        }
      };
    } else {
      share.hidden = true;
      download.classList.add('primary');
    }
  }
  $('#results').append(item);
}

function reportProgress() {
  let pass = 0, start = performance.now();
  return ({ stage, fraction, attempt }) => {
    const now = performance.now();
    if (attempt !== pass) { start = now; pass = attempt; }
    const label = stage + (pass > 1 ? ' · Pass ' + pass : '');
    if ($('#stage').textContent !== label) $('#stage').textContent = label;
    $('#percent').textContent = Math.floor(fraction * 100) + '%';
    $('#progress').value = fraction;
    const remaining = Math.ceil((now - start) / 1000 * (1 - fraction) / fraction);
    $('#eta').textContent = fraction > 0.05 && now - start > 450
      ? (remaining > 60 ? '~' + Math.ceil(remaining / 60) + ' min left' : '~' + remaining + ' s left')
      : 'Estimating…';
  };
}

$('#go').onclick = async () => {
  if (controller) return;
  if (!files.length) { $('#files').click(); return; }
  const size = limit || $('#mb').valueAsNumber;
  if (!(size >= 0.1 && size <= 2000)) {
    message('Choose a limit between 0.1 and 2,000 MB.');
    $('#mb').focus();
    return;
  }
  message();
  controller = new AbortController();
  const options = { maxBytes: Math.floor(size * 1e6), mute: $('#mute').checked,
    resolution: Number($('#resolution').value), fps: Number($('#fps').value), signal: controller.signal };
  view('working');
  $('#cancel').focus({ preventScroll: true });
  window.scrollTo(0, 0);
  let succeeded = 0, processed = 0;
  try {
    for (const file of files) {
      $('#pick-label').textContent = file.name;
      $('#pick-note').textContent = mb(file.size);
      $('#position').textContent = (processed + 1) + ' of ' + files.length;
      $('#target').textContent = mb(file.size) + ' → ' + size + ' MB limit';
      try {
        const result = await shrink(file, { ...options, onProgress: reportProgress() });
        options.signal.throwIfAborted();
        showResult(file, result);
        succeeded++;
      } catch (e) {
        if (options.signal.aborted) { message('Cancelled.'); break; }
        if (files.length === 1) { message(e.message || 'Could not read this file. Try another MP4 or MOV.'); break; }
        showResult(file, null, e);
      }
      processed++;
    }
  } finally {
    controller = null;
    if (processed) {
      if (files.length > 1) {
        $('#pick-label').textContent = succeeded + ' of ' + files.length + ' ready';
        $('#pick-note').textContent = size + ' MB limit per video';
      }
      $('#outcome').textContent = succeeded ? 'Ready to share' : 'Couldn’t shrink these videos';
      view('done');
    } else view('setup');
  }
};
$('#cancel').onclick = () => controller?.abort();
$('#again').onclick = () => {
  for (const url of urls.splice(0)) URL.revokeObjectURL(url);
  $('#results').replaceChildren();
  files.length = 0;
  view('setup');
  message();
  $('#picker').focus();
};

window.addEventListener('beforeinstallprompt', e => { e.preventDefault(); installPrompt = e; });
window.addEventListener('appinstalled', () => { $('#install').hidden = true; });
$('#install').hidden = matchMedia('(display-mode: standalone)').matches || !!navigator.standalone;
$('#install').onclick = async () => {
  if (!installPrompt) return $('dialog').showModal();
  const request = installPrompt;
  installPrompt = null;
  await request.prompt();
};
if ('serviceWorker' in navigator) {
  navigator.serviceWorker.register('./sw.js').then(() => navigator.serviceWorker.ready)
    .then(() => { $('#offline').hidden = false; })
    .catch(() => { $('#offline').textContent = 'Online only'; $('#offline').hidden = false; });
}
