// Тема «Закат» · theme.js: тёплые угольки, вылетающие из карты при свайпе.
// Простой пример хуков: ошибок быть не должно, слой #theme-fx убирается рантаймом при смене темы.
(() => {
  const app = document.getElementById('app');
  const reduced = () => !app || app.dataset.motion === 'reduced';

  function ember(x, y, dx, dy, color) {
    let layer = document.getElementById('theme-fx');
    if (!layer) {
      layer = document.createElement('div');
      layer.id = 'theme-fx';
      layer.style.cssText = 'position:fixed;inset:0;pointer-events:none;z-index:70;overflow:hidden;';
      document.body.appendChild(layer);
    }
    const size = 5 + Math.random() * 6;
    const dot = document.createElement('span');
    dot.style.cssText = `position:absolute;left:${x}px;top:${y}px;width:${size}px;height:${size}px;border-radius:50%;background:${color};opacity:0;`;
    layer.appendChild(dot);
    const anim = dot.animate([
      { transform: 'translate(0, 0) scale(.5)', opacity: 0 },
      { transform: `translate(${dx * 0.4}px, ${dy * 0.4}px) scale(1)`, opacity: 0.95, offset: 0.3 },
      { transform: `translate(${dx}px, ${dy}px) scale(.4)`, opacity: 0 },
    ], { duration: 520 + Math.random() * 260, easing: 'cubic-bezier(.2,.7,.3,1)', fill: 'forwards' });
    anim.onfinish = () => dot.remove();
  }

  window.SwapableTheme.register({
    onFling({ dir, x, y }) {
      if (reduced() || !Number.isFinite(x) || !Number.isFinite(y)) return;
      const color = getComputedStyle(app).getPropertyValue('--accent').trim() || '#f8a35f';
      const sign = dir === 'left' ? -1 : dir === 'right' ? 1 : 0;
      const up = dir === 'up' ? -1 : dir === 'down' ? 1 : 0;
      for (let i = 0; i < 8; i++) {
        ember(x + (Math.random() * 40 - 20), y + (Math.random() * 40 - 20),
          sign * (60 + Math.random() * 90) + (Math.random() * 40 - 20),
          up * (60 + Math.random() * 90) - 30 + (Math.random() * 30 - 15), color);
      }
    },
  });
})();
