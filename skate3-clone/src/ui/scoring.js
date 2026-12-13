/**
 * UI/SCORING OWNER: pure scoring + session timer. No DOM access in this file
 * (it must be importable and testable in Node).
 *
 * createScoring(bus, { sessionSeconds = 120 }) -> Scoring
 *
 * Scoring = {
 *   start(): void,                    // reset everything, emit 'session:start' (snapshot)
 *   update(dt, skaterState): void,    // advance timer + combo window
 *   getSnapshot(): Snapshot,
 * }
 *
 * Snapshot = {
 *   running: boolean, over: boolean,
 *   timeLeft: number, elapsed: number,
 *   score: number, bestCombo: number, landed: number, bailed: number,
 *   combo: { active, points, multiplier, trickCount, timeLeft },
 * }
 *
 * Rules (keep these):
 *  - 'trick'      { name, points }  adds points * multiplier to the live combo.
 *  - 'hold:start' { id, name, pointsPerSecond } starts accumulating into the
 *    live combo each update (pointsPerSecond * multiplier * dt).
 *  - 'hold:end'   { id, points }  adds its banked points, counts as one trick.
 *  - 'bail'       -> combo lost (not banked), bailed++.
 *  - multiplier = min(1 + 0.5 * tricksLandedInCombo, 8).
 *  - combo banks when: skaterState.grounded && !grinding && !manual &&
 *    combo.timeLeft <= 0 (window after the last trick, ~2.4 s).
 *  - When the session timer hits 0: bank any live combo, over = true, emit
 *    'session:end' with the final snapshot.
 *  - Emit 'combo:bank' { points, multiplier, count } and 'combo:lost' {}.
 *
 * --- implementation notes ---
 *  - The multiplier a trick is scored with is the one earned by the tricks
 *    BEFORE it: the first trick of a combo scores x1, the second x1.5, and so
 *    on up to x8. Snapshot.combo.multiplier is the value the NEXT trick will
 *    get, so it already includes the tricks landed so far (it is what the HUD
 *    shows).
 *  - A live hold (grind/manual/grab) keeps the combo window open, so a long
 *    grind cannot expire its own combo.
 *  - Hold points are accumulated every update; 'hold:end' only credits the
 *    difference between the payload total and what was already accumulated,
 *    so a skater that reports its own tally cannot double-count.
 *  - getSnapshot() reuses one object (it is read every frame); emitted
 *    payloads are fresh copies so they stay valid for listeners.
 */

/** Combo window: seconds of grace after the last trick before it banks. */
export const COMBO_WINDOW = 2.4;

/** Hard ceiling on the combo multiplier. */
export const MAX_MULTIPLIER = 8;

const MAX_STEP = 0.1;

function num(value, fallback = 0) {
  const n = Number(value);
  return Number.isFinite(n) ? n : fallback;
}

/** multiplier earned by `tricks` landed tricks in the live combo. */
export function multiplierFor(tricks) {
  return Math.min(1 + 0.5 * Math.max(0, tricks), MAX_MULTIPLIER);
}

export function createScoring(bus, { sessionSeconds = 120 } = {}) {
  const duration =
    Number.isFinite(sessionSeconds) && sessionSeconds > 0 ? sessionSeconds : 120;

  let running = false;
  let over = false;
  let timeLeft = duration;
  let elapsed = 0;
  let score = 0;
  let bestCombo = 0;
  let landed = 0;
  let bailed = 0;

  /* live combo */
  let comboActive = false;
  let comboPoints = 0;
  let comboCount = 0;
  let comboWindow = 0;
  /** id -> { pointsPerSecond, accumulated } for holds in progress. */
  const holds = new Map();
  /** Hold ids whose 'hold:end' has already been handled (or dropped). */
  const staleHolds = new Set();

  /* reused snapshot (read every frame) */
  const live = {
    running: false,
    over: false,
    timeLeft: duration,
    elapsed: 0,
    score: 0,
    bestCombo: 0,
    landed: 0,
    bailed: 0,
    combo: {
      active: false,
      points: 0,
      multiplier: 1,
      trickCount: 0,
      timeLeft: 0,
    },
  };

  function emit(type, payload) {
    if (bus && typeof bus.emit === 'function') bus.emit(type, payload);
  }

  function copySnapshot() {
    return {
      running,
      over,
      timeLeft,
      elapsed,
      score,
      bestCombo,
      landed,
      bailed,
      combo: {
        active: comboActive,
        points: Math.round(comboPoints),
        multiplier: multiplierFor(comboCount),
        trickCount: comboCount,
        timeLeft: comboWindow,
      },
    };
  }

  function resetCombo(discardHolds = false) {
    if (discardHolds) {
      // A hold that was live when the combo ended cannot pay out later.
      for (const id of holds.keys()) staleHolds.add(id);
      if (staleHolds.size > 32) staleHolds.clear();
    }
    comboActive = false;
    comboPoints = 0;
    comboCount = 0;
    comboWindow = 0;
    holds.clear();
  }

  /** Keep the combo alive and restart its window. */
  function touchCombo() {
    comboActive = true;
    comboWindow = COMBO_WINDOW;
  }

  function bankCombo() {
    const points = Math.round(comboPoints);
    const count = comboCount;
    const multiplier = multiplierFor(count);
    resetCombo(true);
    if (points <= 0) return 0;
    score += points;
    if (points > bestCombo) bestCombo = points;
    emit('combo:bank', { points, multiplier, count });
    return points;
  }

  /* ------------------------------------------------------------------ events */

  function onTrick(payload) {
    if (!running) return;
    const base = num(payload && payload.points);
    if (base <= 0) return;
    comboPoints += base * multiplierFor(comboCount);
    comboCount += 1;
    landed += 1;
    touchCombo();
  }

  function onHoldStart(payload) {
    if (!running) return;
    const id = (payload && (payload.id || payload.name)) || 'hold';
    staleHolds.delete(id);
    holds.set(id, {
      pointsPerSecond: Math.max(0, num(payload && payload.pointsPerSecond)),
      accumulated: 0,
      duration: 0,
    });
    touchCombo();
  }

  function onHoldEnd(payload) {
    if (!running) return;
    const id = (payload && (payload.id || payload.name)) || 'hold';
    if (staleHolds.has(id)) {
      // Already closed (or its combo is gone): never pays out twice.
      holds.delete(id);
      return;
    }
    const hold = holds.get(id) || null;
    if (hold) holds.delete(id);

    // A hold too short to ride (or a stutter at a speed threshold) must not
    // become a trick: it would hand out multiplier for nothing.
    if (hold && hold.duration < 0.25) {
      comboPoints = Math.max(0, comboPoints - hold.accumulated);
      staleHolds.add(id);
      if (staleHolds.size > 32) staleHolds.clear();
      return;
    }

    const accumulated = hold ? hold.accumulated : 0;
    const declared = Math.max(0, num(payload && payload.points));
    // The hold was credited while it ran; only a shortfall is still owed.
    const shortfall = Math.max(0, declared - accumulated);
    if (shortfall > 0) comboPoints += shortfall * multiplierFor(comboCount);

    if (accumulated + shortfall <= 0) {
      // Nothing earned (e.g. a zero-length touch): no trick, but the window
      // has already been refreshed by hold:start.
      staleHolds.add(id);
      return;
    }
    staleHolds.add(id);
    if (staleHolds.size > 32) staleHolds.clear();
    comboCount += 1;
    landed += 1;
    touchCombo();
  }

  function onBail() {
    if (!running) return;
    bailed += 1;
    const lostPoints = Math.round(comboPoints);
    const count = comboCount;
    resetCombo(true);
    emit('combo:lost', { points: lostPoints, count });
  }

  function onSessionEnd() {
    // Bank the live combo before closing the books.
    if (comboActive || comboPoints > 0) bankCombo();
    resetCombo();
    timeLeft = 0;
    elapsed = duration;
    running = false;
    over = true;
    emit('session:end', copySnapshot());
  }

  if (bus && typeof bus.on === 'function') {
    bus.on('trick', onTrick);
    bus.on('hold:start', onHoldStart);
    bus.on('hold:end', onHoldEnd);
    bus.on('bail', onBail);
  }

  /* -------------------------------------------------------------------- api */

  function start() {
    running = true;
    over = false;
    timeLeft = duration;
    elapsed = 0;
    score = 0;
    bestCombo = 0;
    landed = 0;
    bailed = 0;
    staleHolds.clear();
    resetCombo();
    emit('session:start', copySnapshot());
  }

  function update(dt, skaterState) {
    if (!running) return;
    const raw = num(dt);
    const step = raw > 0 ? Math.min(raw, MAX_STEP) : 0;

    timeLeft = Math.max(0, timeLeft - step);
    elapsed = duration - timeLeft;

    /* holds accumulate into the live combo */
    if (holds.size > 0) {
      const multiplier = multiplierFor(comboCount);
      for (const hold of holds.values()) {
        hold.duration += step;
        const gain = hold.pointsPerSecond * multiplier * step;
        if (gain > 0) {
          hold.accumulated += gain;
          comboPoints += gain;
        }
      }
      // An active grind/manual/grab holds the combo open.
      if (comboActive) comboWindow = COMBO_WINDOW;
    }

    /* combo window + banking */
    if (comboActive) {
      if (holds.size === 0) comboWindow = Math.max(0, comboWindow - step);
      const s = skaterState || null;
      const settled = !!s && s.grounded === true && !s.grinding && !s.manual;
      if (settled && comboWindow <= 0) bankCombo();
    }

    if (timeLeft <= 0) onSessionEnd();
  }

  function getSnapshot() {
    live.running = running;
    live.over = over;
    live.timeLeft = timeLeft;
    live.elapsed = elapsed;
    live.score = score;
    live.bestCombo = bestCombo;
    live.landed = landed;
    live.bailed = bailed;
    live.combo.active = comboActive;
    live.combo.points = Math.round(comboPoints);
    live.combo.multiplier = multiplierFor(comboCount);
    live.combo.trickCount = comboCount;
    live.combo.timeLeft = comboWindow;
    return live;
  }

  return { start, update, getSnapshot };
}
