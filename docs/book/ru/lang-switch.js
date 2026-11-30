(function () {
  var segments = location.pathname.split('/');
  var index = -1;
  for (var i = 0; i < segments.length; i += 1) {
    if (segments[i] === 'en' || segments[i] === 'ru') {
      index = i;
      break;
    }
  }
  if (index === -1) {
    return;
  }

  var target = segments[index] === 'en' ? 'ru' : 'en';
  segments[index] = target;
  var href = segments.join('/') + location.search + location.hash;
  var label = target === 'ru' ? 'Русский' : 'English';

  var style = document.createElement('style');
  style.textContent =
    '.lang-switch{display:inline-flex;align-items:center;gap:.35rem;padding:0 .5rem;color:var(--fg);text-decoration:none;font-size:.85rem}' +
    '.lang-switch:hover{color:var(--links)}' +
    '.lang-switch svg{flex:none}' +
    '@media(max-width:700px){.lang-switch span{display:none}}';
  document.head.appendChild(style);

  var link = document.createElement('a');
  link.className = 'lang-switch';
  link.href = href;
  link.title = label;
  link.setAttribute('aria-label', label);
  link.setAttribute('hreflang', target);
  link.innerHTML =
    '<svg viewBox="0 0 24 24" width="16" height="16" fill="none" stroke="currentColor" stroke-width="2" aria-hidden="true">' +
    '<circle cx="12" cy="12" r="9"/><path d="M3 12h18M12 3c2.5 2.7 2.5 15.3 0 18M12 3c-2.5 2.7-2.5 15.3 0 18"/>' +
    '</svg><span></span>';
  link.querySelector('span').textContent = label;
  link.addEventListener('click', function () {
    try {
      localStorage.setItem('overglot-docs-lang', target);
    } catch (error) {}
  });

  var bar = document.querySelector('.right-buttons');
  if (bar) {
    bar.insertBefore(link, bar.firstChild);
  }
})();
