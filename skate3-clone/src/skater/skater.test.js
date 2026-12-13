import test from 'node:test';
import assert from 'node:assert/strict';
import * as THREE from 'three';
import { createBus } from '../core/events.js';
import { createSkater } from './skater.js';
import { createFlickStick } from './flick.js';
import { flickDirection, flickTrick, grindNameFor, GRINDS } from './tricks.js';
import { RAILS } from '../world/layout.js';

/* ------------------------------------------------------------------ mocks */

function makePark() {
  const rails = [
    {
      id: 'rail-1',
      a: new THREE.Vector3(6, 0.8, -1.5),
      b: new THREE.Vector3(6, 0.8, 1.5),
      height: 0.8,
      type: 'rail',
      radius: 0.45,
    },
  ];
  const blocks = [
    {
      min: { x: -6, y: 0, z: -1.2 },
      max: { x: -4, y: 1.2, z: 1.2 },
      kind: 'ledge',
    },
  ];
  const bounds = { minX: -30, maxX: 30, minZ: -30, maxZ: 30 };

  function sampleGround(x, z, out) {
    const o = out || {};
    let height = 0;
    let nx = 0;
    let ny = 1;
    let nz = 0;
    if (x > 8) {
      height = Math.min(x - 8, 4) * 0.55;
      const len = Math.hypot(1, 0.55);
      nx = -0.55 / len;
      ny = 1 / len;
    }
    o.height = height;
    o.normal = { x: nx, y: ny, z: nz };
    o.surface = x > 8 ? 'bank' : 'flat';
    return o;
  }

  return {
    group: new THREE.Group(),
    bounds,
    spawn: { position: new THREE.Vector3(0, 0, 0), yaw: 0 },
    rails,
    blocks,
    sampleGround,
    update() {},
  };
}

class MockInput {
  constructor() {
    this.keys = new Set();
    this.pressedKeys = new Set();
    this.buttons = new Set();
    this.pressedButtons = new Set();
    this.pointerEvents = [];
    this.pointer = { x: 0, y: 0, dx: 0, dy: 0, ndcX: 0, ndcY: 0, moved: false, inside: false };
    this.enabled = true;
  }

  isDown(code) {
    return this.enabled && this.keys.has(code);
  }

  wasPressed(code) {
    return this.enabled && this.pressedKeys.has(code);
  }

  wasReleased() {
    return false;
  }

  down(button = 0) {
    return this.enabled && this.buttons.has(button);
  }

  justPressed(button = 0) {
    return this.enabled && this.pressedButtons.has(button);
  }

  justReleased() {
    return false;
  }

  axis() {
    if (!this.enabled) return { x: 0, y: 0 };
    const right = this.keys.has('KeyD') || this.keys.has('ArrowRight') ? 1 : 0;
    const left = this.keys.has('KeyA') || this.keys.has('ArrowLeft') ? 1 : 0;
    const up = this.keys.has('KeyW') || this.keys.has('ArrowUp') ? 1 : 0;
    const down = this.keys.has('KeyS') || this.keys.has('ArrowDown') ? 1 : 0;
    return { x: right - left, y: up - down };
  }

  press(code) {
    this.keys.add(code);
    this.pressedKeys.add(code);
  }

  release(code) {
    this.keys.delete(code);
  }

  pressButton(button) {
    this.buttons.add(button);
    this.pressedButtons.add(button);
  }

  releaseButton(button) {
    this.buttons.delete(button);
  }

  addPointer(ev) {
    this.pointerEvents.push(ev);
  }

  endFrame() {
    this.pressedKeys.clear();
    this.pressedButtons.clear();
    this.pointerEvents.length = 0;
    this.pointer.dx = 0;
    this.pointer.dy = 0;
  }
}

function makeHarness(parkOverride) {
  const bus = createBus();
  const events = [];
  bus.on('*', (type, payload) => events.push({ type, payload }));

  const park = parkOverride || makePark();
  const scene = new THREE.Scene();
  const camera = new THREE.PerspectiveCamera(62, 1, 0.1, 200);
  const input = new MockInput();
  const skater = createSkater({ scene, park, bus, camera, input });

  const step = (frames = 1) => {
    for (let i = 0; i < frames; i++) {
      skater.update(1 / 60);
      input.endFrame();
    }
  };
  const of = (type) => events.filter((e) => e.type === type);

  return { bus, events, park, scene, camera, input, skater, step, of };
}

function assertFiniteState(state) {
  for (const v of [state.position.x, state.position.y, state.position.z]) assert.ok(Number.isFinite(v));
  for (const v of [state.velocity.x, state.velocity.y, state.velocity.z]) assert.ok(Number.isFinite(v));
  assert.ok(Number.isFinite(state.speed));
  assert.ok(Number.isFinite(state.yaw));
}

/* ------------------------------------------------------------------ tests */

test('the skater object follows the contract', () => {
  const h = makeHarness();
  assert.ok(h.skater.object3D);
  assert.ok(h.scene.children.includes(h.skater.object3D));
  assert.equal(typeof h.skater.update, 'function');
  assert.equal(typeof h.skater.reset, 'function');
  const state = h.skater.getState();
  for (const key of [
    'position', 'velocity', 'speed', 'grounded', 'airborne', 'grinding',
    'manual', 'holding', 'bailing', 'balance', 'yaw', 'airTime',
  ]) {
    assert.ok(key in state, `missing state.${key}`);
  }
});

test('pushing accelerates the skater and never produces NaN', () => {
  const h = makeHarness();
  h.skater.reset(new THREE.Vector3(0, 0, 0), 0);
  h.input.press('KeyW');
  h.step(120);
  const s = h.skater.getState();
  assertFiniteState(s);
  assert.ok(s.speed > 3, `expected speed > 3, got ${s.speed}`);
  assert.ok(s.position.z < -1, `expected forward travel, z=${s.position.z}`);
  assert.ok(s.grounded);

  h.input.release('KeyW');
  h.step(60);
  assertFiniteState(h.skater.getState());
});

test('ollie leaves the ground, lands and emits land/ollie events', () => {
  const h = makeHarness();
  h.skater.reset(new THREE.Vector3(0, 0, 0), 0);
  h.step(10);
  h.input.press('Space');
  h.step(1);
  const air = h.skater.getState();
  assert.ok(air.airborne, 'expected airborne after ollie');

  h.step(120);
  const s = h.skater.getState();
  assertFiniteState(s);
  assert.ok(s.grounded, 'expected to land');

  const tricks = h.of('trick');
  assert.ok(tricks.some((e) => e.payload.name === 'Ollie' && e.payload.kind === 'ollie'));
  const lands = h.of('land');
  assert.ok(lands.length >= 1, 'expected a land event');
  assert.ok(lands[0].payload.airTime > 0.2);
});

test('grind captures onto a rail, balances, and exits with a hold', () => {
  const h = makeHarness();
  h.skater.reset(new THREE.Vector3(6, 1.6, -1.7), 0);

  let sawGrind = false;
  for (let i = 0; i < 500; i++) {
    h.skater.update(1 / 60);
    h.input.endFrame();
    const s = h.skater.getState();
    if (s.grinding) {
      sawGrind = true;
      assert.ok(s.balance !== null && Math.abs(s.balance) <= 1);
      if (s.balance > 0.05) {
        h.input.press('KeyA');
        h.input.release('KeyD');
      } else if (s.balance < -0.05) {
        h.input.press('KeyD');
        h.input.release('KeyA');
      } else {
        h.input.release('KeyA');
        h.input.release('KeyD');
      }
    }
  }

  assert.ok(sawGrind, 'expected the rail to be captured');
  const starts = h.of('hold:start').filter((e) => e.payload.kind === 'grind');
  const ends = h.of('hold:end').filter((e) => e.payload.kind === 'grind');
  assert.equal(starts.length, 1);
  assert.equal(ends.length, 1);
  assert.ok(GRINDS[starts[0].payload.name], 'grind has a known name');
  assert.ok(ends[0].payload.points > 0);
  assert.ok(ends[0].payload.duration > 0.3);
  assert.equal(h.skater.getState().grinding, false);
});

test('manual: hold M accumulates points and ends on release', () => {
  const h = makeHarness();
  h.skater.reset(new THREE.Vector3(0, 0, 0), 0);
  h.input.press('KeyW');
  h.step(50);
  h.input.release('KeyW');

  h.input.press('KeyM');
  h.step(1);
  let s = h.skater.getState();
  assert.ok(s.manual, 'expected a manual while M is held');
  assert.ok(s.balance !== null);

  h.step(60);
  s = h.skater.getState();
  assert.ok(s.manual, 'manual should still be held');

  h.input.release('KeyM');
  h.step(1);
  s = h.skater.getState();
  assert.ok(!s.manual, 'manual should end on release');
  assert.equal(s.balance, null);

  const starts = h.of('hold:start').filter((e) => e.payload.kind === 'manual');
  const ends = h.of('hold:end').filter((e) => e.payload.kind === 'manual');
  assert.equal(starts.length, 1);
  assert.equal(ends.length, 1);
  assert.equal(starts[0].payload.name, 'Manual');
  assert.ok(ends[0].payload.duration > 0.8);
  assert.ok(ends[0].payload.points > 0);
});

test('right-mouse flicks produce the mapped flip trick', () => {
  const h = makeHarness();
  h.skater.reset(new THREE.Vector3(0, 0, 0), 0);
  h.step(5);

  h.input.addPointer({ type: 'down', button: 2, x: 500, y: 500, dx: 0, dy: 0, time: 1000 });
  h.input.addPointer({ type: 'move', button: -1, x: 575, y: 500, dx: 75, dy: 0, time: 1060 });
  h.input.addPointer({ type: 'up', button: 2, x: 575, y: 500, dx: 0, dy: 0, time: 1080 });
  h.step(1);

  let tricks = h.of('trick');
  assert.equal(tricks.length, 1);
  assert.equal(tricks[0].payload.name, 'Heelflip');
  assert.equal(tricks[0].payload.kind, 'flip');
  assert.ok(h.skater.getState().airborne, 'a ground flip should pop the board');

  h.step(90);

  h.input.addPointer({ type: 'down', button: 2, x: 500, y: 500, dx: 0, dy: 0, time: 5000 });
  h.input.addPointer({ type: 'move', button: -1, x: 410, y: 500, dx: -90, dy: 0, time: 5007 });
  h.input.addPointer({ type: 'up', button: 2, x: 410, y: 500, dx: 0, dy: 0, time: 5015 });
  h.step(1);

  tricks = h.of('trick');
  assert.equal(tricks[tricks.length - 1].payload.name, 'Double Kickflip');
});

test('keyboard aliases fire their tricks', () => {
  const h = makeHarness();
  h.skater.reset(new THREE.Vector3(0, 0, 0), 0);
  h.step(5);
  h.input.press('KeyJ');
  h.step(1);
  assert.equal(h.of('trick')[0].payload.name, 'Kickflip');
});

test('grab is a hold that ends on release', () => {
  const h = makeHarness();
  h.skater.reset(new THREE.Vector3(0, 1.4, 0), 0);
  h.step(1);
  assert.ok(!h.skater.getState().grounded);

  h.input.pressButton(0);
  h.step(1);
  assert.ok(h.skater.getState().holding);

  h.step(10);
  h.input.releaseButton(0);
  h.step(1);
  assert.ok(!h.skater.getState().holding);

  const starts = h.of('hold:start').filter((e) => e.payload.kind === 'grab');
  const ends = h.of('hold:end').filter((e) => e.payload.kind === 'grab');
  assert.equal(starts.length, 1);
  assert.equal(starts[0].payload.name, 'Indy Grab');
  assert.equal(ends.length, 1);
  assert.ok(ends[0].payload.points > 0);
});

test('blocks are solid: the skater is pushed out and speed is bled', () => {
  const h = makeHarness();
  h.skater.reset(new THREE.Vector3(-3, 0, 0), Math.PI / 2);
  h.input.press('KeyW');
  h.step(240);
  const s = h.skater.getState();
  assertFiniteState(s);
  assert.ok(s.position.x > -3.76, `expected to be stopped outside the block, x=${s.position.x}`);
  assert.ok(s.position.x < -3.4, `expected to reach the block, x=${s.position.x}`);
  assert.ok(s.speed < 1.5, `expected speed to bleed off, speed=${s.speed}`);
});

test('R respawns at the park spawn', () => {
  const h = makeHarness();
  h.skater.reset(new THREE.Vector3(0, 0, 0), 0);
  h.input.press('KeyW');
  h.step(90);
  h.input.release('KeyW');
  assert.ok(h.skater.getState().position.z < -1);

  h.input.press('KeyR');
  h.step(1);
  const s = h.skater.getState();
  assert.ok(Math.abs(s.position.x) < 0.2);
  assert.ok(Math.abs(s.position.z) < 0.2);
  assert.ok(Math.abs(s.position.y) < 0.05);
  assert.ok(s.speed < 0.2);
  assert.equal(s.grinding, false);
  assert.equal(s.bailing, false);
});

test('riding up a bank builds height and stays controllable', () => {
  const h = makeHarness();
  h.skater.reset(new THREE.Vector3(6, 0, 0), -Math.PI / 2);
  h.input.press('KeyW');
  let maxY = 0;
  for (let i = 0; i < 240; i++) {
    h.step(1);
    const s = h.skater.getState();
    assertFiniteState(s);
    maxY = Math.max(maxY, s.position.y);
  }
  assert.ok(h.skater.getState().position.x > 8.2, 'expected to reach the bank');
  assert.ok(maxY > 0.5, `expected to climb the bank, maxY=${maxY}`);
});

test('input.enabled = false stops the skater taking input', () => {
  const h = makeHarness();
  h.skater.reset(new THREE.Vector3(0, 0, 0), 0);
  h.input.press('KeyW');
  h.step(40);
  const speedBefore = h.skater.getState().speed;
  assert.ok(speedBefore > 1);

  h.input.enabled = false;
  h.step(60);
  const s = h.skater.getState();
  assert.ok(s.speed < speedBefore, 'expected the skater to coast, not accelerate');
  assertFiniteState(s);
});

test('a hard landing bails', () => {
  const h = makeHarness();
  h.skater.reset(new THREE.Vector3(0, 20, 0), 0);
  h.step(240);
  const bails = h.of('bail');
  assert.ok(bails.some((e) => e.payload.reason === 'hard landing'), 'expected a hard landing bail');
  assertFiniteState(h.skater.getState());
});

test('the park fence keeps the skater inside the bounds', () => {
  const h = makeHarness();
  h.park.bounds = { minX: -1, maxX: 1, minZ: -1, maxZ: 1 };
  h.skater.reset(new THREE.Vector3(0, 0, 0), -Math.PI / 2);
  h.input.press('KeyW');
  h.step(180);
  const s = h.skater.getState();
  assertFiniteState(s);
  assert.ok(s.position.x <= 1.001);
  assert.ok(s.position.z >= -1.001 && s.position.z <= 1.001);
});

test('a held right-mouse drag starts a nose manual and ends on release', () => {
  const h = makeHarness();
  h.skater.reset(new THREE.Vector3(0, 0, 0), 0);
  h.input.press('KeyW');
  h.step(40);
  h.input.release('KeyW');

  h.input.addPointer({ type: 'down', button: 2, x: 500, y: 500, dx: 0, dy: 0, time: 1000 });
  h.input.addPointer({ type: 'move', button: -1, x: 500, y: 460, dx: 0, dy: -40, time: 1400 });
  h.step(1);
  assert.ok(h.skater.getState().manual, 'expected a manual from the held stick');

  h.step(30);
  h.input.addPointer({ type: 'up', button: 2, x: 500, y: 460, dx: 0, dy: 0, time: 1900 });
  h.step(1);
  assert.ok(!h.skater.getState().manual);

  const starts = h.of('hold:start').filter((e) => e.payload.kind === 'manual');
  assert.equal(starts.length, 1);
  assert.equal(starts[0].payload.name, 'Nose Manual');
});

test('a long scripted session stays finite', () => {
  const h = makeHarness();
  h.skater.reset(new THREE.Vector3(0, 0, 0), 0);
  const keys = ['KeyW', 'KeyA', 'KeyS', 'KeyD', 'KeyM'];
  for (let i = 0; i < 900; i++) {
    if (i % 40 === 0) {
      for (const k of keys) h.input.release(k);
      h.input.press(keys[(i / 40) % keys.length]);
    }
    if (i % 120 === 60) {
      h.input.press('Space');
      h.input.press('KeyK');
    }
    h.skater.update(1 / 60);
    h.input.endFrame();
    const s = h.skater.getState();
    assertFiniteState(s);
    assert.ok(Math.abs(s.position.x) <= 30.01);
    assert.ok(Math.abs(s.position.z) <= 30.01);

    const obj = h.skater.object3D;
    assert.ok(Number.isFinite(obj.quaternion.x) && Number.isFinite(obj.quaternion.y));
    assert.ok(Number.isFinite(obj.quaternion.z) && Number.isFinite(obj.quaternion.w));
    assert.ok(Math.abs(obj.position.x - s.position.x) < 1e-6);
    assert.ok(Math.abs(obj.position.z - s.position.z) < 1e-6);
    assert.ok(Number.isFinite(h.camera.position.x) && Number.isFinite(h.camera.position.y));
  }
});

/* -------------------------------------------------------- rail geometry */

test('every rail in the park is low enough for a flat-ground ollie', () => {
  // The capture window accepts the board up to 0.35 m below the rail top, so a
  // rail above (ollie apex + 0.35) can never be reached. Apex is measured here
  // rather than asserted as a constant, so ollie feel and rail heights stay in
  // step even if one of them is retuned.
  const h = makeHarness();
  h.skater.reset(new THREE.Vector3(0, 0, 0), 0);
  h.step(5);
  h.input.press('Space');
  h.step(1);
  let apex = 0;
  for (let i = 0; i < 120; i++) {
    h.step(1);
    apex = Math.max(apex, h.skater.getState().position.y);
  }
  assert.ok(apex > 0.5, `wanted a real ollie, apex=${apex}`);

  for (const rail of RAILS) {
    const top = rail.a[1];
    if (rail.type === 'coping' || rail.type === 'hubba' || rail.type === 'ledge') continue;
    assert.ok(
      top - 0.35 <= apex,
      `rail ${rail.id} at ${top} m cannot be reached by an ollie of ${apex.toFixed(2)} m`
    );
  }
});

test('a kinked rail carries the grind over the bend as one hold', () => {
  const park = makePark();
  // Segments meeting at (6, 0.8, 1.5) with a bend in plan, plus a long run in
  // case the grind outlives the bend.
  park.rails.push(
    {
      id: 'kink-a',
      a: new THREE.Vector3(6, 0.8, -6),
      b: new THREE.Vector3(6, 0.8, 1.5),
      height: 0.8,
      type: 'rail',
      radius: 0.45,
    },
    {
      id: 'kink-b',
      a: new THREE.Vector3(6, 0.8, 1.5),
      b: new THREE.Vector3(20, 0.8, 25.7),
      height: 0.8,
      type: 'rail',
      radius: 0.45,
    }
  );

  const h = makeHarness(park);
  h.skater.reset(new THREE.Vector3(6, 1.3, -5.7), 0);

  let maxZ = -Infinity;
  let sawGrind = false;
  for (let i = 0; i < 400; i++) {
    const s = h.skater.getState();
    // Keep the balance needle in the middle the way a player would.
    h.input.release('KeyA');
    h.input.release('KeyD');
    const b = s.balance || 0;
    if (b > 0.05) h.input.press('KeyA');
    else if (b < -0.05) h.input.press('KeyD');
    h.step(1);
    const now = h.skater.getState();
    if (now.grinding) {
      sawGrind = true;
      maxZ = Math.max(maxZ, now.position.z);
    }
  }

  assert.ok(sawGrind, 'expected the kinked rail to be captured');
  assert.ok(maxZ > 1.5, `expected the grind to pass the bend, maxZ=${maxZ}`);
  const starts = h.of('hold:start').filter((e) => e.payload.kind === 'grind');
  const ends = h.of('hold:end').filter((e) => e.payload.kind === 'grind');
  assert.equal(starts.length, 1, 'a kink must not start a second grind');
  assert.ok(ends.length <= 1, 'a kink must not end the grind for another one');
});

test('an uncorrected grind leans over and bails', () => {
  const park = makePark();
  park.rails.push({
    id: 'long',
    a: new THREE.Vector3(-20, 0.8, 20),
    b: new THREE.Vector3(20, 0.8, 20),
    height: 0.8,
    type: 'rail',
    radius: 0.45,
  });

  const h = makeHarness(park);
  h.skater.reset(new THREE.Vector3(0, 1.3, 19.8), 0);

  let grindTime = 0;
  let bailed = false;
  for (let i = 0; i < 600 && !bailed; i++) {
    h.step(1);
    if (h.skater.getState().grinding) grindTime += 1 / 60;
    bailed = h.of('bail').some((e) => e.payload.reason === 'lost balance');
  }

  assert.ok(h.of('hold:start').some((e) => e.payload.kind === 'grind'), 'expected a grind');
  assert.ok(bailed, 'a grind ridden with no input must eventually lose balance');
  assert.ok(grindTime > 1.5, `a grind should last a moment first, got ${grindTime}`);
});

/* ------------------------------------------------- pure helper unit tests */
test('flick directions map to the documented tricks', () => {
  assert.equal(flickDirection(80, 0), 'right');
  assert.equal(flickDirection(-80, 0), 'left');
  assert.equal(flickDirection(0, -80), 'up');
  assert.equal(flickDirection(0, 80), 'down');
  assert.equal(flickDirection(-60, -60), 'up-left');
  assert.equal(flickDirection(60, -60), 'up-right');
  assert.equal(flickDirection(-60, 60), 'down-left');
  assert.equal(flickDirection(60, 60), 'down-right');
  assert.equal(flickDirection(0, 0), null);

  assert.equal(flickTrick('up', false), 'Ollie');
  assert.equal(flickTrick('down', false), 'Pop Shove-it');
  assert.equal(flickTrick('left', false), 'Kickflip');
  assert.equal(flickTrick('right', false), 'Heelflip');
  assert.equal(flickTrick('up-left', false), 'Varial Kickflip');
  assert.equal(flickTrick('up-right', false), 'Hardflip');
  assert.equal(flickTrick('down-left', false), '360 Flip');
  assert.equal(flickTrick('down-right', false), 'Laser Flip');
  assert.equal(flickTrick('left', true), 'Double Kickflip');
  assert.equal(flickTrick('right', true), 'Double Heelflip');
});

test('the flick stick separates fast flicks from manual holds', () => {
  function gesture(dx, dy, ms) {
    const got = [];
    const stick = createFlickStick({ onFlick: (dir, fast) => got.push({ dir, fast }) });
    stick.handle({ type: 'down', button: 2, x: 500, y: 500, time: 1000 });
    stick.handle({ type: 'move', dx, dy, time: 1000 + ms });
    return { got, stick };
  }

  let g = gesture(80, 0, 60);
  assert.deepEqual(g.got, [{ dir: 'right', fast: false }]);
  assert.equal(g.stick.active, true);
  g.stick.handle({ type: 'up', button: 2, time: 1100 });
  assert.equal(g.stick.active, false);

  g = gesture(-90, 0, 8);
  assert.deepEqual(g.got, [{ dir: 'left', fast: true }]);

  const manual = createFlickStick({ onFlick: () => assert.fail('slow drag must not flick') });
  manual.handle({ type: 'down', button: 2, x: 500, y: 500, time: 2000 });
  manual.handle({ type: 'move', dx: 0, dy: 40, time: 2300 });
  assert.equal(manual.manual, 'tail');
  manual.tick(0.2);
  assert.equal(manual.manual, 'tail');
  manual.handle({ type: 'up', button: 2, time: 2600 });
  assert.equal(manual.manual, null);
});

test('grind names come from the approach angle', () => {
  assert.equal(grindNameFor(0), '50-50');
  assert.equal(grindNameFor(0.4), '50-50');
  assert.equal(grindNameFor(0.8), 'Nosegrind');
  assert.equal(grindNameFor(-0.8), '5-0');
  assert.equal(grindNameFor(Math.PI / 2), 'Boardslide');
  assert.equal(grindNameFor(-Math.PI / 2), 'Noseslide');
});
