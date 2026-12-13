import { BOUNDS, QP, BOWL, FUNBOX, KICKERS } from './layout.js';

/**
 * Analytic ground for the park.
 *
 * `heightAt(x, z)` is the single source of truth for the rideable surface: the
 * physics samples it through park.sampleGround(), and the visual ground mesh is
 * built from the same function, so what you see is exactly what you ride.
 *
 * Continuity rules that keep the field physically safe:
 *  - every feature falls to the plaza height (0) at its footprint edge,
 *  - features never overlap (the north terrace ends at z >= -24.5, the bowl
 *    starts at z >= -2, the funbox south edge is z = 9.7, kickers start at
 *    z = 27.1), so adding heights is never needed,
 *  - the quarter pipe deck, the bowl lip and the bowl floor are plateaus,
 *  - the bowl's south entry blends its wall exponent by angle, so the bowl can
 *    be rolled into instead of dropped into.
 */

const clamp = (v, lo, hi) => (v < lo ? lo : v > hi ? hi : v);

const smooth = (e0, e1, v) => {
  const t = clamp((v - e0) / (e1 - e0), 0, 1);
  return t * t * (3 - 2 * t);
};

const clampX = (x) => clamp(x, BOUNDS.minX, BOUNDS.maxX);
const clampZ = (z) => clamp(z, BOUNDS.minZ, BOUNDS.maxZ);

/** North terrace: quarter pipe in the middle, banks on the flanks, deck behind. */
function northHeight(x, z) {
  if (z <= QP.zTop) return QP.height;
  const seam = smooth(QP.halfWidth, QP.halfWidth + QP.seam, Math.abs(x));
  const base = QP.zTop + QP.run + (QP.flankRun - QP.run) * seam;
  if (z >= base) return 0;
  const q = QP.q + (QP.flankQ - QP.q) * seam;
  const u = (base - z) / (base - QP.zTop);
  return QP.height * Math.pow(u, q);
}

/** Bowl: negative inside, 0 outside the lip. */
function bowlHeight(x, z) {
  const dx = x - BOWL.cx;
  const dz = z - BOWL.cz;
  const d = Math.sqrt(dx * dx + dz * dz);
  if (d >= BOWL.rLip) return 0;
  if (d <= BOWL.rBot) return -BOWL.depth;
  // 0 rad = due south (+Z), where the roll-in notch is.
  const ang = Math.abs(Math.atan2(dx, dz));
  const q = BOWL.qEntry + (BOWL.q - BOWL.qEntry) * smooth(BOWL.entryHalf, BOWL.entryFull, ang);
  const s = (d - BOWL.rBot) / (BOWL.rLip - BOWL.rBot);
  return -BOWL.depth + BOWL.depth * Math.pow(s, q);
}

/** Funbox: flat top with a bank on all four sides (max of the two axes). */
function funboxHeight(x, z) {
  const ex = Math.abs(x - FUNBOX.cx) - FUNBOX.hw;
  const ez = Math.abs(z - FUNBOX.cz) - FUNBOX.hd;
  const d = Math.max(0, ex, ez);
  if (d >= FUNBOX.run) return 0;
  return FUNBOX.height * (1 - d / FUNBOX.run);
}

/** Kicker: concave rise to a lip at zLip, short steep back, rounded shoulders. */
function kickerHeight(k, x, z) {
  const adx = Math.abs(x - k.cx);
  if (adx >= k.halfWidth) return 0;
  const zBase = k.zLip + k.frontRun;
  const zBack = k.zLip - k.backRun;
  if (z >= zBase || z <= zBack) return 0;
  const lon =
    z >= k.zLip
      ? Math.pow((zBase - z) / k.frontRun, k.q)
      : (z - zBack) / k.backRun;
  const lat = smooth(0, k.shoulder, k.halfWidth - adx);
  return k.height * lon * lat;
}

/** Rideable surface height at world (x, z); clamped to the park bounds. */
export function heightAt(x, z) {
  const px = clampX(x);
  const pz = clampZ(z);
  // Only the north terrace exists north of z = -24.5.
  if (pz < QP.zTop + QP.flankRun) return northHeight(px, pz);
  let h = bowlHeight(px, pz);
  if (h !== 0) return h;
  h = funboxHeight(px, pz);
  if (h !== 0) return h;
  for (let i = 0; i < KICKERS.length; i++) {
    h = kickerHeight(KICKERS[i], px, pz);
    if (h !== 0) return h;
  }
  return 0;
}

/** Surface label for the sample at world (x, z). */
export function surfaceAt(x, z) {
  const px = clampX(x);
  const pz = clampZ(z);
  if (pz <= QP.zTop) return 'deck';
  if (pz < QP.zTop + QP.flankRun) {
    const seam = smooth(QP.halfWidth, QP.halfWidth + QP.seam, Math.abs(px));
    const base = QP.zTop + QP.run + (QP.flankRun - QP.run) * seam;
    if (pz < base) return seam < 0.55 ? 'qp' : 'bank';
    return 'flat';
  }
  const bx = px - BOWL.cx;
  const bz = pz - BOWL.cz;
  if (bx * bx + bz * bz < BOWL.rLip * BOWL.rLip) return 'bowl';
  if (funboxHeight(px, pz) > 0) return 'bank';
  for (let i = 0; i < KICKERS.length; i++) {
    if (kickerHeight(KICKERS[i], px, pz) > 0) return 'bank';
  }
  return 'flat';
}

const NORMAL_EPS = 0.09;

/**
 * Builds a `sampleGround(x, z, out?)` function: analytic height, normal from
 * central differences, surface label. `out` is filled in place when given, so
 * per-frame calls allocate nothing.
 */
export function createGroundSampler() {
  return function sampleGround(x, z, out) {
    const sample = out || { height: 0, normal: null, surface: 'flat' };
    const px = clampX(x);
    const pz = clampZ(z);

    const hL = heightAt(px - NORMAL_EPS, pz);
    const hR = heightAt(px + NORMAL_EPS, pz);
    const hD = heightAt(px, pz - NORMAL_EPS);
    const hU = heightAt(px, pz + NORMAL_EPS);
    const nx = -(hR - hL) / (2 * NORMAL_EPS);
    const nz = -(hU - hD) / (2 * NORMAL_EPS);
    const inv = 1 / Math.sqrt(nx * nx + 1 + nz * nz);

    sample.height = heightAt(px, pz);
    let normal = sample.normal;
    if (!normal) normal = sample.normal = { x: 0, y: 1, z: 0 };
    normal.x = nx * inv;
    normal.y = inv;
    normal.z = nz * inv;
    sample.surface = surfaceAt(px, pz);
    return sample;
  };
}

/**
 * Grid coordinates for the visual ground mesh: fine where the surface bends
 * (quarter pipe lip, bowl wall, funbox edges, kicker lips) and coarse on the
 * flat plaza. Every entry is [from, to, step], contiguous from BOUNDS.min.
 */
export const TERRAIN_AXIS = {
  x: [
    [BOUNDS.minX, -34, 1.6],
    [-34, -18, 0.7],
    [-18, -10, 0.22],
    [-10, 14, 0.45],
    [14, 20, 0.22],
    [20, 36, 0.4],
    [36, BOUNDS.maxX, 1.6],
  ],
  z: [
    [BOUNDS.minZ, QP.zTop, 0.3],
    [QP.zTop, QP.zTop + QP.flankRun, 0.25],
    [QP.zTop + QP.flankRun, -8, 0.9],
    [-8, 20, 0.45],
    [20, 26, 1.0],
    [26, 32, 0.22],
    [32, BOUNDS.maxZ, 0.75],
  ],
};

/** Turns a [from, to, step] list into a sorted coordinate array. */
export function axisCoords(breaks) {
  const out = [breaks[0][0]];
  for (let b = 0; b < breaks.length; b++) {
    const [from, to, step] = breaks[b];
    const n = Math.max(1, Math.round((to - from) / step));
    for (let i = 1; i <= n; i++) out.push(from + ((to - from) * i) / n);
  }
  return out;
}
