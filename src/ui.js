const ui = (() => {
  const root = () => document.getElementById('dialog-root');
  const esc = s => String(s).replace(/[&<>"']/g, c => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[c]));
  function open({ title, text, ok = 'OK', cancel = null, danger = false }) {
    return new Promise(done => {
      const r = root(), prev = document.activeElement;
      const box = document.createElement('div');
      box.className = 'back';
      box.innerHTML = `<div class="modal dlg" role="dialog" aria-modal="true">${title ? `<h2>${esc(title)}</h2>` : ''}
        <p class="dlg-text">${esc(text)}</p>
        <div class="acts">${cancel ? `<button class="btn" data-r="0">${esc(cancel)}</button>` : ''}<button class="btn ${danger ? 'danger' : 'brand'}" data-r="1">${esc(ok)}</button></div></div>`;
      const finish = v => {
        document.removeEventListener('keydown', onKey, true);
        box.remove();
        if (prev && prev.isConnected && prev.focus) prev.focus();
        done(v);
      };
      const onKey = e => {
        if (e.key === 'Escape') { e.preventDefault(); e.stopPropagation(); finish(false); }
        else if (e.key === 'Enter' && !e.target.closest('[data-r="0"]')) { e.preventDefault(); e.stopPropagation(); finish(true); }
      };
      box.addEventListener('click', e => { const b = e.target.closest('[data-r]'); if (b) finish(b.dataset.r === '1'); });
      document.addEventListener('keydown', onKey, true);
      r.append(box);
      box.querySelector('[data-r="1"]').focus();
    });
  }
  return {
    alert: (text, title) => open({ title, text }).then(() => undefined),
    confirm: (text, o = {}) => open({ text, ok: o.ok || 'OK', cancel: o.cancel || 'Отмена', danger: !!o.danger, title: o.title })
  };
})();
