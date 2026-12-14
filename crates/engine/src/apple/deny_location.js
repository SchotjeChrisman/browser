// Runs before every page and frame: WebKit on macOS hands location requests to the system's
// location service, which never answers an app that does not ask for it, so the page would
// wait for good. Every request fails at once instead, as a denied permission does.
(() => {
  const denied = Object.freeze({
    code: 1,
    message: "User denied Geolocation",
    PERMISSION_DENIED: 1,
    POSITION_UNAVAILABLE: 2,
    TIMEOUT: 3,
  });
  const deny = (onError) => {
    if (typeof onError === "function") {
      setTimeout(() => onError(denied), 0);
    }
  };
  Object.defineProperties(Geolocation.prototype, {
    getCurrentPosition: { value(_onSuccess, onError) { deny(onError); } },
    watchPosition: { value(_onSuccess, onError) { deny(onError); return 0; } },
    clearWatch: { value() {} },
  });
})();
