import { flickDirection } from './tricks.js';

/**
 * Right-mouse "flick it" gesture recognizer.
 *
 * Feed it the pointer events the game input collects (`down`, `move`, `up`
 * with time-stamped `dx`/`dy`) and call `tick(dt)` once per frame so a gesture
 * that is held still can turn into a manual.
 *
 * - A gesture that moves far and fast fires `onFlick(direction, fast)`, with
 *   direction taken from the eight-way flick map. One trick per gesture.
 * - A gesture held with a vertical offset (and no fast flick) reports
 *   `manual` = 'nose' (pointer up) or 'tail' (pointer down) until released.
 */
export function createFlickStick({
  onFlick,
  deadzone = 26,
  flickDistance = 22,
  flickSpeed = 700,
  fastSpeed = 1600,
} = {}) {
  let active = false;
  let fired = false;
  let manual = null;
  let startTime = 0;
  let startX = 0;
  let startY = 0;
  let hasStartPos = false;
  let dx = 0;
  let dy = 0;
  let age = 0;

  function begin(ev) {
    active = true;
    fired = false;
    manual = null;
    dx = 0;
    dy = 0;
    age = 0;
    startTime = typeof ev.time === 'number' ? ev.time : 0;
    hasStartPos = typeof ev.x === 'number' && typeof ev.y === 'number';
    startX = hasStartPos ? ev.x : 0;
    startY = hasStartPos ? ev.y : 0;
  }

  // Absolute pointer positions are more reliable than summed deltas (browsers
  // may coalesce moves); fall back to the event deltas when they are missing.
  function track(ev) {
    if (hasStartPos && typeof ev.x === 'number' && typeof ev.y === 'number') {
      dx = ev.x - startX;
      dy = ev.y - startY;
    } else {
      dx += ev.dx || 0;
      dy += ev.dy || 0;
    }
  }

  function finish() {
    active = false;
    fired = false;
    manual = null;
    dx = 0;
    dy = 0;
    age = 0;
  }

  // Gesture age in seconds: the larger of the accumulated frame time and the
  // event timestamps, so a slow drag never speeds up when a frame ticks.
  function noteTime(ev) {
    if (ev && typeof ev.time === 'number') {
      age = Math.max(age, (ev.time - startTime) / 1000);
    }
  }

  function evaluate(ev, final) {
    if (!active || fired) return;
    noteTime(ev);
    const dist = Math.hypot(dx, dy);
    const elapsed = Math.max(age, 0.001);
    const speed = dist / elapsed;

    if (dist >= flickDistance && speed >= flickSpeed) {
      const dir = flickDirection(dx, dy);
      if (dir) {
        fired = true;
        manual = null;
        if (onFlick) onFlick(dir, speed >= fastSpeed);
        return;
      }
    }

    if (!final && elapsed > 0.12 && Math.abs(dy) >= deadzone && Math.abs(dy) > Math.abs(dx) * 1.15) {
      manual = dy > 0 ? 'tail' : 'nose';
    }
  }

  return {
    handle(ev) {
      if (!ev) return;
      if (ev.type === 'down') {
        if (ev.button === 2) begin(ev);
        return;
      }
      if (!active) return;
      if (ev.type === 'move') {
        track(ev);
        evaluate(ev, false);
      } else if (ev.type === 'up') {
        track(ev);
        evaluate(ev, true);
        finish();
      }
    },
    tick(dt) {
      if (!active) return;
      age += dt || 0;
      evaluate(null, false);
    },
    reset() {
      finish();
    },
    get manual() {
      return active && !fired ? manual : null;
    },
    get active() {
      return active;
    },
  };
}
