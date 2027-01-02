// Sends private tabs' traffic, names included, to Tor's local port. Everything else goes as usual.
// Until the app says otherwise Tor is on with no port, so a private request fails and never goes bare.
let on = true, port = 0;
browser.proxy.onRequest.addListener(request => {
  const secret = request.incognito || request.cookieStoreId === "firefox-private";
  if (!secret || !on) return { type: "direct" };
  return [{ type: "socks", host: "127.0.0.1", port: port || 9, proxyDNS: true }];
}, { urls: ["<all_urls>"] });

const app = browser.runtime.connectNative("volo");
app.onMessage.addListener(async told => {
  on = told.on;
  port = told.port;
  // WebRTC opens its own connections and would show the real address beside Tor's.
  const webrtc = browser.privacy.network.webRTCIPHandlingPolicy;
  if (told.guard) await webrtc.set({ value: "proxy_only" });
  else await webrtc.clear({});
  app.postMessage({ armed: on, port });
});
app.postMessage({ ready: true });
