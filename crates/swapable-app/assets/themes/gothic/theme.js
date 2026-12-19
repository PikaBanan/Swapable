// Готика · theme.js: у каждого варианта своё удаление и свои частицы.
//   • pixel   — карта распадается на пиксельные клетки: снимок карты (фон, рамка, фото,
//               подписи) рисуется в закадровом canvas, а затем его клетки разлетаются в
//               canvas, привязанном к текущему положению и наклону карты (плавно);
//   • painted — карта не рассыпается на кусочки: она сереет и тонет в тумане
//               (sw-leave-mist), а с неё поднимаются клубы тумана, угольки и пепел.
// Ещё эффекты: пиксельная пыль/сердца при свайпах, мыши и вороны при открытии пачки.
(() => {
  const app = document.getElementById('app');
  if (!app) return;

  const reduced = () => app.dataset.motion === 'reduced';
  const variant = () => ((app.dataset.theme || '').includes('painted') ? 'painted' : 'pixel');
  const color = (name, fallback) => getComputedStyle(app).getPropertyValue(name).trim() || fallback;
  const rand = (a, b) => a + Math.random() * (b - a);
  const pick = (list) => list[Math.floor(Math.random() * list.length)];
  const SPRITES = 'http://swapable.themes/gothic/';

  function layer() {
    let el = document.getElementById('theme-fx');
    if (!el) {
      el = document.createElement('div');
      el.id = 'theme-fx';
      el.setAttribute('aria-hidden', 'true');
      el.style.cssText = 'position:fixed;inset:0;pointer-events:none;z-index:70;overflow:hidden;';
      document.body.appendChild(el);
    }
    return el;
  }

  // Запускает WAAPI-анимацию лёгкого элемента-частицы и убирает его по окончании.
  function fly(el, frames, timing, life, delay) {
    layer().appendChild(el);
    const anim = el.animate(frames, { duration: life, delay: delay || 0, easing: timing, fill: 'forwards' });
    anim.onfinish = () => el.remove();
  }

  // Квадратик пиксельной пыли.
  function pixelDust(x, y, dx, dy, col, size, life) {
    const sq = document.createElement('span');
    sq.style.cssText = `position:absolute;left:${x}px;top:${y}px;width:${size}px;height:${size}px;margin:${-size / 2}px 0 0 ${-size / 2}px;background:${col};opacity:0;`;
    fly(sq, [
      { transform: 'translate(0, 0)', opacity: 0 },
      { transform: `translate(${dx * 0.35}px, ${dy * 0.35}px)`, opacity: 0.9, offset: 0.25 },
      { transform: `translate(${dx}px, ${dy}px)`, opacity: 0 },
    ], 'cubic-bezier(.2,.7,.3,1)', life, rand(0, 50));
  }

  // Тёплый уголёк (живописная готика).
  function ember(x, y, dx, dy, col, size, life, delay) {
    const dot = document.createElement('span');
    dot.style.cssText = `position:absolute;left:${x}px;top:${y}px;width:${size}px;height:${size}px;margin:${-size / 2}px 0 0 ${-size / 2}px;border-radius:50%;background:${col};box-shadow:0 0 ${size * 2}px ${col};opacity:0;`;
    fly(dot, [
      { transform: 'translate(0, 0) scale(.5)', opacity: 0 },
      { transform: `translate(${dx * 0.3}px, ${dy * 0.3 - 12}px) scale(1)`, opacity: 0.95, offset: 0.3 },
      { transform: `translate(${dx}px, ${dy}px) scale(.4)`, opacity: 0 },
    ], 'cubic-bezier(.2,.7,.3,1)', life, delay === undefined ? rand(0, 70) : delay);
  }

  // Спрайт (мышь/ворон/сердце), летящий из точки.
  function sprite(src, x, y, w, h, dx, dy, rot, life, timing) {
    const img = document.createElement('img');
    img.src = src;
    img.alt = '';
    img.style.cssText = `position:absolute;left:${x}px;top:${y}px;width:${w}px;height:${h}px;margin:${-h / 2}px 0 0 ${-w / 2}px;opacity:0;` +
      (variant() === 'pixel' ? 'image-rendering:pixelated;' : '');
    fly(img, [
      { transform: 'translate(0, 0) scale(.6) rotate(0deg)', opacity: 0 },
      { transform: `translate(${dx * 0.3}px, ${dy * 0.3 - 10}px) scale(1) rotate(${rot * 0.4}deg)`, opacity: 1, offset: 0.2 },
      { transform: `translate(${dx}px, ${dy}px) scale(1.05) rotate(${rot}deg)`, opacity: 0 },
    ], timing, life, rand(0, 60));
  }

  // ---------------------------------------------------------------------------
  // Пиксельное распадание (только gothic-pixel).
  // Карта в момент свайпа может быть сдвинута и наклонена (её тащат мышью), поэтому
  // сначала определяем её позу: центр, угол и масштаб из вычисленного transform.
  // Снимок карты рисуем в её собственных (неповёрнутых) координатах, а canvas ставим
  // ровно на место карты с тем же поворотом и масштабом — распад начинается там, где
  // карта была, и с тем же наклоном.
  // ---------------------------------------------------------------------------
  function cardPose(card) {
    const rect = card.getBoundingClientRect();
    const cs = getComputedStyle(card);
    const m = cs.transform && cs.transform !== 'none' ? new DOMMatrix(cs.transform) : new DOMMatrix();
    const scale = Math.hypot(m.a, m.b) || 1;
    const angle = Math.atan2(m.b, m.a);
    // Обратная матрица только линейной части (поворот/масштаб, без переноса):
    // переводит вектор с экрана в локальные координаты карты.
    const inv = new DOMMatrix([m.a, m.b, m.c, m.d, 0, 0]).inverse();
    return {
      w: card.offsetWidth,
      h: card.offsetHeight,
      cx: rect.left + rect.width / 2,
      cy: rect.top + rect.height / 2,
      scale,
      angle,
      inv,
    };
  }

  // Прямоугольник элемента в локальных координатах карты (центр на экране переводим
  // обратно через обратную матрицу, размеры берём из offsetWidth/offsetHeight).
  function localRect(el, pose) {
    const r = el.getBoundingClientRect();
    const p = new DOMPoint(r.left + r.width / 2 - pose.cx, r.top + r.height / 2 - pose.cy).matrixTransform(pose.inv);
    const w = el.offsetWidth;
    const h = el.offsetHeight;
    return { x: p.x + pose.w / 2 - w / 2, y: p.y + pose.h / 2 - h / 2, w, h };
  }

  // Снимок карты на закадровом canvas: фон, рамка, фото из .card__art img и подписи.
  function snapshotCard(card, pose) {
    const w = pose.w;
    const h = pose.h;
    const src = document.createElement('canvas');
    src.width = w;
    src.height = h;
    const ctx = src.getContext('2d');

    const cardBg = getComputedStyle(card).backgroundColor;
    ctx.fillStyle = cardBg && cardBg !== 'rgba(0, 0, 0, 0)' ? cardBg : '#1b1129';
    ctx.fillRect(0, 0, w, h);

    // Пиксельная рамка: фиолетовый кант, тёмная внутренняя линия, золотые углы-самоцветы.
    ctx.fillStyle = '#5a3a85';
    ctx.fillRect(0, 0, w, 6);
    ctx.fillRect(0, h - 6, w, 6);
    ctx.fillRect(0, 0, 6, h);
    ctx.fillRect(w - 6, 0, 6, h);
    ctx.fillStyle = '#0a0612';
    ctx.fillRect(6, 6, w - 12, 2);
    ctx.fillRect(6, h - 8, w - 12, 2);
    ctx.fillRect(6, 6, 2, h - 12);
    ctx.fillRect(w - 8, 6, 2, h - 12);
    for (const [x, y] of [[1, 1], [w - 9, 1], [1, h - 9], [w - 9, h - 9]]) {
      ctx.fillStyle = '#f2c14e';
      ctx.fillRect(x, y, 8, 8);
      ctx.fillStyle = '#e05263';
      ctx.fillRect(x + 2, y + 2, 4, 4);
    }

    // Фото: миниатюра из .card__art img с учётом object-fit: contain.
    const art = card.querySelector('.card__art');
    if (art) {
      const a = localRect(art, pose);
      ctx.save();
      ctx.beginPath();
      ctx.rect(a.x, a.y, a.w, a.h);
      ctx.clip();
      const artBg = getComputedStyle(art).backgroundColor;
      ctx.fillStyle = artBg && artBg !== 'rgba(0, 0, 0, 0)' ? artBg : '#0b0711';
      ctx.fillRect(a.x, a.y, a.w, a.h);
      const img = art.querySelector('img');
      if (img && img.complete && img.naturalWidth > 0) {
        const s = Math.min(a.w / img.naturalWidth, a.h / img.naturalHeight);
        const dw = img.naturalWidth * s;
        const dh = img.naturalHeight * s;
        try {
          ctx.drawImage(img, a.x + (a.w - dw) / 2, a.y + (a.h - dh) / 2, dw, dh);
        } catch (_) { /* картинка ещё не готова — останется фон */ }
      }
      ctx.restore();
    }

    // Подписи: название, строка метаданных и папка (в «Только фото» они внизу).
    for (const [selector, weight, fallbackColor] of [
      ['.card__title', '700', '#f2c14e'],
      ['.card__type', '600', '#a895bd'],
      ['.card__text', '600', '#a895bd'],
    ]) {
      const el = card.querySelector(selector);
      if (!el) continue;
      const r = localRect(el, pose);
      const cs = getComputedStyle(el);
      const size = Math.round(parseFloat(cs.fontSize) || 12);
      ctx.save();
      ctx.beginPath();
      ctx.rect(r.x, r.y, r.w, r.h);
      ctx.clip();
      ctx.font = `${weight} ${size}px ${cs.fontFamily || 'monospace'}`;
      ctx.fillStyle = cs.color || fallbackColor;
      ctx.textBaseline = 'middle';
      ctx.fillText(el.innerText.trim(), r.x, r.y + r.h / 2, r.w);
      ctx.restore();
    }
    return src;
  }

  function crumbleCard(card) {
    if (!card || !card.isConnected) return;
    const pose = cardPose(card);
    if (!(pose.w > 0) || !(pose.h > 0)) return;
    const src = snapshotCard(card, pose);
    const w = pose.w;
    const h = pose.h;
    // Canvas — во всё окно: клетки улетают за левый край экрана, поэтому карточный
    // прямоугольник их бы обрезал. Позу карты (центр, наклон, масштаб) задаёт контекст
    // при отрисовке, так что в начале распад совпадает с картой пиксель в пиксель.
    const canvas = document.createElement('canvas');
    canvas.width = window.innerWidth;
    canvas.height = window.innerHeight;
    canvas.style.cssText = `position:fixed;inset:0;width:${window.innerWidth}px;height:${window.innerHeight}px;pointer-events:none;z-index:70;`;
    layer().appendChild(canvas);
    const ctx = canvas.getContext('2d');

    const cell = 20;
    const cols = Math.ceil(w / cell);
    const rows = Math.ceil(h / cell);
    // Отброс влево — зеркало вылета вправо (sw-leave-right: 75vw + 220px, +24°):
    // клетки улетают за левый край, а по дороге рассыпаются и доворачиваются
    // против часовой. Так и свайп влево, и кнопка «Удалить» отбрасывают карту влево.
    const viewW = window.innerWidth;
    const throwPx = -(viewW * 0.75 + 220);
    const throwSpin = -0.42;
    const cells = [];
    for (let gy = 0; gy < rows; gy++) {
      for (let gx = 0; gx < cols; gx++) {
        const col = gx / cols;
        const row = gy / rows;
        const cw = Math.min(cell, w - gx * cell);
        const ch = Math.min(cell, h - gy * cell);
        cells.push({
          sx: gx * cell,
          sy: gy * cell,
          cw,
          ch,
          // Позиция клетки относительно центра карты (локальные координаты).
          lx: gx * cell + cw / 2 - w / 2,
          ly: gy * cell + ch / 2 - h / 2,
          // Небольшая пауза в начале, чтобы исходная карта под canvas успела погаснуть.
          delay: 20 + col * 30 + row * 22 + rand(0, 24),
          life: rand(480, 640),
          throwX: throwPx + rand(-46, 46),
          dx: (gx - cols / 2) * 1.6 - 14 + rand(-12, 12),
          dy: 18 + gy * 1.8 + rand(0, 34),
          lift: -rand(6, 46),
          rot: rand(-0.6, 0.6),
          shrink: rand(0.45, 0.7),
        });
      }
    }

    const start = performance.now();
    const end = cells.reduce((max, c) => Math.max(max, c.delay + c.life), 0) + 40;
    const vw = window.innerWidth;
    const vh = window.innerHeight;
    function frame(now) {
      const t = now - start;
      if (t > end || !canvas.isConnected) {
        canvas.remove();
        return;
      }
      ctx.clearRect(0, 0, vw, vh);
      // Ставим систему координат в текущую позу карты (центр, наклон, масштаб):
      // клетки рисуются в её локальных координатах, а летят уже по экрану.
      ctx.save();
      ctx.translate(pose.cx, pose.cy);
      ctx.rotate(pose.angle);
      ctx.scale(pose.scale, pose.scale);
      for (const c of cells) {
        const raw = (t - c.delay) / c.life;
        if (raw >= 1) continue;
        const p = raw <= 0 ? 0 : raw;
        // Плавное торможение: клетка срывается с места и мягко доигрывает полёт.
        const e = 1 - (1 - p) * (1 - p);
        const alpha = e < 0.72 ? 1 : Math.max(0, 1 - (e - 0.72) / 0.28);
        const sc = 1 - (1 - c.shrink) * e;
        // Общий доворот карты при полёте + индивидуальный разлёт клетки.
        const ang = throwSpin * e;
        const ca = Math.cos(ang);
        const sa = Math.sin(ang);
        const cx = c.lx * ca - c.ly * sa + c.throwX * e + c.dx * e;
        const cy = c.lx * sa + c.ly * ca + c.dy * e + c.lift * e;
        ctx.save();
        ctx.globalAlpha = alpha;
        ctx.translate(cx, cy);
        if (c.rot) ctx.rotate(c.rot * e);
        ctx.scale(sc, sc);
        ctx.drawImage(src, c.sx, c.sy, c.cw, c.ch, -c.cw / 2, -c.ch / 2, c.cw, c.ch);
        ctx.restore();
      }
      ctx.restore();
      requestAnimationFrame(frame);
    }
    requestAnimationFrame(frame);
  }

  // ---------------------------------------------------------------------------
  // Удаление в живописной готике (свой эффект, без распада на кусочки):
  // карта сереет и тонет в тумане (CSS sw-leave-mist), а здесь — клубы тумана,
  // угольки и хлопья пепла, поднимающиеся с неё.
  // ---------------------------------------------------------------------------
  function mistLeave(left, top, w, h) {
    const gold = color('--favorite', '#e9b44c');
    const crimson = color('--delete', '#d5475a');
    const cx = left + w / 2;
    const cy = top + h / 2;

    // Клубы тумана: мягкие тёмно-лиловые пятна, уплывающие вслед за картой влево и тающие.
    for (let i = 0; i < 4; i++) {
      const size = (w + h) * rand(0.28, 0.42);
      const blob = document.createElement('span');
      blob.style.cssText =
        `position:absolute;left:${cx + rand(-w * 0.22, w * 0.22)}px;top:${cy + rand(-h * 0.2, h * 0.2)}px;` +
        `width:${size}px;height:${size}px;margin:${-size / 2}px 0 0 ${-size / 2}px;border-radius:50%;` +
        'background:radial-gradient(closest-side, rgba(96, 62, 116, .5), rgba(58, 36, 74, .22) 55%, transparent 72%);opacity:0;';
      fly(blob, [
        { transform: 'translate(0, 0) scale(.55)', opacity: 0 },
        { transform: `translate(${-rand(w * 0.16, w * 0.26)}px, ${rand(-30, -10)}px) scale(1)`, opacity: 0.85, offset: 0.35 },
        { transform: `translate(${-rand(w * 0.5, w * 0.85)}px, ${-rand(36, 86)}px) scale(1.35)`, opacity: 0 },
      ], 'cubic-bezier(.2,.6,.3,1)', rand(640, 900), 40 + i * 40);
    }
    // Угольки и хлопья пепла сносятся влево вместе с картой.
    for (let i = 0; i < 9; i++) {
      ember(left + rand(12, w - 12), top + rand(12, h - 12), -rand(w * 0.3, w * 0.75), -rand(50, 140), pick([crimson, gold, '#f6d27a']), rand(3.5, 7), rand(620, 980), 60 + rand(0, 160));
    }
    for (let i = 0; i < 12; i++) {
      const size = rand(3, 7);
      const flake = document.createElement('span');
      flake.style.cssText = `position:absolute;left:${left + rand(10, w - 10)}px;top:${top + rand(10, h - 10)}px;width:${size}px;height:${size}px;border-radius:${Math.random() < 0.5 ? '50%' : '2px'};background:${pick(['#8c8197', '#5d5468', '#c7b6bf', '#6d5d7a'])};opacity:0;`;
      const dx = -rand(w * 0.25, w * 0.7);
      const dy = -rand(36, 120);
      fly(flake, [
        { transform: 'translate(0, 0) scale(1)', opacity: 0 },
        { transform: `translate(${dx * 0.35}px, ${dy * 0.35}px) scale(1.05)`, opacity: 0.9, offset: 0.28 },
        { transform: `translate(${dx}px, ${dy}px) scale(.35) rotate(${rand(-90, 90)}deg)`, opacity: 0 },
      ], 'cubic-bezier(.25,.6,.35,1)', rand(560, 940), 70 + rand(0, 150));
    }
  }

  window.SwapableTheme.register({
    onFling({ dir, x, y, left, top, w, h, card }) {
      if (reduced() || !Number.isFinite(x) || !Number.isFinite(y)) return;
      const pixel = variant() === 'pixel';
      const rectOk = Number.isFinite(left) && Number.isFinite(top) && w > 0 && h > 0;
      const gold = color('--favorite', pixel ? '#f2c14e' : '#e9b44c');
      const crimson = color('--delete', pixel ? '#e05263' : '#d5475a');

      // Удаление: у каждого варианта своё.
      if (dir === 'left' && rectOk) {
        if (pixel) {
          // Пиксель-арт: карта распадается на клетки (canvas на месте карты, с её наклоном).
          crumbleCard(card);
          for (let i = 0; i < 8; i++) pixelDust(x + rand(-40, 40), y + rand(-60, 60), rand(-70, 70), rand(30, 150), pick([gold, crimson, '#efe6d8', color('--outline', '#5a3a85')]), rand(4, 8), rand(440, 700));
        } else {
          // Живописная: карта тонет в тумане, с неё поднимаются угольки и пепел.
          mistLeave(left, top, w, h);
        }
        return;
      }

      const violet = color('--outline', '#5a3a85');
      const ghost = color('--keep', '#8fd18a');
      const sign = dir === 'left' ? -1 : dir === 'right' ? 1 : 0;
      const up = dir === 'up' ? -1 : dir === 'down' ? 1 : 0;

      if (dir === 'up') {
        // Избранное: сердечки-иконки + искры.
        const hearts = SPRITES + (pixel ? 'icons/pixel/favorite.png' : 'icons/painted/favorite.svg');
        for (let i = 0; i < 5; i++) sprite(hearts, x + rand(-26, 26), y + rand(-20, 20), pixel ? 18 : 22, pixel ? 18 : 22, rand(-70, 70), rand(-150, -70), rand(-18, 18), rand(520, 800), pixel ? 'steps(7, end)' : 'cubic-bezier(.2,.7,.3,1)');
        for (let i = 0; i < 5; i++) (pixel ? pixelDust : ember)(x + rand(-24, 24), y + rand(-24, 24), rand(-80, 80), rand(-120, -40), pick([gold, crimson, violet]), pixel ? rand(4, 8) : rand(4, 7), rand(450, 700));
        return;
      }
      const col = dir === 'right' ? ghost : gold;
      for (let i = 0; i < 10; i++) {
        const dx = sign * rand(80, 180) + rand(-30, 30);
        const dy = up * rand(60, 150) - 20 + rand(-30, 30);
        if (pixel) pixelDust(x + rand(-26, 26), y + rand(-30, 30), dx, dy, pick([col, gold, violet]), rand(4, 9), rand(380, 620));
        else ember(x + rand(-26, 26), y + rand(-30, 30), dx * 0.7, dy - 40, pick([col, gold, '#f6d27a']), rand(3.5, 7), rand(520, 820));
      }
    },

    onPackOpened({ x, y }) {
      if (reduced() || !Number.isFinite(x) || !Number.isFinite(y)) return;
      const pixel = variant() === 'pixel';
      const gold = color('--favorite', '#f2c14e');
      const crimson = color('--delete', '#d5475a');
      if (pixel) {
        for (let i = 0; i < 6; i++) {
          const a = rand(-Math.PI * 0.9, -Math.PI * 0.1);
          sprite(SPRITES + 'sprites/pixel/bat.png', x + rand(-16, 16), y + 30, 32, 24, Math.cos(a) * rand(110, 210), Math.sin(a) * rand(110, 190), rand(-24, 24), rand(650, 950), 'steps(9, end)');
        }
        for (let i = 0; i < 14; i++) pixelDust(x + rand(-18, 18), y + rand(-10, 30), rand(-150, 150), rand(-140, 40), pick([gold, crimson, '#efe6d8']), rand(4, 8), rand(450, 760));
      } else {
        for (let i = 0; i < 4; i++) {
          const a = rand(-Math.PI * 0.85, -Math.PI * 0.15);
          sprite(SPRITES + 'sprites/painted/bat.svg', x + rand(-16, 16), y + 30, 58, 36, Math.cos(a) * rand(120, 210), Math.sin(a) * rand(110, 190), rand(-14, 14), rand(800, 1100), 'cubic-bezier(.2,.6,.3,1)');
        }
        for (let i = 0; i < 14; i++) ember(x + rand(-20, 20), y + rand(-10, 30), rand(-120, 120), rand(-130, 30), pick([gold, crimson, '#f6d27a']), rand(3.5, 7), rand(600, 950));
      }
    },
  });
})();
