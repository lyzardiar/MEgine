// Functions here execute only inside a gameplay callback. A component can
// keep its Storage object, but never the borrowed native invocation.
export function createSystem(host, clock, console, beforeWrite) {
  function storage() {
    const target = host().storage;
    if (!target) throw new Error('This MEngine host has no project storage');
    return target;
  }
  function write(key, value) {
    beforeWrite?.();
    if (storage().setItem(key, value) !== true) {
      const error = new Error('MEngine local storage quota exceeded or callback cannot write');
      error.name = 'QuotaExceededError';
      throw error;
    }
  }
  const localStorage = Object.freeze({
    get length() { return storage().keys().length; },
    key(index) { return storage().keys()[Number(index) >>> 0] ?? null; },
    getItem(key) { return storage().getItem(String(key)); },
    setItem(key, value) { write(String(key), String(value)); },
    removeItem(key) { write(String(key), null); },
    clear() {
      beforeWrite?.();
      if (!storage().clear()) throw new Error('MEngine local storage cannot be cleared in this callback');
    },
  });
  // The entry can reference either Creator's system module or the standard
  // global. Keep globals on this instance and leave the host realm intact.
  const globals = Object.create(globalThis);
  Object.defineProperties(globals, {
    globalThis: { value: globals }, window: { value: globals }, localStorage: { value: localStorage },
    // Some native Creator scripts call window.onerror directly before
    // releasing failed assets. Do not intercept actual script exceptions.
    onerror: { configurable: true, writable: true, value(message, url, line, column, error) {
      console.warn(message, url || '', line ?? '', column ?? '', error?.stack ?? error ?? '');
      return false;
    } },
    console: { value: console }, performance: { value: clock.performance },
    setTimeout: { value: clock.setTimeout }, clearTimeout: { value: clock.clearTimeout },
    setInterval: { value: clock.setInterval }, clearInterval: { value: clock.clearInterval },
    Promise: { value: clock.Promise },
  });
  const Platform = Object.freeze({
    UNKNOWN: 'UNKNOWN', WIN32: 'WIN32', MACOS: 'MACOS', ANDROID: 'ANDROID', IOS: 'IOS',
    DESKTOP_BROWSER: 'DESKTOP_BROWSER', MOBILE_BROWSER: 'MOBILE_BROWSER',
  });
  const platforms = new Map([
    ['windows', Platform.WIN32], ['macos', Platform.MACOS], ['android', Platform.ANDROID],
    ['ios', Platform.IOS], ['web', Platform.DESKTOP_BROWSER],
  ]);
  const OS = Object.freeze({ WINDOWS: 'Windows', OSX: 'OS X', LINUX: 'Linux', ANDROID: 'Android',
    IOS: 'iOS', UNKNOWN: 'Unknown' });
  const os = new Map([['windows', OS.WINDOWS], ['macos', OS.OSX], ['linux', OS.LINUX],
    ['android', OS.ANDROID], ['ios', OS.IOS]]);
  let platform;
  // The initial module factories are created before any host is borrowed.
  // Query the immutable target lazily inside the first real callback.
  function target() { return platform ??= host().getPlatform?.() ?? 'unknown'; }
  const sys = Object.freeze({
    Platform, OS, localStorage,
    get os() { return os.get(target()) ?? OS.UNKNOWN; },
    get platform() { return platforms.get(target()) ?? Platform.UNKNOWN; },
    get isNative() { return target() !== 'web'; },
    get isBrowser() { return target() === 'web'; },
    get isMobile() { return target() === 'android' || target() === 'ios'; },
  });
  return { sys, localStorage, globalThis: globals };
}
