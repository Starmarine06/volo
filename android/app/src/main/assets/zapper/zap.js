// Hides what the user picked on this site, and lets them pick more. The app switches picking on.
const KEY = location.hostname;
const style = document.createElement("style");
let removed = [], bar = null;

// One rule each, so one selector that no longer parses cannot take the others down.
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
  // In a private tab the choice lasts only as long as the page: storing it would record the site.
  if (!browser.extension.inIncognitoContext) browser.storage.local.set({[KEY]: removed});
}

function start() {
  if (bar) return;
  bar = document.createElement("div");
  // A shadow root keeps the page's styles off the banner.
  const root = bar.attachShadow({mode: "closed"});
  root.innerHTML = '<div style="position:fixed;left:12px;right:12px;top:12px;z-index:2147483647;display:flex;gap:12px;' +
    'align-items:center;padding:12px 16px;border-radius:14px;background:#fffaf2;color:#3b2a1a;border:2px solid #e0553a;' +
    'font:600 15px system-ui,sans-serif"><span style="flex:1">Tap anything to remove it</span>' +
    '<button style="border:0;border-radius:999px;padding:8px 16px;background:#e0553a;color:#fff;font:inherit">Done</button></div>';
  document.documentElement.append(bar);
  addEventListener("click", onTap, true);
}

function stop() {
  removeEventListener("click", onTap, true);
  bar.remove();
  bar = null;
}

// The app has no other way to learn a page's icon. Fetched here, so a private tab stays private.
async function sendIcon(port) {
  if (document.readyState === "loading") await new Promise(done => addEventListener("DOMContentLoaded", done, {once: true}));
  const link = document.querySelector('link[rel~="icon"], link[rel="apple-touch-icon"]');
  try {
    const answer = await fetch(link ? link.href : location.origin + "/favicon.ico");
    const file = await answer.blob();
    if (!answer.ok || !file.type.startsWith("image/") || file.size > 60000) return;
    const reader = new FileReader();
    reader.onload = () => port.postMessage({icon: reader.result});
    reader.readAsDataURL(file);
  } catch (unreachable) {
    // No icon: the app shows the site's first letter.
  }
}

function connect() {
  const port = browser.runtime.connectNative("volo");
  sendIcon(port);
  port.onMessage.addListener(message => {
    if (message.action === "zap") start();
    if (message.action === "restore") {
      removed = [];
      apply();
      browser.storage.local.remove(KEY);
    }
  });
}

browser.storage.local.get(KEY).then(found => { removed = found[KEY] || []; apply(); });
document.addEventListener("DOMContentLoaded", apply);
// A page brought back by the back button needs a new line to the app.
addEventListener("pageshow", event => { if (event.persisted) connect(); });
connect();
