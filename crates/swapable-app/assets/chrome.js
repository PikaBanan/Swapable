// Своя рамка окна Swapable: перетаскивание за заголовок и двойной клик по нему.
// Кнопки «свернуть / развернуть / закрыть» — обычные кнопки Dioxus, окном управляет
// Rust. Здесь только жесты мыши: нативное перемещение окна запускаем после
// небольшого сдвига указателя, чтобы простой и двойной клик не двигали окно.
(() => {
  const isControl = (target) => target instanceof Element && !!target.closest('button, input, select, textarea, a');

  let press = null;
  window.addEventListener('pointerdown', (e) => {
    if (e.button !== 0 || e.isPrimary === false) return;
    const bar = e.target instanceof Element ? e.target.closest('.titlebar') : null;
    if (!bar || isControl(e.target)) return;
    press = { id: e.pointerId, x: e.screenX, y: e.screenY };
  }, true);

  window.addEventListener('pointermove', (e) => {
    if (!press || e.pointerId !== press.id) return;
    if (Math.hypot(e.screenX - press.x, e.screenY - press.y) < 4) return;
    press = null;
    dioxus.send({ kind: 'window', action: 'drag' });
  }, true);

  const release = (e) => {
    if (press && e.pointerId === press.id) press = null;
  };
  window.addEventListener('pointerup', release, true);
  window.addEventListener('pointercancel', release, true);
  window.addEventListener('blur', () => { press = null; });

  // Двойной клик по свободному месту заголовка — развернуть / восстановить окно.
  window.addEventListener('dblclick', (e) => {
    const bar = e.target instanceof Element ? e.target.closest('.titlebar') : null;
    if (!bar || isControl(e.target)) return;
    dioxus.send({ kind: 'window', action: 'toggleMax' });
  });

  // Кнопки окна не забирают фокус с приложения — клавиши работают сразу после клика.
  window.addEventListener('mousedown', (e) => {
    if (e.target instanceof Element && e.target.closest('.winbtn')) e.preventDefault();
  });
})();

// Держим канал с Rust открытым всё время работы окна.
await new Promise(() => {});
