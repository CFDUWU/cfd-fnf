const $ = s => document.querySelector(s);
const ICONS = {
  home: '<path d="M3 11l9-8 9 8v10H3z"/>',
  discover: '<circle cx="12" cy="12" r="9"/><path d="M15.5 8.5l-2 5-5 2 2-5z"/>',
  plus: '<path d="M12 5v14M5 12h14"/>',
  gear: '<circle cx="12" cy="12" r="3"/><path d="M12 2v3M12 19v3M2 12h3M19 12h3M5 5l2 2M17 17l2 2M19 5l-2 2M7 17l-2 2"/>'
};
Object.assign(ICONS, {
  stats: '<path d="M4 20V10M10 20V4M16 20v-7M22 20H2"/>',
  music: '<path d="M9 18V5l11-2v13"/><circle cx="6" cy="18" r="3"/><circle cx="17" cy="16" r="3"/>'
});
const ENGINES = ['Psych Engine', 'Codename Engine', 'V-Slice', 'Kade Engine', 'Forever Engine', 'Leather Engine'];
const ico = n => `<svg viewBox="0 0 24 24">${ICONS[n]}</svg>`;

let S = null;
let route = { name: 'home' };
const hist = []; let hi = -1;

const busy = () => {
  const a = document.activeElement;
  return !!(document.querySelector('#modal-root > *, #dialog-root > *') || (a && ['INPUT', 'SELECT', 'TEXTAREA'].includes(a.tagName)));
};
async function refresh(force) {
  S = await api.state();
  if (!force && busy()) { updateCoins(); return; }
  render();
}
function go(r, push = true) {
  if (push) { hist.splice(hi + 1); hist.push(r); hi = hist.length - 1; }
  route = r; render();
}

function render() {
  if (typeof stopEditor === 'function' && route.name !== 'editor') stopEditor();
  stopRescan();
  renderSidebar(); renderCrumbs(); updateCoins();
  const v = $('#view');
  v.replaceChildren();
  ({ home: Home, library: Home, discover: Discover, instance: Instance, settings: Settings, stats: Stats, music: Music, songs: Songs, editor: Editor, lobby: LobbyView, shop: Shop }[route.name] || Home)(v);
}

function renderSidebar() {
  const on = n => route.name === n || (n === 'home' && route.name === 'library') ? 'active' : '';
  $('#sidebar').innerHTML = `
    <button class="nav ${on('home')}" data-go="home" title="Главная — библиотека">${ico('home')}</button>
    <button class="nav ${on('discover')}" data-go="discover" title="Каталог модов">${ico('discover')}</button>
    <button class="nav ${on('stats')}" data-go="stats" title="Статистика">${ico('stats')}</button>
    <button class="nav ${on('music')}" data-go="music" title="Музыка">${ico('music')}</button>
    <button class="nav ${on('songs') || on('editor')}" data-go="songs" title="Редактор песен">${ico('songs')}</button>
    <button class="nav ${on('lobby')}" data-go="lobby" title="Мультиплеер">${ico('lobby')}</button>
    <button class="nav ${on('shop')}" data-go="shop" title="Магазин">${ico('shop')}</button>
    <div class="sep"></div>
    ${S.instances.map(i => `<button class="nav inst ${route.id === i.id ? 'active' : ''}" data-inst="${i.id}" title="${esc(i.name)}">${esc(i.name.slice(0, 2).toUpperCase())}</button>`).join('')}
    <button class="nav" id="add" title="Новая сборка">${ico('plus')}</button>
    <div class="grow"></div>
    <button class="nav ${on('settings')}" data-go="settings" title="Настройки">${ico('gear')}</button>`;
}

function renderCrumbs() {
  const names = { home: 'Главная', discover: 'Каталог модов', settings: 'Настройки', stats: 'Статистика', music: 'Музыка', songs: 'Редактор песен', editor: 'Редактор песен', lobby: 'Мультиплеер', shop: 'Магазин' };
  const i = S.instances.find(x => x.id === route.id);
  $('#crumbs').innerHTML = route.name === 'instance' && i
    ? `<span class="muted">Главная ›</span> ${esc(i.name)}` : names[route.name] || 'Главная';
}

const esc = s => String(s).replace(/[&<>"']/g, c => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[c]));

function fmtDur(s) {
  s = Math.max(0, Math.floor(+s || 0));
  if (s < 60) return s ? `${s} с` : '0 мин';
  const m = Math.floor(s / 60);
  if (m < 60) return `${m} мин`;
  return `${Math.floor(m / 60)} ч ${m % 60} мин`;
}
function fmtSize(n) {
  n = Math.max(0, +n || 0);
  if (n >= 1073741824) return (n / 1073741824).toFixed(2) + ' ГБ';
  if (n >= 1048576) return (n / 1048576).toFixed(1) + ' МБ';
  if (n >= 1024) return (n / 1024).toFixed(0) + ' КБ';
  return n + ' Б';
}
let libSort = 'played';
try { const v = localStorage.getItem('cfd.libSort'); if (['played', 'name', 'size'].includes(v)) libSort = v; } catch {}
let libReq = 0;

function instCard(i, size) {
  const sub = [i.engine, verLabel(i)].filter(Boolean).join(' · ');
  const meta = [];
  if (i.playtime) meta.push('в игре ' + fmtDur(i.playtime));
  if (size != null) meta.push(fmtSize(size));
  return `<div class="card" data-inst="${i.id}"><div class="ico">${esc(i.name.slice(0, 2).toUpperCase())}</div>
    <div style="min-width:0"><b>${esc(i.name)}</b><span class="muted">${esc(sub)}</span>${meta.length ? `<span class="muted" style="display:block;font-size:12px">${esc(meta.join(' · '))}</span>` : ''}</div></div>`;
}

const isStandalone = i => i.mods.some(m => m.standalone) || i.engine === 'Своя игра (из мода)';

function Home(v) {
  v.innerHTML = `<div class="head"><h1>Библиотека</h1><div class="grow"></div>
    <label class="sortsel">Сортировка<select id="libSort">
      <option value="played" ${libSort === 'played' ? 'selected' : ''}>Последний запуск</option>
      <option value="name" ${libSort === 'name' ? 'selected' : ''}>По алфавиту</option>
      <option value="size" ${libSort === 'size' ? 'selected' : ''}>По размеру на диске</option>
    </select></label>
    <button class="btn" id="impHome">Импорт с диска</button>
    <button class="btn brand" id="add2">Новая сборка</button></div>
    <div id="libGrid"></div>`;
  $('#libSort').onchange = e => {
    libSort = e.target.value;
    try { localStorage.setItem('cfd.libSort', libSort); } catch {}
    drawLib();
  };
  $('#impHome').onclick = () => importModal(null);
  drawLib();
}

async function drawLib() {
  const g = $('#libGrid'); if (!g) return;
  const req = ++libReq;
  if (!S.instances.length) {
    g.innerHTML = `<div class="empty"><p>Пока нет ни одной сборки. Установи мод из каталога, создай сборку или импортируй мод с диска.</p><button class="btn brand" id="add3">Создать сборку</button></div>`;
    $('#add3').onclick = newInstance;
    return;
  }
  const insts = S.instances.slice();
  let sizes = null;
  if (libSort === 'size') {
    g.innerHTML = '<p class="muted">Считаем размеры сборок…</p>';
    try { sizes = await api.instSizes(); } catch { sizes = {}; }
    if (req !== libReq || !$('#libGrid')) return;
    insts.sort((a, b) => ((sizes[b.id] || 0) - (sizes[a.id] || 0)) || a.name.localeCompare(b.name, 'ru'));
    g.innerHTML = `<div class="grid">${insts.map(i => instCard(i, sizes[i.id] || 0)).join('')}</div>`;
  } else {
    if (libSort === 'name') insts.sort((a, b) => a.name.localeCompare(b.name, 'ru'));
    else insts.sort((a, b) => ((b.lastPlayed || 0) - (a.lastPlayed || 0)) || a.name.localeCompare(b.name, 'ru'));
    g.innerHTML = `<div class="grid">${insts.map(i => instCard(i)).join('')}</div>`;
  }
}

function DiscoverOld(v) {
  v.innerHTML = `<div class="head"><h1>Каталог модов</h1></div>
    <div class="search"><span>⌕</span><input placeholder="Поиск модов…" disabled></div>
    <div class="empty"><p>Каталог появится в части 2.</p></div>`;
}

function Instance(v) {
  const i = S.instances.find(x => x.id === route.id);
  if (!i) return go({ name: 'home' });
  if (isStandalone(i)) return standalonePage(v, i);
  const tab = route.tab || 'content';
  v.innerHTML = `<div class="head"><div class="ico" style="width:72px;height:72px;font-size:26px">${esc(i.name.slice(0, 2).toUpperCase())}</div>
    <div class="grow"><h1>${esc(i.name)}</h1><span class="muted">${esc(i.engine)}${verLabel(i) ? ' · ' + esc(verLabel(i)) : ''}${i.playtime ? ' · в игре ' + esc(fmtDur(i.playtime)) : ''}</span></div>
    <button class="btn brand" data-play="${i.id}">▶ Играть</button>
    ${i.engine !== 'V-Slice' ? `<button class="btn" data-opponent="${i.id}" title="Играть за оппонента: за BF играет бот, скины отключаются">▶ За оппонента</button>` : ''}
    <button class="btn danger" id="del">Удалить</button></div>
    <div class="tabs">${[['content', 'Моды'], ['skins', 'Скины'], ['keys', 'Бинды'], ['logs', 'Логи']]
      .map(([k, n]) => `<button data-tab="${k}" class="${tab === k ? 'on' : ''}">${n}</button>`).join('')}</div>
    <div id="tabbody"></div>`;
  const b = $('#tabbody');
  if (tab === 'keys') b.innerHTML = bindEditor(i.keybinds, i.id);
  else if (tab === 'logs') showLog(i.id);
  else if (tab === 'skins') showSkins(i);
  else if (tab === 'content') b.innerHTML = modsList(i);
  else b.innerHTML = `<div class="empty"><p>${tab === 'content' ? 'Модов пока нет.' : 'Скоро.'}</p></div>`;
  if (tab === 'content') {
    fillModSizes(i.id);
    armRescan(i.id);
  }
  $('#del').onclick = async () => {
    if (!(await ui.confirm('Удалить сборку вместе с файлами?', { danger: true, ok: 'Удалить' }))) return;
    try { S = await api.deleteInstance(i.id); go({ name: 'home' }); } catch (e) { ui.alert(e.message); }
  };
  v.querySelectorAll('[data-tab]').forEach(t => t.onclick = () => go({ ...route, tab: t.dataset.tab }, false));
}

function standalonePage(v, i) {
  const m = i.mods.find(x => x.standalone);
  const eng = m?.gameEngine || '';
  const canScore = !!m?.flags?.score;
  const skinOk = canScore && SCORE_ENGINES.includes(eng);
  const info = canScore
    ? `Очки за пройденные песни записываются автоматически и превращаются в коины.`
    : eng === 'Psych Engine'
      ? 'В этой версии Psych Engine нет поддержки Lua-скриптов, поэтому очки за песни не считаются.'
      : (eng ? 'Для этого движка подсчёт очков в лаунчере не поддерживается.' : 'Движок игры не определён — подсчёт очков может быть недоступен.');
  v.innerHTML = `<div class="head"><div class="ico" style="width:72px;height:72px;font-size:26px">${esc(i.name.slice(0, 2).toUpperCase())}</div>
    <div class="grow"><h1>${esc(i.name)}</h1><span class="muted">Отдельная игра${eng ? ' · ' + esc(eng) : ' · свой движок'}</span></div>
    <button class="btn" data-open-inst="${i.id}">Открыть папку</button>
    <button class="btn brand" data-play="${i.id}">▶ Играть</button>
    ${eng !== 'V-Slice' ? `<button class="btn" data-opponent="${i.id}" title="Играть за оппонента: за BF играет бот, скины отключаются">▶ За оппонента</button>` : ''}
    <button class="btn danger" id="del">Удалить</button></div>
    <div class="game-card"><div class="ico">🎮</div>
      <div style="flex:1;min-width:0"><b>${esc(m?.name || i.name)}</b><div class="muted" style="font-size:13px">${esc(m?.version || '')}</div></div></div>
    <div class="grid" style="margin-top:18px">
      <div class="card stat"><div><span class="muted">Проведено в игре</span><b>${fmtDur(i.playtime)}</b></div></div>
      <div class="card stat"><div><span class="muted">Размер на диске</span><b id="stSize">…</b></div></div>
      <div class="card stat"><div><span class="muted">Очки за песни</span><b>${canScore ? 'Учитываются' : 'Недоступны'}</b></div></div>
    </div>
    <p class="muted" style="font-size:13px;margin-top:14px">${info} Мультиплеер работает для Psych и Codename Engine (в лобби сборка должна совпадать у игроков).</p>
    <div style="display:flex;gap:10px;margin-top:16px"><button class="btn" id="stLog">Показать лог</button></div>
    <div id="stLogBox"></div>
    ${skinOk ? '<h2 style="margin-top:22px">Скины</h2><div id="skinBody"><p class="muted">Загрузка…</p></div>' : ''}`;
  if (skinOk) renderSkins(i, $('#skinBody'));
  $('#del').onclick = async () => {
    if (!(await ui.confirm('Удалить игру вместе с файлами?', { danger: true, ok: 'Удалить' }))) return;
    try { S = await api.deleteInstance(i.id); go({ name: 'home' }); } catch (e) { ui.alert(e.message); }
  };
  $('#stLog').onclick = async () => {
    const box = $('#stLogBox');
    if (box.innerHTML) { box.replaceChildren(); return; }
    const t = await api.getLog(i.id);
    if (route.name === 'instance' && route.id === i.id) box.innerHTML = `<pre class="log" style="margin-top:12px">${esc(t || 'Лог пуст — игра ещё не запускалась.')}</pre>`;
  };
  api.modSizes(i.id).then(list => {
    const el = $('#stSize');
    if (el && route.name === 'instance' && route.id === i.id) el.textContent = fmtSize(list[0]?.size || 0);
  }).catch(() => { const el = $('#stSize'); if (el) el.textContent = '—'; });
}

const verLabel = i => i.engineTag || (i.version && !['latest', 'auto'].includes(i.version) ? i.version : '');

const keyRows = k => Object.entries(k).map(([a, key]) =>
  `<div class="row"><b style="flex:1;color:var(--contrast)">${esc(a)}</b><span class="kbd">${esc(key)}</span></div>`).join('');

async function loadEngineVersions(engEl, verEl, hintEl, withAuto) {
  const base = (withAuto ? '<option value="auto">Авто — подходящая по дате выхода мода</option>' : '') + '<option value="latest">Последняя</option>';
  verEl.innerHTML = base; hintEl.textContent = '';
  const eng = engEl.value;
  if (eng === 'auto') { verEl.disabled = !withAuto; hintEl.textContent = withAuto ? 'Версию движка подберём по дате выхода мода. Чтобы выбрать её вручную, выбери движок.' : ''; return; }
  verEl.disabled = false;
  const token = verEl._t = (verEl._t || 0) + 1;
  hintEl.textContent = 'Загружаем список версий…';
  try {
    const list = await api.engineVersions(eng);
    if (verEl._t !== token || !verEl.isConnected) return;
    verEl.innerHTML = base + list.map(v => `<option value="${esc(v.tag)}">${esc(v.tag)}${v.date ? ' · ' + new Date(v.date * 1000).toLocaleDateString('ru') : ''}${v.prerelease ? ' · пре-релиз' : ''}</option>`).join('');
    hintEl.textContent = list.length ? 'Для старых модов бери старую версию движка.' : 'Для этого движка нет готовых сборок под вашу систему.';
  } catch (e) {
    if (verEl._t === token && verEl.isConnected) hintEl.textContent = 'Не удалось получить список версий: ' + e.message;
  }
}

function newInstance() {
  $('#modal-root').innerHTML = `<div class="back"><div class="modal">
    <h2>Новая сборка</h2>
    <p class="muted" style="font-size:13px">Для игры без модов. Для модов сборка создаётся сама при установке из каталога.</p>
    <label>Название<input id="n" placeholder="Например, VS Kapi"></label>
    <label>Движок<select id="e">${ENGINES.map(e => `<option>${e}</option>`).join('')}</select></label>
    <label>Версия движка<select id="ev"></select></label>
    <p class="muted" id="evh" style="font-size:13px"></p>
    <div class="acts"><button class="btn" id="c">Отмена</button><button class="btn brand" id="ok">Создать</button></div>
  </div></div>`;
  $('#n').focus();
  const close = () => $('#modal-root').replaceChildren();
  const reload = () => loadEngineVersions($('#e'), $('#ev'), $('#evh'), false);
  $('#e').onchange = reload; reload();
  $('#c').onclick = close;
  $('#ok').onclick = async () => {
    const name = $('#n').value.trim(); if (!name) return $('#n').focus();
    try {
      S = await api.createInstance({ name, engine: $('#e').value, version: $('#ev').value || 'latest' });
      close(); go({ name: 'instance', id: S.instances.at(-1).id });
    } catch (e) { ui.alert(e.message); }
  };
}

document.addEventListener('click', e => {
  const t = e.target.closest('[data-go],[data-inst],#add,#add2,[data-w]'); if (!t) return;
  if (t.dataset.go) go({ name: t.dataset.go });
  else if (t.dataset.inst) go({ name: 'instance', id: t.dataset.inst });
  else if (t.dataset.w) api.win(t.dataset.w);
  else newInstance();
});
$('#back').onclick = () => { if (hi > 0) go(hist[--hi], false); };
$('#fwd').onclick = () => { if (hi < hist.length - 1) go(hist[++hi], false); };

window.addEventListener('load', () => { api.state().then(s => { S = s; applyLook(S.settings); go({ name: 'home' }); }); });
$('#titlebar').addEventListener('mousedown', e => {
  if (e.button !== 0 || e.target.closest('button,input,select,a,.coins')) return;
  api.win(e.detail === 2 ? 'max' : 'drag');
});

let dq = '', dpage = 1, dsort = 'downloads', dreq = 0;

function Discover(v) {
  v.innerHTML = `<div class="head"><h1>Каталог модов</h1><div class="grow"></div>
      <label class="sortsel">Сортировка<select id="dsort">
        <option value="downloads" ${dsort === 'downloads' ? 'selected' : ''}>Больше загрузок</option>
        <option value="new" ${dsort === 'new' ? 'selected' : ''}>Самые новые</option>
        <option value="views" ${dsort === 'views' ? 'selected' : ''}>Больше просмотров</option>
      </select></label></div>
    <div class="search"><span>⌕</span><input id="q" placeholder="Поиск модов на GameBanana…" value="${esc(dq)}"></div>
    <div id="res" class="grid" style="margin-top:18px"></div>
    <div id="more" style="text-align:center;margin-top:18px"></div>`;
  $('#dsort').onchange = e => { dsort = e.target.value; loadMods(true); };
  let t;
  $('#q').oninput = e => { clearTimeout(t); t = setTimeout(() => { dq = e.target.value.trim(); loadMods(true); }, 350); };
  loadMods(true);
}

async function loadMods(reset) {
  if (reset) dpage = 1;
  const req = ++dreq;
  const res = $('#res'), more = $('#more'); if (!res) return;
  if (reset) res.innerHTML = '<p class="muted">Загрузка…</p>';
  more.replaceChildren();
  try {
    const list = await api.gbBrowse({ q: dq, page: dpage, sort: dsort });
    if (req !== dreq || !$('#res')) return;
    if (reset) res.replaceChildren();
    if (reset && !list.length) res.innerHTML = '<p class="muted">Ничего не найдено.</p>';
    res.insertAdjacentHTML('beforeend', list.map(modCard).join(''));
    if (list.length >= 20) { more.innerHTML = '<button class="btn" id="moreBtn">Показать ещё</button>'; $('#moreBtn').onclick = () => { dpage++; loadMods(false); }; }
  } catch (err) {
    if (req === dreq && $('#res')) $('#res').innerHTML = `<p class="bad">Не удалось загрузить каталог: ${esc(err.message)}</p>`;
  }
}

const modCard = m => `<div class="mcard">
  ${m.img ? `<img loading="lazy" decoding="async" src="${esc(m.img)}" alt="">` : '<div class="noimg">♪</div>'}
  <div class="mi"><b>${esc(m.name)}</b><span class="muted">${esc(m.author)} · ♥ ${m.likes}${m.views ? ' · 👁 ' + m.views : ''}</span></div>
  <button class="btn brand" data-install="${m.id}" data-name="${esc(m.name)}">Установить</button></div>`;

const lastEngine = () => { try { const e = localStorage.getItem('cfd.engine'); return e === 'auto' || ENGINES.includes(e) ? e : 'auto'; } catch { return 'auto'; } };
async function installModal(id, name) {
  const root = $('#modal-root'), close = () => root.replaceChildren();
  const body = h => root.innerHTML = `<div class="back"><div class="modal"><h2>${esc(name)}</h2>${h}</div></div>`;
  body('<p class="muted">Загрузка версий…</p>');
  try {
    const d = await api.gbDetails(id);
    if (!d.files.length) throw new Error('У мода нет файлов для скачивания');
    const eng = lastEngine();
    body(`<label>Версия мода<select id="f">${d.files.map((f, k) =>
        `<option value="${k}">${esc(f.file)} · ${(f.size / 1048576).toFixed(1)} МБ${k === 0 ? ' (новая)' : ''}</option>`).join('')}</select></label>
      <label>Куда установить<select id="i"><option value="">Новая сборка (создастся сама)</option>${S.instances.map(i => `<option value="${i.id}">${esc(i.name)} · ${esc(i.engine)}</option>`).join('')}</select></label>
      <div id="engBox">
        <label>Движок для мода<select id="eng"><option value="auto" ${eng === 'auto' ? 'selected' : ''}>Авто — определить по файлам мода</option>${ENGINES.map(e => `<option ${e === eng ? 'selected' : ''}>${e}</option>`).join('')}</select></label>
        <label>Версия движка<select id="ever"></select></label>
        <p class="muted" id="everh" style="font-size:13px"></p>
      </div>
      <p class="muted" style="font-size:13px">Сборка создаётся под мод автоматически, движок скачается сам. Если мод — отдельная игра со своим exe, она встанет в свою сборку. После установки мод проверяется на совместимость со скинами и мультиплеером.</p>
      <p class="muted" id="stage" style="font-size:13px"></p>
      <p class="bad" id="err"></p>
      <div class="acts"><button class="btn" id="c">Отмена</button><button class="btn brand" id="ok">Установить</button></div>`);
    $('#c').onclick = close;
    const reloadVer = () => loadEngineVersions($('#eng'), $('#ever'), $('#everh'), true);
    $('#eng').onchange = reloadVer; reloadVer();
    $('#i').onchange = () => { $('#engBox').hidden = !!$('#i').value; };
    api.onStage(t => { const s = $('#stage'); if (s) s.textContent = t; });
    $('#ok').onclick = async () => {
      const ok = $('#ok'); ok.disabled = true; ok.textContent = 'Установка…'; $('#err').textContent = '';
      try {
        const instId = $('#i').value || null, engine = $('#eng').value, engineVersion = $('#ever').value || 'auto';
        try { localStorage.setItem('cfd.engine', engine); } catch {}
        const r = await api.gbInstall({ instId, engine: instId ? null : engine, engineVersion: instId ? null : engineVersion, modId: id, name: d.name || name, file: d.files[+$('#f').value] });
        S = r.state; close(); go({ name: 'instance', id: r.instId, tab: 'content' });
        if (r.note) showToast({ text: r.note });
      } catch (e) { $('#err').textContent = e.message; $('#stage').textContent = ''; ok.disabled = false; ok.textContent = 'Повторить'; }
    };
  } catch (e) {
    body(`<p class="bad">${esc(e.message)}</p><div class="acts"><button class="btn" id="c">Закрыть</button></div>`);
    $('#c').onclick = close;
  }
}

function modsList(i) {
  const bar = `<div class="mods-bar">
    <button class="btn" data-import="${i.id}">Импорт с диска</button>
    <button class="btn" data-rescan="${i.id}">Обновить список</button>
    <span class="muted" style="font-size:12px">Список сам обновляется раз в 2 минуты</span>
    <span class="grow"></span>
    <button class="btn" data-go="discover">Каталог</button>
  </div>`;
  if (!i.mods.length) return bar + '<div class="empty"><p>Модов пока нет. Установи из каталога или импортируй с диска.</p></div>';
  return bar + i.mods.map(m => {
    if (m.standalone) return '';
    const bad = !m.compat.skins || !m.compat.multi;
    const sw = (k, n) => `<label class="sw">${n}<input type="checkbox" data-flag="${k}" data-mod="${m.modId}" ${m.flags[k] ? 'checked' : ''}></label>`;
    return `<div class="row"><div style="flex:1;min-width:0"><b class="${bad ? 'bad' : ''}" style="color:${bad ? '' : 'var(--contrast)'}" title="${esc(m.compat.why.join('\n'))}">${esc(m.name)}</b>
      <div class="mod-meta muted">${esc(m.version)} · <span data-msize="${m.modId}">…</span> · в игре ${fmtDur(m.playtime)}${bad ? ' · ' + esc(m.compat.why[0]) : ''}</div></div>
      ${sw('skins', 'Скины')}${sw('multi', 'Мультиплеер')}
      <button class="btn" data-open-mod="${m.modId}" title="Открыть папку мода">📁</button>
      <button class="btn danger" data-rm="${m.modId}" title="Удалить мод">✕</button></div>`;
  }).join('');
}

async function fillModSizes(id) {
  try {
    const list = await api.modSizes(id);
    if (route.name !== 'instance' || route.id !== id || (route.tab || 'content') !== 'content') return;
    for (const x of list) {
      const el = document.querySelector(`[data-msize="${x.modId}"]`);
      if (el) el.textContent = fmtSize(x.size);
    }
  } catch {}
}

let rescanTimer = null;
function stopRescan() {
  if (rescanTimer) { clearInterval(rescanTimer); rescanTimer = null; }
}
function armRescan(id) {
  stopRescan();
  rescanTimer = setInterval(async () => {
    if (route.name !== 'instance' || route.id !== id || (route.tab || 'content') !== 'content') return;
    if (busy()) return;
    try {
      const ns = await api.rescanMods(id);
      if (route.name !== 'instance' || route.id !== id || (route.tab || 'content') !== 'content') return;
      const cur = S.instances.find(x => x.id === id)?.mods || [];
      const nxt = ns.instances.find(x => x.id === id)?.mods || [];
      if (JSON.stringify(cur) !== JSON.stringify(nxt)) { S = ns; render(); }
    } catch {}
  }, 120000);
}

function importModal(instId) {
  const root = $('#modal-root');
  const close = () => { api.onStage(null); root.replaceChildren(); };
  root.innerHTML = `<div class="back"><div class="modal"><h2>Импорт мода с диска</h2>
    <p class="muted" style="font-size:13px">${instId ? 'Мод будет добавлен в текущую сборку.' : 'Для мода создастся новая сборка. Если это отдельная игра со своим exe, сборка запустит её как игру.'}</p>
    <label>Что импортировать<select id="ik">
      <option value="archive">Архив мода (.zip, .7z, .rar, .tar.gz)</option>
      <option value="folder">Папка с модом</option>
    </select></label>
    <p class="muted" id="istage" style="font-size:13px"></p>
    <p class="bad" id="ierr"></p>
    <div class="acts"><button class="btn" id="ic">Отмена</button><button class="btn brand" id="io">Выбрать и импортировать</button></div></div></div>`;
  $('#ic').onclick = close;
  $('#io').onclick = async () => {
    const b = $('#io'); b.disabled = true; b.textContent = 'Импорт…'; $('#ierr').textContent = ''; $('#istage').textContent = '';
    api.onStage(t => { const s = $('#istage'); if (s) s.textContent = t; });
    try {
      const r = await api.localImport({ instId: instId || null, kind: $('#ik').value });
      S = r.state;
      if (r.note) showToast({ text: r.note });
      close();
      if (!r.instId) return render();
      if (route.name === 'instance' && route.id === r.instId) render();
      else go({ name: 'instance', id: r.instId, tab: 'content' });
    } catch (err) {
      const er = $('#ierr');
      if (er) { er.textContent = err.message; b.disabled = false; b.textContent = 'Повторить'; }
    }
  };
}

document.addEventListener('click', async e => {
  const ins = e.target.closest('[data-install]');
  if (ins) return installModal(+ins.dataset.install, ins.dataset.name);
  const rm = e.target.closest('[data-rm]');
  if (rm && await ui.confirm('Удалить этот мод из сборки?', { danger: true, ok: 'Удалить' })) {
    S = await api.removeMod({ instId: route.id, modId: +rm.dataset.rm }); render();
    return;
  }
  const om = e.target.closest('[data-open-mod]');
  if (om) {
    try { await api.openFolder(route.id, +om.dataset.openMod); } catch (err) { ui.alert(err.message); }
    return;
  }
  const oi = e.target.closest('[data-open-inst]');
  if (oi) {
    try { await api.openFolder(oi.dataset.openInst, null); } catch (err) { ui.alert(err.message); }
    return;
  }
  const im = e.target.closest('[data-import]');
  if (im) return importModal(im.dataset.import);
  const rs = e.target.closest('[data-rescan]');
  if (rs) {
    const id = rs.dataset.rescan;
    rs.disabled = true; rs.textContent = 'Обновляем…';
    try {
      const ns = await api.rescanMods(id);
      const cur = S.instances.find(x => x.id === id)?.mods || [];
      const nxt = ns.instances.find(x => x.id === id)?.mods || [];
      const changed = JSON.stringify(cur) !== JSON.stringify(nxt);
      S = ns; render();
      showToast({ text: changed ? 'Список модов обновлён.' : 'Список модов актуален — изменений нет.' });
    } catch (err) { ui.alert(err.message); render(); }
  }
});

document.addEventListener('change', async e => {
  const t = e.target; if (!t.dataset.flag) return;
  const i = S.instances.find(x => x.id === route.id), m = i.mods.find(x => x.modId === +t.dataset.mod);
  if (t.checked && m.compat[t.dataset.flag] === false &&
      !(await ui.confirm('Мод помечен как несовместимый:\n' + m.compat.why.join('\n') + '\n\nВсё равно включить? Возможны вылеты.'))) { t.checked = false; return; }
  S = await api.setModFlag({ instId: i.id, modId: m.modId, flag: t.dataset.flag, value: t.checked });
});

const BIND_NAMES = { left: 'Влево', down: 'Вниз', up: 'Вверх', right: 'Вправо', accept: 'Принять', back: 'Назад' };
const DIG = ['ZERO', 'ONE', 'TWO', 'THREE', 'FOUR', 'FIVE', 'SIX', 'SEVEN', 'EIGHT', 'NINE'];
const bindEditor = (k, scope) => Object.entries(k).map(([a, key]) =>
  `<div class="row"><b style="flex:1;color:var(--contrast)">${BIND_NAMES[a] || a}</b><button class="kbd" data-bind="${a}" data-scope="${scope}">${esc(key)}</button></div>`).join('');

function keyName(e) {
  if (e.code.startsWith('Arrow')) return e.code.slice(5).toUpperCase();
  if (/^Key[A-Z]$/.test(e.code)) return e.code[3];
  if (/^Digit\d$/.test(e.code)) return DIG[+e.code[5]];
  return ({ Space: 'SPACE', Escape: 'ESCAPE', Enter: 'ENTER' })[e.code] || e.key.toUpperCase();
}
let stopBind = null;
async function saveBind(scope, action, key) {
  const cur = scope === 'def' ? { ...S.settings.keybinds } : { ...S.instances.find(i => i.id === scope).keybinds };
  for (const a in cur) if (cur[a] === key) cur[a] = cur[action];
  cur[action] = key;
  S = scope === 'def' ? await api.setSettings({ keybinds: cur }) : await api.setInstanceKeys({ id: scope, keybinds: cur });
  render();
}
async function showLog(id) {
  const t = await api.getLog(id);
  const b = $('#tabbody'); if (b) b.innerHTML = `<pre class="log">${esc(t || 'Лог пуст — игра ещё не запускалась.')}</pre>`;
}

const dlBox = document.createElement('div'); dlBox.id = 'dl'; dlBox.hidden = true; document.body.append(dlBox);
const mb = n => (n / 1048576).toFixed(1);
const ST = { active: 'Загрузка', paused: 'Пауза', done: 'Готово', error: 'Ошибка' };
function drawDl(list) {
  dlBox.hidden = !list.length;
  dlBox.innerHTML = `<div class="dl-h">Загрузки (${list.length})</div>` + list.map(t => {
    const p = t.total ? Math.min(100, t.received / t.total * 100) : 0;
    const btn = (act, ic) => `<button data-dl="${act}" data-id="${t.id}">${ic}</button>`;
    return `<div class="dl-i"><div class="dl-t"><span>${esc(t.title)}</span><span>${t.state === 'active' ? btn('pause', '⏸') : ''}${t.state === 'paused' ? btn('resume', '▶') : ''}${t.state !== 'done' ? btn('cancel', '✕') : ''}</span></div>
      <div class="bar"><i style="width:${t.state === 'done' ? 100 : p}%"></i></div>
      <div class="muted" style="font-size:12px">${t.state === 'error' ? esc(t.error) : `${ST[t.state]} · ${mb(t.received)}${t.total ? ' / ' + mb(t.total) : ''} МБ`}</div></div>`;
  }).join('');
}
api.onDl(drawDl); api.dlList().then(drawDl);
api.onGame(l => {
  $('.status').innerHTML = l.length ? `<i class="dot on"></i>Запущено: ${esc(l[0].name)}` : '<i class="dot"></i>Нет запущенных игр';
});

document.addEventListener('click', async e => {
  const p = e.target.closest('[data-play]');
  if (p) {
    p.disabled = true; p.textContent = 'Подготовка…';
    try { await api.play(p.dataset.play); } catch (err) { ui.alert(err.message); }
    p.disabled = false; p.textContent = '▶ Играть'; return;
  }
  const op = e.target.closest('[data-opponent]');
  if (op) {
    op.disabled = true; const old = op.textContent; op.textContent = 'Подготовка…';
    try { await api.playOpponent(op.dataset.opponent); } catch (err) { ui.alert(err.message); }
    op.disabled = false; op.textContent = old; return;
  }
  const d = e.target.closest('[data-dl]');
  if (d) return api.dlAct({ id: +d.dataset.id, act: d.dataset.dl });
  if (e.target.id === 'applyAll') { S = await api.applyKeysAll(); ui.alert('Бинды применены ко всем сборкам.'); return; }
  const b = e.target.closest('[data-bind]');
  if (stopBind && !b) stopBind();
  if (b) {
    stopBind?.();
    const prev = b.textContent; b.textContent = 'Нажми клавишу…';
    const end = () => { document.removeEventListener('keydown', h, true); stopBind = null; };
    const h = ev => { ev.preventDefault(); ev.stopPropagation(); end(); saveBind(b.dataset.scope, b.dataset.bind, keyName(ev)); };
    stopBind = () => { end(); b.textContent = prev; };
    document.addEventListener('keydown', h, true);
  }
});

const SCORE_ENGINES = ['Psych Engine', 'Codename Engine'];
const COIN_STEP = 2500;
const coins = s => Math.floor(s.stats.points / COIN_STEP) + s.wallet.bonus - s.wallet.spent;
const updateCoins = () => { const c = $('#coins'); if (c && S) c.textContent = coins(S).toLocaleString('ru'); };
const fmt = n => n.toLocaleString('ru');

function Stats(v) {
  const st = S.stats, into = st.points % COIN_STEP;
  const rows = Object.values(st.songs).sort((a, b) => b.points - a.points);
  v.innerHTML = `<div class="head"><h1>Статистика</h1></div>
    <div class="grid" style="margin-bottom:22px">
      <div class="card"><div><span class="muted">Всего очков</span><b style="font-size:24px">${fmt(st.points)}</b></div></div>
      <div class="card"><div><span class="muted">Коинов сейчас</span><b style="font-size:24px">¢ ${fmt(coins(S))}</b></div></div>
      <div class="card"><div><span class="muted">Песен пройдено</span><b style="font-size:24px">${fmt(rows.length)}</b></div></div></div>
    <h2>До следующего коина: ${fmt(COIN_STEP - into)} очков</h2>
    <div class="bar" style="height:10px;margin-bottom:24px"><i style="width:${into / (COIN_STEP / 100)}%"></i></div>
    <h2>Песни</h2>
    ${rows.length ? rows.map(r => `<div class="row"><div style="flex:1;min-width:0"><b style="color:var(--contrast)">${esc(r.song)}</b>
      <div class="muted" style="font-size:13px">${esc(r.mod)}${r.diff ? ' · ' + esc(r.diff) : ''} · прохождений: ${r.plays}</div></div>
      <div style="text-align:right"><b style="color:var(--contrast)">${fmt(r.points)}</b><div class="muted" style="font-size:13px">рекорд ${fmt(r.best)}</div></div></div>`).join('')
      : '<div class="empty"><p>Очков пока нет. Пройди песню в сборке на Psych или Codename — очки появятся здесь.</p></div>'}
    <p class="muted" style="font-size:13px;margin-top:16px">Считаются все прохождения. Ботплей и практика не учитываются.</p>`;
}

const audio = new Audio(); let playing = null;
audio.onended = async () => {
  const list = S.music.filter(t => t.unlocked), k = list.findIndex(t => t.id === playing); playing = null;
  const nx = list[k + 1];
  if (nx) { const u = await api.musicUrl(nx.id); if (u) { audio.src = u; audio.play().catch(() => {}); playing = nx.id; } }
  if (route.name === 'music') render();
};
function Music(v) {
  v.innerHTML = `<div class="head"><h1>Музыка</h1><div class="grow"></div><button class="btn brand" id="addMusic">Загрузить музыку</button></div>
    <p class="muted" style="margin-bottom:14px">Загруженные треки закрыты. Выкупи трек за 400¢ или выбей его в кейсе в Магазине.</p>
    ${S.music.length ? S.music.map(t => `<div class="row"><div class="ico" style="width:40px;height:40px;font-size:16px">${t.unlocked ? '♪' : '🔒'}</div>
      <b style="flex:1;color:var(--contrast)">${esc(t.title)}</b>
      ${t.unlocked ? `<button class="btn" data-mplay="${t.id}">${playing === t.id ? '⏸' : '▶'}</button>` : `<button class="btn brand" data-mbuy="${t.id}">Выкупить · 400¢</button>`}
      <button class="btn danger" data-mdel="${t.id}">✕</button></div>`).join('')
      : '<div class="empty"><p>Пока нет треков.</p></div>'}`;
}

document.addEventListener('click', async e => {
  const g = s => e.target.closest(s);
  try {
    if (g('#addMusic')) { S = await api.musicAdd(); render(); }
    else if (g('[data-mplay]')) {
      const id = g('[data-mplay]').dataset.mplay;
      if (playing === id) { audio.pause(); playing = null; }
      else { const u = await api.musicUrl(id); if (u) { audio.src = u; await audio.play(); playing = id; } }
      render();
    } else if (g('[data-mbuy]')) { S = await api.musicBuy(g('[data-mbuy]').dataset.mbuy); render(); }
    else if (g('[data-mdel]') && await ui.confirm('Удалить трек?', { danger: true, ok: 'Удалить' })) {
      const id = g('[data-mdel]').dataset.mdel;
      if (playing === id) { audio.pause(); playing = null; }
      S = await api.musicRemove(id); render();
    }
  } catch (err) { ui.alert(err.message); }
});

api.onChanged(() => refresh());
function showToast(t) {
  const el = document.createElement('div'); el.className = 'toast';
  el.innerHTML = `<b style="white-space:pre-line">${esc(t.text)}</b>${t.url ? '<button class="btn brand">Открыть</button>' : ''}<button class="x" title="Закрыть">✕</button>`;
  el.querySelector('.x').onclick = () => el.remove();
  if (t.url) el.querySelector('.brand').onclick = () => { api.openUrl(t.url); el.remove(); };
  document.body.append(el); setTimeout(() => el.remove(), t.url ? 15000 : 25000);
}
api.onToast(showToast);

async function showSkins(i) {
  const b = $('#tabbody');
  const eff = i.mods?.find(x => x.standalone)?.gameEngine || i.engine;
  if (!SCORE_ENGINES.includes(eff)) { b.innerHTML = '<div class="empty"><p>Скины пока поддерживаются для Psych и Codename.</p></div>'; return; }
  await renderSkins(i, b);
  if (route.id !== i.id || route.tab !== 'skins') return;
}
async function renderSkins(i, b) {
  if (!b) return;
  const list = await api.skinsList(i.id).catch(() => []);
  if (!b.isConnected) return;
  const cur = i.skin;
  if (!list.length) { b.innerHTML = '<div class="empty"><p>Скины недоступны для этой сборки.</p></div>'; return; }
  const card = (mod, char, title, sub, sel, locked) => `<div class="card ${sel ? 'sel' : ''} ${locked ? 'locked' : ''}" ${locked ? 'data-locked="1"' : `data-skin="${esc(mod)}" data-char="${esc(char)}"`}>
    <div class="ico">${locked ? '🔒' : esc(title.slice(0, 2).toUpperCase())}</div><div style="min-width:0"><b>${esc(title)}</b><span class="muted">${esc(sub)}</span></div></div>`;
  const standalone = !!i.mods?.find(x => x.standalone);
  const note = standalone
    ? 'Скин подставляется в саму игру при запуске: BF заменяется на выбранного персонажа.'
    : 'Скин подставляется при запуске во все моды с включённым тумблером «Скины»; в сборке без модов — в саму игру.';
  b.innerHTML = `<p class="muted" style="margin-bottom:12px">${note} Скины открываются в кейсе в магазине.</p>
    <div class="grid">${card('', '', 'По умолчанию', 'Как в игре', !cur)}${list.map(s => card(s.mod, s.char, s.name || s.char, s.modName, cur && cur.mod === s.mod && cur.char === s.char, s.locked)).join('')}</div>`;
}
document.addEventListener('click', async e => {
  const c = e.target.closest('[data-skin]'); if (!c) return;
  S = await api.skinsSet({ id: route.id, mod: c.dataset.skin, char: c.dataset.char });
  render();
});
