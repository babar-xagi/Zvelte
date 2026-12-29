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
      if (typeof key === "function") {
        key();
        current.jobs.push(() => { if (key()) fn(); });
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
  function __bound(parent, subscribe, read, key) {
    const node = __text(parent, null);
    // A managed text binding remembers its own output. A promise hands
    // control back to the async renderer and invalidates the cached text.
    let previous = node.data;
    function render() {
      const value = read();
      if (value && typeof value.then === "function") {
        previous = null;
        __setNodeText(node, value);
        return;
      }
      if (node.__pending) node.__pending = null;
      const text = value == null ? "" : String(value);
      if (text !== previous) node.data = previous = text;
    }
    render();
    subscribe(render, key);
    return node;
  }
  function __leaf(parent, tag, scope, subscribe, read, key) {
    const el = __el(parent, tag);
    if (scope) el.setAttribute(scope, "");
    __put(el, __bound(el, subscribe, read, key));
    __put(parent, el);
  }
  function __series(parent, tag, scope, gap, state, subscribe, key, compute, constants) {
    const nodes = [], last = [];
    const start = state[key];
    for (let i = 0; i < constants.length; ++i) {
      if (i && gap !== null) __put(parent, __text(parent, gap));
      const el = __el(parent, tag);
      if (scope) el.setAttribute(scope, "");
      last[i] = String(compute(start, constants[i]));
      const node = __text(el, last[i]);
      nodes.push(node);
      __put(el, node);
      __put(parent, el);
    }
    subscribe(function() {
      const value = state[key];
      for (let i = 0; i < nodes.length; ++i) {
        const text = String(compute(value, constants[i]));
        if (last[i] !== text) nodes[i].data = last[i] = text;
      }
    }, key);
  }
  function __watch(...get) {
    let last;
    return function() {
      let dirty = !last;
      if (!last) last = [];
      for (let i = 0; i < get.length; ++i) {
        const next = get[i]();
        if (!Object.is(last[i], next) || (next !== null && typeof next === "object")) dirty = true;
        last[i] = next;
      }
      return dirty;
    };
  }
