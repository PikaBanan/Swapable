// Мини-рантайм тем Swapable. Загружается один раз (document::eval из app.rs) и держит
// канал с Rust открытым. По команде из Rust принимает theme.js активной темы и раздаёт хуки:
//   onMount, onScreen({screen}), onFling({dir, x, y}), onGone({dir}), onReturned({kind}),
//   onPackOpen(), onPackOpened({x, y}), onPackCancelled().
(() => {
  const runtime = {
    version: 1,
    key: null,
    hooks: {},

    report(message) {
      try { dioxus.send({ kind: 'themeError', message: String(message) }); } catch (_) {}
    },

    register(hooks) {
      this.hooks = hooks && typeof hooks === 'object' ? hooks : {};
      this.emit('mount', {});
    },

    emit(name, detail) {
      const hooks = this.hooks || {};
      const fn = hooks['on' + name.charAt(0).toUpperCase() + name.slice(1)];
      if (typeof fn !== 'function') return;
      try {
        fn(detail || {});
      } catch (e) {
        this.report('hook on' + name + ': ' + ((e && e.message) || e));
      }
    },

    // Загружает theme.js для темы `key`; повторная загрузка той же темы — no-op.
    load(key, source) {
      if (this.key === key && this.loaded) return;
      this.key = key;
      this.loaded = false;
      this.hooks = {};
      const layer = document.getElementById('theme-fx');
      if (layer) layer.remove();
      try {
        // theme.js выполняется в глобальном контексте страницы и сам зовёт SwapableTheme.register().
        (0, eval)(source);
        this.loaded = true;
      } catch (e) {
        this.report('load ' + key + ': ' + ((e && e.message) || e));
      }
    },

    // Сброс (например, при ошибке загрузки темы).
    unload() {
      this.key = null;
      this.loaded = false;
      this.hooks = {};
      const layer = document.getElementById('theme-fx');
      if (layer) layer.remove();
    },
  };
  window.SwapableTheme = runtime;
})();
;(async () => { await new Promise(() => {}); })();
