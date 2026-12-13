import * as THREE from 'three';
import './style.css';
import { CONFIG } from './core/config.js';
import { createBus } from './core/events.js';
import { createInput } from './core/input.js';
import { buildPark } from './world/park.js';
import { createSkater } from './skater/skater.js';
import { createScoring } from './ui/scoring.js';
import { createHUD } from './ui/hud.js';

const app = document.getElementById('app');
const uiRoot = document.getElementById('ui');

/* ------------------------------------------------------------------ renderer */

const renderer = new THREE.WebGLRenderer({
  antialias: true,
  powerPreference: 'high-performance',
});
renderer.setPixelRatio(Math.min(window.devicePixelRatio || 1, CONFIG.maxPixelRatio));
renderer.setSize(window.innerWidth, window.innerHeight);
renderer.shadowMap.enabled = true;
renderer.shadowMap.type = THREE.PCFShadowMap;
renderer.toneMapping = THREE.ACESFilmicToneMapping;
renderer.toneMappingExposure = 1.05;
renderer.domElement.id = 'game-canvas';
renderer.domElement.tabIndex = 0;
app.appendChild(renderer.domElement);

const scene = new THREE.Scene();
const camera = new THREE.PerspectiveCamera(
  CONFIG.cameraFov,
  window.innerWidth / window.innerHeight,
  0.08,
  700
);
camera.position.set(0, 6, 14);

/* --------------------------------------------------------------------- world */

const bus = createBus();
const input = createInput(renderer.domElement);
const park = buildPark(scene, bus);
const skater = createSkater({ scene, park, bus, camera, input });
const scoring = createScoring(bus, { sessionSeconds: CONFIG.sessionSeconds });
const hud = createHUD({ bus, scoring, root: uiRoot });

input.enabled = false;

/* -------------------------------------------------------------------- session */

let running = false;

function startSession() {
  skater.reset(park.spawn.position, park.spawn.yaw);
  input.enabled = true;
  running = true;
  hud.hideStart();
  hud.hideResults();
  scoring.start();
}

bus.on('session:end', (snapshot) => {
  running = false;
  input.enabled = false;
  hud.showResults(snapshot, startSession);
});

/* ----------------------------------------------------------------------- loop */

let lastTime = performance.now();
let firstFrame = true;

function frame(now = performance.now()) {
  requestAnimationFrame(frame);
  const dt = Math.min(Math.max((now - lastTime) / 1000, 0), 1 / 30);
  lastTime = now;

  skater.update(dt);
  if (running) {
    scoring.update(dt, skater.getState());
  }
  park.update(dt);

  hud.update(dt, scoring.getSnapshot(), skater.getState());
  renderer.render(scene, camera);
  input.endFrame();

  if (firstFrame) {
    firstFrame = false;
    const loading = document.getElementById('loading');
    if (loading) {
      loading.classList.add('gone');
      setTimeout(() => loading.remove(), 600);
    }
    hud.showStart(startSession);
  }
}

/* --------------------------------------------------------------------- resize */

window.addEventListener('resize', () => {
  camera.aspect = window.innerWidth / window.innerHeight;
  camera.updateProjectionMatrix();
  renderer.setPixelRatio(Math.min(window.devicePixelRatio || 1, CONFIG.maxPixelRatio));
  renderer.setSize(window.innerWidth, window.innerHeight);
});

/* ---------------------------------------------------------------------- debug */

window.__skate = { THREE, scene, camera, renderer, bus, input, park, skater, scoring, hud, startSession };

frame();
