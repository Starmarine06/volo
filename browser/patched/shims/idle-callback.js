// requestIdleCallback and cancelIdleCallback for engines that lack them (Servo 0.9 has neither).
// Callbacks run from a timer after about 1 ms, with a deadline that reports the time left.
(function () {
  if (typeof window.requestIdleCallback === "function") return;
  var nextHandle = 1;
  var pending = new Map();
  window.requestIdleCallback = function (callback, options) {
    if (typeof callback !== "function") throw new TypeError("requestIdleCallback: callback must be a function");
    var handle = nextHandle++;
    var start = Date.now();
    var timeout = options && typeof options.timeout === "number" ? options.timeout : 0;
    var timer = setTimeout(function () {
      pending.delete(handle);
      callback({
        didTimeout: false,
        timeRemaining: function () { return Math.max(0, 50 - (Date.now() - start)); }
      });
    }, 1);
    pending.set(handle, timer);
    if (timeout > 0) {
      // A timeout bounds how long the callback may wait, so the callback still runs when the
      // timer above has not fired by then.
      setTimeout(function () {
        if (!pending.has(handle)) return;
        clearTimeout(pending.get(handle));
        pending.delete(handle);
        callback({ didTimeout: true, timeRemaining: function () { return 0; } });
      }, timeout);
    }
    return handle;
  };
  window.cancelIdleCallback = function (handle) {
    var timer = pending.get(handle);
    if (timer !== undefined) clearTimeout(timer);
    pending.delete(handle);
  };
  console.log("SHIM idle-callback installed");
})();
