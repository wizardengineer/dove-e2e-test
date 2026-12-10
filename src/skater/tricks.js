const TAU = Math.PI * 2;

/**
 * Instant trick catalog.
 *
 * `roll`  board flip around its long axis in radians (sign picks kick/heel),
 * `shove` board spin around its vertical axis, `duration` seconds of animation.
 */
export const TRICKS = {
  'Ollie': { points: 50, kind: 'ollie', roll: 0, shove: 0, duration: 0 },
  'Pop Shove-it': { points: 150, kind: 'flip', roll: 0, shove: TAU * 0.5, duration: 0.4 },
  'Kickflip': { points: 200, kind: 'flip', roll: TAU, shove: 0, duration: 0.42 },
  'Heelflip': { points: 200, kind: 'flip', roll: -TAU, shove: 0, duration: 0.42 },
  'Varial Kickflip': { points: 320, kind: 'flip', roll: TAU, shove: TAU * 0.5, duration: 0.46 },
  'Hardflip': { points: 380, kind: 'flip', roll: TAU, shove: -TAU * 0.5, duration: 0.46 },
  '360 Flip': { points: 450, kind: 'flip', roll: TAU, shove: TAU, duration: 0.5 },
  'Laser Flip': { points: 500, kind: 'flip', roll: -TAU, shove: TAU, duration: 0.52 },
  'Double Kickflip': { points: 440, kind: 'flip', roll: TAU * 2, shove: 0, duration: 0.56 },
  'Double Heelflip': { points: 440, kind: 'flip', roll: -TAU * 2, shove: 0, duration: 0.56 },
};

/** Right-mouse flick direction -> trick name (the map documented by the HUD). */
export const FLICKS = {
  up: 'Ollie',
  down: 'Pop Shove-it',
  left: 'Kickflip',
  right: 'Heelflip',
  'up-left': 'Varial Kickflip',
  'up-right': 'Hardflip',
  'down-left': '360 Flip',
  'down-right': 'Laser Flip',
};

/** Fast flicks only upgrade the two horizontal directions. */
export const FAST_FLICKS = {
  left: 'Double Kickflip',
  right: 'Double Heelflip',
};

/** Trick for a flick direction, or null for a direction without a trick. */
export function flickTrick(dir, fast) {
  if (!dir) return null;
  if (fast && FAST_FLICKS[dir]) return FAST_FLICKS[dir];
  return FLICKS[dir] || null;
}

/**
 * Classify a flick displacement into one of the eight stick directions.
 * Screen coordinates: +x is right, +y is down.
 */
export function flickDirection(dx, dy) {
  const ax = Math.abs(dx);
  const ay = Math.abs(dy);
  if (ax + ay < 1e-3) return null;
  if (ax > ay * 1.7) return dx > 0 ? 'right' : 'left';
  if (ay > ax * 1.7) return dy > 0 ? 'down' : 'up';
  if (dy < 0) return dx < 0 ? 'up-left' : 'up-right';
  return dx < 0 ? 'down-left' : 'down-right';
}

/** Grind tricks: points per second and the board rotation the rig shows. */
export const GRINDS = {
  '50-50': { pointsPerSecond: 85, boardYaw: 0 },
  '5-0': { pointsPerSecond: 95, boardYaw: 0 },
  'Nosegrind': { pointsPerSecond: 110, boardYaw: 0 },
  'Boardslide': { pointsPerSecond: 120, boardYaw: Math.PI * 0.5 },
  'Noseslide': { pointsPerSecond: 125, boardYaw: -Math.PI * 0.5 },
};

/**
 * Name a grind from the signed angle (radians) between the board's forward
 * direction and the direction of travel along the rail.
 */
export function grindNameFor(relAngle) {
  const a = Math.abs(relAngle);
  if (a <= 0.52) return '50-50';
  if (a <= 1.22) return relAngle > 0 ? 'Nosegrind' : '5-0';
  return relAngle > 0 ? 'Boardslide' : 'Noseslide';
}

export const MANUALS = {
  tail: { name: 'Manual', pointsPerSecond: 60 },
  nose: { name: 'Nose Manual', pointsPerSecond: 70 },
};

export const GRAB = { name: 'Indy Grab', pointsPerSecond: 90 };
