import * as THREE from 'three';
import { mergeGeometries } from 'three/addons/utils/BufferGeometryUtils.js';
import {
  BOUNDS,
  WALL,
  WALLS,
  BOWL,
  QP,
  FUNBOX,
  RAILS,
  PLANTERS,
  LAMPS,
  LEDGE_BLOCKS,
} from './layout.js';
import { heightAt, axisCoords, TERRAIN_AXIS } from './terrain.js';

/**
 * All of the park's meshes, materials, procedural textures, sky and lights.
 *
 * Everything here is built once from the layout + height field; `update(dt)`
 * only slides the cloud layer, so per-frame cost is nil. Nothing touches
 * window/document, so the whole world can be constructed in Node.
 */

/* ------------------------------------------------------------------ helpers */

/** Small deterministic PRNG so every run of the park looks identical. */
function seeded(seed) {
  let s = seed >>> 0 || 1;
  return () => {
    s = (Math.imul(s, 1664525) + 1013904223) >>> 0;
    return s / 4294967296;
  };
}

const UP = new THREE.Vector3(0, 1, 0);
const ONE = new THREE.Vector3(1, 1, 1);

/** Cylinder between two points. */
function tubeGeo(a, b, radius, radialSegments = 8) {
  const dir = new THREE.Vector3().subVectors(b, a);
  const len = dir.length();
  if (len < 1e-6) return null;
  dir.divideScalar(len);
  const geo = new THREE.CylinderGeometry(radius, radius, len, radialSegments, 1, true);
  const quat = new THREE.Quaternion().setFromUnitVectors(UP, dir);
  const mid = new THREE.Vector3().addVectors(a, b).multiplyScalar(0.5);
  geo.applyMatrix4(new THREE.Matrix4().compose(mid, quat, ONE));
  return geo;
}

function boxGeo(w, h, d, x, y, z) {
  const geo = new THREE.BoxGeometry(w, h, d);
  geo.translate(x, y, z);
  return geo;
}

/** Quad helper for the wall ribbons: picks the winding that faces `n`. */
function addQuad(idx, pos, v0, v1, v2, v3, nx, ny, nz) {
  const ax = pos[v1 * 3] - pos[v0 * 3];
  const ay = pos[v1 * 3 + 1] - pos[v0 * 3 + 1];
  const az = pos[v1 * 3 + 2] - pos[v0 * 3 + 2];
  const bx = pos[v2 * 3] - pos[v0 * 3];
  const by = pos[v2 * 3 + 1] - pos[v0 * 3 + 1];
  const bz = pos[v2 * 3 + 2] - pos[v0 * 3 + 2];
  const cx = ay * bz - az * by;
  const cy = az * bx - ax * bz;
  const cz = ax * by - ay * bx;
  if (cx * nx + cy * ny + cz * nz >= 0) {
    idx.push(v0, v1, v2, v0, v2, v3);
  } else {
    idx.push(v0, v2, v1, v0, v3, v2);
  }
}

/* ------------------------------------------------------------------ textures */

/** Speckled concrete with expansion joints every tile (= every 6 m on ground). */
function makeConcreteTexture(size = 256) {
  const rnd = seeded(0x51ce);
  const data = new Uint8Array(size * size * 4);
  for (let y = 0; y < size; y++) {
    for (let x = 0; x < size; x++) {
      const i = (y * size + x) * 4;
      let v = 186 + (rnd() - 0.5) * 15;
      v += Math.sin(x * 0.11) * Math.cos(y * 0.09) * 5;
      v += Math.sin(x * 0.031 + y * 0.017) * 4;
      if (rnd() < 0.03) v -= 15;
      if (rnd() < 0.012) v += 12;
      // expansion joints along the tile edges
      if (x < 2 || y < 2 || x > size - 3 || y > size - 3) v -= 30;
      v = Math.max(60, Math.min(255, v));
      data[i] = v;
      data[i + 1] = Math.round(v * 0.995);
      data[i + 2] = Math.round(v * 0.975);
      data[i + 3] = 255;
    }
  }
  const tex = new THREE.DataTexture(data, size, size, THREE.RGBAFormat);
  tex.wrapS = tex.wrapT = THREE.RepeatWrapping;
  tex.magFilter = THREE.LinearFilter;
  tex.minFilter = THREE.LinearMipmapLinearFilter;
  tex.colorSpace = THREE.SRGBColorSpace;
  tex.needsUpdate = true;
  return tex;
}

/** Painted wall: dark concrete covered in fat bubble tags, drips and spray. */
function makeGraffitiTexture(seed) {
  const W = 1024;
  const H = 256;
  const data = new Uint8Array(W * H * 4);
  const rnd = seeded(seed);

  for (let y = 0; y < H; y++) {
    for (let x = 0; x < W; x++) {
      const i = (y * W + x) * 4;
      let v = 76 + (rnd() - 0.5) * 16;
      v += Math.sin(x * 0.07) * 4 + Math.cos(y * 0.13) * 3;
      if (y > H - 42) v -= (y - (H - 42)) * 0.55;
      data[i] = v;
      data[i + 1] = Math.round(v * 0.97);
      data[i + 2] = Math.round(v * 0.92);
      data[i + 3] = 255;
    }
  }

  function blend(x, y, r, g, b, a) {
    if (x < 0 || y < 0 || x >= W || y >= H) return;
    const i = (y * W + x) * 4;
    data[i] += (r - data[i]) * a;
    data[i + 1] += (g - data[i + 1]) * a;
    data[i + 2] += (b - data[i + 2]) * a;
  }

  function disc(cx, cy, rad, r, g, b, a) {
    const r2 = rad * rad;
    const x0 = Math.max(0, Math.floor(cx - rad));
    const x1 = Math.min(W - 1, Math.ceil(cx + rad));
    const y0 = Math.max(0, Math.floor(cy - rad));
    const y1 = Math.min(H - 1, Math.ceil(cy + rad));
    for (let y = y0; y <= y1; y++) {
      for (let x = x0; x <= x1; x++) {
        const dx = x - cx;
        const dy = y - cy;
        if (dx * dx + dy * dy <= r2) blend(x, y, r, g, b, a);
      }
    }
  }

  function stroke(x0, y0, x1, y1, w, r, g, b, a) {
    const steps = Math.max(1, Math.ceil(Math.hypot(x1 - x0, y1 - y0) / (w * 0.7)));
    for (let i = 0; i <= steps; i++) {
      const t = i / steps;
      disc(x0 + (x1 - x0) * t, y0 + (y1 - y0) * t, w * 0.5, r, g, b, a);
    }
  }

  const palette = [
    [226, 46, 112],
    [40, 178, 212],
    [244, 188, 42],
    [122, 76, 214],
    [58, 196, 120],
    [242, 106, 42],
  ];
  for (let i = palette.length - 1; i > 0; i--) {
    const j = Math.floor(rnd() * (i + 1));
    const tmp = palette[i];
    palette[i] = palette[j];
    palette[j] = tmp;
  }

  const tags = [
    { x: 150 + rnd() * 60, y: 118 + rnd() * 24, col: palette[0] },
    { x: 470 + rnd() * 70, y: 112 + rnd() * 24, col: palette[1] },
    { x: 800 + rnd() * 70, y: 120 + rnd() * 24, col: palette[2] },
  ];

  for (const tag of tags) {
    const [r, g, b] = tag.col;
    const blobs = [];
    for (let i = 0; i < 6; i++) {
      const ang = (i / 6) * Math.PI * 2;
      blobs.push([
        tag.x + Math.cos(ang) * 58 + (rnd() - 0.5) * 34,
        tag.y + Math.sin(ang) * 38 + (rnd() - 0.5) * 22,
        36 + rnd() * 20,
      ]);
    }
    for (const blob of blobs) disc(blob[0], blob[1], blob[2] + 7, 16, 14, 15, 0.92);
    for (const blob of blobs) disc(blob[0], blob[1], blob[2], r, g, b, 0.94);
    for (const blob of blobs) {
      disc(blob[0] - blob[2] * 0.32, blob[1] - blob[2] * 0.36, blob[2] * 0.3, 255, 255, 246, 0.3);
    }
    for (let d = 0; d < 6; d++) {
      const dx = tag.x + (rnd() - 0.5) * 170;
      stroke(dx, tag.y + 26 + rnd() * 12, dx, tag.y + 58 + rnd() * 64, 2.4, r, g, b, 0.5);
    }
    for (let d = 0; d < 140; d++) {
      const ang = rnd() * Math.PI * 2;
      const rr = 46 + rnd() * 96;
      disc(tag.x + Math.cos(ang) * rr, tag.y + Math.sin(ang) * rr * 0.62, 1.2 + rnd() * 2, r, g, b, 0.28);
    }
  }

  // loose white marker tag across the wall
  stroke(70, 66, 250, 44, 4.5, 238, 238, 230, 0.75);
  stroke(250, 44, 300, 78, 4.5, 238, 238, 230, 0.75);
  stroke(300, 78, 430, 40, 4.5, 238, 238, 230, 0.6);

  const tex = new THREE.DataTexture(data, W, H, THREE.RGBAFormat);
  tex.wrapS = tex.wrapT = THREE.ClampToEdgeWrapping;
  tex.magFilter = THREE.LinearFilter;
  tex.minFilter = THREE.LinearMipmapLinearFilter;
  tex.colorSpace = THREE.SRGBColorSpace;
  tex.needsUpdate = true;
  return tex;
}

/** Soft cloud blob, RGBA with alpha falloff. */
function makeCloudTexture() {
  const W = 128;
  const H = 64;
  const data = new Uint8Array(W * H * 4);
  const rnd = seeded(0x30d1);
  const puffs = [];
  for (let i = 0; i < 9; i++) {
    puffs.push([
      W * (0.18 + 0.64 * rnd()),
      H * (0.35 + 0.3 * rnd()),
      H * (0.16 + 0.22 * rnd()),
    ]);
  }
  for (let y = 0; y < H; y++) {
    for (let x = 0; x < W; x++) {
      let a = 0;
      for (const p of puffs) {
        const dx = (x - p[0]) / p[2];
        const dy = (y - p[1]) / (p[2] * 0.72);
        a += Math.exp(-(dx * dx + dy * dy) * 1.6) * 0.45;
      }
      // fade the edges of the tile so clouds never show a hard border
      const ex = Math.min(x, W - 1 - x) / (W * 0.18);
      const ey = Math.min(y, H - 1 - y) / (H * 0.22);
      a *= Math.min(1, ex, ey);
      const i = (y * W + x) * 4;
      data[i] = 255;
      data[i + 1] = 255;
      data[i + 2] = 255;
      data[i + 3] = Math.round(Math.min(1, a) * 255);
    }
  }
  const tex = new THREE.DataTexture(data, W, H, THREE.RGBAFormat);
  tex.magFilter = THREE.LinearFilter;
  tex.minFilter = THREE.LinearMipmapLinearFilter;
  tex.colorSpace = THREE.SRGBColorSpace;
  tex.needsUpdate = true;
  return tex;
}

/* ------------------------------------------------------------------ geometry */

/** The rideable ground: one mesh sampled from the same height field physics uses. */
function buildTerrainGeometry() {
  const xs = axisCoords(TERRAIN_AXIS.x);
  const zs = axisCoords(TERRAIN_AXIS.z);
  const nx = xs.length;
  const nz = zs.length;
  const positions = new Float32Array(nx * nz * 3);
  const uvs = new Float32Array(nx * nz * 2);
  const colors = new Float32Array(nx * nz * 3);
  const idx = new Uint32Array((nx - 1) * (nz - 1) * 6);

  let p = 0;
  let t = 0;
  let c = 0;
  for (let j = 0; j < nz; j++) {
    const z = zs[j];
    for (let i = 0; i < nx; i++) {
      const x = xs[i];
      positions[p++] = x;
      positions[p++] = heightAt(x, z);
      positions[p++] = z;
      uvs[t++] = x / 6;
      uvs[t++] = z / 6;
      // low-frequency mottling so big concrete fields do not look uniform
      const shade =
        0.9 +
        0.1 * (0.5 + 0.5 * Math.sin(x * 0.37 + 1.7) * Math.cos(z * 0.29 - 0.6)) +
        0.03 * Math.sin(x * 1.3 + z * 0.7);
      colors[c++] = shade;
      colors[c++] = shade * 0.995;
      colors[c++] = shade * 0.98;
    }
  }

  let k = 0;
  for (let j = 0; j < nz - 1; j++) {
    for (let i = 0; i < nx - 1; i++) {
      const v = j * nx + i;
      // (A, C, B) and (B, C, D) wind up (+Y) for a height field
      idx[k++] = v;
      idx[k++] = v + nx;
      idx[k++] = v + 1;
      idx[k++] = v + 1;
      idx[k++] = v + nx;
      idx[k++] = v + nx + 1;
    }
  }

  const geo = new THREE.BufferGeometry();
  geo.setAttribute('position', new THREE.BufferAttribute(positions, 3));
  geo.setAttribute('uv', new THREE.BufferAttribute(uvs, 2));
  geo.setAttribute('color', new THREE.BufferAttribute(colors, 3));
  geo.setIndex(new THREE.BufferAttribute(idx, 1));
  geo.computeVertexNormals();
  return geo;
}

/**
 * Perimeter walls as ribbons whose top follows the ground: where the west and
 * east walls run alongside the quarter pipe deck and its banks they rise with
 * it, so the deck is always enclosed.
 */
function buildWallGeometry() {
  const positions = [];
  const uvs = [];
  const indices = [];
  const Y_BOTTOM = -1.6;

  for (const w of WALLS) {
    const alongX = w.axis === 'x';
    const length = w.to - w.from;
    const n = Math.max(1, Math.round(length));
    const base = positions.length / 3;

    for (let i = 0; i <= n; i++) {
      const s = w.from + (length * i) / n;
      const x = alongX ? s : w.inner;
      const z = alongX ? w.inner : s;
      const ground = heightAt(x, z);
      const top = w.id === 'north' ? w.top : ground + w.rise;
      const outerX = x + (alongX ? 0 : w.outward * w.thickness);
      const outerZ = z + (alongX ? w.outward * w.thickness : 0);
      const u = s / 2.4;
      // inner bottom, inner top, outer bottom, outer top
      positions.push(x, Y_BOTTOM, z, x, top, z, outerX, Y_BOTTOM, outerZ, outerX, top, outerZ);
      uvs.push(u, 0, u, top / 2.4, u, 0, u, top / 2.4);
    }

    const innerNormalX = alongX ? 0 : -w.outward;
    const innerNormalZ = alongX ? -w.outward : 0;
    for (let i = 0; i < n; i++) {
      const a = base + i * 4;
      const b = base + (i + 1) * 4;
      // inner face faces into the park
      addQuad(
        indices, positions,
        a, a + 1, b + 1, b,
        innerNormalX, 0, innerNormalZ
      );
      // top cap faces up
      addQuad(indices, positions, a + 1, a + 3, b + 3, b + 1, 0, 1, 0);
      // outer face faces away from the park
      addQuad(
        indices, positions,
        a + 2, b + 2, b + 3, a + 3,
        -innerNormalX, 0, -innerNormalZ
      );
    }
  }

  const geo = new THREE.BufferGeometry();
  geo.setAttribute('position', new THREE.Float32BufferAttribute(positions, 3));
  geo.setAttribute('uv', new THREE.Float32BufferAttribute(uvs, 2));
  geo.setIndex(indices);
  geo.computeVertexNormals();
  return geo;
}

/** Steel fence along the plaza walls: vertical bars, posts, top and mid rails. */
function buildFence(mats) {
  const barGeo = new THREE.CylinderGeometry(1, 1, 1, 5, 1, true);
  const bars = [];
  const railGeos = [];
  const posts = [];
  const rnd = seeded(0x7e11);

  for (const w of WALLS) {
    if (!w.fence) continue;
    const alongX = w.axis === 'x';
    const length = w.to - w.from;
    const mid = w.inner + w.outward * (w.thickness * 0.5);
    const step = 0.48;
    const count = Math.round(length / step);
    const tops = [];

    for (let i = 0; i <= count; i++) {
      const s = w.from + (length * i) / count;
      const x = alongX ? s : mid;
      const z = alongX ? mid : s;
      const ground = heightAt(alongX ? s : w.inner, alongX ? w.inner : s);
      if (ground > 0.06) {
        tops.push(null);
        continue;
      }
      const top = ground + w.rise;
      tops.push(top);
      bars.push([x, top + 0.02, z, 2.32 + rnd() * 0.02]);
    }

    // top + mid rails, in 2 m boxes that follow the wall height
    for (let i = 0; i < count; i += 4) {
      const j = Math.min(count, i + 4);
      const s0 = w.from + (length * i) / count;
      const s1 = w.from + (length * j) / count;
      const t0 = tops[i];
      const t1 = tops[j];
      if (t0 == null || t1 == null) continue;
      const len = s1 - s0;
      if (len < 0.1) continue;
      const hx = alongX ? s0 + len / 2 : mid;
      const hz = alongX ? mid : s0 + len / 2;
      railGeos.push(
        boxGeo(alongX ? len + 0.02 : 0.07, 0.07, alongX ? 0.07 : len + 0.02, hx, Math.max(t0, t1) + 2.32, hz)
      );
      railGeos.push(
        boxGeo(alongX ? len + 0.02 : 0.06, 0.05, alongX ? 0.06 : len + 0.02, hx, Math.max(t0, t1) + 1.15, hz)
      );
    }

    // posts every ~3 m
    for (let i = 0; i <= count; i += 6) {
      const top = tops[i];
      if (top == null) continue;
      const s = w.from + (length * i) / count;
      const x = alongX ? s : mid;
      const z = alongX ? mid : s;
      posts.push([x, top + 1.25, z]);
    }
  }

  const barMesh = new THREE.InstancedMesh(barGeo, mats.fence, bars.length);
  const m = new THREE.Matrix4();
  const q = new THREE.Quaternion();
  for (let i = 0; i < bars.length; i++) {
    const b = bars[i];
    m.compose(new THREE.Vector3(b[0], b[1] + b[3] * 0.5, b[2]), q, new THREE.Vector3(0.02, b[3], 0.02));
    barMesh.setMatrixAt(i, m);
  }
  barMesh.instanceMatrix.needsUpdate = true;

  const postMesh = new THREE.InstancedMesh(new THREE.BoxGeometry(0.09, 1, 0.09), mats.fence, Math.max(1, posts.length));
  for (let i = 0; i < posts.length; i++) {
    const p = posts[i];
    m.compose(new THREE.Vector3(p[0], p[1], p[2]), q, new THREE.Vector3(1, 2.6, 1));
    postMesh.setMatrixAt(i, m);
  }
  postMesh.count = posts.length;
  postMesh.instanceMatrix.needsUpdate = true;

  const railMesh = railGeos.length ? new THREE.Mesh(mergeGeometries(railGeos), mats.fence) : null;
  return { barMesh, postMesh, railMesh };
}

/* --------------------------------------------------------------------- sky */

function buildSky() {
  const radius = 380;
  const geo = new THREE.SphereGeometry(radius, 32, 16);
  const pos = geo.attributes.position;
  const colors = new Float32Array(pos.count * 3);
  const zenith = new THREE.Color(0x2f6cb0);
  const horizon = new THREE.Color(0xdbe7ee);
  const warm = new THREE.Color(0xf3e3cb);
  const c = new THREE.Color();
  for (let i = 0; i < pos.count; i++) {
    const y = pos.getY(i) / radius;
    const t = Math.max(0, y);
    c.copy(horizon).lerp(zenith, Math.pow(t, 0.62));
    // a little warmth low in the sky, strongest towards the sun
    const sunSide = Math.max(0, pos.getX(i) / radius * 0.6 + pos.getZ(i) / radius * 0.4 + 0.4);
    c.lerp(warm, (1 - t) * 0.35 * sunSide);
    colors[i * 3] = c.r;
    colors[i * 3 + 1] = c.g;
    colors[i * 3 + 2] = c.b;
  }
  geo.setAttribute('color', new THREE.BufferAttribute(colors, 3));
  const mat = new THREE.MeshBasicMaterial({
    vertexColors: true,
    side: THREE.BackSide,
    fog: false,
    depthWrite: false,
  });
  const mesh = new THREE.Mesh(geo, mat);
  mesh.name = 'sky';
  mesh.renderOrder = -1;
  mesh.frustumCulled = false;
  return mesh;
}

function buildClouds(cloudTexture) {
  const mat = new THREE.MeshBasicMaterial({
    map: cloudTexture,
    transparent: true,
    depthWrite: false,
    opacity: 0.85,
    fog: false,
    side: THREE.DoubleSide,
  });
  const group = new THREE.Group();
  group.name = 'clouds';
  const rnd = seeded(0x2c10);
  const geo = new THREE.PlaneGeometry(1, 1);
  for (let i = 0; i < 9; i++) {
    const mesh = new THREE.Mesh(geo, mat);
    const w = 110 + rnd() * 120;
    mesh.scale.set(w, w * 0.42, 1);
    const ang = rnd() * Math.PI * 2;
    const rad = 120 + rnd() * 260;
    mesh.position.set(Math.cos(ang) * rad, 92 + rnd() * 46, Math.sin(ang) * rad);
    mesh.rotation.x = -Math.PI / 2;
    mesh.rotation.z = rnd() * Math.PI;
    mesh.renderOrder = -0.5;
    group.add(mesh);
  }
  return group;
}

/** A hazy ring of city blocks beyond the park, for depth against the sky. */
function buildSkyline() {
  const rnd = seeded(0x77a1);
  const count = 26;
  const geo = new THREE.BoxGeometry(1, 1, 1);
  // Flat, fog-tinted silhouettes: the skyline sits in the sun's shadow, and a
  // lit material would turn every face toward the park into a black slab.
  const mat = new THREE.MeshBasicMaterial({ color: 0xffffff, fog: true });
  const mesh = new THREE.InstancedMesh(geo, mat, count);
  const m = new THREE.Matrix4();
  const q = new THREE.Quaternion();
  const color = new THREE.Color();
  for (let i = 0; i < count; i++) {
    const ang = (i / count) * Math.PI * 2 + rnd() * 0.12;
    const rad = 150 + rnd() * 110;
    const w = 18 + rnd() * 24;
    const h = 14 + rnd() * 52;
    const d = 18 + rnd() * 24;
    m.compose(
      new THREE.Vector3(Math.cos(ang) * rad, h * 0.5 - 0.5, Math.sin(ang) * rad),
      q,
      new THREE.Vector3(w, h, d)
    );
    mesh.setMatrixAt(i, m);
    color.setHSL(0.57 + rnd() * 0.04, 0.09, 0.2 + rnd() * 0.12);
    mesh.setColorAt(i, color);
  }
  mesh.instanceMatrix.needsUpdate = true;
  if (mesh.instanceColor) mesh.instanceColor.needsUpdate = true;
  mesh.castShadow = false;
  mesh.receiveShadow = false;
  return mesh;
}

/* ------------------------------------------------------------------- props */

function buildRailVisual() {
  const metal = [];
  const joints = [];

  for (const r of RAILS) {
    const a = new THREE.Vector3(r.a[0], r.a[1], r.a[2]);
    const b = new THREE.Vector3(r.b[0], r.b[1], r.b[2]);
    if (r.visual === 'pipe') {
      const rad = r.type === 'coping' ? 0.07 : 0.035;
      metal.push(tubeGeo(a, b, rad, 10));
      if (r.type !== 'coping') {
        const len = a.distanceTo(b);
        const n = Math.max(2, Math.round(len / 3.4));
        for (let i = 0; i <= n; i++) {
          const t = i / n;
          const x = a.x + (b.x - a.x) * t;
          const z = a.z + (b.z - a.z) * t;
          const g = heightAt(x, z);
          metal.push(tubeGeo(new THREE.Vector3(x, g, z), new THREE.Vector3(x, a.y - rad, z), 0.028, 6));
        }
      }
    } else {
      // flat metal strip along the grind edge (ledge / hubba)
      const len = a.distanceTo(b);
      const dir = new THREE.Vector3().subVectors(b, a).normalize();
      const geo = new THREE.BoxGeometry(len + 0.05, 0.04, 0.08);
      const quat = new THREE.Quaternion().setFromUnitVectors(new THREE.Vector3(1, 0, 0), dir);
      geo.applyMatrix4(
        new THREE.Matrix4().compose(
          new THREE.Vector3((a.x + b.x) / 2, a.y - 0.01, (a.z + b.z) / 2),
          quat,
          ONE
        )
      );
      metal.push(geo);
    }
  }

  // metal trim on the two funbox platform edges that are not a grind line
  const ix0 = FUNBOX.cx - FUNBOX.hw;
  const ix1 = FUNBOX.cx + FUNBOX.hw;
  const iz0 = FUNBOX.cz - FUNBOX.hd;
  const iz1 = FUNBOX.cz + FUNBOX.hd;
  const trimY = FUNBOX.height - 0.015;
  metal.push(boxGeo(ix1 - ix0 + 0.1, 0.04, 0.09, FUNBOX.cx, trimY, iz0));
  metal.push(boxGeo(0.09, 0.04, iz1 - iz0 + 0.1, ix0, trimY, FUNBOX.cz));

  // steel coping around the bowl lip, sitting just proud of the concrete
  metal.push(
    new THREE.TorusGeometry(BOWL.rLip, 0.06, 6, 96)
      .rotateX(-Math.PI / 2)
      .translate(BOWL.cx, 0.02, BOWL.cz)
  );

  // caps at the kinked rail's bend and the down rail's step keep them solid
  const kink = new THREE.SphereGeometry(0.05, 8, 6).translate(32, 0.95, 33);
  joints.push(kink);
  metal.push(tubeGeo(new THREE.Vector3(-34, 1.05, 32), new THREE.Vector3(-33.8, 0.78, 32.2), 0.035, 8));
  metal.push(new THREE.SphereGeometry(0.05, 8, 6).translate(-34, 1.05, 32));
  metal.push(new THREE.SphereGeometry(0.05, 8, 6).translate(-33.8, 0.78, 32.2));

  return { railMesh: mergeGeometries(metal), jointMesh: mergeGeometries(joints) };
}

function buildLedges() {
  const geos = [];
  for (const block of LEDGE_BLOCKS) {
    const [x0, , z0] = block.min;
    const [x1, , z1] = block.max;
    const w = x1 - x0;
    const d = z1 - z0;
    const cx = (x0 + x1) / 2;
    const cz = (z0 + z1) / 2;
    // body to 0.43 and a slightly wider stone cap up to 0.48
    geos.push(boxGeo(w, 0.43, d, cx, 0.215, cz));
  }
  return mergeGeometries(geos);
}

function buildCapGeometry() {
  const geos = [];
  for (const block of LEDGE_BLOCKS) {
    const [x0, , z0] = block.min;
    const [x1, , z1] = block.max;
    geos.push(boxGeo(x1 - x0 + 0.06, 0.05, z1 - z0 + 0.06, (x0 + x1) / 2, 0.455, (z0 + z1) / 2));
  }
  return mergeGeometries(geos);
}

function buildPlanters(mats) {
  const group = new THREE.Group();
  group.name = 'planters';
  const bodyGeo = new THREE.BoxGeometry(2.3, 0.85, 2.3);
  const soilGeo = new THREE.BoxGeometry(2.1, 0.05, 2.1);
  const bushGeo = new THREE.IcosahedronGeometry(1, 0);
  const rnd = seeded(0x5511);

  const bodies = new THREE.InstancedMesh(bodyGeo, mats.planter, PLANTERS.length);
  const soils = new THREE.InstancedMesh(soilGeo, mats.soil, PLANTERS.length);
  const bushCount = PLANTERS.length * 4;
  const bushes = new THREE.InstancedMesh(bushGeo, mats.leaf, bushCount);
  bushes.castShadow = true;
  bushes.receiveShadow = true;

  const m = new THREE.Matrix4();
  const q = new THREE.Quaternion();
  const s = new THREE.Vector3();
  const p = new THREE.Vector3();
  const color = new THREE.Color();
  let bi = 0;

  for (let i = 0; i < PLANTERS.length; i++) {
    const pl = PLANTERS[i];
    m.compose(p.set(pl.x, pl.base + 0.425, pl.z), q, ONE);
    bodies.setMatrixAt(i, m);
    m.compose(p.set(pl.x, pl.base + 0.86, pl.z), q, ONE);
    soils.setMatrixAt(i, m);
    for (let k = 0; k < 4; k++) {
      const ang = (k / 4) * Math.PI * 2 + rnd() * 0.6;
      const rad = 0.25 + rnd() * 0.42;
      const size = 0.38 + rnd() * 0.26;
      m.compose(
        p.set(pl.x + Math.cos(ang) * rad, pl.base + 0.88 + size * 0.55, pl.z + Math.sin(ang) * rad),
        q,
        s.set(size, size * 0.85, size)
      );
      bushes.setMatrixAt(bi, m);
      color.setHSL(0.27 + rnd() * 0.06, 0.42 + rnd() * 0.12, 0.28 + rnd() * 0.1);
      bushes.setColorAt(bi, color);
      bi++;
    }
  }

  bodies.instanceMatrix.needsUpdate = true;
  soils.instanceMatrix.needsUpdate = true;
  bushes.instanceMatrix.needsUpdate = true;
  if (bushes.instanceColor) bushes.instanceColor.needsUpdate = true;
  bodies.castShadow = true;
  bodies.receiveShadow = true;
  soils.receiveShadow = true;

  group.add(bodies, soils, bushes);
  return group;
}

function buildLamps(mats) {
  const group = new THREE.Group();
  group.name = 'lamps';
  const poleGeo = new THREE.CylinderGeometry(0.075, 0.1, 4.6, 8);
  const headGeo = new THREE.BoxGeometry(0.62, 0.16, 0.62);
  const glowGeo = new THREE.BoxGeometry(0.48, 0.05, 0.48);

  const poles = new THREE.InstancedMesh(poleGeo, mats.lamp, LAMPS.length);
  const heads = new THREE.InstancedMesh(headGeo, mats.lamp, LAMPS.length);
  const glows = new THREE.InstancedMesh(glowGeo, mats.glow, LAMPS.length);
  const m = new THREE.Matrix4();
  const q = new THREE.Quaternion();
  const p = new THREE.Vector3();

  for (let i = 0; i < LAMPS.length; i++) {
    const l = LAMPS[i];
    m.compose(p.set(l.x, l.base + 2.3, l.z), q, ONE);
    poles.setMatrixAt(i, m);
    m.compose(p.set(l.x, l.base + 4.66, l.z), q, ONE);
    heads.setMatrixAt(i, m);
    m.compose(p.set(l.x, l.base + 4.56, l.z), q, ONE);
    glows.setMatrixAt(i, m);
  }
  poles.instanceMatrix.needsUpdate = true;
  heads.instanceMatrix.needsUpdate = true;
  glows.instanceMatrix.needsUpdate = true;
  poles.castShadow = true;
  heads.castShadow = true;

  group.add(poles, heads, glows);
  return group;
}

/* --------------------------------------------------------------- markings */

function buildMarkings(mats) {
  const group = new THREE.Group();
  group.name = 'markings';

  // plaza centre ring
  const ring = new THREE.Mesh(new THREE.RingGeometry(5.5, 5.85, 64), mats.paint);
  ring.rotation.x = -Math.PI / 2;
  ring.position.set(0, 0.012, 10);
  group.add(ring);

  // painted band outside the bowl coping
  const bowlRing = new THREE.Mesh(new THREE.RingGeometry(BOWL.rLip + 0.22, BOWL.rLip + 0.95, 80), mats.paint);
  bowlRing.rotation.x = -Math.PI / 2;
  bowlRing.position.set(BOWL.cx, 0.012, BOWL.cz);
  group.add(bowlRing);

  // painted deck edge stripe on the flanking banks
  for (const side of [-1, 1]) {
    const len = BOUNDS.maxX - QP.halfWidth - 0.4;
    const stripe = new THREE.Mesh(new THREE.PlaneGeometry(len, 0.3), mats.paint);
    stripe.rotation.x = -Math.PI / 2;
    stripe.position.set(side * (QP.halfWidth + len / 2 + 0.2), QP.height + 0.012, QP.zTop - 0.35);
    group.add(stripe);
  }

  return group;
}

/* ------------------------------------------------------------------- build */

/**
 * Builds the whole park view into a group and configures the scene's sky,
 * fog and lights. Returns { root, update }.
 */
export function buildScenery(scene) {
  const concrete = makeConcreteTexture();
  const graffitiMats = [0x9a71, 0x1f3c, 0x77b2].map(
    (seed) => new THREE.MeshStandardMaterial({ map: makeGraffitiTexture(seed), roughness: 0.88 })
  );
  const cloudTexture = makeCloudTexture();

  const mats = {
    ground: new THREE.MeshStandardMaterial({
      map: concrete,
      vertexColors: true,
      roughness: 0.96,
      metalness: 0,
      color: 0xf2efe9,
    }),
    wall: new THREE.MeshStandardMaterial({ map: concrete, roughness: 0.92, color: 0xd6d1c8 }),
    ledge: new THREE.MeshStandardMaterial({ map: concrete, roughness: 0.82, color: 0xf0ece2 }),
    // no environment map in this scene, so keep metals mostly diffuse
    metal: new THREE.MeshStandardMaterial({ color: 0xcbd0d5, metalness: 0.35, roughness: 0.3 }),
    fence: new THREE.MeshStandardMaterial({ color: 0x646b72, metalness: 0.3, roughness: 0.55 }),
    planter: new THREE.MeshStandardMaterial({ map: concrete, roughness: 0.95, color: 0xbfb9ad }),
    soil: new THREE.MeshStandardMaterial({ color: 0x40342a, roughness: 1 }),
    leaf: new THREE.MeshStandardMaterial({ color: 0x4f7d3c, roughness: 0.95, flatShading: true }),
    lamp: new THREE.MeshStandardMaterial({ color: 0x454c53, metalness: 0.3, roughness: 0.5 }),
    glow: new THREE.MeshStandardMaterial({
      color: 0xfff4d6,
      emissive: 0xffd49a,
      emissiveIntensity: 1.6,
      roughness: 0.4,
    }),
    paint: new THREE.MeshStandardMaterial({
      color: 0xf3efe4,
      roughness: 0.75,
      metalness: 0,
      polygonOffset: true,
      polygonOffsetFactor: -2,
      polygonOffsetUnits: -2,
    }),
    asphalt: new THREE.MeshStandardMaterial({ color: 0x53514d, roughness: 1 }),
  };

  /* sky, fog, light */
  scene.background = new THREE.Color(0xa8c8e4);
  scene.fog = new THREE.Fog(0xd8e4ef, 160, 620);

  const root = new THREE.Group();
  root.name = 'park';
  const sky = buildSky();
  root.add(sky);
  const clouds = buildClouds(cloudTexture);
  root.add(clouds);
  root.add(buildSkyline());

  const sun = new THREE.DirectionalLight(0xfff1d8, 2.9);
  sun.position.set(62, 86, 46);
  sun.target.position.set(0, 0, 2);
  sun.castShadow = true;
  sun.shadow.mapSize.set(2048, 2048);
  sun.shadow.camera.left = -68;
  sun.shadow.camera.right = 68;
  sun.shadow.camera.top = 68;
  sun.shadow.camera.bottom = -68;
  sun.shadow.camera.near = 20;
  sun.shadow.camera.far = 240;
  sun.shadow.bias = -0.00035;
  sun.shadow.normalBias = 0.045;
  sun.shadow.camera.updateProjectionMatrix();
  root.add(sun);
  root.add(sun.target);
  root.add(new THREE.HemisphereLight(0xb7d5f0, 0x8b8072, 0.9));

  /* ground */
  const ground = new THREE.Mesh(buildTerrainGeometry(), mats.ground);
  ground.name = 'terrain';
  ground.castShadow = true;
  ground.receiveShadow = true;
  root.add(ground);

  // asphalt aprons around the walls (kept out of the bowl's footprint)
  const T = WALL.thickness;
  const x0 = BOUNDS.minX - T;
  const x1 = BOUNDS.maxX + T;
  const z0 = BOUNDS.minZ - T;
  const z1 = BOUNDS.maxZ + T;
  const outer = 420;
  const apronY = -0.08;
  const apronGeos = [
    boxGeo(outer * 2, 0.08, outer + z0, 0, apronY, (z0 - outer) / 2),
    boxGeo(outer * 2, 0.08, outer - z1, 0, apronY, (z1 + outer) / 2),
    boxGeo(outer + x0, 0.08, z1 - z0, (x0 - outer) / 2, apronY, (z0 + z1) / 2),
    boxGeo(outer - x1, 0.08, z1 - z0, (x1 + outer) / 2, apronY, (z0 + z1) / 2),
  ];
  const apron = new THREE.Mesh(mergeGeometries(apronGeos), mats.asphalt);
  apron.receiveShadow = true;
  root.add(apron);

  /* walls and fence */
  const walls = new THREE.Mesh(buildWallGeometry(), mats.wall);
  walls.castShadow = true;
  walls.receiveShadow = true;
  root.add(walls);

  const fence = buildFence(mats);
  fence.barMesh.castShadow = false;
  fence.postMesh.castShadow = true;
  root.add(fence.barMesh, fence.postMesh);
  if (fence.railMesh) {
    fence.railMesh.castShadow = true;
    root.add(fence.railMesh);
  }

  /* graffiti on the backstop and on the side walls */
  const backPanel = new THREE.PlaneGeometry(27, 1.95);
  for (let i = 0; i < 3; i++) {
    const panel = new THREE.Mesh(backPanel, graffitiMats[i]);
    panel.position.set(-30 + i * 30, QP.height + 1.2, BOUNDS.minZ + 0.02);
    panel.receiveShadow = true;
    root.add(panel);
  }
  const sidePanel = new THREE.PlaneGeometry(22, 0.92);
  const east = new THREE.Mesh(sidePanel, graffitiMats[1]);
  east.position.set(BOUNDS.maxX - 0.02, 0.6, 12);
  east.rotation.y = -Math.PI / 2;
  root.add(east);
  const westPanel = new THREE.Mesh(new THREE.PlaneGeometry(18, 0.92), graffitiMats[2]);
  westPanel.position.set(BOUNDS.minX + 0.02, 0.6, -14);
  westPanel.rotation.y = Math.PI / 2;
  root.add(westPanel);

  /* ledges, rails, props */
  const ledgeBody = new THREE.Mesh(buildLedges(), mats.ledge);
  ledgeBody.castShadow = true;
  ledgeBody.receiveShadow = true;
  root.add(ledgeBody);

  const caps = new THREE.Mesh(buildCapGeometry(), mats.ledge);
  caps.castShadow = true;
  caps.receiveShadow = true;
  root.add(caps);

  const rails = buildRailVisual();
  const railMesh = new THREE.Mesh(rails.railMesh, mats.metal);
  railMesh.castShadow = true;
  railMesh.receiveShadow = true;
  root.add(railMesh);
  const jointMesh = new THREE.Mesh(rails.jointMesh, mats.metal);
  jointMesh.castShadow = true;
  root.add(jointMesh);

  root.add(buildPlanters(mats));
  root.add(buildLamps(mats));
  root.add(buildMarkings(mats));

  function update(dt) {
    clouds.rotation.y += dt * 0.0022;
  }

  return { root, update };
}
