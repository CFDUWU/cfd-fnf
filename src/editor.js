Object.assign(ICONS, { songs: '<path d="M4 20h4L19 9l-4-4L4 16z"/>' });
const ed = { hover: null, last: null, p: null, pos: 0, playing: false, snap: 1, drag: null, inst: null, voices: null, raf: 0, undo: [], timer: 0, cv: null };
const LANE_COL = ['#c24b99', '#00cfff', '#12fa05', '#f9393f'];
const PY = 110, SH = 22, GX = 44;
const bpmList = () => [{ step: 0, bpm: ed.p.bpm }, ...(ed.p.bpmChanges || [])].sort((a, b) => a.step - b.step);
function stepToMs(step) {
  let ms = 0; const L = bpmList();
  for (let i = 0; i < L.length; i++) {
    const from = L[i].step, to = i + 1 < L.length ? L[i + 1].step : Infinity;
    if (step <= from) break;
    ms += (Math.min(step, to) - from) * 15000 / L[i].bpm;
  }
  return ms;
}
function msToStep(ms) {
  let acc = 0; const L = bpmList();
  for (let i = 0; i < L.length; i++) {
    const from = L[i].step, to = i + 1 < L.length ? L[i + 1].step : Infinity, per = 15000 / L[i].bpm;
    if (to === Infinity || ms < acc + (to - from) * per) return from + (ms - acc) / per;
    acc += (to - from) * per;
  }
  return 0;
}

async function Songs(v) {
  const list = await api.songList();
  if (route.name !== 'songs') return;
  v.innerHTML = `<div class="head"><h1>Редактор песен</h1><div class="grow"></div><button class="btn brand" id="newSong">Новая песня</button></div>
    ${list.length ? `<div class="grid">${list.map(s => `<div class="card" data-song="${s.id}"><div class="ico">♪</div>
      <div style="min-width:0"><b>${esc(s.name)}</b><span class="muted">${s.bpm} BPM · нот: ${s.notes}</span></div></div>`).join('')}</div>`
      : '<div class="empty"><p>Загрузи инструментал, расставь ноты и экспортируй песню в Psych или Codename.</p></div>'}`;
}

function newSongModal() {
  const root = $('#modal-root'), close = () => root.replaceChildren();
  root.innerHTML = `<div class="back"><div class="modal"><h2>Новая песня</h2>
    <label>Название<input id="sn" placeholder="Например, Kapi Theme"></label>
    <label>BPM<input id="sb" type="number" min="30" max="400" value="120"></label>
    <div class="acts"><button class="btn" id="sc">Отмена</button><button class="btn brand" id="so">Создать</button></div></div></div>`;
  $('#sn').focus(); $('#sc').onclick = close;
  $('#so').onclick = async () => {
    const name = $('#sn').value.trim(); if (!name) return $('#sn').focus();
    const p = await api.songCreate({ name, bpm: +$('#sb').value }); close(); go({ name: 'editor', id: p.id });
  };
}

async function Editor(v) {
  stopEditor();
  const id = route.id, p = await api.songGet(id).catch(() => null);
  if (!p) return go({ name: 'songs' });
  if (route.name !== 'editor' || route.id !== id) return;
  Object.assign(ed, { p, pos: 0, undo: [], drag: null, playing: false });
  v.innerHTML = `<div class="head"><button class="btn" data-go="songs">‹ Назад</button><div class="grow"></div>
      <button class="btn danger" id="edDel">Удалить</button><button class="btn brand" id="edExp">Экспорт</button></div>
    <div class="ed-bar"><input id="edName" value="${esc(p.name)}" maxlength="60" placeholder="Название">
      BPM <input id="edBpm" type="number" min="30" max="400" value="${p.bpm}">
      Скорость <input id="edSpd" type="number" min="0.5" max="10" step="0.1" value="${p.speed}">
      Сетка <select id="edSnap"><option value="1">1/16</option><option value="2">1/8</option><option value="4">1/4</option></select></div>
    <div class="ed-bar"><button class="btn" id="edInst">${p.inst ? 'Инструментал ✓' : 'Загрузить инструментал'}</button>
      <button class="btn" id="edVox">${p.voices ? 'Вокал ✓' : 'Загрузить вокал'}</button>
      <button class="btn brand" id="edPlay">▶ Играть</button><button class="btn" id="edBpmHere">BPM здесь</button><span class="muted" id="edInfo"></span></div>
    <canvas id="ed" width="560" height="560"></canvas>
    <p class="muted" style="font-size:13px;margin-top:8px">Клик — поставить или убрать ноту, потяни вниз — длинная нота. Колесо — прокрутка, Пробел — пуск, Ctrl+Z — отмена. Наведи на ноту: Q — короче, E — длиннее. «BPM здесь» меняет темп с текущего такта (жёлтая метка). Слева оппонент, справа ты.</p>`;
  ed.cv = $('#ed'); bindSongEditor(); await loadAudio(); draw();
}

async function loadAudio() {
  const p = ed.p; if (!p) return;
  for (const k of ['inst', 'voices']) {
    const u = await api.songUrl({ id: p.id, kind: k });
    if (ed.p !== p) return;
    ed[k]?.pause(); ed[k] = null;
    if (u) { ed[k] = new Audio(u); ed[k].preload = 'auto'; }
  }
}

function stopEditor() {
  if (!ed.p) return;
  cancelAnimationFrame(ed.raf); clearTimeout(ed.timer); ed.playing = false;
  for (const k of ['inst', 'voices']) { ed[k]?.pause(); ed[k] = null; }
  document.removeEventListener('keydown', onEdKey); window.removeEventListener('mouseup', edUp);
  api.songSave(ed.p).catch(() => {});
  ed.p = null; ed.cv = null;
}

const pushUndo = () => { ed.undo.push(ed.p.notes.map(n => ({ ...n }))); if (ed.undo.length > 50) ed.undo.shift(); };
const queueSave = () => { clearTimeout(ed.timer); ed.timer = setTimeout(() => ed.p && api.songSave(ed.p).catch(() => {}), 600); };

function bindSongEditor() {
  const c = ed.cv;
  $('#edName').oninput = e => { ed.p.name = e.target.value; queueSave(); };
  $('#edBpm').onchange = e => { ed.p.bpm = Math.min(400, Math.max(30, +e.target.value || 120)); e.target.value = ed.p.bpm; queueSave(); draw(); };
  $('#edSpd').onchange = e => { ed.p.speed = Math.min(10, Math.max(0.5, +e.target.value || 2)); e.target.value = ed.p.speed; queueSave(); };
  $('#edSnap').onchange = e => { ed.snap = +e.target.value; };
  $('#edPlay').onclick = togglePlay;
  $('#edBpmHere').onclick = bpmModal;
  $('#edInst').onclick = () => pickAudio('inst');
  $('#edVox').onclick = () => pickAudio('voices');
  $('#edDel').onclick = async () => { if (await ui.confirm('Удалить песню?', { danger: true, ok: 'Удалить' })) { const id = ed.p.id; stopEditor(); await api.songDelete(id); go({ name: 'songs' }); } };
  $('#edExp').onclick = exportModal;
  c.onwheel = e => { e.preventDefault(); if (!ed.playing) { ed.pos = stepToMs(Math.max(0, msToStep(ed.pos) + e.deltaY * 0.6 / SH)); draw(); } };
  c.onmousedown = edDown; c.onmousemove = edMove;
  window.addEventListener('mouseup', edUp);
  document.addEventListener('keydown', onEdKey);
}

async function pickAudio(kind) {
  const r = await api.songAudio({ id: ed.p.id, kind });
  if (!ed.p) return;
  ed.p.inst = r.inst; ed.p.voices = r.voices;
  $('#edInst').textContent = r.inst ? 'Инструментал ✓' : 'Загрузить инструментал';
  $('#edVox').textContent = r.voices ? 'Вокал ✓' : 'Загрузить вокал';
  await loadAudio();
}

function togglePlay() {
  if (!ed.inst) return ui.alert('Сначала загрузи инструментал.');
  const b = $('#edPlay');
  if (ed.playing) { ed.playing = false; ed.inst.pause(); ed.voices?.pause(); cancelAnimationFrame(ed.raf); b.textContent = '▶ Играть'; return; }
  const t = ed.pos / 1000;
  ed.inst.currentTime = t; ed.inst.play().catch(() => {});
  if (ed.voices) { ed.voices.currentTime = t; ed.voices.play().catch(() => {}); }
  ed.playing = true; b.textContent = '⏸ Пауза';
  const tick = () => {
    if (!ed.playing || !ed.cv) return;
    ed.pos = ed.inst.currentTime * 1000;
    if (ed.inst.ended) return togglePlay();
    draw(); ed.raf = requestAnimationFrame(tick);
  };
  tick();
}

function onEdKey(e) {
  if (['INPUT', 'SELECT', 'TEXTAREA'].includes(e.target.tagName)) return;
  if (e.code === 'Space') { e.preventDefault(); togglePlay(); }
  else if (e.ctrlKey && e.code === 'KeyZ' && ed.undo.length) { ed.p.notes = ed.undo.pop(); ed.hover = ed.last = null; queueSave(); draw(); }
  else if ((e.code === 'KeyQ' || e.code === 'KeyE') && !e.ctrlKey) {
    const n = ed.hover || ed.last; if (!n) return;
    pushUndo(); n.len = Math.min(4999, Math.max(0, n.len + (e.code === 'KeyE' ? 1 : -1) * ed.snap));
    queueSave(); draw();
  }
}

function edPt(e) {
  const r = ed.cv.getBoundingClientRect(), k = ed.cv.width / r.width;
  const x = (e.clientX - r.left) * k, y = (e.clientY - r.top) * k, lw = (ed.cv.width - GX) / 8;
  const step = Math.floor((y - PY) / SH + msToStep(ed.pos));
  return { lane: Math.floor((x - GX) / lw), step, t: Math.floor(step / ed.snap) * ed.snap };
}
function edDown(e) {
  const { lane, step, t } = edPt(e); if (lane < 0 || lane > 7 || step < 0) return;
  const hit = ed.p.notes.findIndex(n => n.lane === lane && step >= n.t && step <= n.t + n.len);
  if (hit >= 0) { pushUndo(); ed.p.notes.splice(hit, 1); ed.hover = ed.last = null; queueSave(); draw(); return; }
  ed.drag = { lane, t, len: 0 };
}
function edMove(e) {
  if (!ed.drag) {
    const { lane, step } = edPt(e);
    const h = ed.p.notes.find(n => n.lane === lane && step >= n.t && step <= n.t + n.len) || null;
    if (h !== ed.hover) { ed.hover = h; if (!ed.playing) draw(); }
    return;
  }
  ed.drag.len = Math.max(0, Math.floor((edPt(e).step - ed.drag.t) / ed.snap) * ed.snap); draw();
}
function edUp() {
  const d = ed.drag; ed.drag = null; if (!d || !ed.p) return;
  pushUndo(); const nn = { t: d.t, lane: d.lane, len: d.len }; ed.p.notes.push(nn); ed.last = nn; queueSave(); draw();
}

function draw() {
  const c = ed.cv; if (!c || !ed.p) return;
  const g = c.getContext('2d'), W = c.width, H = c.height, lw = (W - GX) / 8, cur = msToStep(ed.pos);
  g.clearRect(0, 0, W, H);
  for (let l = 0; l < 8; l++) { g.fillStyle = l < 4 ? '#1d1f23' : '#22252b'; g.fillRect(GX + l * lw, 0, lw, H); }
  g.font = '11px sans-serif';
  for (let s = Math.max(0, Math.floor(cur - PY / SH)); s <= cur + (H - PY) / SH; s++) {
    const y = PY + (s - cur) * SH, major = s % 16 === 0;
    g.fillStyle = major ? '#4a4e57' : s % 4 === 0 ? '#33363d' : '#26292f';
    g.fillRect(GX, y, W - GX, major ? 2 : 1);
    if (major) { g.fillStyle = '#b0bac5'; g.fillText(String(s / 16 + 1), 8, y + 13); }
  }
  for (const c of ed.p.bpmChanges || []) {
    const y = PY + (c.step - cur) * SH;
    if (y > -20 && y < H + 20) { g.fillStyle = '#ffb347'; g.fillRect(GX, y - 1, W - GX, 3); g.fillText(c.bpm + ' BPM', W - 62, y - 4); }
  }
  g.fillStyle = '#1bd96a'; g.fillRect(GX + 4 * lw - 1, 0, 2, H);
  const note = (n, a = 1) => {
    const x = GX + n.lane * lw, y = PY + (n.t - cur) * SH, col = LANE_COL[n.lane % 4];
    g.globalAlpha = a; g.fillStyle = col;
    if (n.len > 0) g.fillRect(x + lw * 0.38, y + SH / 2, lw * 0.24, n.len * SH);
    g.fillRect(x + 3, y + 2, lw - 6, SH - 4); g.globalAlpha = 1;
  };
  for (const n of ed.p.notes) { const y = PY + (n.t - cur) * SH; if (y > -n.len * SH - SH && y < H) note(n); }
  if (ed.drag) note(ed.drag, 0.5);
  if (ed.hover) { const n = ed.hover; g.strokeStyle = '#ecf9fb'; g.lineWidth = 2; g.strokeRect(GX + n.lane * lw + 3, PY + (n.t - cur) * SH + 2, lw - 6, SH - 4 + n.len * SH); }
  g.fillStyle = '#ecf9fb'; g.fillRect(GX, PY - 1, W - GX, 2);
  const sec = Math.floor(ed.pos / 1000);
  $('#edInfo').textContent = `Нот: ${ed.p.notes.length} · ${Math.floor(sec / 60)}:${String(sec % 60).padStart(2, '0')}`;
}

function exportModal() {
  if (!ed.p.inst) return ui.alert('Сначала загрузи инструментал.');
  const list = S.instances.filter(i => SCORE_ENGINES.includes(i.engine));
  const root = $('#modal-root'), close = () => root.replaceChildren();
  root.innerHTML = `<div class="back"><div class="modal"><h2>Экспорт песни</h2>${list.length
    ? `<label>В какую сборку<select id="xi">${list.map(i => `<option value="${i.id}">${esc(i.name)} · ${esc(i.engine)}</option>`).join('')}</select></label>
       <p class="muted" style="font-size:13px">Создастся отдельный мод с песней. Аудио не в .ogg конвертируется автоматически.</p><p class="bad" id="xe"></p>`
    : '<p>Нужна сборка на Psych Engine или Codename Engine. Создай её в библиотеке.</p>'}
    <div class="acts"><button class="btn" id="xc">Закрыть</button>${list.length ? '<button class="btn brand" id="xo">Экспортировать</button>' : ''}</div></div></div>`;
  $('#xc').onclick = close;
  if (!list.length) return;
  $('#xo').onclick = async () => {
    const b = $('#xo'), iid = $('#xi').value; b.disabled = true; b.textContent = 'Экспорт…';
    try {
      clearTimeout(ed.timer); await api.songSave(ed.p);
      S = await api.songExport({ id: ed.p.id, instId: iid });
      close(); stopEditor(); go({ name: 'instance', id: iid, tab: 'content' });
    } catch (e) { $('#xe').textContent = e.message; b.disabled = false; b.textContent = 'Повторить'; }
  };
}

document.addEventListener('click', e => {
  if (e.target.closest('#newSong')) newSongModal();
  const s = e.target.closest('[data-song]'); if (s) go({ name: 'editor', id: s.dataset.song });
});

function bpmModal() {
  const step = Math.floor(Math.max(0, msToStep(ed.pos)) / 16) * 16;
  const cur = bpmList().filter(x => x.step <= step).pop().bpm, has = (ed.p.bpmChanges || []).some(x => x.step === step);
  const root = $('#modal-root'), close = () => root.replaceChildren();
  root.innerHTML = `<div class="back"><div class="modal"><h2>BPM с такта ${step / 16 + 1}</h2>
    <label>Новый BPM<input id="bv" type="number" min="30" max="400" value="${cur}"></label>
    <p class="muted" style="font-size:13px">Темп меняется с начала такта, где сейчас курсор.${step === 0 ? ' В начале песни это основной BPM.' : ''}</p>
    <div class="acts"><button class="btn" id="bc">Отмена</button>${has ? '<button class="btn danger" id="bd">Убрать метку</button>' : ''}<button class="btn brand" id="bo">Применить</button></div></div></div>`;
  $('#bv').focus(); $('#bc').onclick = close;
  const done = () => { queueSave(); close(); draw(); };
  if (has) $('#bd').onclick = () => { ed.p.bpmChanges = ed.p.bpmChanges.filter(x => x.step !== step); done(); };
  $('#bo').onclick = () => {
    const v = Math.min(400, Math.max(30, +$('#bv').value || cur));
    if (step === 0) { ed.p.bpm = v; $('#edBpm').value = v; }
    else ed.p.bpmChanges = (ed.p.bpmChanges || []).filter(x => x.step !== step).concat({ step, bpm: v }).sort((a, b) => a.step - b.step);
    done();
  };
}
