Object.assign(ICONS, { lobby: '<circle cx="9" cy="8" r="3"/><circle cx="17" cy="9" r="2.5"/><path d="M3 20c0-3.5 2.7-6 6-6s6 2.5 6 6M15 14.5c3 0 6 2 6 5.5"/>' });
let L = { status: 'idle', players: [], phase: 'lobby' };
let L_SONGS = null, L_SONGS_FOR = null;
const L_MODE_NAMES = { normal: 'Обычный (до 4 игроков)', duel: 'Дуэль (2 игрока)' };
const L_METRIC_NAMES = { score: 'Больше всего очков', accuracy: 'Больше всего точности', misses: 'Меньше всего пропусков' };
const L_DIFF_NAMES = { easy: 'Easy', normal: 'Normal', hard: 'Hard' };
const ldiff = d => L_DIFF_NAMES[d] || (d ? d[0].toUpperCase() + d.slice(1) : '');
const lkeys = k => [1, 2, 4, 8].map((b, i) => `<span class="lkey ${k & b ? 'on' : ''}">${['<', 'v', '^', '>'][i]}</span>`).join('');

api.onLobby(s => { L = s; if (route.name === 'lobby') drawLobby(); });
api.onLobbyError?.(msg => ui.alert(typeof msg === 'string' ? msg : (msg?.message || String(msg))));

function LobbyView(v) {
  v.innerHTML = '<div class="head"><h1>Мультиплеер</h1></div><div id="lobbyBody"></div>';
  L_SONGS = null; L_SONGS_FOR = null;
  drawLobby();
}

function lobbyForms() {
  if (!S.instances.length) return '<div class="empty"><p>Сначала создай сборку.</p></div>';
  const opts = S.instances.map(i => `<option value="${i.id}">${esc(i.name)} · ${esc(i.engine)}</option>`).join('');
  const sel = L_SEL || {};
  return `${L.error ? `<p class="bad" style="margin-bottom:12px">${esc(L.error)}</p>` : ''}
    ${L.status === 'connecting' ? '<p class="muted" style="margin-bottom:12px">Подключение…</p>' : ''}
    <div class="form" style="margin-bottom:16px;max-width:420px">
      <label>Твой ник<input id="lnick" value="${esc(S.settings.nick || '')}" maxlength="24" placeholder="Игрок"></label>
      <label>Режим игры<select id="lmode">
        <option value="normal" ${sel.lmode !== 'duel' ? 'selected' : ''}>${L_MODE_NAMES.normal}</option>
        <option value="duel" ${sel.lmode === 'duel' ? 'selected' : ''}>${L_MODE_NAMES.duel}</option>
      </select></label>
      <label>Победитель определяется по<select id="lmetric">
        <option value="score" ${(!sel.lmetric || sel.lmetric === 'score') ? 'selected' : ''}>${L_METRIC_NAMES.score}</option>
        <option value="accuracy" ${sel.lmetric === 'accuracy' ? 'selected' : ''}>${L_METRIC_NAMES.accuracy}</option>
        <option value="misses" ${sel.lmetric === 'misses' ? 'selected' : ''}>${L_METRIC_NAMES.misses}</option>
      </select></label>
    </div>
    <div class="grid" style="grid-template-columns:repeat(auto-fit,minmax(280px,1fr))">
      <div class="form"><h2>Создать комнату</h2>
        <label>Сборка<select id="lhi">${opts}</select></label>
        <label>Порт<input id="lport" type="number" min="1024" max="65535" value="7777"></label>
        <button class="btn brand" id="lhost">Создать</button></div>
      <div class="form"><h2>Подключиться</h2>
        <label>Адрес хоста (IP:порт)<input id="laddr" placeholder="192.168.0.10:7777"></label>
        <label>Сборка<select id="lji">${opts}</select></label>
        <button class="btn brand" id="ljoin">Подключиться</button></div></div>
    <p class="muted" style="font-size:13px;margin-top:14px">В обычном режиме могут играть до 4 человек: хост выбирает песню из своей сборки, после финиша всех игроков лаунчер покажет топ. В дуэли играют ровно 2 игрока: хост выбирает песню и свою роль (BF или оппонент), второй получает противоположную роль; скины в дуэли отключаются, а на экране видно нажатия второго игрока. Игра стартует синхронно, когда загрузятся обе игры.</p>`;
}

const LOBBY_FIELDS = ['lnick', 'lport', 'laddr', 'lhi', 'lji', 'lmode', 'lmetric'];
let L_SEL = {};
function saveLobbyForm() {
  const o = {}; for (const id of LOBBY_FIELDS) { const e = document.getElementById(id); if (e) o[id] = e.value; }
  const a = document.activeElement;
  if (a && LOBBY_FIELDS.includes(a.id)) { o.focus = a.id; try { o.sel = [a.selectionStart, a.selectionEnd]; } catch {} }
  return o;
}
function restoreLobbyForm(o) {
  for (const id of LOBBY_FIELDS) { const e = document.getElementById(id); if (e && o[id] != null) e.value = o[id]; }
  const f = o.focus && document.getElementById(o.focus);
  if (f) { f.focus(); try { if (o.sel && o.sel[0] != null) f.setSelectionRange(o.sel[0], o.sel[1]); } catch {} }
}

function lrank(players) {
  const metric = L.metric || 'score';
  const val = p => p.result || { score: 0, misses: 0, acc: 0, failed: true };
  return players.slice().sort((a, b) => {
    const x = val(a), y = val(b);
    if (metric === 'accuracy') return (y.acc - x.acc) || (y.score - x.score) || (x.misses - y.misses) || a.name.localeCompare(b.name);
    if (metric === 'misses') return (x.misses - y.misses) || (y.score - x.score) || (y.acc - x.acc) || a.name.localeCompare(b.name);
    return (y.score - x.score) || (y.acc - x.acc) || (x.misses - y.misses) || a.name.localeCompare(b.name);
  });
}

async function loadLobbySongs(instId) {
  if (L_SONGS_FOR === instId && L_SONGS) return L_SONGS;
  try { L_SONGS = await api.lobbySongs(instId); L_SONGS_FOR = instId; } catch { L_SONGS = []; L_SONGS_FOR = instId; }
  return L_SONGS;
}

function drawLobby() {
  const b = $('#lobbyBody'); if (!b) return;
  if (['idle', 'error', 'connecting'].includes(L.status)) { const keep = saveLobbyForm(); L_SEL = keep; b.innerHTML = lobbyForms(); restoreLobbyForm(keep); return; }
  const i = S.instances.find(x => x.id === L.instId);
  if (!i) { b.innerHTML = lobbyForms(); return; }
  const players = L.players || [];
  const isHost = L.role === 'host';
  const peer = players.find(p => p.isHost && p.id !== L.myId) || players.find(p => p.id !== L.myId);
  const myEngine = i.mods?.find(x => x.standalone)?.gameEngine || i.engine;
  const engineBad = players.find(p => p.engine && p.engine !== myEngine);
  const missing = peer ? (peer.mods || []).filter(pm => pm.modId > 0 && !i.mods.some(m => m.modId === pm.modId && m.version === pm.version)) : [];
  const canReady = !!peer && !engineBad && !missing.length && (L.songOk !== false);
  const others = players.filter(p => p.id !== L.myId);
  const liveCell = p => p.live ? `<span class="muted">${fmt(p.live.score)} · ${(+p.live.acc).toFixed(1)}% · miss ${p.live.misses}</span> <span class="lkeys">${lkeys(p.live.keys || 0)}</span>` : '<span class="muted">—</span>';
  const resCell = p => p.result ? (p.result.failed ? '<span class="bad">не завершил</span>' : `<b>${fmt(p.result.score)}</b> <span class="muted">${(+p.result.acc).toFixed(1)}% · miss ${p.result.misses}</span>`) : '<span class="muted">играет…</span>';
  const rows = players.map(p => `<div class="row">
      <b style="flex:1;color:var(--contrast)">${p.id === L.myId ? 'Ты: ' : ''}${esc(p.name)}${p.isHost ? ' <span class="muted" style="font-weight:400">· хост</span>' : ''}</b>
      ${p.role ? `<span class="muted">${p.role === 'opp' ? 'оппонент' : 'BF'}</span>` : ''}
      <span class="muted">${esc(p.engine || '')}</span>
      ${L.phase === 'results' ? resCell(p) : (L.phase === 'playing' || L.phase === 'launch') ? liveCell(p) : `<span class="${p.ready ? '' : 'muted'}">${p.ready ? 'готов' : 'не готов'}</span>`}
    </div>`).join('');

  let hostPanel = '';
  if (isHost) {
    const canDuel = players.length <= 2;
    const songs = L_SONGS || [];
    const songOpts = songs.map(s => `<option value="${esc(s.id)}" ${L.song && L.song.id === s.id ? 'selected' : ''}>${esc(s.display)} — ${esc(ldiff(s.diff))}</option>`).join('');
    hostPanel = `<div class="grid" style="grid-template-columns:repeat(auto-fit,minmax(220px,1fr));margin:12px 0">
      <div class="form"><label>Режим<select id="rmode">
        <option value="normal" ${L.mode !== 'duel' ? 'selected' : ''}>${L_MODE_NAMES.normal}</option>
        <option value="duel" ${L.mode === 'duel' ? 'selected' : ''} ${canDuel ? '' : 'disabled'}>${L_MODE_NAMES.duel}</option>
      </select></label></div>
      <div class="form"><label>Критерий победы<select id="rmetric">
        <option value="score" ${L.metric === 'score' ? 'selected' : ''}>${L_METRIC_NAMES.score}</option>
        <option value="accuracy" ${L.metric === 'accuracy' ? 'selected' : ''}>${L_METRIC_NAMES.accuracy}</option>
        <option value="misses" ${L.metric === 'misses' ? 'selected' : ''}>${L_METRIC_NAMES.misses}</option>
      </select></label></div>
      ${L.mode === 'duel' ? `<div class="form"><label>Твоя роль<select id="rrole">
        <option value="bf" ${L.hostRole !== 'opp' ? 'selected' : ''}>BF</option>
        <option value="opp" ${L.hostRole === 'opp' ? 'selected' : ''}>Оппонент</option>
      </select></label></div>` : ''}
      <div class="form" style="grid-column:1/-1"><label>Песня из сборки<select id="rsong">
        <option value="">— выбери песню —</option>${songOpts}
      </select></label>${songs.length ? '' : '<p class="muted" style="font-size:12px">В этой сборке не найдено песен (нужны Psych или Codename Engine).</p>'}</div>
    </div>`;
  } else {
    hostPanel = `<div style="margin:12px 0" class="muted">
      Режим: <b style="color:var(--contrast)">${esc(L_MODE_NAMES[L.mode] || L.mode)}</b> · критерий: <b style="color:var(--contrast)">${esc(L_METRIC_NAMES[L.metric] || L.metric)}</b>
      ${L.mode === 'duel' ? ` · твоя роль: <b style="color:var(--contrast)">${L.myRole === 'opp' ? 'Оппонент' : 'BF'}</b>` : ''}
    </div>`;
  }
  const songInfo = L.song ? `<div class="row" style="margin-top:6px"><span class="muted">Песня:</span><b style="flex:1;color:var(--contrast)">${esc(L.song.display)} — ${esc(ldiff(L.song.diff))}</b></div>` : '<p class="muted" style="margin-top:6px">Хост ещё не выбрал песню.</p>';

  let phaseText = '';
  if (L.phase === 'launch') phaseText = '<p class="muted" style="margin-top:12px">Игры запускаются… Ждём загрузки всех игроков, песня стартует синхронно.</p>';
  else if (L.phase === 'playing') phaseText = '<p style="margin-top:12px;color:var(--brand)">Игра идёт! Песня запущена синхронно у всех игроков.</p>';

  let results = '';
  if (L.phase === 'results' && players.length && players.every(p => p.result)) {
    const ranked = lrank(players);
    const medals = ['🥇', '🥈', '🥉', '4.'];
    results = `<h2 style="margin-top:18px">Результаты · ${esc(L_METRIC_NAMES[L.metric] || L.metric)}</h2>
      ${ranked.map((p, idx) => `<div class="row" style="${idx === 0 ? 'border-color:var(--brand)' : ''}">
        <b style="width:34px;font-size:20px">${medals[idx] || (idx + 1) + '.'}</b>
        <b style="flex:1;color:var(--contrast)">${esc(p.name)}${p.id === L.myId ? ' (ты)' : ''}</b>
        ${p.result.failed ? '<span class="bad">не завершил</span>' : ''}
        <span>Очки: <b>${fmt(p.result.score)}</b></span>
        <span class="muted">Точность: ${(+p.result.acc).toFixed(1)}%</span>
        <span class="muted">Промахи: ${p.result.misses}</span>
      </div>`).join('')}
      <p style="margin-top:10px;color:var(--brand)">${ranked.length > 1 ? (L.mode === 'duel' ? 'Победитель дуэли: ' : 'Победитель: ') + esc(ranked[0].name) : ''}</p>`;
  }

  const canStart = isHost && players.length >= 2 && players.every(p => p.ready) && !!L.song && (L.mode !== 'duel' || players.length === 2);
  b.innerHTML = `
    <div class="row"><b style="flex:1;color:var(--contrast)">Комната · ${esc(L_MODE_NAMES[L.mode] || L.mode)}</b>
      <span class="muted">Игроков: ${players.length}${isHost ? '' : ' · хост: ' + esc(players.find(p => p.isHost)?.name || '…')}</span></div>
    ${rows}
    ${!peer ? `<div class="row"><span class="muted">Ждём подключения. Адрес в локальной сети: ${(L.ips || []).map(ip => esc(ip + ':' + L.port)).join(', ') || 'порт ' + L.port}</span></div>` : ''}
    ${engineBad ? `<p class="bad" style="margin-top:12px">Движки разные: у тебя ${esc(myEngine)}, у другого игрока ${esc(engineBad.engine)}. Нужна сборка на том же движке.</p>` : ''}
    ${peer && !engineBad ? (missing.length
      ? `<p style="margin-top:12px;color:var(--contrast)">Не хватает модов у тебя: ${missing.length}</p><p class="muted" style="font-size:13px">${missing.map(m => esc(m.name)).join(', ')}</p><button class="btn brand" id="lsync" style="margin-top:8px">Скачать недостающие</button>`
      : '<p style="margin-top:12px;color:var(--brand)">Моды совпадают.</p>') : ''}
    ${hostPanel}
    ${L.song ? songInfo : ''}
    ${L.songOk === false ? '<p class="bad" style="margin-top:8px">У тебя нет выбранной песни в сборке — попроси хоста выбрать другую или скачай мод.</p>' : ''}
    ${phaseText}
    ${L.error ? `<p class="bad" style="margin-top:10px">${esc(L.error)}</p>` : ''}
    <div style="display:flex;gap:10px;margin:16px 0;flex-wrap:wrap">
      <button class="btn ${L.myReady ? '' : 'brand'}" id="lready" ${canReady && L.phase === 'lobby' ? '' : 'disabled'}>${L.myReady ? 'Отменить готовность' : 'Я готов'}</button>
      ${isHost ? `<button class="btn brand" id="lstart" ${canStart && (L.phase === 'lobby' || L.phase === 'results') ? '' : 'disabled'}>Начать</button>` : ''}
      ${isHost && L.phase === 'results' ? '<button class="btn" id="lreset">Вернуться в лобби</button>' : ''}
      <button class="btn danger" id="lleave">Выйти</button></div>
    ${results}
    ${isHost && L.phase !== 'results' ? `<p class="muted" style="font-size:13px;margin-top:10px">В дуэли скины отключаются автоматически; во время игры вверху экрана видно нажатия второго игрока.</p>` : ''}`;

  if (isHost) {
    if (L_SONGS_FOR !== L.instId) {
      loadLobbySongs(L.instId).then(() => { if (route.name === 'lobby' && L.role === 'host') drawLobby(); });
    }
    const onCfg = async patch => { try { await api.lobbyConfig(patch); } catch (e) { ui.alert(e.message); drawLobby(); } };
    $('#rmode').onchange = e => onCfg({ mode: e.target.value });
    $('#rmetric').onchange = e => onCfg({ metric: e.target.value });
    const rr = $('#rrole'); if (rr) rr.onchange = e => onCfg({ hostRole: e.target.value });
    $('#rsong').onchange = e => onCfg(e.target.value ? { songId: e.target.value } : { clearSong: true });
  }
}

document.addEventListener('click', async e => {
  const id = e.target.id; if (!id || !id.startsWith('l')) return;
  try {
    if (id === 'lhost' || id === 'ljoin') {
      const nick = $('#lnick').value.trim(); S = await api.setSettings({ nick });
      const mode = $('#lmode')?.value || 'normal', metric = $('#lmetric')?.value || 'score';
      if (id === 'lhost') {
        await api.lobbyHost({ instId: $('#lhi').value, nick, port: $('#lport').value });
        try { await api.lobbyConfig({ mode, metric }); } catch (err) { ui.alert(err.message); }
      } else {
        const a = $('#laddr').value.trim(), k = a.lastIndexOf(':');
        await api.lobbyJoin({ instId: $('#lji').value, nick, host: k > 0 ? a.slice(0, k) : a, port: k > 0 ? a.slice(k + 1) : 7777 });
      }
    } else if (id === 'lready') await api.lobbyReady(!L.myReady);
    else if (id === 'lstart') { e.target.disabled = true; try { await api.lobbyStart(); } catch (err) { ui.alert(err.message); } drawLobby(); }
    else if (id === 'lleave') await api.lobbyLeave();
    else if (id === 'lreset') await api.lobbyRoundReset();
    else if (id === 'lsync') { e.target.disabled = true; e.target.textContent = 'Скачивание…'; S = await api.lobbySync(); drawLobby(); }
    else if (id === 'lsong') { await api.lobbyConfig({ songId: $('#lsong').value }); }
  } catch (err) { ui.alert(err.message); drawLobby(); }
});

document.addEventListener('change', async e => {
  if (e.target.id === 'lsong') {
    try { await api.lobbyConfig(e.target.value ? { songId: e.target.value } : { clearSong: true }); } catch (err) { ui.alert(err.message); }
  }
});
