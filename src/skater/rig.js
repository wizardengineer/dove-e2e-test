import * as THREE from 'three';

const TAU = Math.PI * 2;
const UP = new THREE.Vector3(0, 1, 0);

function part(geometry, material) {
  const mesh = new THREE.Mesh(geometry, material);
  mesh.castShadow = true;
  return mesh;
}

/**
 * Low-poly skater + skateboard. The group origin is the BOARD CONTACT POINT
 * (where the wheels meet the ground/rail); everything is built above it.
 *
 *   root
 *     tumble  (bail wipeout tilt)
 *       align (up = surface normal, forward = yaw, forward is -Z)
 *         carrier -> manual pivot -> board (grind yaw / shove / flip)
 *         rider (legs, hips, torso, arms, head, shoes)
 *
 * `update(dt, state, anim)` reads the shared `anim` block the skater fills in
 * each frame (crouch, lean, flip angles, manual pose, bail time, ...).
 */
export function createRig() {
  const root = new THREE.Group();
  root.name = 'skater';

  const tumble = new THREE.Group();
  root.add(tumble);
  const align = new THREE.Group();
  tumble.add(align);

  /* ------------------------------------------------------------------ board */

  const deckMat = new THREE.MeshStandardMaterial({ color: 0x23324a, roughness: 0.65, metalness: 0.05 });
  const gripMat = new THREE.MeshStandardMaterial({ color: 0x11161d, roughness: 0.95 });
  const wheelMat = new THREE.MeshStandardMaterial({ color: 0xf0e9d8, roughness: 0.55 });
  const truckMat = new THREE.MeshStandardMaterial({ color: 0xa8b0b8, roughness: 0.35, metalness: 0.75 });

  const carrier = new THREE.Group();
  carrier.position.set(0, 0.03, 0);
  align.add(carrier);

  const manualPivot = new THREE.Group();
  carrier.add(manualPivot);

  const boardCenter = new THREE.Group();
  boardCenter.position.set(0, 0.09, 0);
  manualPivot.add(boardCenter);

  const boardYawGroup = new THREE.Group();
  boardCenter.add(boardYawGroup);

  const spinGroup = new THREE.Group();
  boardYawGroup.add(spinGroup);

  const rollGroup = new THREE.Group();
  spinGroup.add(rollGroup);

  const deck = part(new THREE.BoxGeometry(0.24, 0.04, 0.78), deckMat);
  rollGroup.add(deck);

  const grip = part(new THREE.BoxGeometry(0.22, 0.006, 0.76), gripMat);
  grip.position.y = 0.023;
  rollGroup.add(grip);

  const nose = part(new THREE.BoxGeometry(0.24, 0.04, 0.16), deckMat);
  nose.position.set(0, 0.02, -0.42);
  nose.rotation.x = 0.32;
  rollGroup.add(nose);

  const tail = part(new THREE.BoxGeometry(0.24, 0.04, 0.16), deckMat);
  tail.position.set(0, 0.02, 0.42);
  tail.rotation.x = -0.32;
  rollGroup.add(tail);

  const wheelGeo = new THREE.CylinderGeometry(0.032, 0.032, 0.05, 10);
  const truckGeo = new THREE.BoxGeometry(0.14, 0.03, 0.05);
  const axleGeo = new THREE.BoxGeometry(0.22, 0.02, 0.02);
  for (const z of [-0.25, 0.25]) {
    const truck = part(truckGeo, truckMat);
    truck.position.set(0, -0.055, z);
    rollGroup.add(truck);
    const axle = part(axleGeo, truckMat);
    axle.position.set(0, -0.075, z);
    rollGroup.add(axle);
    for (const x of [-0.105, 0.105]) {
      const wheel = part(wheelGeo, wheelMat);
      wheel.position.set(x, -0.09, z);
      wheel.rotation.z = Math.PI * 0.5;
      rollGroup.add(wheel);
    }
  }

  /* ------------------------------------------------------------------ rider */

  const skinMat = new THREE.MeshStandardMaterial({ color: 0xc98d63, roughness: 0.8 });
  const shirtMat = new THREE.MeshStandardMaterial({ color: 0xe0602a, roughness: 0.85 });
  const pantsMat = new THREE.MeshStandardMaterial({ color: 0x2b3340, roughness: 0.9 });
  const shoeMat = new THREE.MeshStandardMaterial({ color: 0xeaeaea, roughness: 0.7 });
  const capMat = new THREE.MeshStandardMaterial({ color: 0x141a22, roughness: 0.8 });

  const rider = new THREE.Group();
  rider.position.y = 0.135;
  align.add(rider);

  const legGeo = new THREE.BoxGeometry(0.13, 1, 0.15);
  legGeo.translate(0, -0.5, 0);
  const legL = part(legGeo, pantsMat);
  legL.position.set(-0.1, 0.8, 0);
  rider.add(legL);
  const legR = part(legGeo, pantsMat);
  legR.position.set(0.1, 0.8, 0);
  rider.add(legR);

  const shoeGeo = new THREE.BoxGeometry(0.16, 0.075, 0.12);
  const shoeL = part(shoeGeo, shoeMat);
  shoeL.position.set(-0.1, 0.045, -0.18);
  rider.add(shoeL);
  const shoeR = part(shoeGeo, shoeMat);
  shoeR.position.set(0.1, 0.045, 0.16);
  rider.add(shoeR);

  const torsoGroup = new THREE.Group();
  rider.add(torsoGroup);

  const hips = part(new THREE.BoxGeometry(0.3, 0.18, 0.24), pantsMat);
  hips.position.y = 0.02;
  torsoGroup.add(hips);

  const torso = part(new THREE.BoxGeometry(0.36, 0.5, 0.22), shirtMat);
  torso.position.y = 0.32;
  torsoGroup.add(torso);

  const head = part(new THREE.IcosahedronGeometry(0.115, 0), skinMat);
  head.position.y = 0.65;
  torsoGroup.add(head);

  const cap = part(new THREE.BoxGeometry(0.2, 0.06, 0.2), capMat);
  cap.position.y = 0.72;
  torsoGroup.add(cap);

  const armGeo = new THREE.BoxGeometry(0.09, 0.34, 0.09);
  armGeo.translate(0, -0.17, 0);
  const armL = part(armGeo, shirtMat);
  armL.position.set(-0.22, 0.52, 0);
  armL.rotation.z = -0.2;
  torsoGroup.add(armL);
  const armR = part(armGeo, shirtMat);
  armR.position.set(0.22, 0.52, 0);
  armR.rotation.z = 0.2;
  torsoGroup.add(armR);

  /* -------------------------------------------------------------- animation */

  const nUp = new THREE.Vector3(0, 1, 0);
  const wantedUp = new THREE.Vector3(0, 1, 0);
  const forward = new THREE.Vector3();
  const right = new THREE.Vector3();
  const back = new THREE.Vector3();
  const basis = new THREE.Matrix4();
  const quat = new THREE.Quaternion();

  function update(dt, state, anim) {
    root.position.set(state.position.x, state.position.y, state.position.z);

    // Surface alignment: up follows the ground normal while riding.
    if (state.grounded && !state.grinding && anim.normal) wantedUp.copy(anim.normal);
    else wantedUp.copy(UP);
    if (wantedUp.lengthSq() < 1e-6) wantedUp.copy(UP);
    wantedUp.normalize();
    const upMix = dt > 0 ? 1 - Math.exp(-16 * dt) : 1;
    nUp.lerp(wantedUp, upMix);
    if (nUp.lengthSq() < 1e-6) nUp.copy(UP);
    nUp.normalize();

    forward.set(-Math.sin(state.yaw), 0, -Math.cos(state.yaw));
    forward.addScaledVector(nUp, -forward.dot(nUp));
    if (forward.lengthSq() < 1e-5) forward.set(0, 0, -1);
    forward.normalize();
    right.crossVectors(forward, nUp).normalize();
    back.copy(forward).negate();
    basis.makeBasis(right, nUp, back);
    quat.setFromRotationMatrix(basis);
    align.quaternion.copy(quat);

    // Bail wipeout.
    if (state.bailing) {
      const t = anim.bailT || 0;
      const k = Math.min(t / 0.7, 1);
      tumble.rotation.x = -1.45 * k + Math.sin(t * 8) * 0.3 * k;
      tumble.rotation.z = Math.sin(t * 9.5) * 0.5 * k;
    } else {
      const k = Math.min(1, Math.max(dt, 0) * 8);
      tumble.rotation.x -= tumble.rotation.x * k;
      tumble.rotation.z -= tumble.rotation.z * k;
    }

    // Board flip / shove / grind pose.
    const p = anim.flipDur > 0.001 ? Math.min(Math.max(anim.flipT / anim.flipDur, 0), 1) : 1;
    const ease = p * p * (3 - 2 * p);
    rollGroup.rotation.z = (anim.flipRoll || 0) * ease;
    spinGroup.rotation.y = (anim.flipShove || 0) * ease;
    boardYawGroup.rotation.y = anim.boardYaw || 0;

    const manual = anim.manualPose || 0;
    const manualDir = anim.manualDir >= 0 ? 1 : -1;
    carrier.position.z = manualDir * 0.26 * manual;
    boardCenter.position.z = -manualDir * 0.26 * manual;
    manualPivot.rotation.x = manualDir * 0.34 * manual + (anim.olliePose || 0) * 0.26;

    // Rider pose.
    const crouch = Math.min(Math.max(anim.crouch || 0, 0), 1);
    const hipHeight = 0.8 - crouch * 0.32;
    torsoGroup.position.y = hipHeight;

    const dzFront = 0.18;
    const dzBack = 0.16;
    const pushSwing = Math.sin((anim.pushPhase || 0) * TAU) * (anim.pushAmount || 0);

    legL.position.y = hipHeight;
    legL.scale.y = Math.hypot(hipHeight, dzFront);
    legL.rotation.x = Math.atan2(dzFront, hipHeight) + pushSwing * 0.25;

    legR.position.y = hipHeight;
    legR.scale.y = Math.hypot(hipHeight, dzBack);
    legR.rotation.x = -Math.atan2(dzBack, hipHeight) - pushSwing * 0.5;

    rider.rotation.set(0, 0, -(anim.lean || 0));
    rider.rotation.x = manual * 0.12 * manualDir - (anim.grabPose || 0) * 0.3;

    torsoGroup.rotation.x = -(anim.grabPose || 0) * 0.3;
    torsoGroup.rotation.z = (anim.lean || 0) * 0.25;

    if (state.bailing) {
      const t = anim.bailT || 0;
      armL.rotation.z = -0.2 + Math.sin(t * 14) * 0.85;
      armR.rotation.z = 0.2 + Math.sin(t * 12 + 1) * 0.85;
      armL.rotation.x = Math.sin(t * 11) * 0.6;
      armR.rotation.x = Math.sin(t * 13 + 2) * 0.6;
    } else {
      armL.rotation.z = -0.2 - (anim.lean || 0) * 0.25;
      armR.rotation.z = 0.2 - (anim.lean || 0) * 0.25;
      armL.rotation.x = 0.1;
      armR.rotation.x = 0.1 + (anim.grabPose || 0) * 1.25;
    }
  }

  return { object3D: root, update };
}
