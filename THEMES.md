# Темы Swapable

Тема — это папка с манифестом `theme.toml`, стилями `theme.css`, необязательным
скриптом `theme.js` и ассетами (спрайты, иконки, шрифты, текстуры). Тема может менять
интерфейс целиком: цвета и токены, обводки, шрифты, форму и расположение элементов,
иконки, вид карт, коробки и модалок, анимации (`sw-*`) и добавлять свои эффекты через хуки.

## Где лежат темы

- **Встроенные** — в `crates/swapable-app/assets/themes/<id>/`, вшиты в бинарник:
  `catppuccin` (четыре флейвора: Mocha, Macchiato, Frappé, Latte), `gothic`
  («Готика»: «Пиксель-арт» и «Живописная»), `tavern` («Таверна»: «Пиксель-арт» и
  «Живописная») и `pocket` («Карманные монстры»: «Пиксель-арт» и «Живописная»).
  Их id зарезервированы.
- **Пользовательские** — `%LOCALAPPDATA%\Swapable\themes\<id>\` (кнопка
  «Открыть папку тем» в настройках создаёт папку и открывает её). Загружаются при
  старте приложения; битая тема пропускается с записью в журнал
  (`%LOCALAPPDATA%\Swapable\logs\swapable.log`).

```
themes/sunset/
  theme.toml      манифест
  theme.css       оформление (обязательно)
  theme.js        скрипт с хуками (необязательно)
  icons/…         спрайты и иконки (необязательно)
```

Имя папки должно совпадать с `id` темы: `[a-z0-9_-]`, до 40 символов, не начинается с `-`.

## Манифест `theme.toml`

```toml
id = "sunset"                 # = имя папки; ключ темы, если вариантов нет
name = "Закат"                # название в галерее
author = "Вы"                 # необязательно
version = "1.0"               # необязательно
description = "Тёплый вечерний стиль."   # необязательно
css = "theme.css"             # обязательно, .css внутри папки темы
js = "theme.js"               # необязательно, до 256 КБ

[[variants]]                  # необязательно: варианты одного стиля
id = "pixel"
name = "Пиксель-арт"
[[variants]]
id = "painted"
name = "Живописная"
```

- **Ключ темы** (значение `Settings.theme` и атрибута `data-theme` у `#app`):
  `<id>-<вариант>`; у стиля без `variants` — просто `<id>`.
  Пример: `catppuccin-latte`, `sunset`, `gothic-pixel`.
- Вариантов — до 16. В галерее настроек стиль показывается одной карточкой с
  переключателем вариантов и живым превью.

## CSS темы

Файл `theme.css` подключается как `<link rel="stylesheet" href="http://swapable.themes/<id>/<css>">`
**после** базовых стилей. Относительные `url(...)` внутри него работают относительно
папки темы (`url("icons/keep.svg")`, `url("sprites/frame.png")`).

### Скоуп: `data-theme` + `@scope`

Токены задаются на элементе с `data-theme`. Правила оформления оборачивайте в
`@scope ([data-theme^="sunset"]) to (.theme-preview[data-theme]) { … }`:

```css
/* токены варианта — на самом элементе с data-theme */
[data-theme="sunset"] {
  --bg: #1b1420;
  --surface: #241a2b;
  --surface-high: #32243b;
  --surface-max: #47324f;
  --line: #47324f;
  --text: #f6e7d8;
  --text-dim: #c9b2a6;
  --keep: #9fd08a;
  --delete: #f07f8f;
  --favorite: #f7cf7a;
  --warn: #f7a45c;
  --art-bg: #120d17;
  --outline: #6a4e63;
  --outline-w: 3px;
  --shadow-card: 0 14px 30px rgba(0, 0, 0, .45);
  --shadow-float: 0 26px 60px rgba(0, 0, 0, .55);
  --font: "Nunito", "Segoe UI", sans-serif;
}

/* оформление — внутри @scope: применяется к поддереву активной темы (или превью)
   и останавливается на вложенных превью других тем */
@scope ([data-theme^="sunset"]) to (.theme-preview[data-theme]) {
  .btn { border-radius: 14px; }
  .card { border: var(--outline-w) solid var(--outline); }
}
```

`@scope` поддержан WebView2 (Chromium 118+). Он нужен из-за галереи: в настройках
одновременно показываются живые превью всех тем, и без границы `.theme-preview[data-theme]`
правила активной темы (например, `.icon` у Catppuccin) протекали бы в чужое превью.
Внутри `@scope` можно использовать `:scope` (корень — `#app` активной темы или
контейнер превью), например `:scope[data-theme="sunset-night"] .modal { … }`.

**Исключение — `@keyframes`**: они всегда глобальны; переопределяя `sw-*`, вы
меняете анимации активной темы (и превью это не затрагивает). Свои ключевые кадры
называйте с префиксом стиля.

### Токены

Значения по умолчанию — в `assets/base.css` (`:root`). Тема переопределяет их на
элементе с `data-theme` (обычно `#app`), и они наследуются всем поддеревом.

| Группа | Токены |
| --- | --- |
| Поверхности | `--bg`, `--surface`, `--surface-high`, `--surface-max`, `--line`, `--art-bg`, `--stamp-bg` |
| Текст | `--text`, `--text-dim`, `--on-accent` (вычисляется приложением по яркости акцента), `--font` |
| Семантика | `--keep`, `--delete`, `--favorite`, `--warn` |
| Акцент | `--accent` (задаётся приложением из настроек), `--on-accent` |
| Форма | `--radius`, `--radius-sm`, `--outline`, `--outline-w` (целые px: дробные Chromium округляет), `--outline-soft` |
| Тени | `--shadow-card`, `--shadow-float` |
| Иконки | `--icon-undo`, `--icon-delete`, `--icon-close`, `--icon-later`, `--icon-favorite`, `--icon-keep`, `--icon-settings`, `--icon-star`, `--icon-win-min`, `--icon-win-max`, `--icon-win-restore`, `--icon-win-close` |
| Время | `--ease`, `--motion-fast`, `--motion`, `--motion-slow`, `--favorite-pack`, `--pack-lid`, `--pack-rise`, `--pack-burst`, `--motion-pack` |

Приложение задаёт инлайном на `#app`: `--accent`, `--on-accent`, `--swipe-threshold`
(доля от базы порога 430 px, 0.12–0.6). При `data-motion="reduced"` на `#app`
база укорачивает все `--motion*` и `--pack-*`; если тема вводит свои длительности
в правилах, добавляйте укороченный вариант через `#app[data-motion="reduced"] .селектор`.

### Иконки

Разметка: `<span class="icon icon--keep">` и т. п. (классы: `undo`, `delete`,
`close`, `later`, `favorite`, `keep`, `settings`, `star`). Базовый `.icon` —
монохромная маска (`mask-image: var(--icon)`, цвет = `currentColor`), токены
`--icon-*` указывают на `http://swapable.icons/<name>.svg`.

Тема может:
- подменить спрайты, оставшись на маске: `--icon-keep: url("icons/keep.svg")`;
- перейти на цветные картинки: переопределить `.icon` (снять маску и включить
  `background-image: var(--icon)`) и задать свои `--icon-*` — как в Catppuccin
  (`[data-theme^="catppuccin"] .icon { -webkit-mask: none; mask: none; background: var(--icon) center/contain no-repeat; }`).

### Компоненты и классы (контракт разметки)

Классы стабильны — за них можно цепляться. Основное:

- **Своя рамка окна**: `.titlebar` (перетаскивание за заголовок, двойной клик —
  развернуть/восстановить), `.titlebar__brand`, `.titlebar__logo`, `.titlebar__title`,
  `.wincontrols`, `.winbtn` (+ `--min`, `--max`, `--close`), `.winbtn__glyph`
  (+ `--min`, `--max`, `--restore`, `--close`; монохромные маски `--icon-win-*`).
  Системный заголовок окна скрыт, поэтому тему можно оформить и здесь; на `#app`
  есть атрибут `data-maximized="true|false"`.
- **Экраны**: `.picker`, `.pack-screen`, `.deck`, `.summary`; у `.app__body` (тело окна
  под своей рамкой) сетка `auto 1fr auto` (верхняя панель / контент / нижняя панель).
- **Верхняя панель**: `.topbar`, `.topbar__folder`, `.topbar__name`, `.topbar__actions`,
  `.progress` (`.progress__bar`, `.progress__keep`, `.progress__delete`, `.progress__text`).
- **Переключатели** `.seg` (`data-seg="mode|theme-variant|card-mode|motion"`):
  `.seg > button`, активный — `.is-active` (+ `aria-pressed="true"`). База даёт только
  раскладку и нейтральный фолбэк; тему никто не заставляет делать «пилюлю в пилюле».
- **Кнопки** `.btn`: `--primary`, `--big`, `--icon`, `--ghost`, `--keep`, `--delete`,
  `--favorite`, `--later`, `.modal__close`. Цвет действия несёт иконка.
- **Карта**: `.card` (+ `.card--top`, `.card--1`, `.card--2`, `.card--leaving`,
  `.card--return` + `--return-left/right/up`, `.card--settling`), `.card__frame`,
  `.card__title`, `.card__art` (`img`), `.card__type`, `.card__text`.
  - При перетаскивании JS ставит карте `data-dragging`, `data-hint="keep|delete|favorite|later"`
    и CSS-переменные `--drag-x`, `--drag-y`, `--drag-rot`, `--drag-progress` (0…1).
  - База собирает трансформ из `--drag-*`; тема может переопределить `.card` и
    `.card[data-hint="…"]` (по умолчанию при `data-hint` просто проявляется штамп).
- **Штампы**: `.stamp` + `--keep` / `--delete` / `--favorite` / `--later`
  (видны при `.card[data-hint="…"]`). Классы те же в обоих режимах; в «Отборе»
  текст штампов меняется на «В «Лучшее»» и «Пропустить» (пропуск ничего не удаляет).
- **Протектор избранного**: `.card__sleeve`.
- **Колода**: `.deck__stack`, `.deck--photo`, `.deck--fresh` (раздача из пачки), `.controls`, `.hint`.
- **Кнопки-иконки**: `.btn--icon .icon`.
- **Пачка**: `.pack-screen`, `.pack-scene` (+ `.is-opening`), `.pack-scene__glow`,
  `.pack-scene__clock` (невидимый «клок» сцены), `.pack-box`, `.pack-box__back`,
  `.pack-box__cavity`, `.pack-box__lid`, `.pack-box__well`, `.pack` (`.pack__crimp`,
  `.pack__art`, `.pack__brand`, `.pack__star`, `.pack__kind`, `.pack__count`),
  `.pack__burst` (`.pack__mini--1/2/3`), `.pack-box__front` (`.pack-box__emblem`,
  `.pack-box__label`, `.pack-box__sub`), `.pack-screen__info` (`.pack-screen__eyebrow`,
  `.pack-screen__title`, `.pack-screen__sub`).
- **Итоги**: `.summary__card`, `.summary__stats`, `.stat` (+ `--keep/--favorite/--delete`),
  `.summary__actions`, `.summary__target`.
- **Выбор папки**: `.picker__card`, `.picker__logo`, `.picker__tag`, `.picker__mode`,
  `.recent` (`.recent__name`, `.recent__path`, `.recent__date`).
- **Модалки**: `.modal`, `.modal__card`, `.modal__head`, `.modal__title`,
  `.modal__close`, `.modal__actions`, `.field`, `.field__label`, `.field__help`,
  `.field__scale`, `.swatch` (+ `.is-active`), `input[type=range]`, `input[type=color]`,
  `.report`, `.report__ok`, `.report__fail`.

### Анимации

База задаёт keyframes `sw-*`; тема переопределяет их (или правила, которые их
назначают), чтобы получить собственные движения. JS не знает длительностей — он ждёт
`animationend`.

| Что | Где назначается | Keyframes | Токены времени |
| --- | --- | --- | --- |
| Вылет влево/вправо/вниз | `.card--leaving[data-dir="left|right|down"]` | `sw-leave-left`, `sw-leave-right`, `sw-leave-down` | `--motion` |
| Избранное (сначала протектор, потом вылет) | `.card--leaving[data-dir="up"]` и его `.card__sleeve` | `sw-leave-up` (задержка `--favorite-pack`), `sw-sleeve-in` | `--favorite-pack`, `--motion` |
| Возврат после отмены | `.card--return` + `--return-left/right/up` | `sw-return-left`, `sw-return-right`, `sw-return-up` | `--motion` |
| «Позже»: карта встаёт в конец колоды | `.card--settling` | `sw-settle` | `--motion-slow` |
| Раздача из свежей пачки | `.deck--fresh .card--top/--1/--2` | `sw-deal` | `--motion-slow` (+ задержки .07/.14 с в правиле) |
| Крышка коробки | `.pack-scene.is-opening .pack-box__lid` | `sw-pack-lid` | `--pack-lid` |
| Подъём бустера | `.pack-scene.is-opening .pack` (1-я анимация) | `sw-pack-rise` | `--pack-rise`, задержка `--pack-lid` |
| Раскрытие бустера | `.pack-scene.is-opening .pack` (2-я анимация) | `sw-pack-burst` | `--pack-burst`, задержка `calc(--pack-lid + --pack-rise)` |
| Мини-карты | `.pack-scene.is-opening .pack__mini--1/2/3` | `sw-burst-1/2/3` | `--pack-burst` (+ 0/30/60 мс) |
| Свечение | `.pack-scene.is-opening .pack-scene__glow` | `sw-pack-glow` | `--pack-rise` |
| Тряска коробки | `.pack-scene.is-opening .pack-box` | `sw-box-bump` | `260ms` в правиле |
| Клок сцены пачки | `.pack-scene.is-opening .pack-scene__clock` | `sw-pack-open` | `--motion-pack` (≈ сумме этапов) |

Правила и длительности — в `assets/base.css` (раздел «Пачка» и «Анимации карт»).
Если анимация вылета/пачки не доиграла, срабатывают страховочные таймеры JS
(3,5 с на вылет, 3 с на пачку) — карта всё равно уберётся, а пачка откроется.

Удаление (вылет влево) у каждого стиля своё, и его можно переопределить в теме:

| Тема | Что происходит при удалении |
| --- | --- |
| Catppuccin, база | Карта улетает влево (`sw-leave-left`) с частицами-искрами. |
| Готика · Пиксель-арт | Карта рассыпается на пиксельные клетки: снимок карты рисуется в canvas и разлетается влево с наклоном (`sw-leave-pixel` + `theme.js`). |
| Готика · Живописная | Карта сереет, уезжает влево и тонет в тумане; угольки и пепел (`sw-leave-mist` + `theme.js`). |
| Таверна (оба варианта) | Сгорание: карта обугливается и уносится вверх в пламени и дыме (`sw-leave-burn-pixel` / `sw-leave-burn-painted` + `theme.js`). |
| Карманные монстры (оба варианта) | Карта по дуге улетает в мусорное ведро слева внизу, крышка открывается и захлопывается (`sw-leave-trash` + `theme.js`; координаты ведра передаются через `--trash-x/y/mx/my`). |

В `theme.js` для удаления используйте хук `onFling` с `dir === 'left'` (при `card`
можно читать/писать CSS-переменные карты: они сохраняются, пока Rust не уберёт её).
Свои эффекты рисуйте в слое `#theme-fx`; при `data-motion="reduced"` их лучше пропускать,
а CSS-анимация вылета должна работать и без них.

## `theme.js` — хуки

Если в манифесте указан `js`, его исходник загружается в рантайм при активации темы
(`window.SwapableTheme.load(key, source)`); при смене темы хуки и слой `#theme-fx`
сбрасываются. Скрипт выполняется в контексте страницы и регистрирует хуки:

```js
(() => {
  const app = document.getElementById('app');
  const color = (name) => getComputedStyle(app).getPropertyValue(name).trim();

  window.SwapableTheme.register({
    onScreen({ screen }),          // 'picker' | 'pack' | 'deck' | 'summary'
    onFling({ dir, id, x, y, left, top, w, h, card }), // свайп: dir = 'left'|'right'|'up'|'down'; (x, y) — центр карты, left/top/w/h — её прямоугольник в момент отпускания, card — сам DOM-элемент карты (для эффектов вроде распада на тайлы: клонируйте его и анимируйте кусочки)
    onGone({ dir, id }),           // анимация вылета доиграла
    onReturned({ id, kind }),      // kind = 'return' (отмена) | 'settle' («позже» встала в колоду)
    onMount(),                     // хук зарегистрирован
    onPackOpen(),                  // началось открытие пачки (is-opening)
    onPackOpened({ x, y }),        // сцена доиграла; (x, y) — центр сцены пачки
  });
})();
```

- Хуки вызываются в `try/catch`: ошибка не ломает приложение и пишется в журнал
  (`theme.js: …`).
- Для эффектов создавайте собственный слой, например `<div id="theme-fx">` в `body`
  с `position: fixed; inset: 0; pointer-events: none;` — рантайм удаляет элемент с
  `id="theme-fx"` при смене темы. Не вставляйте свои узлы внутрь элементов, которыми
  управляет Dioxus (`#app` и его потомки).
- Цвета берите из `getComputedStyle(document.getElementById('app'))` — токены
  `--accent`, `--keep`, `--delete`, `--favorite`, `--fg` и т. д.
- Уважайте сокращённые анимации: `app.dataset.motion === 'reduced'` → пропускайте эффекты.
- Пример с частицами — `assets/themes/catppuccin/theme.js`.

## Ассеты

Файлы темы отдаются протоколом по адресу `http://swapable.themes/<id>/<путь-в-папке>`
с заголовком `Cache-Control: no-cache` (правки видны после перезапуска).
В `theme.css` можно писать относительные пути: `background: url("sprites/paw.png")`.

- Разрешённые расширения: `css`, `js`, `json`, `svg`, `png`, `jpg`/`jpeg`, `webp`,
  `gif`, `avif`, `woff2`, `woff`, `ttf`, `otf`. Файл — до 24 МБ.
- Пути с `..`, абсолютные пути, обратные слэши и двоеточия запрещены; отдаются
  только файлы из папки темы.
- Шрифты: `@font-face` в `theme.css`; протокол отдаёт CORS-заголовок, так что
  шрифты из папки темы работают (`src: url("fonts/my.woff2")`).

## Выпадающий список тем и живое превью

В настройках тема выбирается из выпадающего списка: стили идут группами, внутри —
варианты (у Catppuccin — четыре флейвора, у «Готики» — «Пиксель-арт» и
«Живописная»). Рядом показывается компактное живое превью **текущей** темы: мини-карта,
кнопки, иконки и прогресс-бар внутри `<div class="theme-preview" data-theme="<ключ>">`.
При открытии списка подключается CSS выбранной темы.

- Правила темы привязывайте к `data-theme` (а не к `#app[data-theme…]`) — тогда
  превью оживает само, а тему можно применить к любому контейнеру;
- `@scope (…) to (.theme-preview[data-theme])` изолирует превью от внешних правил
  темы — пригодится, если в будущем в списке появятся превью всех стилей сразу;
- размеры мини-элементов база поджимает селекторами с классом `.theme-picker .theme-preview`
  (они специфичнее правил темы), так что «взрослые» отступы теме можно не трогать.

## Пример

Готовый пример пользовательской темы — в `examples/themes/sunset/`. Скопируйте
папку в `%LOCALAPPDATA%\Swapable\themes\` и перезапустите приложение (или нажмите
«Открыть папку тем» в настройках).

## Ограничения

- `@keyframes` глобальны: переопределяя `sw-*`, тема меняет анимации; свои ключевые
  кадры называйте с префиксом темы (например, `sunset-glow`).
- Порядок каскада: `base.css` → `theme.css` активной темы → `theme.css` тем,
  открытых в галерее (все правила скоупятся по `data-theme`, конфликтов нет).
- Скрипты тем выполняются с правами приложения — ставьте только темы, которым доверяете.
