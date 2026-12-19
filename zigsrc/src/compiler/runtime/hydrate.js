  // Each parent owns a cursor. A mismatched branch cannot consume a sibling
  // from another component, and a matching element stays connected.
  let __cursors = null;
  function __start(root) {
    if (root.getAttribute("data-zvelte-ssr") === "true") {
      __cursors = new Map([[root, root.firstChild]]);
    } else root.replaceChildren();
  }
  function __take(parent, tag, text) {
    let node = __cursors.get(parent);
    const fits = n => n && (tag ? n.localName === tag : n.nodeType === 3);
    if (tag && !fits(node) && node && fits(node.nextSibling)) {
      const extra = node;
      node = node.nextSibling;
      extra.remove();
    }
    if (!fits(node)) {
      node = tag ? document.createElement(tag) : document.createTextNode(text == null ? "" : text);
      parent.insertBefore(node, __cursors.get(parent) || null);
    }
    __cursors.set(parent, node.nextSibling);
    if (tag) __cursors.set(node, node.firstChild);
    else if (text !== null && node.data !== text) node.data = text;
    return node;
  }
  function __el(parent, tag) {
    return __cursors ? __take(parent, tag, "") : document.createElement(tag);
  }
  function __text(parent, text) {
    return __cursors ? __take(parent, null, text) : document.createTextNode(text == null ? "" : text);
  }
  function __put(parent, node) {
    if (node.parentNode !== parent) parent.appendChild(node);
  }
  function __reset(node) {
    if (!__cursors) node.replaceChildren();
  }
  function __finish(root) {
    if (!__cursors) return;
    for (const [parent, first] of __cursors) {
      let n = first;
      while (n && n.parentNode === parent) {
        const next = n.nextSibling;
        n.remove();
        n = next;
      }
    }
    __cursors = null;
    root.removeAttribute("data-zvelte-ssr");
  }
