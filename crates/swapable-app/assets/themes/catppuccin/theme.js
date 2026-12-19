// Catppuccin · theme.js: уютные частицы-искры при свайпах и конфетти при открытии пачки.
// Выполняется в контексте страницы; хуки регистрируются через SwapableTheme.register().
(() => {
  const app = document.getElementById('app');
  if (!app) return;

  const reduced = () => app.dataset.motion === 'reduced';
  const cssVar = (name, fallback) => {
    const v = getComputedStyle(app).getPropertyValue(name).trim();
    return v || fallback;
  };
  const rand = (min, max) => min + Math.random() * (max - min);
  const pick = (list) => list[Math.floor(Math.random() * list.length)];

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

  // Мягкий кружок-искра, летящий из точки (x, y) в направлении (dx, dy).
  function spark(x, y, dx, dy, color, size, life) {
    const dot = document.createElement('span');
    dot.style.cssText = `position:absolute;left:${x}px;top:${y}px;width:${size}px;height:${size}px;` +
      `margin:${-size / 2}px 0 0 ${-size / 2}px;border-radius:50%;background:${color};opacity:0;`;
    layer().appendChild(dot);
    const anim = dot.animate([
      { transform: 'translate(0, 0) scale(.4)', opacity: 0 },
      { transform: `translate(${dx * 0.35}px, ${dy * 0.35}px) scale(1)`, opacity: 0.9, offset: 0.25 },
      { transform: `translate(${dx}px, ${dy}px) scale(.6)`, opacity: 0 },
    ], { duration: life, easing: 'cubic-bezier(.2,.7,.3,1)', delay: rand(0, 60), fill: 'forwards' });
    anim.onfinish = () => dot.remove();
  }

  // Маленькое сердечко для избранного.
  function heart(x, y, dx, dy, color, size, life) {
    const el = document.createElement('span');
    el.innerHTML = '<svg viewBox="0 0 32 32" width="100%" height="100%"><path d="M16 27C9 22.4 4.4 18 4.4 12.8 4.4 8.9 7.3 6 10.9 6c2.4 0 4.2 1.2 5.1 2.9C16.9 7.2 18.7 6 21.1 6c3.6 0 6.5 2.9 6.5 6.8 0 5.2-4.6 9.6-11.6 14.2z" fill="' + color + '"/></svg>';
    el.style.cssText = `position:absolute;left:${x}px;top:${y}px;width:${size}px;height:${size}px;` +
      `margin:${-size / 2}px 0 0 ${-size / 2}px;opacity:0;`;
    layer().appendChild(el);
    const anim = el.animate([
      { transform: 'translate(0, 0) scale(.3) rotate(0deg)', opacity: 0 },
      { transform: `translate(${dx * 0.4}px, ${dy * 0.4 - 8}px) scale(1.1) rotate(-8deg)`, opacity: 0.95, offset: 0.3 },
      { transform: `translate(${dx}px, ${dy}px) scale(.7) rotate(10deg)`, opacity: 0 },
    ], { duration: life, easing: 'cubic-bezier(.2,.7,.3,1)', delay: rand(0, 50), fill: 'forwards' });
    anim.onfinish = () => el.remove();
  }

  window.SwapableTheme.register({
    onFling({ dir, x, y }) {
      if (reduced() || !Number.isFinite(x) || !Number.isFinite(y)) return;
      const keep = cssVar('--keep', '#a6e3a1');
      const del = cssVar('--delete', '#f38ba8');
      const fav = cssVar('--favorite', '#f9e2af');
      const accent = cssVar('--accent', '#fab387');
      if (dir === 'up') {
        for (let i = 0; i < 6; i++) heart(x + rand(-30, 30), y + rand(-20, 20), rand(-70, 70), rand(-150, -70), pick([fav, accent, '#f48b84']), rand(14, 26), rand(520, 780));
        for (let i = 0; i < 5; i++) spark(x + rand(-24, 24), y + rand(-24, 24), rand(-90, 90), rand(-130, -40), pick([fav, '#fff1d0']), rand(5, 9), rand(450, 700));
        return;
      }
      const color = dir === 'right' ? keep : del;
      const sign = dir === 'right' ? 1 : -1;
      for (let i = 0; i < 9; i++) {
        spark(x + rand(-26, 26), y + rand(-30, 30), sign * rand(90, 190), rand(-110, 30), pick([color, accent, '#fff1d0']), rand(5, 11), rand(420, 720));
      }
    },

    onPackOpened({ x, y }) {
      if (reduced() || !Number.isFinite(x) || !Number.isFinite(y)) return;
      const colors = [cssVar('--accent', '#fab387'), cssVar('--favorite', '#f9e2af'), cssVar('--keep', '#a6e3a1'), cssVar('--delete', '#f38ba8'), '#fff1d0'];
      for (let i = 0; i < 18; i++) {
        const angle = rand(0, Math.PI * 2);
        const dist = rand(70, 190);
        spark(x + rand(-20, 20), y + rand(-20, 20), Math.cos(angle) * dist, Math.sin(angle) * dist - 40, pick(colors), rand(5, 11), rand(520, 900));
      }
    },
  });
})();
