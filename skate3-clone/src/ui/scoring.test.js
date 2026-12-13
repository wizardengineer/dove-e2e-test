import test from 'node:test';
import assert from 'node:assert/strict';
import { createBus } from '../core/events.js';
import { createScoring, COMBO_WINDOW, multiplierFor } from './scoring.js';

const grounded = { grounded: true, grinding: false, manual: false };
const airborne = { grounded: false, grinding: false, manual: false };

function makeHarness(sessionSeconds = 120) {
  const bus = createBus();
  const events = [];
  bus.on('*', (type, payload) => events.push({ type, payload }));
  const scoring = createScoring(bus, { sessionSeconds });
  const of = (type) => events.filter((e) => e.type === type);
  return { bus, events, scoring, of };
}

/** Advance the clock in 1/60 s steps, reporting `skaterState` each step. */
function run(scoring, seconds, skaterState = grounded) {
  const step = 1 / 60;
  for (let t = 0; t < seconds; t += step) scoring.update(step, skaterState);
}

test('the multiplier ladder starts at x1 and caps at x8', () => {
  assert.equal(multiplierFor(0), 1);
  assert.equal(multiplierFor(1), 1.5);
  assert.equal(multiplierFor(2), 2);
  assert.equal(multiplierFor(100), 8);
});

test('a combo banks once the skater is settled and the window runs out', () => {
  const h = makeHarness();
  h.scoring.start();

  h.bus.emit('trick', { name: 'Kickflip', points: 100 });
  h.bus.emit('trick', { name: 'Heelflip', points: 100 });

  // Still in the air: nothing banks however long it takes.
  run(h.scoring, COMBO_WINDOW + 1, airborne);
  assert.equal(h.of('combo:bank').length, 0);
  assert.equal(h.scoring.getSnapshot().score, 0);

  run(h.scoring, COMBO_WINDOW + 0.5, grounded);
  assert.equal(h.of('combo:bank').length, 1);
  // First trick at x1, second at x1.5.
  assert.equal(h.of('combo:bank')[0].payload.points, 250);
  assert.equal(h.of('combo:bank')[0].payload.count, 2);
  assert.equal(h.scoring.getSnapshot().score, 250);
  assert.equal(h.scoring.getSnapshot().bestCombo, 250);
});

test('the multiplier an emitted trick scores with is the one earned before it', () => {
  const h = makeHarness();
  h.scoring.start();
  h.bus.emit('trick', { name: 'Ollie', points: 50 });
  assert.equal(h.scoring.getSnapshot().combo.multiplier, 1.5, 'next trick is worth x1.5');
  h.bus.emit('trick', { name: 'Kickflip', points: 100 });
  assert.equal(h.scoring.getSnapshot().combo.points, 200);
});

test('a bail loses the live combo and counts', () => {
  const h = makeHarness();
  h.scoring.start();
  h.bus.emit('trick', { name: 'Kickflip', points: 100 });
  h.bus.emit('bail', { reason: 'hard landing' });

  const snap = h.scoring.getSnapshot();
  assert.equal(snap.combo.points, 0);
  assert.equal(snap.combo.active, false);
  assert.equal(snap.bailed, 1);
  assert.equal(h.of('combo:lost').length, 1);
  assert.equal(h.of('combo:lost')[0].payload.points, 100);

  run(h.scoring, COMBO_WINDOW + 1);
  assert.equal(h.scoring.getSnapshot().score, 0, 'a lost combo is never banked');
});

test('a hold pays per second, once, and closes on hold:end', () => {
  const h = makeHarness();
  h.scoring.start();

  h.bus.emit('hold:start', { id: 'h1', name: '50-50', pointsPerSecond: 100, kind: 'grind' });
  run(h.scoring, 1, { grounded: false, grinding: true, manual: false });
  const live = h.scoring.getSnapshot();
  assert.ok(live.combo.points > 90, `expected live grind points, got ${live.combo.points}`);
  assert.equal(live.combo.timeLeft, COMBO_WINDOW, 'a live hold keeps the window open');

  h.bus.emit('hold:end', { id: 'h1', name: '50-50', points: 100, kind: 'grind' });
  const after = h.scoring.getSnapshot();
  assert.equal(after.combo.trickCount, 1);
  assert.ok(Math.abs(after.combo.points - 100) <= 2, `hold pays out once, got ${after.combo.points}`);

  // A duplicate end must not pay again.
  h.bus.emit('hold:end', { id: 'h1', name: '50-50', points: 100, kind: 'grind' });
  assert.ok(Math.abs(h.scoring.getSnapshot().combo.points - 100) <= 2);
});

test('a hold too short to ride does not become a trick', () => {
  const h = makeHarness();
  h.scoring.start();

  h.bus.emit('hold:start', { id: 'h2', name: 'Manual', pointsPerSecond: 200, kind: 'manual' });
  run(h.scoring, 0.1);
  const mid = h.scoring.getSnapshot().combo.points;
  assert.ok(mid > 0);

  h.bus.emit('hold:end', { id: 'h2', name: 'Manual', points: 20, kind: 'manual' });
  const snap = h.scoring.getSnapshot();
  assert.equal(snap.combo.trickCount, 0, 'no trick counted for a stub hold');
  assert.equal(snap.combo.points, 0, 'its points are given back');
  assert.equal(snap.combo.multiplier, 1, 'and it earns no multiplier');
  assert.equal(snap.landed, 0);
});

test('the session ends once, banks the live combo and reports the final score', () => {
  const h = makeHarness(5);
  h.scoring.start();

  h.bus.emit('trick', { name: 'Kickflip', points: 100 });
  run(h.scoring, 5.2, airborne);

  const ends = h.of('session:end');
  assert.equal(ends.length, 1, 'exactly one session:end');
  const snap = h.scoring.getSnapshot();
  assert.equal(snap.running, false);
  assert.equal(snap.over, true);
  assert.equal(snap.timeLeft, 0);
  assert.equal(snap.score, 100, 'the live combo is banked at the whistle');

  run(h.scoring, 1);
  assert.equal(h.of('session:end').length, 1, 'the timer cannot fire twice');

  // Nothing scores after the session.
  h.bus.emit('trick', { name: 'Heelflip', points: 500 });
  assert.equal(h.scoring.getSnapshot().score, 100);
});

test('start() clears the previous session', () => {
  const h = makeHarness(3);
  h.scoring.start();
  h.bus.emit('trick', { name: 'Kickflip', points: 100 });
  h.bus.emit('bail', {});
  run(h.scoring, 3.2);
  assert.equal(h.of('session:end').length, 1);

  h.scoring.start();
  const snap = h.scoring.getSnapshot();
  assert.equal(snap.running, true);
  assert.equal(snap.over, false);
  assert.equal(snap.timeLeft, 3);
  assert.equal(snap.score, 0);
  assert.equal(snap.bestCombo, 0);
  assert.equal(snap.bailed, 0);
  assert.equal(snap.combo.trickCount, 0);
  assert.equal(h.of('session:start').length, 2);
});

test('a hold that was live when its combo died cannot pay out later', () => {
  const h = makeHarness();
  h.scoring.start();

  h.bus.emit('hold:start', { id: 'h3', name: '50-50', pointsPerSecond: 100, kind: 'grind' });
  run(h.scoring, 0.5, { grounded: false, grinding: true, manual: false });
  h.bus.emit('bail', { reason: 'lost balance' });
  h.bus.emit('hold:end', { id: 'h3', name: '50-50', points: 200, kind: 'grind' });

  const snap = h.scoring.getSnapshot();
  assert.equal(snap.combo.points, 0);
  assert.equal(snap.combo.trickCount, 0);
  assert.equal(snap.score, 0);
});
