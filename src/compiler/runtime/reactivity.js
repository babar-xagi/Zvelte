  // A scope owns its bindings and disposal callbacks. A detached keyed row
  // never appears in the component's main subscriber list.
  function __scope() {
    return { jobs: [], cleanup: null, groups: null };
  }
  function __clear_scope(scope) {
    const callbacks = scope.cleanup;
    scope.cleanup = scope.groups = null;
    scope.jobs.length = 0;
    if (callbacks) for (let i = callbacks.length - 1; i >= 0; --i) {
      try { callbacks[i](); } catch (err) { console.error(err); }
    }
  }
  function __flush(scope) {
    const list = scope.jobs;
    const end = list.length;
    for (let i = 0; i < end && i < list.length; ++i) list[i]();
  }
  function __runtime(state, derive, sync) {
    const root = __scope();
    let current = root, busy = false;
    function subscribe(fn, key) {
      if (key === undefined) {
        current.jobs.push(fn);
        return;
      }
      // One comparison per distinct primitive dependency, even when hundreds
      // of expressions read the same property. Objects can mutate in place.
      const groups = current.groups || (current.groups = Object.create(null));
      let group = groups[key];
      if (!group) {
        group = groups[key] = [];
        let previous = state[key];
        current.jobs.push(function() {
          const next = state[key];
          if (Object.is(previous, next) && (next === null || typeof next !== "object")) return;
          previous = next;
          for (let i = 0; i < group.length; ++i) group[i]();
        });
      }
      group.push(fn);
    }
    function cleanup(fn) {
      (current.cleanup || (current.cleanup = [])).push(fn);
    }
    function enter(scope) {
      const old = current;
      current = scope;
      return old;
    }
    function block() {
      const scope = __scope();
      cleanup(function() { __clear_scope(scope); });
      return scope;
    }
    function update() {
      if (busy) return;
      busy = true;
      try {
        derive();
        if (sync) sync();
        __flush(root);
      } finally { busy = false; }
    }
    return { root, subscribe, cleanup, block, enter, update };
  }
  function __setNodeText(node, value) {
    if (value && typeof value.then === "function") {
      node.__pending = value;
      value.then(v => { if (node.__pending === value) __setNodeText(node, v); });
      return;
    }
    if (node.__pending) node.__pending = null;
    const text = value == null ? "" : String(value);
    if (node.data !== text) node.data = text;
  }
  function __attr(node, key, value) {
    const text = String(value);
    if (node.getAttribute(key) !== text) node.setAttribute(key, text);
  }
