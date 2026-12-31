// Hides what the user picked on this site, and lets them pick more. Runs in the app's own script
// world, so websites can neither see it nor talk to the app through it.
(() => {
  const app = window.webkit.messageHandlers.volo;
  const style = document.createElement("style");
  let removed = [], bar = null;

  function apply() {
    style.textContent = removed.map(s => s + "{display:none!important}").join("\n");
    if (!style.isConnected && document.documentElement) document.documentElement.append(style);
  }

  function selectorFor(node) {
    const parts = [];
    for (; node && node !== document.documentElement; node = node.parentElement) {
      if (node.id && document.querySelectorAll("#" + CSS.escape(node.id)).length === 1) {
        parts.unshift("#" + CSS.escape(node.id));
        break;
      }
      let n = 1;
      for (let s = node.previousElementSibling; s; s = s.previousElementSibling) if (s.localName === node.localName) n++;
      parts.unshift(CSS.escape(node.localName) + ":nth-of-type(" + n + ")");
    }
    return parts.join(" > ");
  }

  function onTap(event) {
    const path = event.composedPath();
    event.preventDefault();
    event.stopImmediatePropagation();
    if (path.includes(bar)) {
      if (path[0].localName === "button") stop();
      return;
    }
    const target = path[0];
    if (!(target instanceof Element) || target === document.body || target === document.documentElement) return;
    removed.push(selectorFor(target));
    apply();
    app.postMessage({save: removed});
  }

  function stop() {
    removeEventListener("click", onTap, true);
    bar.remove();
    bar = null;
  }

  window.voloZap = () => {
    if (bar) return;
    bar = document.createElement("div");
    const root = bar.attachShadow({mode: "closed"});
    root.innerHTML = '<div style="position:fixed;left:12px;right:12px;top:12px;z-index:2147483647;display:flex;gap:12px;' +
      'align-items:center;padding:12px 16px;border-radius:14px;background:#fffaf2;color:#3b2a1a;border:2px solid #e0553a;' +
      'font:600 15px system-ui,sans-serif"><span style="flex:1">Tap anything to remove it</span>' +
      '<button style="border:0;border-radius:999px;padding:8px 16px;background:#e0553a;color:#fff;font:inherit">Done</button></div>';
    document.documentElement.append(bar);
    addEventListener("click", onTap, true);
  };

  window.voloRestore = () => {
    removed = [];
    apply();
    app.postMessage({save: []});
  };

  app.postMessage({load: true}).then(found => { removed = found || []; apply(); });
  const icon = document.querySelector('link[rel~="icon"], link[rel="apple-touch-icon"]');
  app.postMessage({icon: icon ? icon.href : location.origin + "/favicon.ico"});
})();
