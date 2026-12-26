'use strict';
// Puts the visitor's own system on the big button. Without JavaScript, the button opens the release page.
(function (root) {
  const ABOUT = {
    windows: ['Download for Windows (.msi)', 'Native Rust Windows installer (.msi) with GitHub build provenance attestation.'],
    mac: ['Download for Mac', 'For Macs with an Apple chip (M1 and later). Intel Macs: use the link below.'],
    linux: ['Download for Linux', 'AppImage, for 64-bit PCs.'],
  };
  function detect({ userAgent = '', platform = '', maxTouchPoints = 0 }) {
    if (/Android|iPhone|iPad|iPod|Mobile/i.test(userAgent)) return 'phone';
    if (/Windows/i.test(userAgent)) return 'windows';
    if (/Mac/i.test(platform || userAgent)) return maxTouchPoints > 1 ? 'phone' : 'mac'; // iPads say they are Macs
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
    document.querySelector('#about').textContent = 'Works right in your phone’s browser — your video never leaves your device (100% local, zero uploads). Desktop builds are below.';
    return;
  }
  const link = document.querySelector(`#others a[data-os="${os}"]`);
  if (!link) return;
  get.href = link.href;
  [get.textContent, document.querySelector('#about').textContent] = ABOUT[os];
  link.parentElement.remove();
}(globalThis));
