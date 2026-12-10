import * as THREE from 'three';
import { BOUNDS, SPAWN, RAILS, WALLS, PLANTERS, LAMPS, LEDGE_BLOCKS } from './layout.js';
import { heightAt, createGroundSampler } from './terrain.js';
import { buildScenery } from './scenery.js';

/**
 * WORLD OWNER: this file is the park.
 *
 * --------------------------------------------------------------------------
 * CONTRACT
 * --------------------------------------------------------------------------
 * buildPark(scene, bus) -> Park
 *
 * Adds the park, sky and lights to `scene`. Must be importable in Node (no
 * top-level use of window/document) so it can be validated headlessly.
 *
 * Park = {
 *   group: THREE.Group,               // everything the park added (root)
 *   bounds: { minX, maxX, minZ, maxZ }, // ridable world extent
 *   spawn: { position: THREE.Vector3, yaw: number },
 *     // position = board contact point on the ground, yaw = radians,
 *     // 0 faces -Z. Must be on flat ground inside bounds.
 *   rails: Rail[],
 *   blocks: Block[],
 *   sampleGround(x, z, out?) -> GroundSample,
 *   update(dt: number): void,
 * }
 *
 * Rail = { id: string, a: THREE.Vector3, b: THREE.Vector3, height: number,
 *          type: 'rail' | 'ledge' | 'hubba' | 'coping', radius: number }
 *   a/b are the two ends of the grind line, at the exact contact height
 *   (height === a.y === b.y). `radius` is the grind capture radius (~0.45).
 *
 * Block = { min: {x,y,z}, max: {x,y,z}, kind: 'ledge' | 'prop' | 'wall' }
 *   Solid, axis-aligned obstacles the skater cannot roll through. Do NOT put
 *   a block where the skater is meant to ride (ramps, banks, bowl, deck).
 *
 * GroundSample = { height, normal, surface }
 *   height is the rideable surface height at world (x, z); `out` may be reused
 *   to avoid allocations. The field is analytic and continuous over the whole
 *   ridable area (see terrain.js), so the skater can never be teleported by a
 *   step.
 *
 * --------------------------------------------------------------------------
 * LAYOUT
 * --------------------------------------------------------------------------
 *  - 92 x 84 m plaza inside fence-topped concrete walls.
 *  - North terrace: an 18 m quarter pipe (2.8 m, near-vertical lip, coping)
 *    flanked by banks, with a full-width flat deck behind it against a
 *    graffiti backstop. The deck connects to the plaza over the quarter pipe
 *    and the banks, so there is no pit behind the lip.
 *  - Bowl at (25, 8): 10 m lip radius, 3 m deep, steep carveable walls with a
 *    mellow roll-in notch on its south side.
 *  - Funbox at (-24, 2): 9 x 9 m platform with banks on all four sides.
 *  - Two launch kickers on the south side, plus six grind features: a long
 *    handrail, a kinked rail, a kinked-down rail, a hubba, a funbox ledge and
 *    a plaza ledge, plus the quarter pipe coping.
 *
 * `bus` is accepted for parity with the other modules; the park itself has no
 * gameplay events to emit.
 */
export function buildPark(scene, bus) {
  void bus;

  const scenery = buildScenery(scene);
  const group = scenery.root;
  scene.add(group);

  const rails = RAILS.map((r) => {
    const a = new THREE.Vector3(r.a[0], r.a[1], r.a[2]);
    const b = new THREE.Vector3(r.b[0], r.b[1], r.b[2]);
    return { id: r.id, a, b, height: a.y, type: r.type, radius: 0.45 };
  });

  /** @type {Array<{min:{x:number,y:number,z:number},max:{x:number,y:number,z:number},kind:string}>} */
  const blocks = [];

  for (const w of WALLS) {
    blocks.push({
      min: { x: w.x0, y: -1.2, z: w.z0 },
      max: { x: w.x1, y: w.top, z: w.z1 },
      kind: 'wall',
    });
  }

  for (const b of LEDGE_BLOCKS) {
    blocks.push({
      min: { x: b.min[0], y: b.min[1], z: b.min[2] },
      max: { x: b.max[0], y: b.max[1], z: b.max[2] },
      kind: b.kind,
    });
  }

  for (const p of PLANTERS) {
    blocks.push({
      min: { x: p.x - 1.15, y: p.base - 0.1, z: p.z - 1.15 },
      max: { x: p.x + 1.15, y: p.base + 0.9, z: p.z + 1.15 },
      kind: 'prop',
    });
  }

  for (const l of LAMPS) {
    blocks.push({
      min: { x: l.x - 0.22, y: l.base, z: l.z - 0.22 },
      max: { x: l.x + 0.22, y: l.base + 4.5, z: l.z + 0.22 },
      kind: 'prop',
    });
  }

  const sampleGround = createGroundSampler();

  return {
    group,
    bounds: { minX: BOUNDS.minX, maxX: BOUNDS.maxX, minZ: BOUNDS.minZ, maxZ: BOUNDS.maxZ },
    spawn: {
      position: new THREE.Vector3(SPAWN.x, heightAt(SPAWN.x, SPAWN.z), SPAWN.z),
      yaw: SPAWN.yaw,
    },
    rails,
    blocks,
    sampleGround,
    update(dt) {
      scenery.update(dt);
    },
  };
}
