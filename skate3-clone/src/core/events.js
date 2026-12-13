/**
 * Minimal synchronous event bus.
 *
 *   const bus = createBus();
 *   const off = bus.on('trick', (payload) => {});
 *   bus.emit('trick', { name: 'Kickflip' });
 *
 * Listeners registered for '*' receive (type, payload). Listener errors are
 * caught and logged so one bad listener cannot stop the game loop.
 */
export function createBus() {
  /** @type {Map<string, Set<Function>>} */
  const listeners = new Map();

  function on(type, fn) {
    let set = listeners.get(type);
    if (!set) listeners.set(type, (set = new Set()));
    set.add(fn);
    return () => off(type, fn);
  }

  function off(type, fn) {
    const set = listeners.get(type);
    if (!set) return;
    set.delete(fn);
    if (set.size === 0) listeners.delete(type);
  }

  function emit(type, payload) {
    const set = listeners.get(type);
    if (set) {
      for (const fn of [...set]) {
        try {
          fn(payload);
        } catch (err) {
          console.error(`[bus] listener for "${type}" threw`, err);
        }
      }
    }
    const wild = listeners.get('*');
    if (wild) {
      for (const fn of [...wild]) {
        try {
          fn(type, payload);
        } catch (err) {
          console.error('[bus] wildcard listener threw', err);
        }
      }
    }
  }

  return { on, off, emit };
}
