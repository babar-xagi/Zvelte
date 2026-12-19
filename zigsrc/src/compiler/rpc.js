  async function __zvelte_rpc(method, params) {
    try {
      const response = await fetch("/api/rpc", {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({ method: method, params: params || [] })
      });
      const data = await response.json();
      if (data && data.error) {
        console.error("[Zvelte RPC Error]", data.error);
        return "RPC Error: " + data.error;
      }
      return data ? data.result : "No response data";
    } catch (err) {
      console.error("[Zvelte RPC Network Error]", err);
      return "Network Error: " + err;
    }
  }
  window.__zvelte_rpc = __zvelte_rpc;

  async function __zvelte_rpc_stream(method, params, onChunk) {
    const response = await fetch("/api/rpc/stream", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ method: method, params: params || [], stream: true })
    });
    if (!response.body || typeof response.body.getReader !== "function") {
      const text = typeof response.text === "function" ? await response.text() : "";
      let acc = "";
      for (const line of text.split(/\r?\n/)) {
        const trimmed = line.trim();
        if (!trimmed.startsWith("data:")) continue;
        const payload = JSON.parse(trimmed.slice(5).trim());
        if (payload.error) throw new Error(payload.error);
        if (Object.prototype.hasOwnProperty.call(payload, "chunk")) {
          const chunkStr = payload.chunk != null ? String(payload.chunk) : "";
          acc += chunkStr;
          if (typeof onChunk === "function") { onChunk(payload.chunk, acc); update(); }
        }
      }
      return acc;
    }
    const reader = response.body.getReader();
    const decoder = new TextDecoder();
    let buffer = "";
    let fullText = "";
    while (true) {
      const step = await reader.read();
      if (step.done) break;
      buffer += decoder.decode(step.value, { stream: true });
      const frames = buffer.split("\n\n");
      buffer = frames.pop() || "";
      for (const frame of frames) {
        for (const rawLine of frame.split(/\r?\n/)) {
          const line = rawLine.trim();
          if (!line.startsWith("data:")) continue;
          const payload = JSON.parse(line.slice(5).trim());
          if (payload.error) throw new Error(payload.error);
          if (Object.prototype.hasOwnProperty.call(payload, "chunk")) {
            const c = payload.chunk != null ? String(payload.chunk) : "";
            fullText += c;
            if (typeof onChunk === "function") { onChunk(payload.chunk, fullText); update(); }
          }
        }
      }
    }
    return fullText;
  }
  window.__zvelte_rpc_stream = __zvelte_rpc_stream;

  // Zvelte v0.3.0 Bidirectional WebSocket RPC Bridge (ws:// /api/ws)
  let __zvelte_ws = null;
  let __zvelte_ws_ready = null;
  let __zvelte_ws_seq = 0;
  const __zvelte_ws_pending = {};
  function __zvelte_ws_connect() {
    if (__zvelte_ws && __zvelte_ws.readyState === 1) return Promise.resolve(__zvelte_ws);
    if (__zvelte_ws_ready) return __zvelte_ws_ready;
    if (typeof WebSocket === "undefined" || typeof window === "undefined" || !window.location) {
      return Promise.reject(new Error("WebSocket unavailable"));
    }
    const proto = window.location.protocol === "https:" ? "wss:" : "ws:";
    const wsUrl = proto + "//" + window.location.host + "/api/ws";
    __zvelte_ws_ready = new Promise(function(resolve, reject) {
      const ws = new WebSocket(wsUrl);
      __zvelte_ws = ws;
      ws.onopen = function() { __zvelte_ws_ready = null; resolve(ws); };
      ws.onerror = function(e) { __zvelte_ws_ready = null; reject(e); };
      ws.onclose = function() {
        __zvelte_ws = null;
        __zvelte_ws_ready = null;
        for (const k of Object.keys(__zvelte_ws_pending)) {
          __zvelte_ws_pending[k].reject(new Error("WebSocket closed"));
          delete __zvelte_ws_pending[k];
        }
      };
      ws.onmessage = function(evt) {
        let msg;
        try { msg = JSON.parse(evt.data); } catch (_) { return; }
        const entry = msg && msg.id != null ? __zvelte_ws_pending[msg.id] : null;
        if (!entry) return;
        if (msg.error) {
          delete __zvelte_ws_pending[msg.id];
          entry.reject(new Error(msg.error));
          return;
        }
        if (entry.stream) {
          if (Object.prototype.hasOwnProperty.call(msg, "chunk")) {
            const c = msg.chunk != null ? String(msg.chunk) : "";
            entry.acc += c;
            if (typeof entry.onChunk === "function") { entry.onChunk(msg.chunk, entry.acc); update(); }
          }
          if (msg.done) {
            delete __zvelte_ws_pending[msg.id];
            entry.resolve(entry.acc);
          }
        } else {
          delete __zvelte_ws_pending[msg.id];
          entry.resolve(msg.result);
        }
      };
    });
    return __zvelte_ws_ready;
  }
  async function __zvelte_ws_call(method, params, stream, onChunk) {
    let ws;
    try {
      ws = await __zvelte_ws_connect();
    } catch (_) {
      return stream ? __zvelte_rpc_stream(method, params, onChunk) : __zvelte_rpc(method, params);
    }
    // Once sent, a failed response must never cause a second invocation over HTTP.
    const id = ++__zvelte_ws_seq;
    const payload = JSON.stringify({ id, method, params: params || [], stream });
    return new Promise(function(resolve, reject) {
      __zvelte_ws_pending[id] = { resolve, reject, stream, acc: "", onChunk };
      try { ws.send(payload); }
      catch (e) { delete __zvelte_ws_pending[id]; reject(e); }
    });
  }
  function __zvelte_ws_rpc(method, params) {
    return __zvelte_ws_call(method, params, false);
  }
  function __zvelte_ws_stream(method, params, onChunk) {
    return __zvelte_ws_call(method, params, true, onChunk);
  }
  window.__zvelte_ws_rpc = __zvelte_ws_rpc;
  window.__zvelte_ws_stream = __zvelte_ws_stream;
