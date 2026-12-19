  function __keyed(host, read, keyOf, mount, runtime, localOnly, indexed, identity) {
    let rows = [];
    const { enter, cleanup, subscribe } = runtime;
    // With a primitive key equal to the item, an unindexed row reading only
    // that item can never need rebinding. Discard its temporary render jobs.
    const scratch = identity ? __scope() : null;
    function release(row) {
      if (row.scope) __clear_scope(row.scope);
    }
    function dispose(row) {
      release(row);
      if (row.node) row.node.remove();
      else for (const node of row.nodes) node.remove();
    }
    cleanup(function() {
      for (const row of rows) release(row);
      rows = [];
    });
    function refresh(row, item, i) {
      if (!row.scope) return;
      if (localOnly && Object.is(row.item, item) && (!indexed || row.index === i)
          && (item === null || typeof item !== "object")) return;
      row.item = item;
      row.index = i;
      row.bind(item, i);
      __flush(row.scope);
    }
    function render() {
      const items = read() || [];
      const n = items.length;
      if (!n) {
        if (rows.length) {
          for (const row of rows) release(row);
          rows = [];
          host.replaceChildren();
        }
        return;
      }
      // A stable prefix needs neither a lookup table nor a DOM move.
      let start = 0;
      while (start < n && start < rows.length) {
        const item = items[start];
        if (!Object.is(rows[start].key, keyOf(items, start))) break;
        refresh(rows[start], item, start);
        ++start;
      }
      if (start === n) {
        for (let i = start; i < rows.length; ++i) dispose(rows[i]);
        rows.length = n;
        return;
      }
      const old = new Map();
      for (let i = start; i < rows.length; ++i) old.set(rows[i].key, rows[i]);
      const keys = new Set();
      for (let i = 0; i < start; ++i) keys.add(rows[i].key);
      const next = rows.slice(0, start);
      for (let i = start; i < n; ++i) {
        const key = keyOf(items, i);
        if (keys.has(key)) throw new Error("Duplicate each key: " + String(key));
        keys.add(key);
        next.push({ key });
      }
      const append = start === rows.length;
      const batch = append && !__cursors ? document.createDocumentFragment() : host;
      for (let i = start; i < n; ++i) {
        const key = next[i].key;
        const existing = old.get(key);
        if (existing) {
          old.delete(key);
          next[i] = existing;
          refresh(existing, items[i], i);
        } else {
          const item = items[i];
          const fixed = identity && (item === null || (typeof item !== "object" && typeof item !== "function"));
          const scope = fixed ? scratch : __scope();
          const before = enter(scope);
          try {
            const row = next[i];
            const nodes = [];
            const bind = mount(item, i, nodes);
            if (fixed) {
              scope.jobs.length = 0;
            } else {
              row.scope = scope;
              row.index = i;
              row.item = item;
              row.bind = bind;
            }
            if (nodes.length === 1) row.node = nodes[0];
            else row.nodes = nodes;
            if (append && !__cursors) for (const node of nodes) batch.appendChild(node);
          } finally { enter(before); }
        }
      }
      for (const row of old.values()) dispose(row);
      if (append) {
        if (batch !== host) host.appendChild(batch);
      } else {
        // Walk backwards so the next row is always a valid insertion anchor.
        let anchor = null;
        for (let i = n - 1; i >= start; --i) {
          const row = next[i];
          for (let j = row.node ? 0 : row.nodes.length - 1; j >= 0; --j) {
            const node = row.node || row.nodes[j];
            if (node.parentNode !== host) host.insertBefore(node, anchor);
            else if (node.nextSibling !== anchor) {
              if (host.moveBefore && host.isConnected) host.moveBefore(node, anchor);
              else host.insertBefore(node, anchor);
            }
            anchor = node;
          }
        }
      }
      rows = next;
    }
    render();
    subscribe(render);
  }
