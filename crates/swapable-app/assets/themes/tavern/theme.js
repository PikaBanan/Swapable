// Таверна · theme.js: огонь, угольки, искры и пламя из бустера.
//   • tavern-pixel   — пиксельные частицы: квадратики пламени и дыма, ступенчатые спрайты;
//   • tavern-painted — живые языки пламени, тёплые угольки и клубы дыма.
// Удаление (dir === 'left') — отброс влево и сгорание на лету: карта улетает влево
// зеркально вылету вправо (CSS-анимации sw-leave-burn-pixel / sw-leave-burn-painted),
// а здесь вдоль её пути летят пламя, угольки и дым.
(() => {
  const app = document.getElementById('app');
  if (!app) return;

  const reduced = () => app.dataset.motion === 'reduced';
  const variant = () => ((app.dataset.theme || '').includes('painted') ? 'painted' : 'pixel');
  const color = (name, fallback) => getComputedStyle(app).getPropertyValue(name).trim() || fallback;
  const rand = (a, b) => a + Math.random() * (b - a);
  const pick = (list) => list[Math.floor(Math.random() * list.length)];
  const SPRITES = 'http://swapable.themes/tavern/';

  const FIRE = ['#ffd75e', '#ffb23e', '#ff8a2e', '#f05a3c'];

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

  // Квадратик пиксельного пламени / дыма / искр.
  function px(x, y, dx, dy, col, size, life, delay) {
    const sq = document.createElement('span');
    sq.style.cssText = `position:absolute;left:${x}px;top:${y}px;width:${size}px;height:${size}px;margin:${-size / 2}px 0 0 ${-size / 2}px;background:${col};opacity:0;`;
    fly(sq, [
      { transform: 'translate(0, 0) scale(.7)', opacity: 0 },
      { transform: `translate(${dx * 0.3}px, ${dy * 0.3}px) scale(1)`, opacity: 0.95, offset: 0.22 },
      { transform: `translate(${dx}px, ${dy}px) scale(.55)`, opacity: 0 },
    ], 'steps(9, end)', life, delay === undefined ? rand(0, 60) : delay);
  }

  // Тёплый уголёк (живописная таверна).
  function ember(x, y, dx, dy, col, size, life, delay) {
    const dot = document.createElement('span');
    dot.style.cssText = `position:absolute;left:${x}px;top:${y}px;width:${size}px;height:${size}px;margin:${-size / 2}px 0 0 ${-size / 2}px;border-radius:50%;background:${col};box-shadow:0 0 ${size * 2.2}px ${col};opacity:0;`;
    fly(dot, [
      { transform: 'translate(0, 0) scale(.5)', opacity: 0 },
      { transform: `translate(${dx * 0.3}px, ${dy * 0.3 - 10}px) scale(1)`, opacity: 0.95, offset: 0.28 },
      { transform: `translate(${dx}px, ${dy}px) scale(.35)`, opacity: 0 },
    ], 'cubic-bezier(.2,.7,.3,1)', life, delay === undefined ? rand(0, 80) : delay);
  }

  // Клуб дыма (живописная таверна).
  function smoke(x, y, dx, dy, size, life, delay) {
    const blob = document.createElement('span');
    blob.style.cssText =
      `position:absolute;left:${x}px;top:${y}px;width:${size}px;height:${size}px;margin:${-size / 2}px 0 0 ${-size / 2}px;border-radius:50%;` +
      'background:radial-gradient(closest-side, rgba(52, 34, 24, .55), rgba(30, 18, 12, .24) 55%, transparent 72%);opacity:0;';
    fly(blob, [
      { transform: 'translate(0, 0) scale(.5)', opacity: 0 },
      { transform: `translate(${dx * 0.35}px, ${dy * 0.35}px) scale(1)`, opacity: 0.85, offset: 0.3 },
      { transform: `translate(${dx}px, ${dy}px) scale(1.5)`, opacity: 0 },
    ], 'cubic-bezier(.2,.6,.3,1)', life, delay);
  }

  // Спрайт-язык пламени (или сердечко), летящий из точки.
  function sprite(src, x, y, w, h, frames, life, delay, timing) {
    const img = document.createElement('img');
    img.src = src;
    img.alt = '';
    img.style.cssText = `position:absolute;left:${x}px;top:${y}px;width:${w}px;height:${h}px;margin:${-h / 2}px 0 0 ${-w / 2}px;opacity:0;` +
      (variant() === 'pixel' ? 'image-rendering:pixelated;' : '');
    fly(img, frames, timing, life, delay);
  }

  // Значение cubic-bezier(x1, y1, x2, y2) в точке p (0…1) — как в CSS-анимации.
  function bezier(p, x1, y1, x2, y2) {
    const coord = (t, a, b) => (((1 - 3 * b + 3 * a) * t + (3 * b - 6 * a)) * t + 3 * a) * t;
    const slope = (t, a, b) => 3 * (1 - 3 * b + 3 * a) * t * t + 2 * (3 * b - 6 * a) * t + 3 * a;
    let t = p;
    for (let i = 0; i < 6; i++) {
      const x = coord(t, x1, x2) - p;
      const d = slope(t, x1, x2);
      if (Math.abs(x) < 1e-4 || Math.abs(d) < 1e-5) break;
      t -= x / d;
    }
    t = Math.min(1, Math.max(0, t));
    return coord(t, y1, y2);
  }

  // Где окажется центр карты в момент t (мс) своего вылета влево. Траектория и
  // тайминги повторяют sw-leave-burn-pixel / sw-leave-burn-painted:
  //   • painted — cubic-bezier(.45, 0, .7, 1) за 620 мс (--motion 380 + 240);
  //   • pixel   — steps(10, end) за 440 мс (--motion 260 + 180).
  // Конец пути — зеркало sw-leave-right: translate(-75vw - 220px, -60px).
  function throwPoint(card, left, top, w, h, at, pixel) {
    const dragX = card ? parseFloat(card.style.getPropertyValue('--drag-x')) || 0 : 0;
    const dragY = card ? parseFloat(card.style.getPropertyValue('--drag-y')) || 0 : 0;
    const cx = left + w / 2;
    const cy = top + h / 2;
    // «Спокойное» положение карты (без перетаскивания) — от него считается transform.
    const restX = cx - dragX;
    const restY = cy - dragY;
    const endX = -(window.innerWidth * 0.75 + 220);
    const endY = -60;
    const duration = pixel ? 440 : 620;
    const p = Math.min(1, Math.max(0, at / duration));
    const e = pixel ? Math.floor(p * 10) / 10 : bezier(p, 0.45, 0, 0.7, 1);
    return {
      x: restX + dragX + (endX - dragX) * e,
      y: restY + dragY + (endY - dragY) * e,
    };
  }

  // Пламя вслед за картой при удалении: частицы появляются вдоль её пути влево,
  // поэтому огонь именно летит вместе с картой, а не горит на старом месте.
  function fireFromCard(card, left, top, w, h, pixel) {
    if (pixel) {
      // Пиксельные искры и дым — по всей траектории полёта.
      for (let i = 0; i < 16; i++) {
        const delay = (i / 16) * 360 + rand(0, 20);
        const pt = throwPoint(card, left, top, w, h, delay, true);
        px(pt.x + rand(-w * 0.32, w * 0.32), pt.y + rand(-h * 0.18, h * 0.36), -rand(20, 70), -rand(60, 150), pick(FIRE), rand(4, 9), rand(380, 620), delay);
      }
      for (let i = 0; i < 8; i++) {
        const delay = 40 + (i / 8) * 340 + rand(0, 20);
        const pt = throwPoint(card, left, top, w, h, delay, true);
        px(pt.x + rand(-w * 0.28, w * 0.28), pt.y + rand(-h * 0.2, h * 0.25), -rand(16, 50), -rand(80, 160), pick(['#3a2418', '#553a26', '#24140c']), rand(6, 10), rand(440, 680), delay);
      }
      for (let i = 0; i < 4; i++) {
        const delay = 40 + i * 80 + rand(0, 20);
        const pt = throwPoint(card, left, top, w, h, delay, true);
        sprite(SPRITES + 'sprites/pixel/flame.png', pt.x + rand(-w * 0.2, w * 0.2), pt.y + rand(-h * 0.1, h * 0.3), 36, 27, [
          { transform: 'translate(0, 0) scale(.7)', opacity: 0 },
          { transform: `translate(${-rand(16, 34)}px, ${-rand(30, 54)}px) scale(1.08)`, opacity: 1, offset: 0.3 },
          { transform: `translate(${-rand(44, 78)}px, ${-rand(70, 110)}px) scale(.55)`, opacity: 0 },
        ], rand(400, 560), delay, 'steps(8, end)');
      }
      return;
    }
    // Живописная: языки пламени, угольки и клубы дыма летят вслед за бросаемой картой.
    for (let i = 0; i < 6; i++) {
      const delay = 30 + i * 88 + rand(0, 24);
      const pt = throwPoint(card, left, top, w, h, delay, false);
      sprite(SPRITES + 'sprites/painted/flame.svg', pt.x + rand(-w * 0.24, w * 0.24), pt.y + rand(-h * 0.18, h * 0.3), 70, 54, [
        { transform: 'translate(0, 0) scale(.5)', opacity: 0 },
        { transform: `translate(${-rand(30, 56)}px, ${-rand(26, 58)}px) scale(1.06)`, opacity: 1, offset: 0.3 },
        { transform: `translate(${-rand(80, 130)}px, ${-rand(56, 110)}px) scale(.58)`, opacity: 0 },
      ], rand(500, 700), delay, 'cubic-bezier(.2,.6,.3,1)');
    }
    for (let i = 0; i < 16; i++) {
      const delay = 20 + (i / 16) * 480 + rand(0, 30);
      const pt = throwPoint(card, left, top, w, h, delay, false);
      ember(pt.x + rand(-w * 0.3, w * 0.3), pt.y + rand(-h * 0.2, h * 0.32), -rand(40, 110), -rand(40, 130), pick([...FIRE, '#ffe996']), rand(3.5, 7), rand(540, 860), delay);
    }
    for (let i = 0; i < 5; i++) {
      const delay = 90 + i * 95 + rand(0, 30);
      const pt = throwPoint(card, left, top, w, h, delay, false);
      smoke(pt.x + rand(-w * 0.2, w * 0.2), pt.y + rand(-h * 0.15, h * 0.25), -rand(50, 110), -rand(40, 110), (w + h) * rand(0.24, 0.38), rand(620, 920), delay);
    }
  }

  window.SwapableTheme.register({
    onFling({ dir, x, y, left, top, w, h, card }) {
      if (reduced() || !Number.isFinite(x) || !Number.isFinite(y)) return;
      const pixel = variant() === 'pixel';
      const rectOk = Number.isFinite(left) && Number.isFinite(top) && w > 0 && h > 0;
      const gold = color('--favorite', pixel ? '#ffc94a' : '#f2b84b');
      const green = color('--keep', pixel ? '#8fd16a' : '#9fd07a');
      const crimson = color('--delete', pixel ? '#f05a3c' : '#e8583e');
      const accent = color('--accent', '#fab387');

      // Удаление — отброс влево и сгорание на лету (CSS-анимация карты + пламя,
      // угольки и дым вдоль её пути).
      if (dir === 'left') {
        if (rectOk) fireFromCard(card, left, top, w, h, pixel);
        return;
      }

      if (dir === 'up') {
        // Избранное: золотые сердечки и тёплые искры.
        const hearts = SPRITES + (pixel ? 'icons/pixel/favorite.png' : 'icons/painted/favorite.svg');
        for (let i = 0; i < 5; i++) {
          const hx = x + rand(-26, 26);
          const hy = y + rand(-20, 20);
          const dx = rand(-70, 70);
          const dy = rand(-160, -80);
          if (pixel) {
            sprite(hearts, hx, hy, 22, 22, [
              { transform: 'translate(0, 0) scale(.5)', opacity: 0 },
              { transform: `translate(${dx * 0.35}px, ${dy * 0.35}px) scale(1)`, opacity: 1, offset: 0.25 },
              { transform: `translate(${dx}px, ${dy}px) scale(.7)`, opacity: 0 },
            ], rand(540, 820), rand(0, 60), 'steps(7, end)');
          } else {
            sprite(hearts, hx, hy, 24, 24, [
              { transform: 'translate(0, 0) scale(.4) rotate(0deg)', opacity: 0 },
              { transform: `translate(${dx * 0.4}px, ${dy * 0.4}px) scale(1.1) rotate(-8deg)`, opacity: 1, offset: 0.3 },
              { transform: `translate(${dx}px, ${dy}px) scale(.7) rotate(10deg)`, opacity: 0 },
            ], rand(600, 880), rand(0, 60), 'cubic-bezier(.2,.7,.3,1)');
          }
        }
        for (let i = 0; i < 6; i++) {
          const sx = x + rand(-24, 24);
          const sy = y + rand(-24, 24);
          const dx = rand(-80, 80);
          const dy = rand(-130, -50);
          if (pixel) px(sx, sy, dx, dy, pick([gold, '#ffe996', accent]), rand(4, 8), rand(460, 700));
          else ember(sx, sy, dx, dy, pick([gold, '#ffe996', accent]), rand(4, 7), rand(520, 800));
        }
        return;
      }

      if (dir === 'right') {
        // Оставить: зелёно-золотые искры.
        for (let i = 0; i < 10; i++) {
          const sx = x + rand(-26, 26);
          const sy = y + rand(-30, 30);
          const dx = rand(90, 190);
          const dy = rand(-100, 30);
          if (pixel) px(sx, sy, dx, dy, pick([green, gold, '#ffe996']), rand(4, 9), rand(400, 660));
          else ember(sx, sy, dx, dy, pick([green, gold, '#ffe996']), rand(3.5, 7), rand(520, 820));
        }
        return;
      }

      // «Позже»: тёплые искры медленно оседают вниз.
      for (let i = 0; i < 8; i++) {
        const sx = x + rand(-26, 26);
        const sy = y + rand(-10, 30);
        const dx = rand(-40, 40);
        const dy = rand(70, 150);
        if (pixel) px(sx, sy, dx, dy, pick([gold, accent, '#ffe996']), rand(3.5, 7), rand(460, 720));
        else ember(sx, sy, dx, dy, pick([gold, accent, '#ffe996']), rand(3.5, 6), rand(560, 860));
      }
    },

    onPackOpened({ x, y }) {
      if (reduced() || !Number.isFinite(x) || !Number.isFinite(y)) return;
      const pixel = variant() === 'pixel';
      const gold = color('--favorite', pixel ? '#ffc94a' : '#f2b84b');
      const accent = color('--accent', '#fab387');
      if (pixel) {
        for (let i = 0; i < 6; i++) {
          const a = rand(-Math.PI * 0.9, -Math.PI * 0.1);
          const dx = Math.cos(a) * rand(110, 210);
          const dy = Math.sin(a) * rand(110, 190);
          sprite(SPRITES + 'sprites/pixel/flame.png', x + rand(-16, 16), y + 24, 36, 27, [
            { transform: 'translate(0, 0) scale(.5)', opacity: 0 },
            { transform: `translate(${dx * 0.35}px, ${dy * 0.35}px) scale(1)`, opacity: 1, offset: 0.25 },
            { transform: `translate(${dx}px, ${dy}px) scale(.6)`, opacity: 0 },
          ], rand(640, 920), rand(0, 70), 'steps(9, end)');
        }
        for (let i = 0; i < 16; i++) px(x + rand(-18, 18), y + rand(-6, 28), rand(-150, 150), rand(-150, 30), pick([...FIRE, gold]), rand(4, 8), rand(440, 760), rand(0, 80));
      } else {
        for (let i = 0; i < 4; i++) {
          const a = rand(-Math.PI * 0.85, -Math.PI * 0.15);
          const dx = Math.cos(a) * rand(110, 200);
          const dy = Math.sin(a) * rand(100, 180);
          sprite(SPRITES + 'sprites/painted/flame.svg', x + rand(-16, 16), y + 24, 54, 42, [
            { transform: 'translate(0, 0) scale(.5)', opacity: 0 },
            { transform: `translate(${dx * 0.35}px, ${dy * 0.35}px) scale(1.05)`, opacity: 1, offset: 0.28 },
            { transform: `translate(${dx}px, ${dy}px) scale(.65)`, opacity: 0 },
          ], rand(780, 1080), rand(0, 70), 'cubic-bezier(.2,.6,.3,1)');
        }
        for (let i = 0; i < 16; i++) ember(x + rand(-20, 20), y + rand(-6, 28), rand(-130, 130), rand(-140, 30), pick([...FIRE, gold, accent]), rand(3.5, 7), rand(600, 950), rand(0, 90));
      }
    },
  });
})();
