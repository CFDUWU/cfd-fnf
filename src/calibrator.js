let calOverlay = null, calCtx = null, calCanvas = null, calImg = null;
let calSkins = [], calData = null, calSaved = {}, calEdits = {};
let calSkinId = '', calAnimName = '', calRaf = 0, calTime = 0, calLast = 0;
let calZoom = 1, calFit = { w: 0, h: 0, ox: 0, oy: 0 };
let calDrag = null, calKeys = new Set(), calDirty = false;

const calR2 = v => Math.round(v * 100) / 100;
const calEsc = s => String(s ?? '').replace(/[&<>"']/g, c => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[c]));

function calEditsFor(skin, anim) {
  if (!calEdits[skin]) calEdits[skin] = {};
  if (!calEdits[skin][anim]) {
    const sv = calSaved?.[skin]?.animations?.[anim];
    calEdits[skin][anim] = { dx: +(sv?.dx || 0), dy: +(sv?.dy || 0) };
  }
  return calEdits[skin][anim];
}
function calCurAnim() { return calData?.anims?.find(a => a.name === calAnimName) || null; }
function calIdleAnim() { return calData?.anims?.find(a => a.name === 'idle') || calData?.anims?.[0] || null; }

function calRecalcFit() {
  if (!calCanvas || !calData) return;
  let mw = 0, mh = 0;
  for (const a of calData.anims) for (const f of a.frames) {
    mw = Math.max(mw, f.frameW || f.w, f.w);
    mh = Math.max(mh, f.frameH || f.h, f.h);
  }
  if (!mw || !mh) { mw = 400; mh = 400; }
  calFit.w = mw; calFit.h = mh;
  calZoom = Math.min((calCanvas.width - 100) / mw, (calCanvas.height - 100) / mh, 1.8);
  if (!(calZoom > 0.05)) calZoom = 1;
  calFit.ox = (calCanvas.width - mw * calZoom) / 2;
  calFit.oy = (calCanvas.height - mh * calZoom) / 2;
}

function calDrawAnim(ctx, a, dx, dy, t, alpha) {
  if (!a || !a.frames?.length) return;
  const fps = a.fps > 0 ? a.fps : 24;
  let idx = Math.floor(t * fps / 1000);
  if (a.loop) idx %= a.frames.length;
  else idx = Math.min(idx, a.frames.length - 1);
  if (idx < 0) idx = 0;
  const f = a.frames[idx];
  const x = calFit.ox + (a.x + dx) * calZoom - f.frameX * calZoom;
  const y = calFit.oy + (a.y + dy) * calZoom - f.frameY * calZoom;
  ctx.save();
  ctx.globalAlpha = alpha;
  ctx.drawImage(calImg, f.x, f.y, f.w, f.h, x, y, f.w * calZoom, f.h * calZoom);
  ctx.restore();
}

function calRender(ts) {
  if (!calOverlay) return;
  const dt = calLast ? Math.min(100, ts - calLast) : 0;
  calLast = ts;
  if (!calData || !calImg || !calCtx) { calRaf = requestAnimationFrame(calRender); return; }
  calTime += dt;
  const anim = calCurAnim();
  if (anim && calKeys.size) {
    const d = calEditsFor(calSkinId, calAnimName);
    const sp = (calKeys.has('shift') ? 420 : 110) * (dt / 1000);
    let mx = 0, my = 0;
    if (calKeys.has('a') || calKeys.has('arrowleft')) mx -= 1;
    if (calKeys.has('d') || calKeys.has('arrowright')) mx += 1;
    if (calKeys.has('w') || calKeys.has('arrowup')) my -= 1;
    if (calKeys.has('s') || calKeys.has('arrowdown')) my += 1;
    if (mx || my) {
      d.dx = calR2(d.dx + mx * sp);
      d.dy = calR2(d.dy + my * sp);
      calDirty = true;
      calUpdateCoords();
    }
  }
  const ctx = calCtx, W = calCanvas.width, H = calCanvas.height;
  ctx.clearRect(0, 0, W, H);
  const cell = 32;
  for (let y = 0; y < H; y += cell) for (let x = 0; x < W; x += cell) {
    ctx.fillStyle = ((x / cell + y / cell) & 1) ? '#20242b' : '#191c22';
    ctx.fillRect(x, y, cell, cell);
  }
  ctx.strokeStyle = 'rgba(255,255,255,.10)';
  ctx.lineWidth = 1;
  ctx.strokeRect(calFit.ox, calFit.oy, calFit.w * calZoom, calFit.h * calZoom);
  ctx.beginPath();
  ctx.moveTo(calFit.ox + calFit.w * calZoom / 2, 0);
  ctx.lineTo(calFit.ox + calFit.w * calZoom / 2, H);
  ctx.strokeStyle = 'rgba(255,255,255,.06)';
  ctx.stroke();

  const showIdle = calOverlay.querySelector('#calIdle')?.checked !== false;
  const idle = calIdleAnim();
  if (showIdle && idle) {
    const id = calEditsFor(calSkinId, idle.name);
    calDrawAnim(ctx, idle, id.dx, id.dy, calTime, 0.5);
  }
  if (anim) {
    const d = calEditsFor(calSkinId, calAnimName);
    calDrawAnim(ctx, anim, d.dx, d.dy, calTime, 1);
  }
  calRaf = requestAnimationFrame(calRender);
}

function calUpdateCoords() {
  if (!calOverlay) return;
  const a = calCurAnim();
  const d = calEditsFor(calSkinId, calAnimName || '');
  const dxy = calOverlay.querySelector('#calDxy');
  const xy = calOverlay.querySelector('#calXY');
  if (dxy) dxy.textContent = `${calR2(d.dx)}, ${calR2(d.dy)}`;
  if (xy) xy.textContent = a ? `${calR2(a.x + d.dx)}, ${calR2(a.y + d.dy)}` : '—';
  const status = calOverlay.querySelector('#calStatus');
  if (status && calDirty) status.textContent = 'Есть несохранённые изменения';
}

function calSelectAnim(name) {
  calAnimName = name;
  calTime = 0;
  calDirty = false;
  calUpdateCoords();
  const sel = calOverlay?.querySelector('#calAnim');
  if (sel && sel.value !== name) sel.value = name;
  const status = calOverlay?.querySelector('#calStatus');
  if (status) status.textContent = '';
}

async function calLoadSkin(id) {
  try {
    calData = await api.calibratorSkin(id);
  } catch (e) {
    calData = null;
    const status = calOverlay?.querySelector('#calStatus');
    if (status) status.textContent = 'Ошибка загрузки скина: ' + e.message;
    return;
  }
  calImg = new Image();
  await new Promise(res => { calImg.onload = res; calImg.onerror = res; calImg.src = calData.image; });
  if (!calOverlay) return;
  calRecalcFit();
  calTime = 0;
  const sel = calOverlay.querySelector('#calAnim');
  sel.innerHTML = calData.anims.map(a => `<option value="${calEsc(a.name)}">${calEsc(a.name)} (${calEsc(a.source)})</option>`).join('');
  const first = calData.anims.some(a => a.name === 'idle') ? 'idle' : (calData.anims[0]?.name || '');
  calSelectAnim(first);
}

async function calSaveCurrent() {
  const status = calOverlay.querySelector('#calStatus');
  if (!calData) return;
  const animations = {};
  for (const a of calData.anims) {
    const d = calEditsFor(calSkinId, a.name);
    const dx = calR2(d.dx), dy = calR2(d.dy);
    animations[a.name] = {
      source: a.source,
      fps: a.fps,
      loop: !!a.loop,
      baseX: a.x, baseY: a.y,
      dx, dy,
      x: calR2(a.x + dx), y: calR2(a.y + dy),
    };
  }
  try {
    const path = await api.calibratorSave(calSkinId, animations);
    calSaved[calSkinId] = { animations };
    calDirty = false;
    if (status) status.textContent = 'Сохранено: ' + path;
  } catch (e) {
    if (status) status.textContent = 'Ошибка сохранения: ' + e.message;
  }
}

async function openCalibrator() {
  if (calOverlay) { calOverlay.remove(); calOverlay = null; }
  cancelAnimationFrame(calRaf);
  calOverlay = document.createElement('div');
  calOverlay.className = 'calib-overlay';
  calOverlay.innerHTML = `<div class="calib-box">
    <div class="calib-head"><h2>Калибровщик скинов</h2><button class="btn" id="calClose">Закрыть</button></div>
    <div class="calib-bar">
      <label>Скин <select id="calSkin"></select></label>
      <label>Анимация <select id="calAnim"></select></label>
      <button class="btn" id="calReplay">Повторить</button>
      <label class="calib-chk"><input type="checkbox" id="calIdle" checked> idle 50% сзади</label>
    </div>
    <div class="calib-main">
      <canvas id="calCanvas" width="900" height="620"></canvas>
      <div class="calib-side">
        <div class="calib-row">Смещение: <b id="calDxy">0, 0</b></div>
        <div class="calib-row">Итоговый offset: <b id="calXY">0, 0</b></div>
        <p class="calib-help">Тяни анимацию мышкой или двигай <b>WASD</b> / стрелками (Shift — быстрее). Полупрозрачный <b>idle</b> сзади показывает, куда должны попадать ноги/тело.</p>
        <button class="btn" id="calResetAnim">Сбросить анимацию</button>
        <button class="btn" id="calResetSkin">Сбросить скин</button>
        <button class="btn brand" id="calSave">Сохранить калибровку</button>
        <div id="calStatus" class="muted"></div>
      </div>
    </div>
  </div>`;
  document.body.append(calOverlay);
  calCanvas = calOverlay.querySelector('#calCanvas');
  calCtx = calCanvas.getContext('2d');
  calDrag = null; calKeys.clear(); calTime = 0; calLast = 0; calDirty = false;

  const close = () => {
    cancelAnimationFrame(calRaf); calRaf = 0;
    window.removeEventListener('keydown', onKeyDown);
    window.removeEventListener('keyup', onKeyUp);
    calOverlay?.remove(); calOverlay = null; calData = null; calImg = null;
    if (typeof render === 'function') render();
  };
  calOverlay.querySelector('#calClose').onclick = close;

  const onKeyDown = e => {
    if (!calOverlay) return;
    if (['INPUT', 'SELECT', 'TEXTAREA'].includes(document.activeElement?.tagName)) return;
    const k = e.key.toLowerCase();
    if (['w', 'a', 's', 'd', 'arrowup', 'arrowdown', 'arrowleft', 'arrowright', 'shift'].includes(k)) {
      calKeys.add(k); e.preventDefault();
    }
  };
  const onKeyUp = e => calKeys.delete(e.key.toLowerCase());
  window.addEventListener('keydown', onKeyDown);
  window.addEventListener('keyup', onKeyUp);
  window.addEventListener('blur', () => calKeys.clear());

  try { calSaved = (await api.calibratorLoad()) || {}; } catch { calSaved = {}; }
  try { calSkins = await api.calibratorSkins(); } catch { calSkins = []; }
  if (!calOverlay) return;
  const skinSel = calOverlay.querySelector('#calSkin');
  skinSel.innerHTML = calSkins.map(s => `<option value="${calEsc(s.id)}">${calEsc(s.name)} (${calEsc(s.id)})</option>`).join('');
  if (!calSkins.length) {
    calOverlay.querySelector('#calStatus').textContent = 'Нет доступных встроенных скинов.';
    return;
  }
  calSkinId = calSkins[0].id;
  skinSel.value = calSkinId;
  skinSel.onchange = async () => {
    calSkinId = skinSel.value;
    calDirty = false;
    await calLoadSkin(calSkinId);
  };
  calOverlay.querySelector('#calAnim').onchange = e => calSelectAnim(e.target.value);
  calOverlay.querySelector('#calReplay').onclick = () => { calTime = 0; };
  calOverlay.querySelector('#calResetAnim').onclick = () => {
    if (!calAnimName) return;
    calEdits[calSkinId] = calEdits[calSkinId] || {};
    calEdits[calSkinId][calAnimName] = { dx: 0, dy: 0 };
    calDirty = true; calUpdateCoords();
  };
  calOverlay.querySelector('#calResetSkin').onclick = () => {
    calEdits[calSkinId] = {};
    for (const a of (calData?.anims || [])) calEdits[calSkinId][a.name] = { dx: 0, dy: 0 };
    calDirty = true; calUpdateCoords();
  };
  calOverlay.querySelector('#calSave').onclick = calSaveCurrent;
  calOverlay.querySelector('#calIdle').onchange = () => {};

  const canvasPos = ev => {
    const r = calCanvas.getBoundingClientRect();
    return { x: (ev.clientX - r.left) * calCanvas.width / r.width, y: (ev.clientY - r.top) * calCanvas.height / r.height };
  };
  calCanvas.addEventListener('pointerdown', ev => {
    if (!calData || !calAnimName) return;
    calCanvas.setPointerCapture(ev.pointerId);
    calDrag = { ...canvasPos(ev) };
    ev.preventDefault();
  });
  calCanvas.addEventListener('pointermove', ev => {
    if (!calDrag || !calData || !calAnimName) return;
    const p = canvasPos(ev);
    const d = calEditsFor(calSkinId, calAnimName);
    d.dx = calR2(d.dx + (p.x - calDrag.x) / calZoom);
    d.dy = calR2(d.dy + (p.y - calDrag.y) / calZoom);
    calDrag = p; calDirty = true;
    calUpdateCoords();
  });
  calCanvas.addEventListener('pointerup', () => { calDrag = null; });
  calCanvas.addEventListener('pointercancel', () => { calDrag = null; });

  await calLoadSkin(calSkinId);
  calRaf = requestAnimationFrame(calRender);
}
