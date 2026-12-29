  // Kept once per bundle. Each instance owns its props, scope and callbacks.
  function __child(parent, state, derive, bindings) {
    const el = __el(parent, "span");
    el.style.display = "contents";
    const mounts = [], destroys = [];
    let __syncing_props = false;
    const rt = __runtime(state, derive, function() {
      if (!__syncing_props) for (const k in bindings) {
        if (Object.prototype.hasOwnProperty.call(state, k)) bindings[k].set(state[k]);
      }
    });
    rt.el = el;
    rt.onMount = fn => { mounts.push(fn); };
    rt.onDestroy = fn => { destroys.push(fn); };
    rt.$effect = function(fn) {
      let cleanup, ran = false;
      function dispose() {
        if (typeof cleanup === "function") { try { cleanup(); } catch (_) {} }
        cleanup = null;
      }
      function run() { ran = true; dispose(); cleanup = fn(); }
      rt.cleanup(dispose);
      rt.subscribe(run);
      if (__root_mounted) __schedule_mount(function() { if (!ran) run(); });
    };
    rt.mount = function() {
      if (mounts.length) __schedule_mount(function() {
        while (mounts.length) {
          const cleanup = mounts.shift()();
          if (typeof cleanup === "function") destroys.push(cleanup);
        }
        rt.update();
      });
    };
    rt.setProp = function(k, v) {
      if (Object.is(state[k], v) && (v === null || typeof v !== "object")) return;
      __syncing_props = true;
      try { state[k] = v; rt.update(); } finally { __syncing_props = false; }
    };
    rt.destroy = function() {
      while (destroys.length) { try { destroys.pop()(); } catch (_) {} }
      __clear_scope(rt.root);
    };
    return rt;
  }
  function __view(parent, props, bindings, key, fallback, render) {
    const state = { [key]: bindings[key] ? bindings[key].get() :
      props[key] === undefined ? fallback : props[key] };
    const rt = __child(parent, state, () => {}, bindings);
    render(rt.el, state, rt.subscribe, rt.cleanup);
    return rt;
  }
