import * as THREE from 'three';

const clamp = (v, a, b) => (v < a ? a : v > b ? b : v);
const damp = (rate, dt) => 1 - Math.exp(-rate * Math.max(dt, 0));
const wrap = (a) => {
  while (a > Math.PI) a -= Math.PI * 2;
  while (a < -Math.PI) a += Math.PI * 2;
  return a;
};

/**
 * Smooth third-person chase camera for the skater.
 *
 * Follows a smoothed yaw (leaning toward the velocity direction at speed),
 * looks a little way ahead of the board, clamps itself above the park surface
 * so it follows the skater down into the bowl, kicks the field of view with
 * speed and shakes on hard landings. `snap` places it instantly on respawn.
 */
export function createChaseCamera({ camera, park, fov = 62, distance = 6.4, height = 2.75 } = {}) {
  if (!camera) return null;

  const baseFov = typeof camera.fov === 'number' && camera.fov > 1 ? camera.fov : fov;

  const camPos = new THREE.Vector3();
  const lookPos = new THREE.Vector3();
  const wantPos = new THREE.Vector3();
  const wantLook = new THREE.Vector3();
  const ground = { height: 0, normal: null, surface: 'flat' };

  let camYaw = 0;
  let fovNow = baseFov;
  let shakeAmp = 0;
  let time = 0;
  let ready = false;

  function targetYaw(state) {
    let y = state.yaw || 0;
    const speed = state.speed || 0;
    if (speed > 2) {
      const velYaw = Math.atan2(-state.velocity.x, -state.velocity.z);
      y += wrap(velYaw - y) * clamp((speed - 2) / 7, 0, 0.55);
    }
    return y;
  }

  function groundHeight(x, z) {
    if (!park || typeof park.sampleGround !== 'function') return null;
    const s = park.sampleGround(x, z, ground);
    if (s && typeof s.height === 'number' && Number.isFinite(s.height)) return s.height;
    return null;
  }

  function compute(state, yaw) {
    const speed = state.speed || 0;
    const dist = distance + clamp(speed * 0.05, 0, 0.9);
    const bx = Math.sin(yaw);
    const bz = Math.cos(yaw);

    wantPos.set(
      state.position.x + bx * dist,
      state.position.y + height,
      state.position.z + bz * dist
    );

    const gh = groundHeight(wantPos.x, wantPos.z);
    if (gh !== null && wantPos.y < gh + 0.9) wantPos.y = gh + 0.9;

    const fx = -Math.sin(state.yaw || 0);
    const fz = -Math.cos(state.yaw || 0);
    wantLook.set(
      state.position.x + fx * 1.7 + (state.velocity.x || 0) * 0.1,
      state.position.y + 1.2,
      state.position.z + fz * 1.7 + (state.velocity.z || 0) * 0.1
    );
  }

  function apply() {
    const sx = Math.sin(time * 61.7) * shakeAmp;
    const sy = Math.sin(time * 47.3 + 1.7) * shakeAmp * 0.7;
    camera.position.set(camPos.x + sx, camPos.y + sy, camPos.z);
    camera.lookAt(lookPos);
  }

  return {
    update(dt, state) {
      time += dt || 0;
      camYaw += wrap(targetYaw(state) - camYaw) * damp(4.5, dt);
      compute(state, camYaw);

      if (!ready) {
        camPos.copy(wantPos);
        lookPos.copy(wantLook);
        ready = true;
      } else {
        const kxz = damp(8, dt);
        const ky = damp(5, dt);
        camPos.x += (wantPos.x - camPos.x) * kxz;
        camPos.y += (wantPos.y - camPos.y) * ky;
        camPos.z += (wantPos.z - camPos.z) * kxz;
        lookPos.lerp(wantLook, damp(11, dt));

        // never let the smoothed position sink into the ground
        const gh = groundHeight(camPos.x, camPos.z);
        if (gh !== null && camPos.y < gh + 0.45) camPos.y = gh + 0.45;
      }

      shakeAmp *= Math.exp(-6 * Math.max(dt, 0));
      if (shakeAmp < 0.001) shakeAmp = 0;

      const kick = clamp((state.speed || 0) / 12, 0, 1) * 7 + (state.airborne ? 1.5 : 0);
      fovNow += (baseFov + kick - fovNow) * damp(2.5, dt);
      if (Math.abs(camera.fov - fovNow) > 0.02) {
        camera.fov = fovNow;
        camera.updateProjectionMatrix();
      }

      apply();
    },

    snap(state) {
      camYaw = state.yaw || 0;
      compute(state, camYaw);
      camPos.copy(wantPos);
      lookPos.copy(wantLook);
      shakeAmp = 0;
      fovNow = baseFov;
      ready = true;
      if (Math.abs(camera.fov - baseFov) > 0.001) {
        camera.fov = baseFov;
        camera.updateProjectionMatrix();
      }
      apply();
    },

    shake(amount) {
      shakeAmp = Math.min(0.35, Math.max(shakeAmp, amount || 0));
    },
  };
}
