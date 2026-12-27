'use strict';
// Puts the visitor's own system on the big button. Without JavaScript, the button opens the release page.
(function (root) {
  const ABOUT = {
    windows: 'Download for Windows',
    mac: 'Download for Mac (Apple chip)',
    linux: 'Download for Linux',
  };
  function detect({ userAgent = '', platform = '', maxTouchPoints = 0 }) {
    if (/Android|iPhone|iPad|iPod|Mobile/i.test(userAgent)) return 'phone';
    if (/Windows/i.test(userAgent)) return 'windows';
    if (/Mac/i.test(platform) || /Macintosh/i.test(userAgent)) return maxTouchPoints > 1 ? 'phone' : 'mac'; // iPads say they are Macs
    if (/Linux|X11/i.test(userAgent) && !/CrOS/.test(userAgent)) return 'linux';
    return 'other';
  }
  if (typeof module !== 'undefined') { module.exports = { detect }; return; }

  const os = detect(root.navigator);
  const get = document.querySelector('#get');
  if (os === 'phone') {
    get.href = './mobile/';
    get.textContent = 'Shrink on your phone';
    document.querySelector('.actions .secondary')?.remove();
    document.querySelector('#others summary').textContent = 'Download for a computer';
    return;
  }
  const link = document.querySelector(`#others a[data-os="${os}"]`);
  if (!link) return;
  get.href = link.href;
  get.textContent = ABOUT[os];
  if (os === 'mac') document.querySelector('#others summary').textContent = 'Intel Mac and other downloads';
  link.parentElement.remove();
}(globalThis));
