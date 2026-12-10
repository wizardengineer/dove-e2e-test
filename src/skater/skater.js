import * as THREE from 'three';
import { createRig } from './rig.js';
import { createChaseCamera } from './camera.js';
import { createFlickStick } from './flick.js';
import { TRICKS, GRINDS, MANUALS, GRAB, flickTrick, grindNameFor } from './tricks.js';

/**
 * SKATER OWNER: player physics, tricks, camera, animation.
 *
 * --------------------------------------------------------------------------
 * CONTRACT
 * --------------------------------------------------------------------------
 * createSkater({ scene, park, bus, camera, input }) -> Skater
 *
 * Skater = {
 *   object3D: THREE.Object3D,          // added to the scene
 *   update(dt: number): void,          // physics + animation + camera
 *   reset(position: THREE.Vector3, yaw: number): void,
 *   getState(): SkaterState,
 * }
 *
 * SkaterState = {
 *   position: {x,y,z}, velocity: {x,y,z},
 *   speed: number,                     // horizontal speed, m/s
 *   grounded: boolean, airborne: boolean, grinding: boolean, manual: boolean,
 *   holding: boolean,                  // grab in progress
 *   bailing: boolean,
 *   balance: number|null,              // -1..1 while grinding/manual, else null
 *   yaw: number, airTime: number,
 * }
 *
 * position is the BOARD CONTACT POINT (where the deck touches ground/rail).
 * The mesh is built relative to that point. Yaw 0 faces -Z.
 *
 * Events emitted on the bus (see src/ui/scoring.js for how they are scored):
 *   'trick'      { name, points, kind }              instant trick
 *   'hold:start' { id, name, pointsPerSecond, kind } grind/manual/grab begins
 *   'hold:end'   { id, name, points, kind, duration } grind/manual/grab ends
 *   'bail'       { reason }
 *   'land'       { airTime, trick? }
 *
 * Controls (exact mapping, HUD documents it):
 *   W / Up push, S / Down brake, A D / Left Right steer,
 *   Space ollie, R respawn, M hold manual,
 *   Right mouse button = trick stick: flick a direction, or hold up/down
 *   for nose manual / manual. Flick map documented in the UI overlay.
 *
 * --- implementation notes ---
 *  - The skater rides the heightfield: gravity pulls it down, the board
 *    contact point resolves against park.sampleGround and the velocity is
 *    projected onto the surface tangent, so slopes accelerate and bowls carry
 *    speed. When the ground falls away faster than the skater can follow it,
 *    the skater is airborne and air-time/landing checks take over.
 *  - park.blocks are solid AABBs: the contact point is pushed outwards (radius
 *    ~0.3 m) and the inward speed is bled off.
 *  - Grinds capture when the board comes down near a rail line (within
 *    rail.radius horizontally, within ~0.9 m above it), snap the board to the
 *    rail and slide it along the segment. Ollie beside a rail, then fall onto
 *    it: capture is airborne only. A rail that kinks (two segments meeting
 *    end to end) carries the grind over the bend without ending the hold. A/D
 *    corrects the balance meter, which leans further the longer you ride;
 *    |balance| > 1 bails. The end of the rail pops the skater off.
 *  - Holds (grind/manual/grab) emit exactly one hold:start and one hold:end;
 *    points are accumulated locally and reported with the hold:end.
 *  - This module must stay importable in Node: no window/document at module
 *    scope, everything is injected.
 */

const GRAVITY = 20;
const SUBSTEP = 1 / 120;
const MAX_SUBSTEPS = 4;
const MAX_PUSH_SPEED = 10.5;
const PUSH_ACCEL = 5.4;
const BRAKE_DECEL = 9.5;
const MAX_SPEED = 16;
const ROLL_DRAG = 0.32;
const DRAG_QUAD = 0.014;
const OLLIE_IMPULSE = 5.4;
const AIR_TURN_RATE = 2.2;
const AIR_ACCEL = 2.6;
const COLLIDER_RADIUS = 0.3;
const BODY_HEIGHT = 1.55;
const STICK_GAP = 0.16;
const LANDING_ANGLE = 1.25;
const HARD_LANDING_SPEED = 15;
const BAIL_TIME = 1.2;
const GRIND_COOLDOWN = 0.3;
const TAU = Math.PI * 2;

const clamp = (v, a, b) => (v < a ? a : v > b ? b : v);
const lerp = (a, b, t) => a + (b - a) * t;
const wrapAngle = (a) => {
  while (a > Math.PI) a -= TAU;
  while (a < -Math.PI) a += TAU;
  return a;
};

export function createSkater({ scene, park, bus, camera, input } = {}) {
  const rig = createRig();
  const object3D = rig.object3D;
  if (scene && typeof scene.add === 'function') scene.add(object3D);

  const chase = camera ? createChaseCamera({ camera, park }) : null;

  const spawnPosition = new THREE.Vector3();
  if (park && park.spawn && park.spawn.position) spawnPosition.copy(park.spawn.position);
  const spawnYaw = park && park.spawn && Number.isFinite(park.spawn.yaw) ? park.spawn.yaw : 0;

  /* ------------------------------------------------------------------ state */

  const pos = new THREE.Vector3().copy(spawnPosition);
  const vel = new THREE.Vector3();
  const normal = new THREE.Vector3(0, 1, 0);

  let yaw = spawnYaw;
  let grounded = false;
  let grinding = false;
  let airTime = 0;
  let time = 0;
  let bailing = false;
  let bailTimer = 0;
  let flipCooldown = 0;
  let grindCooldown = 0;
  let lastAirTrick = null;
  let balance = 0;
  let steer = 0;
  let pushIn = 0;
  let brakeIn = 0;
  let inputEnabled = true;
  let manualRequest = null;

  const state = {
    position: { x: 0, y: 0, z: 0 },
    velocity: { x: 0, y: 0, z: 0 },
    speed: 0,
    grounded: false,
    airborne: false,
    grinding: false,
    manual: false,
    holding: false,
    bailing: false,
    balance: null,
    yaw: 0,
    airTime: 0,
  };

  const anim = {
    crouch: 0.08,
    lean: 0,
    pushPhase: 0,
    pushAmount: 0,
    manualPose: 0,
    manualDir: 1,
    grabPose: 0,
    bailT: 0,
    flipT: 0,
    flipDur: 1,
    flipRoll: 0,
    flipShove: 0,
    flipping: false,
    boardYaw: 0,
    boardYawTarget: 0,
    olliePose: 0,
    normal: new THREE.Vector3(0, 1, 0),
  };

  /* --------------------------------------------------------------- helpers */

  function emit(type, payload) {
    if (bus && typeof bus.emit === 'function') bus.emit(type, payload);
  }

  // Ground sample (reused to stay allocation free in the physics loop).
  const sampleScratch = { height: 0, normal: null, surface: 'flat' };
  const ground = { height: 0, nx: 0, ny: 1, nz: 0, surface: 'flat' };

  function sampleGroundAt(x, z) {
    let s = null;
    if (park && typeof park.sampleGround === 'function') {
      s = park.sampleGround(x, z, sampleScratch);
    }
    if (s && Number.isFinite(s.height)) {
      ground.height = s.height;
      const n = s.normal;
      if (n && Number.isFinite(n.x) && Number.isFinite(n.y) && Number.isFinite(n.z)) {
        const len = Math.hypot(n.x, n.y, n.z) || 1;
        ground.nx = n.x / len;
        ground.ny = n.y / len;
        ground.nz = n.z / len;
      } else {
        ground.nx = 0;
        ground.ny = 1;
        ground.nz = 0;
      }
      if (ground.ny < 0) {
        ground.nx = 0;
        ground.ny = 1;
        ground.nz = 0;
      }
      ground.surface = s.surface || 'flat';
    } else {
      ground.height = 0;
      ground.nx = 0;
      ground.ny = 1;
      ground.nz = 0;
      ground.surface = 'flat';
    }
    return ground;
  }

  /* ---------------------------------------------------------------- holds */

  let holdSeq = 0;
  let grindHold = null;
  let manualHold = null;
  let grabHold = null;

  function beginHold(kind, name, pointsPerSecond) {
    holdSeq += 1;
    const hold = { id: `hold-${holdSeq}`, name, kind, pps: pointsPerSecond, duration: 0, points: 0 };
    emit('hold:start', { id: hold.id, name, pointsPerSecond, kind });
    return hold;
  }

  function finishHold(hold) {
    if (!hold) return;
    emit('hold:end', {
      id: hold.id,
      name: hold.name,
      points: Math.round(hold.points),
      kind: hold.kind,
      duration: hold.duration,
    });
  }

  function endGrindHold() {
    if (grindHold) {
      finishHold(grindHold);
      grindHold = null;
    }
  }

  function endManual() {
    if (!manualHold) return;
    finishHold(manualHold);
    manualHold = null;
    balance = 0;
  }

  function endGrab() {
    if (!grabHold) return;
    finishHold(grabHold);
    grabHold = null;
  }

  /* ----------------------------------------------------------------- tricks */

  const flick = createFlickStick({
    onFlick(dir, fast) {
      if (!inputEnabled || bailing) return;
      if (dir === 'up') {
        if (grounded && !grinding) doOllie(false);
        return;
      }
      if (grinding) return;
      const name = flickTrick(dir, fast);
      if (name) doFlip(name);
    },
  });

  function doOllie(silent) {
    if (!grounded || grinding || bailing) return false;
    endManual();
    vel.x += normal.x * OLLIE_IMPULSE * 0.55;
    vel.z += normal.z * OLLIE_IMPULSE * 0.55;
    vel.y = Math.max(vel.y, 0) + normal.y * OLLIE_IMPULSE;
    if (vel.y < 2.6) vel.y = 2.6;
    grounded = false;
    airTime = 0;
    anim.crouch = 1;
    anim.olliePose = 1;
    if (!silent) emit('trick', { name: 'Ollie', points: TRICKS['Ollie'].points, kind: 'ollie' });
    return true;
  }

  function doFlip(name) {
    const def = TRICKS[name];
    if (!def || bailing || grinding) return false;
    if (flipCooldown > 0) return false;
    if (!grounded && airTime < 0.03) return false;
    endManual();
    if (grounded && !doOllie(true)) return false;
    anim.flipT = 0;
    anim.flipDur = def.duration > 0 ? def.duration : 0.42;
    anim.flipRoll = def.roll || 0;
    anim.flipShove = def.shove || 0;
    anim.flipping = true;
    flipCooldown = 0.22;
    lastAirTrick = name;
    emit('trick', { name, points: def.points, kind: def.kind || 'flip' });
    return true;
  }

  /* ---------------------------------------------------------------- camera */

  function bail(reason) {
    if (bailing) return;
    stopGrind();
    endManual();
    endGrab();
    bailing = true;
    bailTimer = BAIL_TIME;
    anim.bailT = 0;
    anim.flipping = false;
    balance = 0;
    vel.x *= 0.35;
    vel.z *= 0.35;
    emit('bail', { reason });
  }

  function land(impactSpeed) {
    const air = airTime;
    if (air > 0.14 && !bailing) {
      const hs = Math.hypot(vel.x, vel.z);
      let misalign = 0;
      if (hs > 1.5) {
        const heading = Math.atan2(-vel.x, -vel.z);
        misalign = Math.abs(wrapAngle(yaw - heading));
      }
      if ((misalign > LANDING_ANGLE && hs > 2.5) || impactSpeed > HARD_LANDING_SPEED) {
        bail(impactSpeed > HARD_LANDING_SPEED ? 'hard landing' : 'sketchy landing');
        lastAirTrick = null;
        return;
      }
      if (chase) chase.shake(clamp(0.04 + impactSpeed * 0.012, 0.04, 0.26));
      emit('land', {
        airTime: Math.round(air * 100) / 100,
        trick: lastAirTrick || undefined,
      });
    }
    lastAirTrick = null;
    flipCooldown = 0;
    if (anim.flipping) {
      anim.flipT = anim.flipDur;
      anim.flipping = false;
    }
  }

  /* ---------------------------------------------------------------- grinds */

  const grind = {
    rail: null,
    s: 0,
    dir: 1,
    speed: 0,
    length: 1,
    tx: 0,
    tz: 1,
    name: '50-50',
    seed: 0,
    /** Which way the unridden lean grows on this rail (+1 / -1). */
    bias: 1,
  };

  function stopGrind() {
    grinding = false;
    grind.rail = null;
    anim.boardYawTarget = 0;
    endGrindHold();
  }

  function tryCaptureRail() {
    if (grindCooldown > 0 || bailing || grinding) return false;
    if (vel.y > 1.0) return false; // must be descending or flat
    const rails = park && park.rails;
    if (!rails || rails.length === 0) return false;

    for (let i = 0; i < rails.length; i++) {
      const rail = rails[i];
      if (!rail || !rail.a || !rail.b) continue;
      const abx = rail.b.x - rail.a.x;
      const abz = rail.b.z - rail.a.z;
      const len2 = abx * abx + abz * abz;
      if (len2 < 1e-6) continue;

      const railY = Number.isFinite(rail.height) ? rail.height : rail.a.y;
      const dy = pos.y - railY;
      if (dy > 0.9 || dy < -0.35) continue;

      let t = ((pos.x - rail.a.x) * abx + (pos.z - rail.a.z) * abz) / len2;
      t = clamp(t, 0, 1);
      const cx = rail.a.x + abx * t;
      const cz = rail.a.z + abz * t;
      const dx = pos.x - cx;
      const dz = pos.z - cz;
      const radius = Number.isFinite(rail.radius) ? rail.radius : 0.45;
      if (dx * dx + dz * dz > radius * radius) continue;

      startGrind(rail, t, railY);
      return true;
    }
    return false;
  }

  function startGrind(rail, t, railY) {
    const abx = rail.b.x - rail.a.x;
    const abz = rail.b.z - rail.a.z;
    const len = Math.hypot(abx, abz) || 1;
    const tx = abx / len;
    const tz = abz / len;
    const dir = vel.x * tx + vel.z * tz >= 0 ? 1 : -1;
    const travelX = tx * dir;
    const travelZ = tz * dir;

    const fwdX = -Math.sin(yaw);
    const fwdZ = -Math.cos(yaw);
    const dot = fwdX * travelX + fwdZ * travelZ;
    const cross = fwdX * travelZ - fwdZ * travelX;
    const name = grindNameFor(Math.atan2(cross, dot));
    const def = GRINDS[name] || GRINDS['50-50'];

    const hs = Math.hypot(vel.x, vel.z);
    grind.rail = rail;
    grind.s = t;
    grind.dir = dir;
    grind.length = len;
    grind.tx = tx;
    grind.tz = tz;
    grind.speed = clamp(hs * 0.96, 1.6, 14);
    grind.name = name;
    grind.seed = (rail.a.x * 1.7 + rail.a.z * 0.9 + rail.b.x * 0.3) % TAU;
    grind.bias = Math.sin(grind.seed * 2.7) >= 0 ? 1 : -1;

    pos.x = rail.a.x + abx * t;
    pos.z = rail.a.z + abz * t;
    pos.y = railY;
    normal.set(0, 1, 0);
    yaw = Math.atan2(-travelX, -travelZ);
    vel.set(travelX * grind.speed, 0, travelZ * grind.speed);
    grinding = true;
    grounded = false;
    airTime = 0;
    balance = 0;
    anim.flipping = false;
    anim.boardYawTarget = def.boardYaw || 0;
    endManual();
    endGrab();
    grindHold = beginHold('grind', name, def.pointsPerSecond);
  }

  function exitGrind(pop) {
    if (!grinding) return;
    const rail = grind.rail;
    const tx = grind.tx * grind.dir;
    const tz = grind.tz * grind.dir;
    const speed = grind.speed;
    if (rail) {
      const s = clamp(grind.s, 0, 1);
      pos.x = rail.a.x + (rail.b.x - rail.a.x) * s;
      pos.z = rail.a.z + (rail.b.z - rail.a.z) * s;
      pos.y = Number.isFinite(rail.height) ? rail.height : rail.a.y;
    }
    vel.set(tx * speed, pop, tz * speed);
    grinding = false;
    grind.rail = null;
    grounded = false;
    airTime = 0;
    grindCooldown = GRIND_COOLDOWN;
    anim.boardYawTarget = 0;
    endGrindHold();
  }

  function popOffGrind() {
    if (!grinding) return;
    anim.crouch = 0.8;
    exitGrind(2.8);
  }

  /* --------------------------------------------------------------- physics */

  function readInput(dt) {
    inputEnabled = !!(input && input.enabled !== false);

    if (inputEnabled && input && input.pointerEvents) {
      const events = input.pointerEvents;
      for (let i = 0; i < events.length; i++) flick.handle(events[i]);
    }
    flick.tick(dt);

    steer = 0;
    pushIn = 0;
    brakeIn = 0;
    if (inputEnabled && input && typeof input.axis === 'function') {
      const axis = input.axis();
      if (axis) {
        steer = clamp(axis.x || 0, -1, 1);
        pushIn = Math.max(0, axis.y || 0);
        brakeIn = Math.max(0, -(axis.y || 0));
      }
    }

    if (!inputEnabled) {
      manualRequest = null;
      flick.reset();
      return;
    }

    const down = (code) => !!(input && typeof input.isDown === 'function' && input.isDown(code));
    const pressed = (code) => !!(input && typeof input.wasPressed === 'function' && input.wasPressed(code));

    if (pressed('KeyR')) {
      reset(spawnPosition, spawnYaw);
      return;
    }

    manualRequest = flick.manual || (down('KeyM') ? 'tail' : null);

    if (pressed('Space')) {
      if (grinding) popOffGrind();
      else if (grounded && !bailing) doOllie(false);
    }

    if (pressed('KeyJ')) doFlip('Kickflip');
    if (pressed('KeyK')) doFlip('Heelflip');
    if (pressed('KeyU')) doFlip('360 Flip');
    if (pressed('KeyI')) doFlip('Pop Shove-it');
    if (pressed('KeyO')) doFlip('Varial Kickflip');
  }

  function stepPhysics(dt) {
    const steps = clamp(Math.ceil(dt / SUBSTEP), 1, MAX_SUBSTEPS);
    const h = dt / steps;
    for (let i = 0; i < steps; i++) {
      if (flipCooldown > 0) flipCooldown -= h;
      if (grindCooldown > 0) grindCooldown -= h;
      if (bailing) stepBail(h);
      else if (grinding) stepGrind(h);
      else stepRide(h);
    }
  }

  function stepRide(h) {
    const hs = Math.hypot(vel.x, vel.z);

    if (grounded) {
      const turnRate = lerp(3.1, 1.2, clamp(hs / 12, 0, 1)) * (manualHold ? 0.7 : 1);
      yaw = wrapAngle(yaw + steer * turnRate * h);

      if (hs > 0.001) {
        const grip = lerp(9, 4.2, clamp(hs / 12, 0, 1));
        const fX = -Math.sin(yaw);
        const fZ = -Math.cos(yaw);
        const k = 1 - Math.exp(-grip * h);
        vel.x += (fX * hs - vel.x) * k;
        vel.z += (fZ * hs - vel.z) * k;

        if (Math.abs(steer) > 0.1) {
          const scrub = 1 - 0.12 * Math.abs(steer) * h * clamp(hs / 8, 0, 1);
          vel.x *= scrub;
          vel.z *= scrub;
        }
      }

      if (pushIn > 0 && !manualHold && hs < MAX_PUSH_SPEED) {
        let fx = -Math.sin(yaw);
        let fy = 0;
        let fz = -Math.cos(yaw);
        const d = fx * normal.x + fy * normal.y + fz * normal.z;
        fx -= normal.x * d;
        fy -= normal.y * d;
        fz -= normal.z * d;
        const fl = Math.hypot(fx, fy, fz);
        if (fl > 1e-4) {
          const accel = PUSH_ACCEL * (0.4 + 0.6 * clamp(normal.y, 0, 1));
          vel.x += (fx / fl) * accel * h;
          vel.y += (fy / fl) * accel * h;
          vel.z += (fz / fl) * accel * h;
        }
      }

      if (brakeIn > 0 && !manualHold && hs > 0.01) {
        const scale = Math.max(0, hs - BRAKE_DECEL * h) / hs;
        vel.x *= scale;
        vel.z *= scale;
      }

      if (hs > 0.01) {
        const drag = ROLL_DRAG + DRAG_QUAD * hs * hs;
        const scale = Math.max(0, hs - drag * h) / hs;
        vel.x *= scale;
        vel.z *= scale;
      }
    } else {
      yaw = wrapAngle(yaw + steer * AIR_TURN_RATE * h);
      if (steer !== 0) {
        const rx = Math.cos(yaw);
        const rz = -Math.sin(yaw);
        vel.x += rx * steer * AIR_ACCEL * h;
        vel.z += rz * steer * AIR_ACCEL * h;
      }
    }

    vel.y -= GRAVITY * h;
    if (vel.y < -32) vel.y = -32;

    const hs2 = Math.hypot(vel.x, vel.z);
    if (hs2 > MAX_SPEED) {
      const k = MAX_SPEED / hs2;
      vel.x *= k;
      vel.z *= k;
    }

    pos.x += vel.x * h;
    pos.y += vel.y * h;
    pos.z += vel.z * h;

    if (!grounded && tryCaptureRail()) return;

    resolveGround(h);
    resolveBlocks();
    resolveBounds();
  }

  function resolveGround(h) {
    const g = sampleGroundAt(pos.x, pos.z);
    normal.set(g.nx, g.ny, g.nz);

    const gh = g.height;
    const wasGrounded = grounded;
    const gap = pos.y - gh;
    const hs = Math.hypot(vel.x, vel.z);

    if (gap <= 0) {
      pos.y = gh;
      const impactSpeed = -vel.y;
      const vn = vel.x * normal.x + vel.y * normal.y + vel.z * normal.z;
      if (vn < 0) {
        vel.x -= normal.x * vn;
        vel.y -= normal.y * vn;
        vel.z -= normal.z * vn;
      }
      if (wasGrounded) grounded = true;
      else if (bailing) grounded = true;
      else if (normal.y > 0.12) {
        land(impactSpeed);
        grounded = true;
      } else {
        grounded = false;
      }
    } else if (wasGrounded && gap <= STICK_GAP + Math.min(hs * 0.02, 0.25) && vel.y <= 1.2) {
      pos.y = gh;
      const vn = vel.x * normal.x + vel.y * normal.y + vel.z * normal.z;
      if (vn < 0) {
        vel.x -= normal.x * vn;
        vel.y -= normal.y * vn;
        vel.z -= normal.z * vn;
      }
      grounded = true;
    } else {
      grounded = false;
    }

    if (grounded) airTime = 0;
    else airTime += h;
  }

  function resolveBlocks() {
    const blocks = park && park.blocks;
    if (!blocks || blocks.length === 0) return;
    const feet = pos.y;
    const head = pos.y + BODY_HEIGHT;

    for (let i = 0; i < blocks.length; i++) {
      const block = blocks[i];
      if (!block || !block.min || !block.max) continue;
      if (feet > block.max.y - 0.03) continue;
      if (head < block.min.y) continue;

      for (let pass = 0; pass < 2; pass++) {
        const cx = clamp(pos.x, block.min.x, block.max.x);
        const cz = clamp(pos.z, block.min.z, block.max.z);
        const dx = pos.x - cx;
        const dz = pos.z - cz;
        const d2 = dx * dx + dz * dz;
        if (d2 > COLLIDER_RADIUS * COLLIDER_RADIUS - 1e-6) break;

        if (d2 > 1e-8) {
          const d = Math.sqrt(d2);
          const nx = dx / d;
          const nz = dz / d;
          pos.x = cx + nx * COLLIDER_RADIUS;
          pos.z = cz + nz * COLLIDER_RADIUS;
          const vn = vel.x * nx + vel.z * nz;
          if (vn < 0) {
            vel.x -= vn * nx;
            vel.z -= vn * nz;
          }
          vel.x *= 0.85;
          vel.z *= 0.85;
        } else {
          const left = pos.x - block.min.x;
          const right = block.max.x - pos.x;
          const back = pos.z - block.min.z;
          const front = block.max.z - pos.z;
          const m = Math.min(left, right, back, front);
          if (m === left) {
            pos.x = block.min.x - COLLIDER_RADIUS;
            if (vel.x > 0) vel.x *= -0.2;
          } else if (m === right) {
            pos.x = block.max.x + COLLIDER_RADIUS;
            if (vel.x < 0) vel.x *= -0.2;
          } else if (m === back) {
            pos.z = block.min.z - COLLIDER_RADIUS;
            if (vel.z > 0) vel.z *= -0.2;
          } else {
            pos.z = block.max.z + COLLIDER_RADIUS;
            if (vel.z < 0) vel.z *= -0.2;
          }
          vel.x *= 0.7;
          vel.z *= 0.7;
        }
      }
    }
  }

  function resolveBounds() {
    if (!Number.isFinite(pos.x) || !Number.isFinite(pos.y) || !Number.isFinite(pos.z) || pos.y < -80) {
      emit('bail', { reason: 'out of bounds' });
      reset(spawnPosition, spawnYaw);
      return;
    }

    const bounds = park && park.bounds;
    if (!bounds) return;

    if (pos.x < bounds.minX) {
      pos.x = bounds.minX;
      if (vel.x < 0) vel.x *= -0.2;
    } else if (pos.x > bounds.maxX) {
      pos.x = bounds.maxX;
      if (vel.x > 0) vel.x *= -0.2;
    }
    if (pos.z < bounds.minZ) {
      pos.z = bounds.minZ;
      if (vel.z < 0) vel.z *= -0.2;
    } else if (pos.z > bounds.maxZ) {
      pos.z = bounds.maxZ;
      if (vel.z > 0) vel.z *= -0.2;
    }
  }

  /**
   * A kinked rail is stored as two segments meeting end to end, so when the
   * grind runs off the end of one, look for the segment that starts there and
   * keeps going the way we were travelling. Returns null for a dead end.
   */
  function findRailContinuation(rail, s) {
    const rails = park && park.rails;
    if (!rails || rails.length === 0) return null;

    const ex = rail.a.x + (rail.b.x - rail.a.x) * s;
    const ez = rail.a.z + (rail.b.z - rail.a.z) * s;
    const ey = Number.isFinite(rail.height) ? rail.height : rail.a.y;
    const tx = grind.tx * grind.dir;
    const tz = grind.tz * grind.dir;

    let best = null;
    let bestAlign = 0.6; // ~53 deg: a bend, not a corner
    for (let i = 0; i < rails.length; i++) {
      const other = rails[i];
      if (!other || other === rail || !other.a || !other.b) continue;
      const oy = Number.isFinite(other.height) ? other.height : other.a.y;
      if (Math.abs(oy - ey) > 0.4) continue;
      const len = Math.hypot(other.b.x - other.a.x, other.b.z - other.a.z);
      if (len < 1e-4) continue;
      const ox = (other.b.x - other.a.x) / len;
      const oz = (other.b.z - other.a.z) / len;

      for (let end = 0; end < 2; end++) {
        const at = end === 0 ? other.a : other.b;
        const dx = at.x - ex;
        const dz = at.z - ez;
        if (dx * dx + dz * dz > 0.16) continue; // within 0.4 m
        const dir = end === 0 ? 1 : -1;
        const align = ox * dir * tx + oz * dir * tz;
        if (align <= bestAlign) continue;
        bestAlign = align;
        best = { rail: other, t: end === 0 ? 0 : 1, dir, y: oy, len, tx: ox, tz: oz };
      }
    }
    return best;
  }

  /** Carry a live grind over a kink: same hold, same speed, next segment. */
  function followRail(next) {
    grind.rail = next.rail;
    grind.s = next.t;
    grind.dir = next.dir;
    grind.length = next.len;
    grind.tx = next.tx;
    grind.tz = next.tz;

    const r = next.rail;
    pos.x = r.a.x + (r.b.x - r.a.x) * next.t;
    pos.z = r.a.z + (r.b.z - r.a.z) * next.t;
    pos.y = next.y;

    const tx = next.tx * next.dir;
    const tz = next.tz * next.dir;
    vel.set(tx * grind.speed, 0, tz * grind.speed);
    yaw = Math.atan2(-tx, -tz);
    normal.set(0, 1, 0);
    grounded = false;
    airTime = 0;
    resolveBounds();
  }

  function stepGrind(h) {
    const rail = grind.rail;
    if (!rail) {
      grinding = false;
      return;
    }
    grind.s += (grind.dir * grind.speed * h) / grind.length;
    if (grind.s >= 1 || grind.s <= 0) {
      const next = findRailContinuation(rail, grind.s >= 1 ? 1 : 0);
      if (next) {
        followRail(next);
        return;
      }
      exitGrind(1.4);
      return;
    }

    pos.x = rail.a.x + (rail.b.x - rail.a.x) * grind.s;
    pos.z = rail.a.z + (rail.b.z - rail.a.z) * grind.s;
    pos.y = Number.isFinite(rail.height) ? rail.height : rail.a.y;

    const tx = grind.tx * grind.dir;
    const tz = grind.tz * grind.dir;
    vel.set(tx * grind.speed, 0, tz * grind.speed);
    yaw = Math.atan2(-tx, -tz);
    normal.set(0, 1, 0);
    grounded = false;
    airTime = 0;
    resolveBounds();
  }

  function stepBail(h) {
    bailTimer -= h;
    anim.bailT += h;

    vel.y -= GRAVITY * h;
    if (vel.y < -26) vel.y = -26;

    const hs = Math.hypot(vel.x, vel.z);
    if (hs > 0.01) {
      const scale = Math.max(0, hs - 3 * h) / hs;
      vel.x *= scale;
      vel.z *= scale;
    }

    pos.x += vel.x * h;
    pos.y += vel.y * h;
    pos.z += vel.z * h;

    const g = sampleGroundAt(pos.x, pos.z);
    normal.set(g.nx, g.ny, g.nz);
    if (pos.y <= g.height) {
      pos.y = g.height;
      if (vel.y < 0) vel.y = 0;
      grounded = true;
    } else {
      grounded = false;
      airTime += h;
    }

    resolveBlocks();
    resolveBounds();

    if (bailTimer <= 0 && grounded && bailing) {
      bailing = false;
      bailTimer = 0;
      anim.bailT = 0;
      airTime = 0;
      vel.set(0, 0, 0);
    }
  }

  /* ----------------------------------------------------------- holds/balance */

  function applyManual(request) {
    if (bailing) {
      endManual();
      return;
    }
    const hs = Math.hypot(vel.x, vel.z);
    // Hysteresis: start a manual only with real speed, but keep it through a
    // slow patch so hovering around the threshold cannot farm fresh tricks.
    const want = !!request && grounded && !grinding && hs > (manualHold ? 0.15 : 0.8);
    if (manualHold) {
      if (!want) endManual();
      else if (manualHold.type !== request) {
        endManual();
        startManual(request);
      }
    } else if (want) {
      startManual(request);
    }
  }

  function startManual(type) {
    const def = MANUALS[type] || MANUALS.tail;
    manualHold = beginHold('manual', def.name, def.pointsPerSecond);
    manualHold.type = type;
    balance = 0;
  }

  function updateGrab() {
    const want = inputEnabled && input && typeof input.down === 'function' ? input.down(0) : false;
    const canGrab = want && !grounded && !grinding && !bailing;
    if (canGrab && !grabHold) {
      grabHold = beginHold('grab', GRAB.name, GRAB.pointsPerSecond);
    } else if ((!canGrab || grounded) && grabHold) {
      endGrab();
    }
  }

  function updateHolds(dt) {
    const hs = Math.hypot(vel.x, vel.z);
    if (grindHold) {
      grindHold.duration += dt;
      grindHold.points += grindHold.pps * dt;
    }
    if (manualHold) {
      manualHold.duration += dt;
      manualHold.points += manualHold.pps * dt * (hs > 0.5 ? 1 : 0);
    }
    if (grabHold) {
      grabHold.duration += dt;
      grabHold.points += grabHold.pps * dt;
    }
  }

  function updateBalance(dt) {
    if (bailing) return;

    if (grinding) {
      const held = grindHold ? grindHold.duration : 0;
      const amp = 0.5 + Math.min(held * 0.15, 0.5);
      const drift =
        Math.sin(time * 1.7 + grind.seed) * amp + Math.sin(time * 3.3 + grind.seed * 2.1) * 0.2;
      // The rail leans further the longer it is ridden, so a grind left alone
      // crosses the danger band within a few seconds: that is what A/D is for.
      const lean = grind.bias * 0.35 * clamp(held / 4, 0, 1);
      balance += (drift + lean + steer * 2.4) * dt;
      if (balance > 1 || balance < -1) {
        balance = clamp(balance, -1, 1);
        bail('lost balance');
      }
    } else if (manualHold) {
      // A manual leans toward its own tail (or nose) as it goes; steering holds
      // it level. Pushing is not a correction on purpose: a manual needs speed.
      const lean =
        (manualHold.type === 'nose' ? -1 : 1) * 0.45 * clamp(manualHold.duration / 4, 0, 1);
      const drift = Math.sin(time * 1.2 + 1.7) * 0.4 + Math.sin(time * 2.6) * 0.15;
      balance += (drift + lean + steer * 1.5) * dt;
      if (balance > 1 || balance < -1) {
        balance = clamp(balance, -1, 1);
        bail('lost balance');
      }
    } else {
      balance += (0 - balance) * Math.min(1, dt * 8);
    }
  }

  function updateAnim(dt) {
    const smoothing = 1 - Math.exp(-11 * dt);

    let crouchTarget = 0.08;
    if (bailing) crouchTarget = 0.5;
    else if (!grounded && !grinding) crouchTarget = 0.35;
    if (grounded && (pushIn > 0 || brakeIn > 0)) crouchTarget = 0.34;
    if (manualHold) crouchTarget = 0.3;
    if (grabHold) crouchTarget = 0.55;
    anim.crouch += (crouchTarget - anim.crouch) * smoothing;

    const leanTarget = (grounded ? steer : steer * 0.5) * 0.32;
    anim.lean += (leanTarget - anim.lean) * smoothing;

    anim.manualPose += ((manualHold ? 1 : 0) - anim.manualPose) * (1 - Math.exp(-14 * dt));
    if (manualHold) anim.manualDir = manualHold.type === 'nose' ? -1 : 1;

    anim.grabPose += ((grabHold ? 1 : 0) - anim.grabPose) * (1 - Math.exp(-14 * dt));

    anim.pushAmount += ((pushIn > 0 && grounded && !manualHold ? 1 : 0) - anim.pushAmount) * smoothing;
    if (grounded && pushIn > 0 && !manualHold) anim.pushPhase = (anim.pushPhase + dt * 2.2) % 1;

    const yawTarget = grinding ? anim.boardYawTarget : 0;
    anim.boardYaw += wrapAngle(yawTarget - anim.boardYaw) * (1 - Math.exp(-12 * dt));

    anim.olliePose *= Math.exp(-7 * dt);
    if (anim.olliePose < 0.001) anim.olliePose = 0;

    if (anim.flipping) {
      anim.flipT += dt;
      if (anim.flipT >= anim.flipDur) {
        anim.flipT = anim.flipDur;
        if (grounded || grinding) anim.flipping = false;
      }
    }

    anim.normal.copy(normal);
  }

  function publishState() {
    state.position.x = pos.x;
    state.position.y = pos.y;
    state.position.z = pos.z;
    state.velocity.x = vel.x;
    state.velocity.y = vel.y;
    state.velocity.z = vel.z;
    state.speed = Math.hypot(vel.x, vel.z);
    state.grounded = grounded && !grinding;
    state.airborne = !grounded && !grinding;
    state.grinding = grinding;
    state.manual = !!manualHold;
    state.holding = !!grabHold;
    state.bailing = bailing;
    state.balance = grinding || manualHold ? clamp(balance, -1, 1) : null;
    state.yaw = yaw;
    state.airTime = airTime;
    return state;
  }

  /* ----------------------------------------------------------------- reset */

  function reset(position, yawValue) {
    stopGrind();
    endManual();
    endGrab();

    bailing = false;
    bailTimer = 0;
    flipCooldown = 0;
    lastAirTrick = null;
    grindCooldown = 0.2;
    balance = 0;
    vel.set(0, 0, 0);

    const p = position && Number.isFinite(position.x) ? position : spawnPosition;
    pos.set(p.x, Number.isFinite(p.y) ? p.y : 0, Number.isFinite(p.z) ? p.z : 0);
    if (!Number.isFinite(pos.x) || !Number.isFinite(pos.y) || !Number.isFinite(pos.z)) {
      pos.copy(spawnPosition);
    }
    yaw = wrapAngle(Number.isFinite(yawValue) ? yawValue : spawnYaw);

    const g = sampleGroundAt(pos.x, pos.z);
    normal.set(g.nx, g.ny, g.nz);
    if (pos.y < g.height) pos.y = g.height;
    grounded = pos.y - g.height <= 0.2;
    airTime = 0;

    anim.crouch = 0.08;
    anim.lean = 0;
    anim.pushPhase = 0;
    anim.pushAmount = 0;
    anim.manualPose = 0;
    anim.manualDir = 1;
    anim.grabPose = 0;
    anim.bailT = 0;
    anim.flipT = 0;
    anim.flipDur = 1;
    anim.flipRoll = 0;
    anim.flipShove = 0;
    anim.flipping = false;
    anim.boardYaw = 0;
    anim.boardYawTarget = 0;
    anim.olliePose = 0;

    publishState();
    rig.update(0, state, anim);
    if (chase) chase.snap(state);
  }

  /* ------------------------------------------------------------------ loop */

  function update(dtRaw) {
    const dt = clamp(Number.isFinite(dtRaw) ? dtRaw : 0, 0, 1 / 30);
    time += dt;

    if (dt > 0) {
      readInput(dt);
      stepPhysics(dt);
      applyManual(manualRequest);
      updateGrab();
      updateHolds(dt);
      updateBalance(dt);
      updateAnim(dt);
    }

    publishState();
    if (chase) chase.update(dt, state);
    rig.update(dt, state, anim);
  }

  reset(spawnPosition, spawnYaw);

  return {
    object3D,
    update,
    reset,
    getState: publishState,
  };
}
