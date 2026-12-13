import './ui.css';
import { COMBO_WINDOW } from './scoring.js';

/**
 * UI/SCORING OWNER: DOM HUD + overlays. Owns src/ui/ui.css.
 *
 * createHUD({ bus, scoring, root }) -> HUD   (root = #ui element)
 *
 * HUD = {
 *   showStart(onStart): void,            // title + controls + START, onStart() on click
 *   hideStart(): void,
 *   showResults(snapshot, onRestart): void,
 *   hideResults(): void,
 *   update(dt, snapshot, skaterState): void,  // called every frame
 *   destroy(): void,
 * }
 *
 * Show at least: total score, session timer, live combo (points + multiplier +
 * trick names), balance meter while grinding/manual, trick-name popups, and
 * speed. Overlays: start (title, how to play, flick map) and results (score,
 * best combo, tricks landed, bails, restart).
 *
 * Listen on the bus for 'trick', 'hold:start', 'hold:end', 'bail',
 * 'combo:bank', 'combo:lost', 'session:start', 'session:end'.
 *
 * --- implementation notes ---
 *  - update() is allocation-light and only touches the DOM when a displayed
 *    value actually changes: every text node goes through a setter that caches
 *    its last string, classes go through a toggler that caches its last state,
 *    and the combo decay bar / balance needle move with transforms only.
 *  - Trick names come from the bus events (the snapshot only carries numbers),
 *    so chips and popups are added on events and cleared on bank/lose.
 *  - Everything is built here and appended to `root`; every DOM write is
 *    guarded, so a missing element can never throw from update().
 */

const NOOP = () => {};

function stubHUD() {
  return {
    showStart: NOOP,
    hideStart: NOOP,
    showResults: NOOP,
    hideResults: NOOP,
    update: NOOP,
    destroy: NOOP,
  };
}

/* ------------------------------------------------------------------ helpers */

function h(tag, className, text) {
  const node = document.createElement(tag);
  if (className) node.className = className;
  if (text != null) node.textContent = text;
  return node;
}

function clamp(value, lo, hi) {
  return value < lo ? lo : value > hi ? hi : value;
}

function upper(value) {
  return String(value == null ? '' : value).toUpperCase();
}

function formatInt(value) {
  const n = Math.round(Number(value) || 0);
  const sign = n < 0 ? '-' : '';
  return sign + String(Math.abs(n)).replace(/\B(?=(\d{3})+(?!\d))/g, ',');
}

function formatClock(seconds) {
  const total = Math.max(0, Math.ceil(Number(seconds) || 0));
  const m = Math.floor(total / 60);
  const s = total % 60;
  return m + ':' + (s < 10 ? '0' + s : String(s));
}

function formatMultiplier(value) {
  const n = Number.isFinite(Number(value)) ? Number(value) : 1;
  return 'x' + n.toFixed(1);
}

/** Text setter that only writes when the string changes. */
function textSetter(node) {
  let last = null;
  return (value) => {
    if (!node) return;
    const str = String(value);
    if (str === last) return;
    last = str;
    node.textContent = str;
  };
}

/** Class toggler that only writes when the state changes. */
function classToggler(node, name) {
  let last = null;
  return (on) => {
    const next = !!on;
    if (!node || next === last) return;
    last = next;
    node.classList.toggle(name, next);
  };
}

/* -------------------------------------------------------------------- HUD */

export function createHUD({ bus, scoring, root } = {}) {
  if (typeof document === 'undefined') return stubHUD();
  const doc = document;

  const host =
    root && root.appendChild
      ? root
      : doc.getElementById('ui') || doc.createElement('div');

  const shell = h('div', 'hud');

  /* ---------------------------------------------------------- score + timer */

  const left = h('div', 'hud-left');

  const scoreBox = h('div', 'hud-panel hud-score');
  scoreBox.appendChild(h('div', 'hud-label', 'TOTAL SCORE'));
  const scoreValue = h('div', 'hud-score-value', '0');
  scoreBox.appendChild(scoreValue);

  const timerBox = h('div', 'hud-panel hud-timer');
  timerBox.appendChild(h('span', 'hud-timer-label', 'SESSION'));
  const timerValue = h('span', 'hud-timer-value', '2:00');
  timerBox.appendChild(timerValue);

  left.append(scoreBox, timerBox);

  /* ----------------------------------------------------------- combo panel */

  const comboBox = h('div', 'hud-panel hud-combo');
  comboBox.setAttribute('aria-hidden', 'true');

  const comboHead = h('div', 'hud-combo-head');
  const comboLabel = h('span', 'hud-combo-label', 'COMBO');
  const comboMult = h('span', 'hud-combo-mult', 'x1.0');
  comboHead.append(comboLabel, comboMult);

  const comboPoints = h('div', 'hud-combo-points', '0');
  const chips = h('div', 'hud-combo-chips');

  const comboBar = h('div', 'hud-combo-bar');
  const comboBarFill = h('div', 'hud-combo-bar-fill');
  comboBar.appendChild(comboBarFill);

  comboBox.append(comboHead, comboPoints, chips, comboBar);

  /* ------------------------------------------------- popups + center flashes */

  const center = h('div', 'hud-center');
  const popups = h('div', 'hud-popups');
  const flashBanked = h('div', 'hud-flash hud-flash--banked', 'BANKED');
  const flashBailed = h('div', 'hud-flash hud-flash--bailed', 'BAILED');
  center.append(popups, flashBanked, flashBailed);

  /* ------------------------------------------------------------- balance */

  const balanceBox = h('div', 'hud-panel hud-balance');
  balanceBox.setAttribute('aria-hidden', 'true');
  balanceBox.appendChild(h('span', 'hud-balance-label', 'BALANCE'));
  const balanceTrack = h('div', 'hud-balance-track');
  balanceTrack.appendChild(h('span', 'hud-balance-tick'));
  const balanceNeedle = h('div', 'hud-balance-needle');
  balanceNeedle.appendChild(h('span', 'hud-balance-mark'));
  balanceTrack.appendChild(balanceNeedle);
  const balanceHint = h('span', 'hud-balance-hint', 'HOLD THE LINE');
  balanceBox.append(balanceTrack, balanceHint);

  /* --------------------------------------------------------------- speed */

  const speedBox = h('div', 'hud-speed');
  const speedValue = h('span', 'hud-speed-value', '0.0');
  speedBox.append(speedValue, h('span', 'hud-speed-unit', 'm/s'));

  shell.append(left, comboBox, speedBox, balanceBox, center);

  /* ------------------------------------------------------ start overlay */

  const startOverlay = h('div', 'overlay overlay--start');
  startOverlay.setAttribute('aria-hidden', 'true');

  const startCard = h('div', 'overlay-card start-card');

  const brand = h('div', 'brand');
  brand.append('SKATE', h('sup', 'brand-sup', '3'));
  startCard.append(brand, h('div', 'brand-sub', 'A PARK SESSION'));

  const startBtn = h('button', 'btn btn-primary btn-start', 'START');
  startBtn.type = 'button';
  const startRow = h('div', 'start-row');
  startRow.appendChild(startBtn);
  startCard.appendChild(startRow);

  /* controls card */
  const controlsCard = h('div', 'controls-card');
  controlsCard.appendChild(h('h3', 'controls-title', 'CONTROLS'));

  const controlsCols = h('div', 'controls-cols');

  const keyList = h('ul', 'controls-list');
  const keyRows = [
    ['W / \u2191', 'push'],
    ['S / \u2193', 'brake'],
    ['A D / \u2190 \u2192', 'steer'],
    ['Space', 'ollie'],
    ['R', 'respawn'],
    ['Right mouse \u2191 (hold)', 'nose manual'],
    ['Right mouse \u2193 (hold)', 'manual'],
    ['M (hold)', 'manual'],
    ['Left mouse in air (hold)', 'grab'],
    ['Near a rail (ollie)', 'auto-grind'],
  ];
  for (const [key, action] of keyRows) {
    const li = h('li', 'controls-row');
    li.append(h('span', 'controls-key', key), h('span', 'controls-action', action));
    keyList.appendChild(li);
  }

  const flickCol = h('div', 'flick-col');
  flickCol.appendChild(h('h4', 'flick-title', 'TRICK STICK \u2014 RIGHT MOUSE FLICK'));
  const flickMap = h('div', 'flick-map');
  const flicks = [
    ['\u2191', 'ollie'],
    ['\u2193', 'pop shove-it'],
    ['\u2190', 'kickflip'],
    ['\u2192', 'heelflip'],
    ['\u2196', 'varial kickflip'],
    ['\u2197', 'hardflip'],
    ['\u2199', '360 flip'],
    ['\u2198', 'laser flip'],
    ['\u2190 fast', 'double kickflip'],
    ['\u2192 fast', 'double heelflip'],
  ];
  for (const [dir, name] of flicks) {
    const cell = h('div', 'flick');
    cell.append(h('span', 'flick-dir', dir), h('span', 'flick-name', name));
    flickMap.appendChild(cell);
  }
  flickCol.appendChild(flickMap);

  controlsCols.append(keyList, flickCol);
  controlsCard.appendChild(controlsCols);
  startCard.appendChild(controlsCard);

  startCard.appendChild(
    h(
      'p',
      'note',
      'One 120-second session. Link tricks inside the combo window to build your multiplier (up to x8) \u2014 it banks when you roll out clean. Bail, and the combo is gone.'
    )
  );

  startOverlay.appendChild(startCard);

  /* ---------------------------------------------------- results overlay */

  const resultsOverlay = h('div', 'overlay overlay--results');
  resultsOverlay.setAttribute('aria-hidden', 'true');

  const resultsCard = h('div', 'overlay-card results-card');
  resultsCard.appendChild(h('div', 'results-label', 'FINAL SCORE'));
  const resultsScore = h('div', 'results-score', '0');
  resultsCard.appendChild(resultsScore);

  const resultsStats = h('dl', 'results-stats');
  const statBest = h('dd', 'results-stat-value', '0');
  const statLanded = h('dd', 'results-stat-value', '0');
  const statBailed = h('dd', 'results-stat-value', '0');
  const statRows = [
    ['BEST COMBO', statBest],
    ['TRICKS LANDED', statLanded],
    ['BAILS', statBailed],
  ];
  for (const [label, valueEl] of statRows) {
    const row = h('div', 'results-stat');
    row.append(h('dt', 'results-stat-label', label), valueEl);
    resultsStats.appendChild(row);
  }
  resultsCard.appendChild(resultsStats);

  const restartBtn = h('button', 'btn btn-primary btn-restart', 'RESTART SESSION');
  restartBtn.type = 'button';
  const restartRow = h('div', 'results-row');
  restartRow.appendChild(restartBtn);
  resultsCard.appendChild(restartRow);

  resultsOverlay.appendChild(resultsCard);

  shell.append(startOverlay, resultsOverlay);
  host.appendChild(shell);

  /* ---------------------------------------------------------- text setters */

  const setScoreText = textSetter(scoreValue);
  const setTimerText = textSetter(timerValue);
  const setComboPoints = textSetter(comboPoints);
  const setComboMult = textSetter(comboMult);
  const setSpeedText = textSetter(speedValue);
  const setBankedText = textSetter(flashBanked);
  const setResultsScore = textSetter(resultsScore);
  const setStatBest = textSetter(statBest);
  const setStatLanded = textSetter(statLanded);
  const setStatBailed = textSetter(statBailed);

  const setComboOn = classToggler(comboBox, 'is-on');
  const setTimerLow = classToggler(timerValue, 'is-low');
  const setBalanceOn = classToggler(balanceBox, 'is-on');
  const setBalanceDanger = classToggler(balanceTrack, 'is-danger');
  const setBankedOn = classToggler(flashBanked, 'is-on');
  const setBailedOn = classToggler(flashBailed, 'is-on');
  const setStartOn = classToggler(startOverlay, 'is-on');
  const setResultsOn = classToggler(resultsOverlay, 'is-on');

  /* --------------------------------------------------------------- state */

  let shownScore = 0;
  let timerLow = false;
  let comboOn = false;
  let barShown = -1;
  let balancePct = -1;
  let balanceDanger = false;
  let speedShown = null;

  /** live popups: { el, age, life } */
  const livePopups = [];
  let bankedFade = Infinity;
  let bailedFade = Infinity;

  let startArmed = false;
  let startHandler = null;
  let restartArmed = false;
  let restartHandler = null;

  const openHolds = new Set();
  // False between 'session:end' and the next 'session:start': a skater still
  // rolling on the results screen must not chip the finished session's HUD.
  let sessionLive = false;
  const unsubscribers = [];

  /* --------------------------------------------------------- popups/misc */

  function removePopup(item) {
    if (item.el && item.el.parentNode) item.el.parentNode.removeChild(item.el);
  }

  function pushPopup(name, kind) {
    if (!popups) return;
    const node = h('div', 'hud-popup hud-popup--' + kind, name);
    popups.appendChild(node);
    livePopups.push({ el: node, age: 0, life: 1.35 });
    while (livePopups.length > 3) removePopup(livePopups.shift());
  }

  function clearPopups() {
    while (livePopups.length) removePopup(livePopups.pop());
  }

  function addChip(name) {
    if (!chips) return;
    chips.appendChild(h('span', 'chip', name));
    while (chips.childElementCount > 6) chips.removeChild(chips.firstElementChild);
  }

  function clearChips() {
    if (!chips) return;
    chips.replaceChildren();
  }

  function showBanked(points) {
    bailedFade = Infinity;
    setBailedOn(false);
    setBankedText('BANKED +' + formatInt(points));
    bankedFade = 0;
    setBankedOn(true);
  }

  function showBailed() {
    bankedFade = Infinity;
    setBankedOn(false);
    bailedFade = 0;
    setBailedOn(true);
  }

  function resetDisplays() {
    shownScore = 0;
    setScoreText('0');
    timerLow = false;
    setTimerLow(false);
    speedShown = null;
    balancePct = -1;
    balanceDanger = false;
    if (balanceNeedle) balanceNeedle.style.transform = 'translateX(0%)';
    barShown = -1;
    comboOn = false;
    setComboOn(false);
    comboBox.setAttribute('aria-hidden', 'true');
    setComboPoints('0');
    setComboMult(formatMultiplier(1));
    if (comboBarFill) comboBarFill.style.transform = 'scaleX(0)';
    clearChips();
    clearPopups();
    bankedFade = Infinity;
    bailedFade = Infinity;
    setBankedOn(false);
    setBailedOn(false);
    setBalanceOn(false);
    setBalanceDanger(false);
    openHolds.clear();
  }

  /* --------------------------------------------------------------- events */

  function listen(type, fn) {
    if (!bus || typeof bus.on !== 'function') return;
    const off = bus.on(type, fn);
    if (typeof off === 'function') unsubscribers.push(off);
  }

  listen('trick', (payload) => {
    const name = upper(payload && payload.name) || 'TRICK';
    addChip(name);
    pushPopup(name, 'trick');
  });

  listen('hold:start', (payload) => {
    const id = (payload && (payload.id || payload.name)) || 'hold';
    openHolds.add(id);
    const name = upper(payload && payload.name) || 'GRIND';
    addChip(name);
    pushPopup(name, 'hold');
  });

  listen('hold:end', (payload) => {
    if (!sessionLive) {
      openHolds.clear();
      return;
    }
    const id = (payload && (payload.id || payload.name)) || 'hold';
    if (openHolds.delete(id)) return;
    // Safety: a skater that only reports the end still gets its chip/popup.
    const name = upper(payload && payload.name);
    if (!name) return;
    addChip(name);
    pushPopup(name, 'hold');
  });

  listen('bail', () => {
    openHolds.clear();
    if (!sessionLive) return;
    showBailed();
  });

  listen('combo:bank', (payload) => {
    showBanked(payload && payload.points != null ? payload.points : 0);
    clearChips();
    openHolds.clear();
  });

  listen('combo:lost', () => {
    clearChips();
    openHolds.clear();
  });

  listen('session:start', () => {
    sessionLive = true;
    resetDisplays();
    setTimerLow(false);
  });

  listen('session:end', () => {
    sessionLive = false;
    openHolds.clear();
  });

  /* ------------------------------------------------------------- overlays */

  function triggerStart() {
    if (!startArmed) return;
    startArmed = false;
    const fn = startHandler;
    startHandler = null;
    if (typeof fn === 'function') fn();
  }

  function triggerRestart() {
    if (!restartArmed) return;
    restartArmed = false;
    const fn = restartHandler;
    restartHandler = null;
    if (typeof fn === 'function') fn();
  }

  const onStartBtnClick = (event) => {
    if (event && event.preventDefault) event.preventDefault();
    triggerStart();
  };

  const onRestartBtnClick = (event) => {
    if (event && event.preventDefault) event.preventDefault();
    triggerRestart();
  };

  const onKeyDown = (event) => {
    if (!startArmed && !restartArmed) return;
    const code = event.code;
    if (code !== 'Space' && code !== 'Enter' && code !== 'NumpadEnter') return;
    if (event.preventDefault) event.preventDefault();
    // The start/restart key must not also reach the game input: input is
    // enabled by the same keypress, and it would read the press as an ollie.
    if (event.stopPropagation) event.stopPropagation();
    if (startArmed) triggerStart();
    else triggerRestart();
  };

  startBtn.addEventListener('click', onStartBtnClick);
  restartBtn.addEventListener('click', onRestartBtnClick);
  doc.addEventListener('keydown', onKeyDown);

  function showStart(onStart) {
    startHandler = typeof onStart === 'function' ? onStart : null;
    startArmed = true;
    setStartOn(true);
    startOverlay.setAttribute('aria-hidden', 'false');
    setResultsOn(false);
    resultsOverlay.setAttribute('aria-hidden', 'true');
    restartArmed = false;
    restartHandler = null;
  }

  function hideStart() {
    startArmed = false;
    startHandler = null;
    setStartOn(false);
    startOverlay.setAttribute('aria-hidden', 'true');
  }

  function showResults(snapshot, onRestart) {
    const s = snapshot || {};
    setResultsScore(formatInt(s.score || 0));
    setStatBest(formatInt(s.bestCombo || 0));
    setStatLanded(String(Math.round(Number(s.landed) || 0)));
    setStatBailed(String(Math.round(Number(s.bailed) || 0)));
    restartHandler = typeof onRestart === 'function' ? onRestart : null;
    restartArmed = true;
    setResultsOn(true);
    resultsOverlay.setAttribute('aria-hidden', 'false');
    setStartOn(false);
    startOverlay.setAttribute('aria-hidden', 'true');
    startArmed = false;
  }

  function hideResults() {
    restartArmed = false;
    restartHandler = null;
    setResultsOn(false);
    resultsOverlay.setAttribute('aria-hidden', 'true');
  }

  /* --------------------------------------------------------------- update */

  function updateScore(step, snapshot) {
    const target = Math.max(0, Number(snapshot.score) || 0);
    if (shownScore === target) return;
    const diff = target - shownScore;
    if (step <= 0 || Math.abs(diff) < 1) {
      shownScore = target;
    } else {
      shownScore += diff * Math.min(1, step * 9);
    }
    setScoreText(formatInt(shownScore));
  }

  function updateTimer(snapshot) {
    const left = Math.max(0, Number(snapshot.timeLeft) || 0);
    setTimerText(formatClock(left));
    const low = left > 0 && left < 15;
    if (low !== timerLow) {
      timerLow = low;
      setTimerLow(low);
    }
  }

  function updateCombo(snapshot) {
    const combo = snapshot.combo || null;
    const on = !!(combo && combo.active);
    if (on !== comboOn) {
      comboOn = on;
      setComboOn(on);
      comboBox.setAttribute('aria-hidden', on ? 'false' : 'true');
      if (!on) {
        barShown = -1;
        if (comboBarFill) comboBarFill.style.transform = 'scaleX(0)';
        clearChips();
      }
    }
    if (!on) return;

    setComboPoints(formatInt(combo.points || 0));
    setComboMult(formatMultiplier(combo.multiplier));

    const window01 =
      COMBO_WINDOW > 0 ? clamp((Number(combo.timeLeft) || 0) / COMBO_WINDOW, 0, 1) : 0;
    const quantised = Math.round(window01 * 100) / 100;
    if (quantised !== barShown) {
      barShown = quantised;
      if (comboBarFill) comboBarFill.style.transform = 'scaleX(' + quantised + ')';
    }
  }

  function updateSpeed(skaterState) {
    const speed = Math.max(0, Number(skaterState.speed) || 0);
    const text = speed.toFixed(1);
    if (text === speedShown) return;
    speedShown = text;
    setSpeedText(text);
  }

  function updateBalance(skaterState) {
    const on = !!(skaterState.grinding || skaterState.manual);
    setBalanceOn(on);
    if (!on) {
      if (balancePct !== -1) {
        balancePct = -1;
        if (balanceNeedle) balanceNeedle.style.transform = 'translateX(0%)';
      }
      if (balanceDanger) {
        balanceDanger = false;
        setBalanceDanger(false);
      }
      return;
    }
    const b =
      typeof skaterState.balance === 'number' && Number.isFinite(skaterState.balance)
        ? clamp(skaterState.balance, -1, 1)
        : 0;
    const pct = Math.round(b * 50); // -50..50, percent of the track
    if (pct !== balancePct) {
      balancePct = pct;
      if (balanceNeedle) balanceNeedle.style.transform = 'translateX(' + pct + '%)';
    }
    const danger = Math.abs(b) > 0.82;
    if (danger !== balanceDanger) {
      balanceDanger = danger;
      setBalanceDanger(danger);
    }
  }

  function updateFades(step) {
    if (bankedFade !== Infinity) {
      bankedFade += step;
      if (bankedFade >= 1.35) {
        bankedFade = Infinity;
        setBankedOn(false);
      }
    }
    if (bailedFade !== Infinity) {
      bailedFade += step;
      if (bailedFade >= 1.1) {
        bailedFade = Infinity;
        setBailedOn(false);
      }
    }
    for (let i = livePopups.length - 1; i >= 0; i--) {
      const item = livePopups[i];
      item.age += step;
      if (item.age >= item.life) {
        removePopup(item);
        livePopups.splice(i, 1);
      }
    }
  }

  function update(dt, snapshot, skaterState) {
    const raw = Number(dt);
    const step = raw > 0 ? Math.min(raw, 0.1) : 0;
    const snap = snapshot || {};
    const skater = skaterState || {};

    updateScore(step, snap);
    updateTimer(snap);
    updateCombo(snap);
    updateSpeed(skater);
    updateBalance(skater);
    updateFades(step);
  }

  /* -------------------------------------------------------------- destroy */

  function destroy() {
    doc.removeEventListener('keydown', onKeyDown);
    startBtn.removeEventListener('click', onStartBtnClick);
    restartBtn.removeEventListener('click', onRestartBtnClick);
    for (const off of unsubscribers) {
      try {
        off();
      } catch (err) {
        console.error('[hud] unsubscribe failed', err);
      }
    }
    unsubscribers.length = 0;
    clearPopups();
    openHolds.clear();
    if (shell.parentNode) shell.parentNode.removeChild(shell);
  }

  return { showStart, hideStart, showResults, hideResults, update, destroy };
}
