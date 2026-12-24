const THEMES = [
  { id: 'dark', name: 'Тёмная', c: ['#16181c', '#26292f', '#1bd96a'] },
  { id: 'amoled', name: 'AMOLED', c: ['#000000', '#151518', '#1bd96a'] },
  { id: 'light', name: 'Светлая', c: ['#e6e9ef', '#ffffff', '#10a552'] },
  { id: 'midnight', name: 'Полночь', c: ['#0d1322', '#1b2543', '#4d8dff'] },
  { id: 'purple', name: 'Фиолетовая', c: ['#150f1d', '#2a1c3a', '#b46bff'] },
  { id: 'sunset', name: 'Закат', c: ['#1a1313', '#322222', '#ff7a45'] },
  { id: 'forest', name: 'Лес', c: ['#0e1913', '#1e3025', '#3ddc84'] },
  { id: 'rose', name: 'Сакура', c: ['#1c1117', '#34202b', '#ff5fa2'] }
];
const ACCENTS = ['#1bd96a', '#4d8dff', '#b46bff', '#ff5fa2', '#ff7a45', '#ffc933', '#2ee6d6', '#ff4d4d'];

let wpName = null, wpUrl = null;

async function applyLook(s) {
  const r = document.documentElement;
  r.dataset.theme = THEMES.some(t => t.id === s.theme) ? s.theme : 'dark';
  r.classList.toggle('no-anim', s.animations === false);
  if (s.accent) {
    const n = parseInt(s.accent.slice(1), 16), L = (0.299 * (n >> 16) + 0.587 * ((n >> 8) & 255) + 0.114 * (n & 255)) / 255;
    r.style.setProperty('--brand', s.accent);
    r.style.setProperty('--brand-dim', `color-mix(in srgb, ${s.accent} 22%, var(--raised))`);
    r.style.setProperty('--on-brand', L > 0.6 ? '#0b0f0c' : '#ffffff');
    r.style.setProperty('--glow', s.accent + '33');
  } else ['--brand', '--brand-dim', '--on-brand', '--glow'].forEach(k => r.style.removeProperty(k));
  document.body.style.zoom = (s.uiScale || 100) / 100;
  r.style.setProperty('--wp-dim', (s.wallpaperDim ?? 55) / 100);
  r.style.setProperty('--wp-blur', (s.wallpaperBlur || 0) + 'px');
  if (s.wallpaper !== wpName) {
    wpName = s.wallpaper;
    wpUrl = wpName ? await api.wallpaperUrl() : null;
    document.getElementById('wallpaper').style.backgroundImage = wpUrl ? `url("${wpUrl}")` : '';
  }
  r.classList.toggle('has-wp', !!wpUrl);
}

async function setS(patch) {
  S = await api.setSettings(patch);
  await applyLook(S.settings);
}

function Settings(v) {
  const s = S.settings;
  const tog = (id, on) => `<label class="sw"><input type="checkbox" id="${id}" ${on ? 'checked' : ''}></label>`;
  const slider = (id, min, max, val, unit, off) => `<input type="range" id="${id}" min="${min}" max="${max}" value="${val}" ${off ? 'disabled' : ''}><span class="val" id="${id}V">${val}${unit}</span>`;
  v.innerHTML = `<div class="head"><h1>Настройки</h1></div>
  <div class="panel"><h2>Тема</h2><p class="muted hint">Оформление лаунчера. Применяется сразу.</p>
    <div class="themes">${THEMES.map(t => `<button class="theme ${s.theme === t.id ? 'on' : ''}" data-theme-id="${t.id}">
      <div class="sw3">${t.c.map(c => `<i style="background:${c}"></i>`).join('')}</div>${t.name}</button>`).join('')}</div>
    <div class="set-row"><div class="lbl">Цвет акцента<small>Кнопки, переключатели и выделения</small></div>
      <div class="accents">${ACCENTS.map(c => `<button class="dot-c ${s.accent === c ? 'on' : ''}" data-accent="${c}" style="background:${c}" title="${c}"></button>`).join('')}
      <input type="color" id="accentPick" value="${s.accent || '#1bd96a'}"><button class="btn" id="accentReset" ${s.accent ? '' : 'disabled'}>Как в теме</button></div></div></div>

  <div class="panel"><h2>Обои</h2><p class="muted hint">Картинка за интерфейсом. Файл копируется в папку данных лаунчера.</p>
    <div class="set-row first"><div class="wp-prev" id="wpPrev">${s.wallpaper ? '' : 'нет обоев'}</div>
      <div class="lbl"></div><button class="btn brand" id="wpSet">Выбрать картинку…</button><button class="btn danger" id="wpClear" ${s.wallpaper ? '' : 'disabled'}>Убрать</button></div>
    <div class="set-row"><div class="lbl">Затемнение<small>Чтобы текст читался на любой картинке</small></div>${slider('wpDim', 0, 90, s.wallpaperDim, '%', !s.wallpaper)}</div>
    <div class="set-row"><div class="lbl">Размытие</div>${slider('wpBlur', 0, 30, s.wallpaperBlur, ' px', !s.wallpaper)}</div></div>

  <div class="panel"><h2>Интерфейс</h2>
    <div class="set-row first"><div class="lbl">Масштаб<small>Размер всего интерфейса</small></div>${slider('uiScale', 80, 130, s.uiScale, '%')}</div>
    <div class="set-row"><div class="lbl">Анимации<small>Плавные переходы и появление окон</small></div>${tog('tAnim', s.animations)}</div>
    <div class="set-row"><div class="lbl">Звуки кейсов<small>Тики рулетки и фанфары выпадения</small></div>${tog('tSfx', s.sfx)}</div>
    <div class="set-row"><div class="lbl">Debug-логи в игре<small>Показывать сообщения [CFD] поверх игры и писать debug-файлы</small></div>${tog('tDbg', s.debugLog)}</div>
    <div class="set-row"><div class="lbl">Уведомления о релизах движков<small>Проверка раз в день, когда лаунчер запущен</small></div>${tog('tUpd', s.updateCheck)}</div></div>

  <div class="panel"><h2>Папка сборок</h2><p class="muted hint">Сюда ставятся новые сборки. Уже созданные остаются на старом месте.</p>
    <div class="set-row first"><div class="lbl" style="word-break:break-all;font-weight:500">${esc(s.gamesDir)}</div><button class="btn" id="dirSet">Изменить…</button></div></div>

  <div class="panel"><h2>Бинды по умолчанию</h2>
    <p class="muted hint">Применяются ко всем новым сборкам. Нажми на клавишу, чтобы изменить.</p>
    ${bindEditor(s.keybinds, 'def')}<button class="btn" style="margin-top:12px" id="applyAll">Применить ко всем сборкам</button></div>

  <div class="panel"><h2>Калибровщик скинов</h2>
    <p class="muted hint">Помогает выставить анимации скинов относительно idle: перетаскивай мышкой или двигай WASD / стрелками. Ничего не меняет в игре — только сохраняет смещения в файл калибровки.</p>
    <button class="btn brand" id="openCalib">Открыть калибровщик скинов</button></div>`;

  const q = id => v.querySelector('#' + id), fail = e => ui.alert(e.message);
  if (wpUrl && s.wallpaper) q('wpPrev').style.backgroundImage = `url("${wpUrl}")`;
  v.querySelectorAll('[data-theme-id]').forEach(b => b.onclick = async () => { await setS({ theme: b.dataset.themeId }); render(); });
  v.querySelectorAll('[data-accent]').forEach(b => b.onclick = async () => { await setS({ accent: b.dataset.accent }); render(); });
  q('accentPick').onchange = async e => { await setS({ accent: e.target.value }); render(); };
  q('accentReset').onclick = async () => { await setS({ accent: null }); render(); };
  q('wpSet').onclick = async () => { try { S = await api.wallpaperSet(); await applyLook(S.settings); render(); } catch (e) { fail(e); } };
  q('wpClear').onclick = async () => { try { S = await api.wallpaperClear(); await applyLook(S.settings); render(); } catch (e) { fail(e); } };
  q('dirSet').onclick = async () => { try { S = await api.gamesDirSet(); render(); } catch (e) { fail(e); } };
  const bind = (id, key, unit, live) => {
    const el = q(id); if (!el) return;
    el.oninput = () => { q(id + 'V').textContent = el.value + unit; if (live) applyLook({ ...S.settings, [key]: +el.value }); };
    el.onchange = () => setS({ [key]: +el.value }).catch(fail);
  };
  bind('wpDim', 'wallpaperDim', '%', true); bind('wpBlur', 'wallpaperBlur', ' px', true); bind('uiScale', 'uiScale', '%', false);
  q('tAnim').onchange = e => setS({ animations: e.target.checked }).catch(fail);
  q('tSfx').onchange = e => setS({ sfx: e.target.checked }).catch(fail);
  q('tDbg').onchange = e => setS({ debugLog: e.target.checked }).catch(fail);
  q('tUpd').onchange = e => setS({ updateCheck: e.target.checked }).catch(fail);
  q('openCalib').onclick = () => openCalibrator();
}
