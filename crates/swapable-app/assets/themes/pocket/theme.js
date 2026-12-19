// Карманные монстры · theme.js: звёздные шары, искры и корзина для удалённых карт.
//   • pocket-pixel   — пиксельные квадратики-искры, ступенчатые анимации;
//   • pocket-painted — мягкие светящиеся искры и золотые звёздочки.
// Удаление (dir === 'left') — отправка в корзину: карта по дуге улетает в мусорное
// ведро, которое выскакивает слева внизу; крышка открывается, карта падает внутрь,
// крышка захлопывается. Координаты ведра передаются карте через --trash-* (их читает
// sw-leave-trash в theme.css). При сокращённых анимациях ведро не создаётся — карта
// просто улетает влево по запасным значениям переменных.
(() => {
  const app = document.getElementById('app');
  if (!app) return;

  const reduced = () => app.dataset.motion === 'reduced';
  const variant = () => ((app.dataset.theme || '').includes('painted') ? 'painted' : 'pixel');
  const color = (name, fallback) => getComputedStyle(app).getPropertyValue(name).trim() || fallback;
  const rand = (a, b) => a + Math.random() * (b - a);
  const pick = (list) => list[Math.floor(Math.random() * list.length)];
  const SPRITES = 'http://swapable.themes/pocket/';
  const clamp = (v, lo, hi) => Math.min(hi, Math.max(lo, v));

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

  function fly(el, frames, timing, life, delay) {
    layer().appendChild(el);
    const anim = el.animate(frames, { duration: life, delay: delay || 0, easing: timing, fill: 'forwards' });
    anim.onfinish = () => el.remove();
  }

  // Пиксельная искра-квадратик.
  function px(x, y, dx, dy, col, size, life, delay) {
    const sq = document.createElement('span');
    sq.style.cssText = `position:absolute;left:${x}px;top:${y}px;width:${size}px;height:${size}px;margin:${-size / 2}px 0 0 ${-size / 2}px;background:${col};opacity:0;`;
    fly(sq, [
      { transform: 'translate(0, 0) scale(.6)', opacity: 0 },
      { transform: `translate(${dx * 0.35}px, ${dy * 0.35}px) scale(1)`, opacity: 0.95, offset: 0.25 },
      { transform: `translate(${dx}px, ${dy}px) scale(.5)`, opacity: 0 },
    ], 'steps(8, end)', life, delay === undefined ? rand(0, 60) : delay);
  }

  // Светящаяся искра (живописная).
  function spark(x, y, dx, dy, col, size, life, delay) {
    const dot = document.createElement('span');
    dot.style.cssText = `position:absolute;left:${x}px;top:${y}px;width:${size}px;height:${size}px;margin:${-size / 2}px 0 0 ${-size / 2}px;border-radius:50%;background:${col};box-shadow:0 0 ${size * 2}px ${col};opacity:0;`;
    fly(dot, [
      { transform: 'translate(0, 0) scale(.4)', opacity: 0 },
      { transform: `translate(${dx * 0.35}px, ${dy * 0.35 - 8}px) scale(1)`, opacity: 0.95, offset: 0.28 },
      { transform: `translate(${dx}px, ${dy}px) scale(.5)`, opacity: 0 },
    ], 'cubic-bezier(.2,.7,.3,1)', life, delay === undefined ? rand(0, 70) : delay);
  }

  // Спрайт (звёздный шар / сердце), летящий из точки.
  function sprite(src, x, y, w, h, frames, life, delay, timing) {
    const img = document.createElement('img');
    img.src = src;
    img.alt = '';
    img.style.cssText = `position:absolute;left:${x}px;top:${y}px;width:${w}px;height:${h}px;margin:${-h / 2}px 0 0 ${-w / 2}px;opacity:0;` +
      (variant() === 'pixel' ? 'image-rendering:pixelated;' : '');
    fly(img, frames, timing, life, delay);
  }

  // ---------------------------------------------------------------------------
  // Корзина: появляется слева внизу, крышка открывается, карта падает внутрь,
  // крышка захлопывается с облачком пыли, ведро исчезает.
  // ---------------------------------------------------------------------------
  function sendToTrash(card, left, top, w, h) {
    const stack = document.querySelector('.deck__stack') || card.parentElement;
    const sr = stack ? stack.getBoundingClientRect() : { left, width: w, bottom: top + h };
    const vw = window.innerWidth;
    const vh = window.innerHeight;
    // .deck__stack занимает всю ширину колоды, а карта стоит по центру — берём её
    // «спокойное» положение без учёта перетаскивания и ставим ведро левее карты,
    // у нижнего края колоды.
    const restLeft = sr.left + (sr.width - card.offsetWidth) / 2;
    const bx = clamp(restLeft - 86, 56, Math.max(56, vw - 60));
    const binTop = clamp(sr.bottom - 96, 72, Math.max(72, vh - 150));
    const cx = left + w / 2;
    const cy = top + h / 2;
    const mouthY = binTop + 46;
    const tx = bx - cx;
    const ty = mouthY - cy;

    // Поза карты: она летит по дуге к горловине ведра и там уменьшается.
    card.style.setProperty('--trash-x', `${tx}px`);
    card.style.setProperty('--trash-y', `${ty}px`);
    card.style.setProperty('--trash-mx', `${tx * 0.52}px`);
    card.style.setProperty('--trash-my', `${ty * 0.55 - 84}px`);

    const pixel = variant() === 'pixel';
    const travel = pixel ? 460 : 560; // совпадает с длительностью sw-leave-trash
    const easer = pixel ? 'steps(5, end)' : 'cubic-bezier(.2,.8,.3,1)';

    const bin = document.createElement('div');
    bin.className = 'sw-bin ' + (pixel ? 'sw-bin--pixel' : 'sw-bin--painted');
    bin.style.left = `${bx - 38}px`;
    bin.style.top = `${binTop}px`;
    bin.innerHTML = '<span class="sw-bin__body"></span><span class="sw-bin__lid"></span>';
    layer().appendChild(bin);
    const lid = bin.querySelector('.sw-bin__lid');

    // Появление ведра (чуть подпрыгивает).
    bin.animate([
      { transform: 'translateY(28px) scale(.35)', opacity: 0 },
      { transform: 'translateY(-4px) scale(1.08)', opacity: 1, offset: 0.68 },
      { transform: 'translateY(0) scale(1)', opacity: 1 },
    ], { duration: 230, easing: easer, fill: 'forwards' });

    // Крышка открывается...
    lid.animate([
      { transform: 'rotate(0deg) translate(0, 0)' },
      { transform: 'rotate(-108deg) translate(-12px, -8px)' },
    ], { duration: 200, easing: easer, fill: 'forwards' });

    // ...и захлопывается, когда карта уже внутри (с лёгким отскоком).
    const closeAt = Math.round(travel * 0.7);
    lid.animate([
      { transform: 'rotate(-108deg) translate(-12px, -8px)' },
      { transform: 'rotate(10deg) translate(0, 0)', offset: 0.7 },
      { transform: 'rotate(0deg) translate(0, 0)' },
    ], { duration: 230, delay: closeAt, easing: easer, fill: 'forwards' });

    // Облачко пыли/искр из ведра в момент захлопывания.
    const puffAt = closeAt + 90;
    const gold = color('--favorite', '#ffd24d');
    const blue = pixel ? '#6fb1e8' : '#4f9be0';
    const n = pixel ? 12 : 10;
    for (let i = 0; i < n; i++) {
      const angle = rand(-Math.PI * 0.95, -Math.PI * 0.05);
      const dist = rand(26, 64);
      const fx = bx + rand(-16, 16);
      const fy = binTop + 14 + rand(-6, 6);
      const dx = Math.cos(angle) * dist;
      const dy = Math.sin(angle) * dist - 8;
      const col = pick([gold, blue, '#ffffff', color('--keep', '#7bd67a')]);
      if (pixel) px(fx, fy, dx, dy, col, rand(3, 6), rand(360, 560), puffAt + rand(0, 50));
      else spark(fx, fy, dx, dy, col, rand(3, 6), rand(420, 620), puffAt + rand(0, 50));
    }

    // Ведро тает после того, как карта убрана из колоды.
    const fade = bin.animate([
      { transform: 'translateY(0) scale(1)', opacity: 1 },
      { transform: 'translateY(8px) scale(.92)', opacity: 0 },
    ], { duration: 220, delay: travel + 280, easing: 'ease-in', fill: 'forwards' });
    fade.onfinish = () => bin.remove();
  }

  window.SwapableTheme.register({
    onFling({ dir, x, y, left, top, w, h, card }) {
      if (reduced() || !Number.isFinite(x) || !Number.isFinite(y)) return;
      const pixel = variant() === 'pixel';
      const rectOk = Number.isFinite(left) && Number.isFinite(top) && w > 0 && h > 0;
      const gold = color('--favorite', pixel ? '#ffd24d' : '#c98a1a');
      const green = color('--keep', pixel ? '#7bd67a' : '#4fae62');
      const blue = pixel ? '#6fb1e8' : '#4f9be0';
      const accent = color('--accent', '#fab387');
      const cream = '#fffaf0';

      // Удаление — в корзину.
      if (dir === 'left') {
        if (card && card.isConnected && rectOk) sendToTrash(card, left, top, w, h);
        return;
      }

      if (dir === 'up') {
        // Избранное: звёздные шары/сердечки и золотые искры.
        const icon = SPRITES + (pixel ? 'icons/pixel/favorite.png' : 'icons/painted/favorite.svg');
        for (let i = 0; i < 5; i++) {
          const sx = x + rand(-26, 26);
          const sy = y + rand(-20, 20);
          const dx = rand(-70, 70);
          const dy = rand(-160, -80);
          if (pixel) {
            sprite(icon, sx, sy, 22, 22, [
              { transform: 'translate(0, 0) scale(.5)', opacity: 0 },
              { transform: `translate(${dx * 0.35}px, ${dy * 0.35}px) scale(1)`, opacity: 1, offset: 0.25 },
              { transform: `translate(${dx}px, ${dy}px) scale(.7)`, opacity: 0 },
            ], rand(540, 820), rand(0, 60), 'steps(7, end)');
          } else {
            sprite(icon, sx, sy, 24, 24, [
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
          if (pixel) px(sx, sy, dx, dy, pick([gold, cream, blue]), rand(4, 8), rand(460, 700));
          else spark(sx, sy, dx, dy, pick([gold, cream, blue]), rand(4, 7), rand(520, 800));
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
          if (pixel) px(sx, sy, dx, dy, pick([green, gold, blue]), rand(4, 9), rand(400, 660));
          else spark(sx, sy, dx, dy, pick([green, gold, blue]), rand(4, 7), rand(520, 820));
        }
        return;
      }

      // «Позже»: синие и золотые искры медленно оседают вниз.
      for (let i = 0; i < 8; i++) {
        const sx = x + rand(-26, 26);
        const sy = y + rand(-10, 30);
        const dx = rand(-40, 40);
        const dy = rand(70, 150);
        if (pixel) px(sx, sy, dx, dy, pick([gold, blue, accent]), rand(3.5, 7), rand(460, 720));
        else spark(sx, sy, dx, dy, pick([gold, blue, accent]), rand(3.5, 6), rand(560, 860));
      }
    },

    onPackOpened({ x, y }) {
      if (reduced() || !Number.isFinite(x) || !Number.isFinite(y)) return;
      const pixel = variant() === 'pixel';
      const gold = color('--favorite', pixel ? '#ffd24d' : '#c98a1a');
      const blue = pixel ? '#6fb1e8' : '#4f9be0';
      const orb = SPRITES + (pixel ? 'sprites/pixel/orb.png' : 'sprites/painted/orb.svg');
      const n = pixel ? 6 : 4;
      for (let i = 0; i < n; i++) {
        const a = rand(-Math.PI * 0.9, -Math.PI * 0.1);
        const dx = Math.cos(a) * rand(110, 210);
        const dy = Math.sin(a) * rand(110, 190);
        sprite(orb, x + rand(-16, 16), y + 24, pixel ? 36 : 44, pixel ? 36 : 44, [
          { transform: 'translate(0, 0) scale(.5) rotate(0deg)', opacity: 0 },
          { transform: `translate(${dx * 0.35}px, ${dy * 0.35}px) scale(1.05) rotate(${dx * 0.3}deg)`, opacity: 1, offset: 0.25 },
          { transform: `translate(${dx}px, ${dy}px) scale(.6) rotate(${dx * 0.7}deg)`, opacity: 0 },
        ], rand(660, 940), rand(0, 70), pixel ? 'steps(9, end)' : 'cubic-bezier(.2,.6,.3,1)');
      }
      for (let i = 0; i < 16; i++) {
        const sx = x + rand(-18, 18);
        const sy = y + rand(-6, 28);
        const dx = rand(-150, 150);
        const dy = rand(-150, 30);
        const col = pick([gold, blue, '#fffaf0', color('--keep', '#7bd67a')]);
        if (pixel) px(sx, sy, dx, dy, col, rand(4, 8), rand(440, 760), rand(0, 80));
        else spark(sx, sy, dx, dy, col, rand(4, 8), rand(520, 860), rand(0, 80));
      }
    },
  });
})();
