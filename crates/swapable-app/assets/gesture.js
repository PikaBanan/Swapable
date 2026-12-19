// Слой жестов Swapable: перетаскивание верхней карты и её вылет.
//
// Вся логика решений живёт в Rust. JS не знает длительностей и не пишет
// трансформы напрямую: он только двигает CSS-переменные --drag-* при
// перетаскивании, а как именно карта улетает, возвращается или открывается
// пачка — решает тема своими CSS-анимациями (keyframes sw-*).
// О конце анимации JS узнаёт по animationend и сообщает Rust (gone / returned / packOpened).

const root = document.getElementById('app');
const THRESHOLD_FALLBACK = 0.22;
// С какой скоростью (px/мс) нужно «бросить» карту, чтобы она улетела,
// даже если сдвиг меньше порога (но больше FLICK_MIN от него).
const FLICK_SPEED = 0.55;
const FLICK_MIN = 0.4;
// База для порога не зависит от вида карты: в «Только фото» карта шире,
// но ощущение свайпа должно оставаться тем же.
const THRESHOLD_BASE_MAX = 430;

const topCard = () => document.querySelector('.deck__stack .card--top');

// Сообщает активной теме о событии (хуки onFling, onGone, onPackOpened, …).
const emit = (name, detail) => {
  const runtime = window.SwapableTheme;
  if (runtime && typeof runtime.emit === 'function') runtime.emit(name, detail || {});
};

// Порог срабатывания в пикселях: доля --swipe-threshold от min(ширины карты, 430px).
const thresholdPx = (card) => {
  const v = parseFloat(getComputedStyle(root).getPropertyValue('--swipe-threshold'));
  const width = card ? card.offsetWidth : 400;
  const base = Math.min(width, THRESHOLD_BASE_MAX);
  return (Number.isFinite(v) ? Math.min(0.8, Math.max(0.1, v)) : THRESHOLD_FALLBACK) * base;
};

let drag = null;

// Снимает с карты всё, что слой жестов поставил для перетаскивания.
// Сама карта плавно возвращается на место CSS-переходом (transition у .card).
function clearDrag(el) {
  delete el.dataset.dragging;
  delete el.dataset.hint;
  el.style.removeProperty('--drag-x');
  el.style.removeProperty('--drag-y');
  el.style.removeProperty('--drag-rot');
  el.style.removeProperty('--drag-progress');
}

function onDown(e) {
  if (e.button !== 0) return;
  const el = e.target.closest('.deck__stack .card--top');
  if (!el || el.classList.contains('card--leaving')) return;
  drag = {
    el,
    pointerId: e.pointerId,
    startX: e.clientX,
    startY: e.clientY,
    dx: 0,
    dy: 0,
    axis: null,
    // Порог фиксируется в начале жеста и не пересчитывается на каждом движении.
    threshold: thresholdPx(el),
    samples: [{ x: e.clientX, y: e.clientY, t: e.timeStamp }],
  };
  el.dataset.dragging = 'true';
  try { el.setPointerCapture(e.pointerId); } catch (_) {}
  root.focus({ preventScroll: true });
}

function onMove(e) {
  if (!drag || e.pointerId !== drag.pointerId) return;
  const dx = e.clientX - drag.startX;
  const dy = e.clientY - drag.startY;
  drag.dx = dx;
  drag.dy = dy;
  drag.samples.push({ x: e.clientX, y: e.clientY, t: e.timeStamp });
  if (drag.samples.length > 8) drag.samples.shift();
  // Ось выбираем один раз по первому заметному движению, чтобы карта не дёргалась.
  if (!drag.axis) {
    if (Math.max(Math.abs(dx), Math.abs(dy)) < 10) return;
    drag.axis = Math.abs(dy) > Math.abs(dx) ? 'y' : 'x';
  }
  const el = drag.el;
  const t = drag.threshold;
  let hint = '';
  let progress = 0;
  if (drag.axis === 'x') {
    const rot = Math.max(-16, Math.min(16, (dx / el.offsetWidth) * 22));
    el.style.setProperty('--drag-x', `${dx}px`);
    el.style.setProperty('--drag-y', `${dy * 0.3}px`);
    el.style.setProperty('--drag-rot', `${rot}deg`);
    progress = Math.abs(dx) / t;
    // Штамп и подсветка появляются ровно тогда, когда отпускание уже приведёт к свайпу.
    hint = dx > t ? 'keep' : dx < -t ? 'delete' : '';
  } else {
    el.style.setProperty('--drag-x', `${dx * 0.3}px`);
    el.style.setProperty('--drag-y', `${dy}px`);
    el.style.setProperty('--drag-rot', '0deg');
    progress = Math.abs(dy) / t;
    hint = dy < -t ? 'favorite' : dy > t ? 'later' : '';
  }
  el.style.setProperty('--drag-progress', Math.min(1, Math.max(0, progress)).toFixed(3));
  if (hint) el.dataset.hint = hint;
  else delete el.dataset.hint;
}

// Скорость указателя в конце жеста, px/мс (по выборке последних ~140 мс).
function velocity(d, axis) {
  const s = d.samples;
  if (s.length < 2) return 0;
  const last = s[s.length - 1];
  let first = s[0];
  for (let i = s.length - 2; i >= 0; i--) {
    if (last.t - s[i].t > 140) break;
    first = s[i];
  }
  const dt = last.t - first.t;
  if (dt <= 0) return 0;
  return (axis === 'x' ? last.x - first.x : last.y - first.y) / dt;
}

function onUp(e) {
  if (!drag || e.pointerId !== drag.pointerId) return;
  const d = drag;
  drag = null;
  d.samples.push({ x: e.clientX, y: e.clientY, t: e.timeStamp });
  const t = d.threshold;
  const vx = velocity(d, 'x');
  const vy = velocity(d, 'y');
  // Отладка жестов: последние измеренные значения видны в data-debug карты.
  d.el.dataset.debug = `t=${Math.round(t)} dx=${Math.round(d.dx)} dy=${Math.round(d.dy)} vx=${vx.toFixed(2)} vy=${vy.toFixed(2)} n=${d.samples.length}`;
  // Свайп засчитывается, если карту дотянули до порога ИЛИ резко бросили
  // (скорость выше FLICK_SPEED и сдвиг больше FLICK_MIN от порога).
  if (d.axis === 'x') {
    if (d.dx > t || (vx > FLICK_SPEED && d.dx > t * FLICK_MIN)) fling('right');
    else if (d.dx < -t || (vx < -FLICK_SPEED && d.dx < -t * FLICK_MIN)) fling('left');
    else clearDrag(d.el);
  } else if (d.axis === 'y') {
    if (d.dy < -t || (vy < -FLICK_SPEED && d.dy < -t * FLICK_MIN)) fling('up');
    else if (d.dy > t || (vy > FLICK_SPEED && d.dy > t * FLICK_MIN)) fling('down');
    else clearDrag(d.el);
  } else {
    clearDrag(d.el); // не долетела — пружинка обратно
  }
}

// Просит Rust принять решение по верхней карте. Rust ставит ей card--leaving
// и data-dir; тема проигрывает анимацию вылета, по её концу придёт animationend.
function fling(dir) {
  const el = topCard();
  if (!el || el.classList.contains('card--leaving')) return;
  const id = Number(el.dataset.id);
  // data-hint и data-dragging снимаем, а --drag-* оставляем: анимация вылета
  // стартует с того места, где карту отпустили.
  delete el.dataset.hint;
  delete el.dataset.dragging;
  dioxus.send({ kind: 'swipe', dir, id });
  // Тема получает событие жеста: центр, прямоугольник и сам DOM-элемент карты
  // в момент отпускания (по ним тема может рассыпать карту на тайлы или пепел).
  const rect = el.getBoundingClientRect();
  emit('fling', {
    dir,
    id,
    x: rect.left + rect.width / 2,
    y: rect.top + rect.height / 2,
    left: rect.left,
    top: rect.top,
    w: rect.width,
    h: rect.height,
    card: el,
  });

  // Страховка: если тема по какой-то причине не проиграла анимацию вылета,
  // карта всё равно должна исчезнуть из колоды.
  window.setTimeout(() => {
    const card = document.querySelector(`.deck__stack .card--leaving[data-id="${id}"]`);
    if (card) {
      clearDrag(card);
      dioxus.send({ kind: 'gone', id });
    }
  }, 3500);
}

// Открытие пачки: коробка открывается, пачка выезжает вверх. Когда анимация
// `sw-pack-rise` доиграет (или сработает страховка), Rust получает `packOpened`.
let packPending = false;
let packSeq = 0;

function finishPack() {
  if (!packPending) return;
  packPending = false;
  // Центр сцены — оттуда тема выпускает свои частицы (сцена сейчас размонтируется).
  const scene = document.querySelector('.pack-scene');
  let x = window.innerWidth / 2;
  let y = window.innerHeight / 2;
  if (scene) {
    const rect = scene.getBoundingClientRect();
    x = rect.left + rect.width / 2;
    y = rect.top + rect.height * 0.3;
  }
  emit('packOpened', { x, y });
  dioxus.send({ kind: 'packOpened' });
}

function openPack() {
  const scene = document.querySelector('.pack-scene');
  if (!scene || scene.classList.contains('is-opening')) return;
  scene.classList.add('is-opening');
  packPending = true;
  emit('packOpen', {});
  const seq = ++packSeq;
  window.setTimeout(() => {
    if (packPending && packSeq === seq && scene.isConnected) finishPack();
  }, 3000);
}

// Все события окончания анимаций приходят сюда.
document.addEventListener('animationend', (e) => {
  const el = e.target;
  if (!(el instanceof Element)) return;
  const name = e.animationName || '';

  if (el.classList.contains('card') && el.classList.contains('card--leaving') && name.startsWith('sw-leave')) {
    // Карта улетела: чистим переменные перетаскивания (fill-mode удерживает
    // конечный кадр, так что скачка нет) и сообщаем Rust, что можно убирать её из стопки.
    clearDrag(el);
    dioxus.send({ kind: 'gone', id: Number(el.dataset.id) });
    emit('gone', { dir: el.dataset.dir || '', id: Number(el.dataset.id) });
  } else if (el.classList.contains('card') && (name.startsWith('sw-return') || name.startsWith('sw-settle'))) {
    // Карта вернулась после отмены или «позже» встала в конец колоды.
    dioxus.send({ kind: 'returned', id: Number(el.dataset.id) });
    emit('returned', { id: Number(el.dataset.id), kind: name.startsWith('sw-settle') ? 'settle' : 'return' });
  } else if (el.classList.contains('pack-scene__clock') && name === 'sw-pack-open') {
    // Сцена открытия пачки доиграла (крышка → бустер → вылет карт).
    finishPack();
  }
});

// Клик по пустому месту не уводит фокус с корня — клавиши работают всегда.
window.addEventListener('mousedown', (e) => {
  if (!e.target.closest('button, input, select, textarea, a, [contenteditable]')) e.preventDefault();
});

window.addEventListener('pointerdown', onDown, true);
window.addEventListener('pointermove', onMove, true);
window.addEventListener('pointerup', onUp, true);
window.addEventListener('pointercancel', onUp, true);

window.__swapable = { fling, openPack };

// Держим канал с Rust открытым всё время работы окна.
await new Promise(() => {});
