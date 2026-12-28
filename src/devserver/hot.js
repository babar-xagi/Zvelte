(function(version, values) {
  const nodes = new Map(), instances = new Map();
  let factories = [], installed;
  window.__zvelteInstall = (generation, modules) => {
    installed = generation;
    factories = modules;
  };
  window.__zvelteBind = (id, state, update, dispose) => {
    const handlers = factories[id](state, update);
    const refresh = () => {
      Object.assign(handlers, factories[id](state, update));
      update();
    };
    let group = instances.get(id);
    if (!group) instances.set(id, group = new Set());
    group.add(refresh);
    dispose(() => group.delete(refresh));
    return handlers;
  };
  async function loadModules(next) {
    const script = document.createElement("script");
    try {
      await new Promise((ok, fail) => {
        script.onload = ok;
        script.onerror = fail;
        script.src = "/__zvelte_handlers.js?v=" + next.version;
        document.head.appendChild(script);
      });
      if (installed !== next.version) throw Error("stale hot module");
      for (const id of next.modules) {
        const group = instances.get(id);
        if (group) for (const refresh of [...group]) refresh();
      }
    } finally { script.remove(); }
  }
  window.__zvelteText = function(id, dispose) {
    const node = document.createTextNode(values[id]);
    let group = nodes.get(id);
    if (!group) nodes.set(id, group = new Set());
    group.add(node);
    dispose(() => group.delete(node));
    return node;
  };
  if (!window.EventSource) {
    setInterval(() => fetch("/__zvelte_version").then(r => r.text()).then(v => {
      if (v !== String(version)) location.reload();
    }).catch(() => {}), 500);
    return;
  }
  let updates;
  function connect() {
    updates = new EventSource("/__zvelte_reload?v=" + version);
    updates.onmessage = async event => {
      updates.close();
      if (event.data === "reload") return location.reload();
      try {
        const next = JSON.parse(event.data);
        if (next.version !== version + 1) return location.reload();
        if (next.modules) await loadModules(next);
        for (const [id, value] of next.text) {
          values[id] = value;
          const group = nodes.get(id);
          if (group) for (const node of group) node.data = value;
        }
        if ("css" in next) {
          let style = document.querySelector("style[data-zvelte-dev]");
          if (!style && next.css) {
            style = document.createElement("style");
            style.setAttribute("data-zvelte-dev", "");
            document.head.appendChild(style);
          }
          if (style && style.textContent !== next.css) style.textContent = next.css;
        }
        version = next.version;
        connect();
      } catch (_) { location.reload(); }
    };
  }
  addEventListener("DOMContentLoaded", connect, {once:true});
  addEventListener("pagehide", () => updates.close());
  addEventListener("pageshow", e => { if (e.persisted) connect(); });
})
