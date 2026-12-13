/**
 * Keyboard + pointer input for the game.
 *
 * The game loop calls input.endFrame() once per frame, which clears all
 * per-frame state (pressed/released sets, pointer deltas, pointerEvents).
 *
 * While `input.enabled` is false every query returns false / empty and
 * keyboard state is cleared, so the start and results overlays never feed
 * the skater.
 */

const GAME_KEYS = new Set([
  'Space', 'ArrowUp', 'ArrowDown', 'ArrowLeft', 'ArrowRight',
  'KeyW', 'KeyA', 'KeyS', 'KeyD',
  'KeyJ', 'KeyK', 'KeyU', 'KeyI', 'KeyO', 'KeyM', 'KeyR',
]);

export function createInput(canvas) {
  const keys = new Set();
  const pressed = new Set();
  const released = new Set();

  const buttons = new Set();
  const buttonsPressed = new Set();
  const buttonsReleased = new Set();

  /** Pointer events collected since the last endFrame(). */
  const pointerEvents = [];
  const pointer = {
    x: 0,
    y: 0,
    dx: 0,
    dy: 0,
    ndcX: 0,
    ndcY: 0,
    moved: false,
    inside: false,
  };

  let enabled = true;
  let lastEventX = 0;
  let lastEventY = 0;

  const input = {
    keys,
    pointer,
    pointerEvents,

    get enabled() {
      return enabled;
    },
    set enabled(value) {
      enabled = !!value;
      if (!enabled) {
        keys.clear();
        buttons.clear();
        pointerEvents.length = 0;
        pointer.dx = 0;
        pointer.dy = 0;
        pointer.moved = false;
      }
    },

    isDown(code) {
      return enabled && keys.has(code);
    },
    wasPressed(code) {
      return enabled && pressed.has(code);
    },
    wasReleased(code) {
      return enabled && released.has(code);
    },

    down(button = 0) {
      return enabled && buttons.has(button);
    },
    justPressed(button = 0) {
      return enabled && buttonsPressed.has(button);
    },
    justReleased(button = 0) {
      return enabled && buttonsReleased.has(button);
    },

    /** Steering axis: x = right(+)/left(-), y = forward(+)/back(-). */
    axis() {
      if (!enabled) return { x: 0, y: 0 };
      const right = keys.has('KeyD') || keys.has('ArrowRight') ? 1 : 0;
      const left = keys.has('KeyA') || keys.has('ArrowLeft') ? 1 : 0;
      const fwd = keys.has('KeyW') || keys.has('ArrowUp') ? 1 : 0;
      const back = keys.has('KeyS') || keys.has('ArrowDown') ? 1 : 0;
      return { x: right - left, y: fwd - back };
    },

    endFrame() {
      pressed.clear();
      released.clear();
      buttonsPressed.clear();
      buttonsReleased.clear();
      pointerEvents.length = 0;
      pointer.dx = 0;
      pointer.dy = 0;
      pointer.moved = false;
    },
  };

  function updatePointer(e) {
    const dx = e.clientX - lastEventX;
    const dy = e.clientY - lastEventY;
    lastEventX = e.clientX;
    lastEventY = e.clientY;
    pointer.x = e.clientX;
    pointer.y = e.clientY;
    pointer.inside = true;
    pointer.ndcX = (e.clientX / window.innerWidth) * 2 - 1;
    pointer.ndcY = -(e.clientY / window.innerHeight) * 2 + 1;
    return { dx, dy };
  }

  function onKeyDown(e) {
    if (e.repeat) {
      if (GAME_KEYS.has(e.code)) e.preventDefault();
      // A key held through a session boundary was cleared while input was off;
      // its auto-repeat is the only way to learn it is still down.
      if (enabled && GAME_KEYS.has(e.code) && !keys.has(e.code)) keys.add(e.code);
      return;
    }
    if (GAME_KEYS.has(e.code)) e.preventDefault();
    if (!enabled) return;
    keys.add(e.code);
    pressed.add(e.code);
  }

  function onKeyUp(e) {
    if (GAME_KEYS.has(e.code)) e.preventDefault();
    if (!enabled) return;
    keys.delete(e.code);
    released.add(e.code);
  }

  function onPointerDown(e) {
    if (e.target && e.target.closest && e.target.closest('#ui button, #ui a, #ui input')) return;
    lastEventX = e.clientX;
    lastEventY = e.clientY;
    updatePointer(e);
    if (!enabled) return;
    buttons.add(e.button);
    buttonsPressed.add(e.button);
    pointerEvents.push({
      type: 'down',
      x: e.clientX,
      y: e.clientY,
      dx: 0,
      dy: 0,
      button: e.button,
      time: e.timeStamp,
      inside: true,
    });
    if (e.button === 2 && canvas && canvas.focus) canvas.focus();
  }

  function onPointerMove(e) {
    const { dx, dy } = updatePointer(e);
    if (!enabled) return;
    pointer.dx += dx;
    pointer.dy += dy;
    if (dx !== 0 || dy !== 0) pointer.moved = true;
    if (buttons.size > 0) {
      pointerEvents.push({
        type: 'move',
        x: e.clientX,
        y: e.clientY,
        dx,
        dy,
        button: -1,
        time: e.timeStamp,
        inside: true,
      });
    }
  }

  function onPointerUp(e) {
    updatePointer(e);
    if (!enabled) return;
    buttons.delete(e.button);
    buttonsReleased.add(e.button);
    pointerEvents.push({
      type: 'up',
      x: e.clientX,
      y: e.clientY,
      dx: 0,
      dy: 0,
      button: e.button,
      time: e.timeStamp,
      inside: true,
    });
  }

  function onPointerLeave() {
    pointer.inside = false;
  }

  function onBlur() {
    keys.clear();
    buttons.clear();
    pointerEvents.length = 0;
  }

  function onContextMenu(e) {
    if (e.target === canvas) e.preventDefault();
  }

  window.addEventListener('keydown', onKeyDown, { passive: false });
  window.addEventListener('keyup', onKeyUp, { passive: false });
  window.addEventListener('pointerdown', onPointerDown, { passive: true });
  window.addEventListener('pointermove', onPointerMove, { passive: true });
  window.addEventListener('pointerup', onPointerUp, { passive: true });
  window.addEventListener('pointercancel', onPointerUp, { passive: true });
  window.addEventListener('blur', onBlur);
  document.addEventListener('visibilitychange', () => {
    if (document.hidden) onBlur();
  });
  if (canvas) {
    canvas.addEventListener('pointerleave', onPointerLeave);
    canvas.addEventListener('contextmenu', onContextMenu);
  }
  window.addEventListener('contextmenu', (e) => {
    if (e.target === canvas) e.preventDefault();
  });

  input.dispose = () => {
    window.removeEventListener('keydown', onKeyDown);
    window.removeEventListener('keyup', onKeyUp);
    window.removeEventListener('pointerdown', onPointerDown);
    window.removeEventListener('pointermove', onPointerMove);
    window.removeEventListener('pointerup', onPointerUp);
    window.removeEventListener('pointercancel', onPointerUp);
    window.removeEventListener('blur', onBlur);
    if (canvas) {
      canvas.removeEventListener('pointerleave', onPointerLeave);
      canvas.removeEventListener('contextmenu', onContextMenu);
    }
  };

  return input;
}
