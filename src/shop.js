Object.assign(ICONS, { shop: '<path d="M3 9l1.5-5h15L21 9M4 9v11h16V9M9 20v-6h6v6"/>' });
let shopD = null, shopTab = 'skin', opening = false;

const sfx = (() => {
  let ctx; const ac = () => { ctx ||= new AudioContext(); if (ctx.state === 'suspended') ctx.resume(); return ctx; };
  const tone = (f, t0, d, type = 'sine', v = .12) => {
    if (S && S.settings && S.settings.sfx === false) return;
    const a = ac(), o = a.createOscillator(), g = a.createGain(), t = a.currentTime + t0;
    o.type = type; o.frequency.value = f; g.gain.setValueAtTime(v, t); g.gain.exponentialRampToValueAtTime(.0001, t + d);
    o.connect(g).connect(a.destination); o.start(t); o.stop(t + d + .02);
  };
  return {
    start: () => { tone(160, 0, .3, 'sawtooth', .07); tone(320, .06, .35, 'triangle', .06); },
    tick: () => tone(1500, 0, .035, 'square', .05),
    reveal: tier => {
      const n = ['common', 'rare', 'epic', 'legend', 'mythic'].indexOf(tier), base = [523, 587, 659, 784, 880][n];
      [1, 1.25, 1.5, 2].slice(0, 2 + Math.min(n, 2)).forEach((m, k) => tone(base * m, k * .09, .5, 'triangle', .1));
      if (n >= 3) tone(base * 3, .4, .9, 'sine', .08);
    }
  };
})();

async function Shop(v) {
  v.innerHTML = '<div class="head"><h1>Магазин</h1></div><div id="shopBody"><p class="muted">Загрузка…</p></div>';
  try { shopD = await api.shopCatalog(); } catch { shopD = null; }
  if (route.name === 'shop') drawShop();
}
const tierOf = id => shopD.tiers.find(t => t.id === id) || shopD.tiers[0];

function drawShop() {
  const b = $('#shopBody'); if (!b) return;
  if (!shopD) { b.innerHTML = '<p class="bad">Не удалось загрузить магазин.</p>'; return; }
  const d = shopD, P = d.prices;
  const box = (kind, title, price, n, desc) => `<div class="case"><div class="case-art">${caseSprite(kind, 'shop')}</div>
    <h2 style="margin:0">${title}</h2><span class="muted">${desc}</span><span class="muted">Предметов в кейсе: ${n}</span>
    <button class="btn brand" data-case="${kind}" ${opening || d.coins < price || !n ? 'disabled' : ''}>Открыть · ${price}¢</button></div>`;
  const list = shopTab === 'skin' ? d.skins : d.music, price = shopTab === 'skin' ? P.skin : P.music;
  b.innerHTML = `<p class="muted" style="margin-bottom:14px">Баланс: <b style="color:var(--brand)">¢ ${fmt(d.coins)}</b> · 1¢ за каждые 2500 очков · дубликат из кейса возвращает ${P.dupe}¢</p>
    <div class="shop-cases">${box('skin', 'Кейс со скинами', P.skinCase, d.skins.length, 'Случайный скин BF из твоих модов')}${box('music', 'Кейс с музыкой', P.musicCase, d.music.length, 'Случайная пройденная песня или загруженный трек')}</div>
    <h2>Выкупить сразу</h2>
    <div class="tabs"><button data-stab="skin" class="${shopTab === 'skin' ? 'on' : ''}">Скины · ${P.skin}¢</button><button data-stab="music" class="${shopTab === 'music' ? 'on' : ''}">Музыка · ${P.music}¢</button></div>
    ${list.length ? list.map(it => `<div class="row"><span class="rdot-ico" style="color:${tierOf(it.rarity).col}">${itemIcon(shopTab === 'skin' ? 'skin' : 'song')}</span>
      <div style="flex:1;min-width:0"><b style="color:var(--contrast)">${esc(it.name)}</b><div class="muted" style="font-size:13px">${esc(it.sub)} · ${esc(tierOf(it.rarity).name)}</div></div>
      ${it.owned ? '<span class="muted">Есть</span>' : `<button class="btn" data-buy="${esc(it.key)}" ${opening || d.coins < price ? 'disabled' : ''}>Купить · ${price}¢</button>`}</div>`).join('')
      : `<div class="empty"><p>${shopTab === 'skin' ? 'Скинов пока нет: установи моды с новыми BF.' : 'Песен пока нет: пройди песню в моде на Psych или Codename.'}</p></div>`}`;
}

async function openCase(kind) {
  opening = true; drawShop();
  try { await roulette(await api.shopOpen(kind), kind); }
  catch (err) { ui.alert(err.message); }
  opening = false; await refresh();
}

function roulette(r, kind) {
  return new Promise(done => {
    const root = $('#modal-root');
    const card = it => `<div class="rl-c" style="--c:${tierOf(it.rarity).col}"><div class="rl-i">${itemIcon(kind === 'skin' ? 'skin' : 'song')}</div><b>${esc(it.name)}</b><span>${esc(it.sub)}</span></div>`;
    root.innerHTML = `<div class="back"><div class="rl"><div class="rl-head"><div class="case-art">${caseSprite(kind, 'rl')}</div><h2 style="margin:0">${kind === 'skin' ? 'Кейс со скинами' : 'Кейс с музыкой'}</h2></div>
      <div class="rl-view"><div class="rl-mark"></div><div class="rl-strip" id="strip">${r.reel.map(card).join('')}</div></div><div id="rlRes" style="min-height:96px"></div></div></div>`;
    const strip = $('#strip'), W = 158, mid = strip.parentElement.clientWidth / 2;
    const target = r.winIndex * W + 14 + Math.random() * (W - 40) - mid;
    sfx.start();
    strip.style.transform = 'translateX(0)'; strip.getBoundingClientRect();
    strip.style.transition = 'transform 6.5s cubic-bezier(.1,.65,.1,1)';
    strip.style.transform = `translateX(${-target}px)`;
    let last = -1, fin = false;
    const loop = () => {
      if (fin) return;
      const k = Math.floor((-new DOMMatrix(getComputedStyle(strip).transform).m41 + mid) / W);
      if (k !== last) { last = k; sfx.tick(); }
      requestAnimationFrame(loop);
    };
    requestAnimationFrame(loop);
    const reveal = () => {
      if (fin) return; fin = true;
      strip.children[r.winIndex].classList.add('win'); sfx.reveal(r.win.rarity);
      const t = tierOf(r.win.rarity);
      $('#rlRes').innerHTML = `<div style="text-align:center"><div style="color:${t.col};font-weight:800;font-size:13px;text-transform:uppercase;letter-spacing:.08em">${esc(t.name)}</div>
        <div style="color:var(--contrast);font-size:22px;font-weight:800">${esc(r.win.name)}</div><div class="muted">${esc(r.win.sub)}</div>
        <p style="margin:8px 0;color:${r.dupe ? 'var(--text)' : 'var(--brand)'}">${r.dupe ? 'Дубликат — возвращено 50¢' : 'Новый предмет добавлен!'}</p>
        <button class="btn brand" id="rlClose">Закрыть</button></div>`;
      $('#rlClose').onclick = () => { root.replaceChildren(); done(); };
    };
    strip.addEventListener('transitionend', reveal, { once: true });
    setTimeout(reveal, 7500);
  });
}

document.addEventListener('click', async e => {
  const st = e.target.closest('[data-stab]'), by = e.target.closest('[data-buy]'), cs = e.target.closest('[data-case]');
  if (st) { shopTab = st.dataset.stab; drawShop(); }
  else if (by && !opening) { try { S = await api.shopBuy({ kind: shopTab, key: by.dataset.buy }); render(); } catch (err) { ui.alert(err.message); } }
  else if (cs && !opening) openCase(cs.dataset.case);
  else if (e.target.closest('[data-locked]')) ui.alert('Скин закрыт: выбей его в кейсе или выкупи в магазине.');
});
