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

// ---- Полноэкранный зум фото (клавиша Z) ------------------------------------

const ZOOM_MIN = 1;
const ZOOM_MAX = 5;
// При открытии фото просто вписывается в экран (масштаб 1 = без приближения).
const ZOOM_INITIAL = 1;
const ZOOM_PADDING = 24;
const ZOOM_WHEEL_SPEED = 0.0015;
// Курсор нормируется не по всему окну, а по центральным 80% — условной
// «сжатой копии». Так край увеличенной картинки доезжает до края окна
// раньше, чем курсор упрётся в границу экрана.
const ZOOM_MOUSE_RANGE = 0.8;

// Активный зум: { layer, img, naturalW, naturalH, fitW, fitH, scale, mx, my, closing, timer }.
let zoom = null;

const reducedMotion = () => root.dataset.motion === 'reduced'
  || (window.matchMedia && window.matchMedia('(prefers-reduced-motion: reduce)').matches);
const zoomDuration = () => (reducedMotion() ? 0 : 240);

function zoomSource() {
  const card = topCard();
  if (!card || card.classList.contains('card--leaving')) return null;
  const img = card.querySelector('.card__art img');
  if (!img || !img.naturalWidth || !img.naturalHeight) return null;
  const src = img.currentSrc || img.src;
  if (!src) return null;
  return { img, src, width: img.naturalWidth, height: img.naturalHeight };
}

function fitZoomSize(nw, nh) {
  const availW = Math.max(1, window.innerWidth - ZOOM_PADDING * 2);
  const availH = Math.max(1, window.innerHeight - ZOOM_PADDING * 2);
  const k = Math.min(availW / nw, availH / nh);
  return { w: Math.max(1, nw * k), h: Math.max(1, nh * k) };
}

// Увеличенная картинка панорамируется за курсором: чем ближе курсор к краю
// условной сжатой копии окна, тем сильнее сдвинута соответствующая часть фото.
// При изменении масштаба точка под курсором остаётся на месте, а пустые края
// не появляются; за пределами сжатой копии координата упирается в ±1.
function applyZoomTransform(duration) {
  if (!zoom) return;
  const { img, fitW, fitH, scale } = zoom;
  const vw = window.innerWidth;
  const vh = window.innerHeight;
  const rangeX = (vw * ZOOM_MOUSE_RANGE) / 2 || 1;
  const rangeY = (vh * ZOOM_MOUSE_RANGE) / 2 || 1;
  const nx = Math.max(-1, Math.min(1, (zoom.mx - vw / 2) / rangeX));
  const ny = Math.max(-1, Math.min(1, (zoom.my - vh / 2) / rangeY));
  const maxPanX = Math.max(0, (fitW * scale - vw) / 2);
  const maxPanY = Math.max(0, (fitH * scale - vh) / 2);
  const panX = -nx * maxPanX;
  const panY = -ny * maxPanY;
  img.style.transition = duration > 0 ? `transform ${duration}ms cubic-bezier(.2, .8, .2, 1)` : 'none';
  img.style.transform = `translate3d(${panX.toFixed(2)}px, ${panY.toFixed(2)}px, 0) scale(${scale.toFixed(4)})`;
}

function openZoom() {
  if (zoom) return;
  const source = zoomSource();
  if (!source) return;
  const fit = fitZoomSize(source.width, source.height);

  const layer = document.createElement('div');
  layer.className = 'zoom-layer';
  if (root.dataset.theme) layer.dataset.theme = root.dataset.theme;

  const img = document.createElement('img');
  img.className = 'zoom-img';
  img.src = source.src;
  img.alt = source.img.alt || '';
  img.draggable = false;
  img.style.width = `${fit.w}px`;
  img.style.height = `${fit.h}px`;
  img.style.transition = 'none';
  img.style.transform = 'translate3d(0, 0, 0) scale(1)';
  layer.appendChild(img);

  const state = {
    layer,
    img,
    naturalW: source.width,
    naturalH: source.height,
    fitW: fit.w,
    fitH: fit.h,
    scale: ZOOM_INITIAL,
    mx: window.innerWidth / 2,
    my: window.innerHeight / 2,
    closing: false,
    timer: 0,
  };
  zoom = state;
  document.body.appendChild(layer);
  document.body.classList.add('is-zoomed');
  if (reducedMotion()) layer.style.transition = 'none';
  void layer.offsetWidth;
  layer.style.opacity = '1';
  dioxus.send({ kind: 'zoom', active: true });
  emit('zoom', { active: true });
}

function closeZoom() {
  const state = zoom;
  if (!state || state.closing) return;
  state.closing = true;
  const duration = zoomDuration();
  state.scale = 1;
  state.mx = window.innerWidth / 2;
  state.my = window.innerHeight / 2;
  applyZoomTransform(duration);
  state.layer.style.transition = duration > 0 ? `opacity ${duration}ms ease` : 'none';
  state.layer.style.opacity = '0';
  document.body.classList.remove('is-zoomed');
  dioxus.send({ kind: 'zoom', active: false });
  emit('zoom', { active: false });

  const finish = () => {
    if (zoom !== state) return;
    state.layer.remove();
    zoom = null;
  };
  if (duration > 0) state.timer = window.setTimeout(finish, duration + 30);
  else finish();
}

function toggleZoom() {
  if (zoom) closeZoom();
  else openZoom();
}

function exitZoom() {
  if (zoom) closeZoom();
}

window.addEventListener('mousemove', (e) => {
  if (!zoom || zoom.closing) return;
  zoom.mx = e.clientX;
  zoom.my = e.clientY;
  applyZoomTransform(0);
});

window.addEventListener('wheel', (e) => {
  if (!zoom || zoom.closing) return;
  e.preventDefault();
  zoom.mx = e.clientX;
  zoom.my = e.clientY;
  const unit = e.deltaMode === 1 ? 16 : e.deltaMode === 2 ? window.innerHeight : 1;
  const next = Math.max(ZOOM_MIN, Math.min(ZOOM_MAX, zoom.scale * Math.exp(-e.deltaY * unit * ZOOM_WHEEL_SPEED)));
  if (Math.abs(next - zoom.scale) < 1e-4) return;
  zoom.scale = next;
  applyZoomTransform(0);
}, { passive: false });

window.addEventListener('resize', () => {
  if (!zoom || zoom.closing) return;
  const fit = fitZoomSize(zoom.naturalW, zoom.naturalH);
  zoom.fitW = fit.w;
  zoom.fitH = fit.h;
  zoom.img.style.width = `${fit.w}px`;
  zoom.img.style.height = `${fit.h}px`;
  applyZoomTransform(0);
});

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
  if (zoom) return;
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
  if (zoom) return;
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
  if (zoom) return;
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

window.__swapable = { fling, openPack, toggleZoom, exitZoom };

// Держим канал с Rust открытым всё время работы окна.
await new Promise(() => {});
