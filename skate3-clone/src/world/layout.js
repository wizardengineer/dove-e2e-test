/**
 * Static layout for the park: every number that places a feature in one file.
 *
 * Metres, Y up, yaw 0 faces -Z. The plaza floor is y = 0. The rideable
 * surface is defined analytically in terrain.js from these numbers, and the
 * visual meshes, the grind lines and the solid blocks are built from the same
 * values so the three can never drift apart.
 *
 * Park at a glance (top-down, -Z is north):
 *
 *        north wall + graffiti backstop
 *        ────────────────────────────────────  z = -38
 *        QP deck (h 2.8)                        deck runs the full width
 *        ══════════ coping, x -9..9 ═══════════  z = -32
 *          quarter pipe (18 wide)   flank banks
 *        ────────────────────────────────────  z = -24.5
 *        ┌ funbox (-24, 2) ┐       ( bowl 25, 8 )
 *        └─────────────────┘            ( r 10, -3 deep )
 *              long handrail
 *                     kicker          kicker
 *                              SPAWN (0, 18) facing -Z
 *        ────────────────────────────────────  z = 46 south wall
 */

export const BOUNDS = { minX: -46, maxX: 46, minZ: -38, maxZ: 46 };

/** Board contact point at spawn, on flat plaza, looking into the park. */
export const SPAWN = { x: 0, z: 18, yaw: 0 };

/**
 * North terrace. The middle 18 m is a quarter pipe whose transition ends at a
 * near-vertical lip; the flanks widen into mellow banks. Behind the coping the
 * whole width is a flat deck at `height`, enclosed by the north wall (so there
 * is no pit to drop into).
 */
export const QP = {
  zTop: -32, // coping line
  height: 2.8, // deck height
  halfWidth: 9, // transition is 18 m wide
  seam: 5, // x-distance over which the transition blends into the banks
  run: 4.5, // horizontal run of the quarter pipe transition
  flankRun: 7.5, // longer run where the flanks become banks
  q: 5, // profile exponent at the quarter pipe (vertical-ish lip)
  flankQ: 1, // linear bank on the flanks
};

/** Circular bowl sunk into the plaza, with a mellow roll-in on its south side. */
export const BOWL = {
  cx: 25,
  cz: 8,
  rLip: 10,
  rBot: 4.2,
  depth: 3.0,
  q: 5.0, // steepness of the carveable wall
  qEntry: 1.0, // mellow wall inside the entry notch
  entryHalf: 0.3, // |angle from due south| fully mellow
  entryFull: 0.72, // |angle from due south| back to a steep wall
};

/** Funbox with a bank on every side. */
export const FUNBOX = {
  cx: -24,
  cz: 2,
  hw: 4.5,
  hd: 4.5,
  height: 1.15,
  run: 3.2,
};

/**
 * Launch kickers, each facing -Z: a concave rise to a lip, then a short steep
 * back. Lateral shoulders keep the height field continuous at their sides.
 */
export const KICKERS = [
  {
    cx: -14,
    zLip: 28,
    frontRun: 3.4,
    backRun: 0.9,
    height: 1.35,
    halfWidth: 2.3,
    shoulder: 1.1,
    q: 1.6,
  },
  {
    cx: 16,
    zLip: 28,
    frontRun: 3.4,
    backRun: 0.9,
    height: 1.35,
    halfWidth: 2.3,
    shoulder: 1.1,
    q: 1.6,
  },
];

export const WALL = {
  thickness: 1.4,
  plaza: 1.15, // concrete base height around the plaza
  fence: 3.6, // top of the fence bars
  north: 5.0, // graffiti backstop above the quarter pipe deck
};

const T = WALL.thickness;

/**
 * Perimeter walls, outside the bounds so they never sit on rideable ground.
 * `inner` is the face the skater sees, `outward` the direction the wall body
 * extends away from the park, and `rise` how far the visual wall stands above
 * the ground it is built on (the west/east walls climb with the deck banks).
 * `top` is the top of the solid block.
 */
export const WALLS = [
  {
    id: 'south',
    axis: 'x',
    from: BOUNDS.minX - T,
    to: BOUNDS.maxX + T,
    inner: BOUNDS.maxZ,
    outward: 1,
    thickness: T,
    rise: WALL.plaza,
    top: WALL.fence,
    fence: true,
    x0: BOUNDS.minX - T,
    x1: BOUNDS.maxX + T,
    z0: BOUNDS.maxZ,
    z1: BOUNDS.maxZ + T,
  },
  {
    id: 'north',
    axis: 'x',
    from: BOUNDS.minX - T,
    to: BOUNDS.maxX + T,
    inner: BOUNDS.minZ,
    outward: -1,
    thickness: T,
    rise: WALL.north - QP.height,
    top: WALL.north,
    fence: false,
    x0: BOUNDS.minX - T,
    x1: BOUNDS.maxX + T,
    z0: BOUNDS.minZ - T,
    z1: BOUNDS.minZ,
  },
  {
    id: 'west',
    axis: 'z',
    from: BOUNDS.minZ,
    to: BOUNDS.maxZ,
    inner: BOUNDS.minX,
    outward: -1,
    thickness: T,
    rise: WALL.plaza,
    top: QP.height + WALL.plaza + 0.05,
    fence: true,
    x0: BOUNDS.minX - T,
    x1: BOUNDS.minX,
    z0: BOUNDS.minZ,
    z1: BOUNDS.maxZ,
  },
  {
    id: 'east',
    axis: 'z',
    from: BOUNDS.minZ,
    to: BOUNDS.maxZ,
    inner: BOUNDS.maxX,
    outward: 1,
    thickness: T,
    rise: WALL.plaza,
    top: QP.height + WALL.plaza + 0.05,
    fence: true,
    x0: BOUNDS.maxX,
    x1: BOUNDS.maxX + T,
    z0: BOUNDS.minZ,
    z1: BOUNDS.maxZ,
  },
];

/**
 * Grind lines. `a` and `b` are [x, y, z] at the exact contact height; the
 * y values of both ends equal the rail height (all our rails are level).
 * Kinked rails are split into several segments that meet end to end.
 */
export const RAILS = [
  {
    id: 'qp-coping',
    type: 'coping',
    a: [-9, QP.height, QP.zTop],
    b: [9, QP.height, QP.zTop],
    visual: 'pipe',
  },
  {
    id: 'handrail-long',
    type: 'rail',
    a: [-36, 0.9, 26],
    b: [-12, 0.9, 18],
    visual: 'pipe',
  },
  // kinked rail: two runs meeting at (32, 33) with a bend in plan
  {
    id: 'kink-rail-a',
    type: 'rail',
    a: [24, 0.95, 36],
    b: [32, 0.95, 33],
    visual: 'pipe',
  },
  {
    id: 'kink-rail-b',
    type: 'rail',
    a: [32, 0.95, 33],
    b: [38, 0.95, 27],
    visual: 'pipe',
  },
  // kinked-down rail: level run, a 0.15 m step down, then a lower level run
  {
    id: 'down-rail-a',
    type: 'rail',
    a: [-42, 0.9, 30],
    b: [-34, 0.9, 32],
    visual: 'pipe',
  },
  {
    id: 'down-rail-b',
    type: 'rail',
    a: [-33.8, 0.75, 32.2],
    b: [-26, 0.75, 34],
    visual: 'pipe',
  },
  // hubba: the grindable top edge of the funbox's south edge
  {
    id: 'funbox-hubba',
    type: 'hubba',
    a: [FUNBOX.cx - 3.6, FUNBOX.height, FUNBOX.cz + FUNBOX.hd],
    b: [FUNBOX.cx + 3.6, FUNBOX.height, FUNBOX.cz + FUNBOX.hd],
    visual: 'edge',
  },
  // the funbox's east top edge
  {
    id: 'funbox-ledge-east',
    type: 'ledge',
    a: [FUNBOX.cx + FUNBOX.hw, FUNBOX.height, FUNBOX.cz + 3.4],
    b: [FUNBOX.cx + FUNBOX.hw, FUNBOX.height, FUNBOX.cz - 3.4],
    visual: 'edge',
  },
  // long plaza ledge along the south edge
  {
    id: 'plaza-ledge',
    type: 'ledge',
    a: [24, 0.5, 40],
    b: [40, 0.5, 40],
    visual: 'ledge',
  },
];

/** Concrete planter boxes (with shrubs). `base` is the ground they sit on. */
export const PLANTERS = [
  { x: -40.5, z: -8, base: 0 },
  { x: 40.5, z: -8, base: 0 },
  { x: -43.5, z: 43.5, base: 0 },
  { x: 43.5, z: 43.5, base: 0 },
  { x: -30, z: -36, base: QP.height },
  { x: 30, z: -36, base: QP.height },
];

/** Lamp posts. `base` is the ground they stand on. */
export const LAMPS = [
  { x: -43.2, z: 24, base: 0 },
  { x: 43.2, z: 24, base: 0 },
  { x: -43.2, z: -18, base: 0 },
  { x: 43.2, z: -18, base: 0 },
  { x: -43.2, z: -35.2, base: QP.height },
  { x: 43.2, z: -35.2, base: QP.height },
];

/** Solid bodies that are not walls or props (the plaza ledge). */
export const LEDGE_BLOCKS = [
  {
    min: [23.7, -0.2, 39.7],
    max: [40.3, 0.48, 40.3],
    kind: 'ledge',
  },
];
