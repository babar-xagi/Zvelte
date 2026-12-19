  function __parseQuery(qs) {
    const out = {};
    if (!qs) return out;
    const raw = qs.charAt(0) === "?" ? qs.slice(1) : qs;
    if (!raw) return out;
    for (const pair of raw.split("&")) {
      if (!pair) continue;
      const eq = pair.indexOf("=");
      const k = decodeURIComponent(eq >= 0 ? pair.slice(0, eq) : pair);
      const v = eq >= 0 ? decodeURIComponent(pair.slice(eq + 1)) : "";
      out[k] = v;
    }
    return out;
  }
  function __readLocation() {
    if (typeof window === "undefined" || !window.location) {
      return { path: "/", params: {}, query: {}, hash: "" };
    }
    let rawPath = window.location.pathname || "/";
    let search = window.location.search || "";
    let hash = window.location.hash || "";
    if (__router_mode === "hash") {
      const h = hash.replace(/^#/, "") || "/";
      const qi = h.indexOf("?");
      rawPath = qi >= 0 ? h.slice(0, qi) : h;
      search = qi >= 0 ? h.slice(qi) : "";
    }
    if (__router_base && rawPath.startsWith(__router_base)) {
      rawPath = rawPath.slice(__router_base.length) || "/";
    }
    if (!rawPath.startsWith("/")) rawPath = "/" + rawPath;
    if (rawPath.length > 1 && rawPath.endsWith("/")) rawPath = rawPath.slice(0, -1);
    return { path: rawPath, params: {}, query: __parseQuery(search), hash: hash };
  }
  let $route = __readLocation();
  let $params = $route.params;
  function __matchRoute(pattern, pathname) {
    if (!pattern) return null;
    if (pattern === "*") return {};
    const p = pattern.length > 1 && pattern.endsWith("/") ? pattern.slice(0, -1) : pattern;
    const cur = pathname.length > 1 && pathname.endsWith("/") ? pathname.slice(0, -1) : pathname;
    if (p === cur) return {};
    const pSegs = p.split("/").filter(Boolean);
    const cSegs = cur.split("/").filter(Boolean);
    const params = {};
    for (let i = 0; i < pSegs.length; i++) {
      const seg = pSegs[i];
      if (seg.startsWith("[...") && seg.endsWith("]")) {
        params[seg.slice(4, -1)] = decodeURIComponent(cSegs.slice(i).join("/"));
        return params;
      }
      if (seg === "*") return params;
      if (i >= cSegs.length) return null;
      if (seg.startsWith("[") && seg.endsWith("]")) {
        params[seg.slice(1, -1)] = decodeURIComponent(cSegs[i]);
      } else if (seg.startsWith(":")) {
        params[seg.slice(1)] = decodeURIComponent(cSegs[i]);
      } else if (seg !== cSegs[i]) {
        return null;
      }
    }
    if (pSegs.length !== cSegs.length) return null;
    return params;
  }
  function navigate(to, opts) {
    opts = opts || {};
    const target = String(to || "/");
    if (typeof window !== "undefined" && window.history) {
      if (__router_mode === "hash") {
        const nextHash = "#" + (target.startsWith("/") ? target : "/" + target);
        if (opts.replace && typeof window.location.replace === "function") window.location.replace(nextHash);
        else window.location.hash = nextHash;
      } else {
        const fullUrl = (__router_base || "") + (target.startsWith("/") ? target : "/" + target);
        if (opts.replace) window.history.replaceState({}, "", fullUrl);
        else window.history.pushState({}, "", fullUrl);
      }
      $route = __readLocation();
    } else {
      const qi = target.indexOf("?");
      const p = qi >= 0 ? target.slice(0, qi) : target;
      const q = qi >= 0 ? target.slice(qi) : "";
      $route = { path: p || "/", params: {}, query: __parseQuery(q), hash: "" };
    }
    $params = $route.params;
    if (typeof update === "function") update();
  }
  window.navigate = navigate;
  if (typeof window !== "undefined" && typeof window.addEventListener === "function") {
    const __onRouteEvt = function() {
      $route = __readLocation();
      $params = $route.params;
      if (typeof update === "function") update();
    };
    window.addEventListener("popstate", __onRouteEvt);
    if (__router_mode === "hash") window.addEventListener("hashchange", __onRouteEvt);
  }

