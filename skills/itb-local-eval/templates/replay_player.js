(function () {
  'use strict';

  function byId(id) { return document.getElementById(id); }
  function isObj(value) { return value !== null && typeof value === 'object' && !Array.isArray(value); }
  function asList(value) { return Array.isArray(value) ? value : []; }
  function txt(value) { return typeof value === 'string' ? value : ''; }
  function hasValue(value) { return value !== null && value !== undefined && value !== ''; }
  function num(value) { return typeof value === 'number' && isFinite(value) ? value : null; }
  function isInt(value) { return typeof value === 'number' && isFinite(value) && Math.floor(value) === value; }
  function lookup(map, key) { return Object.prototype.hasOwnProperty.call(map, key) ? map[key] : undefined; }
  function clear(node) { while (node && node.firstChild) node.removeChild(node.firstChild); }
  function el(tag, className, text) {
    var node = document.createElement(tag);
    if (className) node.className = className;
    if (text !== undefined && text !== null) node.textContent = String(text);
    return node;
  }
  function preview(value, limit) {
    var text = txt(value).replace(/\s+/g, ' ').trim();
    if (limit === undefined) limit = 96;
    if (text.length <= limit) return text;
    return text.slice(0, Math.max(1, limit - 1)).replace(/\s+$/, '') + '…';
  }
  function cullHiddenVoxels(assets) {
    Object.keys(assets).forEach(function (key) {
      var data = assets[key];
      if (!isObj(data) || !Array.isArray(data.voxels)) return;
      var index = {};
      data.voxels.forEach(function (v) { if (Array.isArray(v) && v.length >= 3) index[v[0] + ',' + v[1] + ',' + v[2]] = true; });
      data.voxels = data.voxels.filter(function (v) {
        if (!Array.isArray(v) || v.length < 3) return false;
        var x = v[0], y = v[1], z = v[2];
        return !(index[(x + 1) + ',' + y + ',' + z] && index[(x - 1) + ',' + y + ',' + z] && index[x + ',' + (y + 1) + ',' + z] && index[x + ',' + (y - 1) + ',' + z] && index[x + ',' + y + ',' + (z + 1)] && index[x + ',' + y + ',' + (z - 1)]);
      });
    });
  }
  function parseJsonScript(id) {
    var node = byId(id);
    if (!node) return null;
    try { return JSON.parse(node.textContent); } catch (error) { return null; }
  }
  function coord(value) {
    if (!isObj(value)) return null;
    var x = value.x, y = value.y;
    if (isInt(x) && isInt(y)) return { x: x, y: y };
    return null;
  }
  function coordEq(a, b) { return !!a && !!b && a.x === b.x && a.y === b.y; }
  function coordText(value) {
    var c = coord(value);
    return c ? '(' + c.x + ',' + c.y + ')' : '—';
  }
  var WEAPON_INFO = {
    punch: { label: 'Punch' },
    cannon: { label: 'Cannon' },
    artillery: { label: 'Artillery' },
    grapple: { label: 'Grapple' },
    swap: { label: 'Swap' },
    laser: { label: 'Laser' },
    smoke_pulse: { label: 'SmokePulse' }
  };
  var ENEMY_KIND_INFO = {
    melee_bug: { label: 'Melee Bug' },
    spitter: { label: 'Spitter' },
    artillery_bug: { label: 'Artillery Bug' },
    webber: { label: 'Webber' }
  };
  var TERRAIN_INFO = {
    plain: { char: 'P', label: 'Plain' },
    building: { char: 'B', label: 'Building' },
    water: { char: 'W', label: 'Water' },
    mountain: { char: 'M', label: 'Mountain' },
    forest: { char: 'F', label: 'Forest' },
    cracked: { char: 'R', label: 'Cracked' },
    cracked_mountain: { char: 'C', label: 'CrackedMountain' },
    chasm: { char: 'H', label: 'Chasm' }
  };
  function snakeKey(value) {
    return txt(value).trim().replace(/([a-z0-9])([A-Z])/g, '$1_$2').replace(/[-\s]+/g, '_').toLowerCase();
  }
  function normalizeWeaponKey(value) {
    var key = snakeKey(value);
    if (key === 'smokepulse' || key === 'smoke_pulse' || key === 'smoke_pulse_') return 'smoke_pulse';
    return key;
  }
  function effectiveWeapon(unit) {
    if (!isObj(unit)) return '';
    if (typeof unit.weapon === 'string' && unit.weapon.trim()) return normalizeWeaponKey(unit.weapon);
    var kind = txt(unit.kind).toLowerCase();
    if (kind === 'mech_a') return 'punch';
    if (kind === 'mech_b') return 'artillery';
    if (kind === 'mech_c') return 'cannon';
    return '';
  }
  function weaponLabel(value) {
    var key = normalizeWeaponKey(value);
    var info = lookup(WEAPON_INFO, key);
    return info ? info.label : (txt(value) || '');
  }
  function normalizeEnemyKind(value) {
    var key = snakeKey(value);
    if (key === 'meleebug') return 'melee_bug';
    if (key === 'artillerybug') return 'artillery_bug';
    return key;
  }
  function normalizeTerrainKey(value) {
    var key = snakeKey(value);
    if (key === 'crackedmountain') return 'cracked_mountain';
    if (lookup(TERRAIN_INFO, key)) return key;
    return 'plain';
  }
  function normalizeStatusKey(value) {
    var key = txt(value).trim().toUpperCase().replace(/\s+/g, '_');
    if (key === 'ONFIRE') key = 'ON_FIRE';
    return key;
  }
  function normalizeTraitKey(value) {
    var key = snakeKey(value);
    if (key === 'Flying' || key === 'flying') return 'flying';
    if (key === 'Armor' || key === 'armor') return 'armor';
    if (key === 'Leap' || key === 'leap') return 'leap';
    return key;
  }
  function toValueList(value) {
    var list = asList(value);
    if (list.length) return list;
    if (isObj(value)) return Object.keys(value).map(function (key) { return value[key]; }).filter(function (item) { return typeof item === 'string'; });
    if (typeof value === 'string' && value) return [value];
    return [];
  }
  function coordMapEntries(value) {
    var entries = [];
    if (Array.isArray(value)) {
      value.forEach(function (item) {
        if (!isObj(item)) return;
        var pos = coord(item.pos);
        if (!pos && isInt(item.x) && isInt(item.y)) pos = { x: item.x, y: item.y };
        if (!pos) return;
        var entryValue = item.statuses !== undefined ? item.statuses : (item.hp !== undefined ? item.hp : item.value);
        entries.push({ pos: pos, value: entryValue });
      });
      return entries;
    }
    if (!isObj(value)) return entries;
    Object.keys(value).forEach(function (key) {
      var matches = txt(key).match(/-?\d+/g);
      if (!matches || matches.length < 2) return;
      var x = parseInt(matches[0], 10);
      var y = parseInt(matches[1], 10);
      if (!isInt(x) || !isInt(y) || x < 0 || x >= 6 || y < 0 || y >= 6) return;
      entries.push({ pos: { x: x, y: y }, value: value[key] });
    });
    return entries;
  }
  function normalizeStatusList(value) {
    return toValueList(value).map(normalizeStatusKey).filter(function (item) { return item.length > 0; });
  }
  function normalizeTraitList(value) {
    return toValueList(value).map(normalizeTraitKey).filter(function (item) { return item.length > 0; });
  }
  function enemyKindLabel(unit) {
    var kind = normalizeEnemyKind(unit && unit.enemy_kind);
    var info = lookup(ENEMY_KIND_INFO, kind);
    if (info) return info.label;
    if (isObj(unit) && unit.side === 'enemy') {
      var intentKind = isObj(unit.intent) ? snakeKey(unit.intent.kind) : '';
      if (intentKind === 'artillery') return 'Artillery Bug';
      return intentKind === 'projectile' ? 'Projectile Bug' : 'Melee Bug';
    }
    return '';
  }
  function prettyJson(value) {
    try { return JSON.stringify(value, null, 2); } catch (error) { return String(value); }
  }
  function formatTime(ms) {
    if (typeof ms !== 'number' || !isFinite(ms)) return '';
    try {
      var date = new Date(ms);
      if (isNaN(date.getTime())) return '';
      return date.toISOString().replace('T', ' ').replace('Z', ' UTC');
    } catch (error) { return ''; }
  }
  function clamp(value, low, high) { return Math.max(low, Math.min(high, value)); }
  function wait(ms) { return new Promise(function (resolve) { setTimeout(resolve, ms); }); }
  function nextFrames(count) {
    return new Promise(function (resolve) {
      var left = Math.max(1, count || 1);
      function step() { left -= 1; if (left <= 0) resolve(); else requestAnimationFrame(step); }
      requestAnimationFrame(step);
    });
  }
  function setStatusPill(node, status) {
    if (!node) return;
    var key = txt(status).toUpperCase() || 'UNKNOWN';
    var tone = key === 'WIN' ? 'win' : (key === 'LOSE' || key === 'CIRCUIT_BROKEN') ? 'bad' : key === 'PLAYING' ? 'playing' : 'neutral';
    node.className = 'status-pill status-' + tone;
    node.textContent = key;
  }
  function tagClass(tag) {
    var map = { WATER_KILL: 'tag-water', FRIENDLY_FIRE: 'tag-fire', MULTI_SAVE: 'tag-save', BODY_BLOCK: 'tag-body', CHAIN_COMBO: 'tag-combo', CLEAN_HANDS: 'tag-clean', SPAWN_BLOCK: 'tag-spawn' };
    return lookup(map, tag) || '';
  }
  function renderTags(container, tags) {
    if (!container) return;
    clear(container);
    var list = asList(tags).filter(function (tag) { return typeof tag === 'string' && tag.length > 0; });
    list.forEach(function (tag) {
      var cls = tagClass(tag);
      container.appendChild(el('span', 'tag-chip' + (cls ? ' ' + cls : ''), tag));
    });
  }
  function streamLabel(stream) { return stream === 'engine' ? 'ENGINE' : stream === 'pi' ? 'MODEL' : stream === 'meta' ? 'META' : stream === 'summary' ? 'SUMMARY' : 'REPLAY'; }
  function hpPercent(hp, maxHp) {
    if (num(hp) === null || num(maxHp) === null || maxHp <= 0) return 0;
    return clamp(Math.round((hp / maxHp) * 100), 0, 100);
  }

  var initialPayload = parseJsonScript('replay-data');
  if (!isObj(initialPayload)) initialPayload = { schema_version: 1, title: 'ITB Replay', meta: {}, summary: {}, overview: {}, contexts: [], frames: [], boards: [] };
  var demoBundle = parseJsonScript('demo-data');
  if (!isObj(demoBundle)) demoBundle = { schema_version: 1, scenarios: [] };
  var demoScenarios = asList(demoBundle.scenarios).filter(function (item) { return isObj(item) && item.payload && item.id; });
  var ASSETS = parseJsonScript('voxel-assets');
  if (!isObj(ASSETS)) ASSETS = {};
  cullHiddenVoxels(ASSETS);
  var importOptionLabel = '';

  var stageWrap = byId('stage-wrap');
  var canvas = byId('three-canvas');
  var elTitle = byId('replay-title');
  var elScenarioSelect = byId('scenario-select');
  var elTeamColorSelect = byId('team-color-select');
  var elBtnSingle = byId('btn-mode-single');
  var elBtnQuad = byId('btn-mode-quad');
  var elBtnTimeline = byId('btn-timeline');
  var elBtnRecord = byId('btn-record');
  var elBtnSound = byId('btn-sound');
  var elInputJsonl = byId('jsonl-input');
  var elSingleHud = byId('single-hud');
  var elQuadOverlay = byId('quad-overlay');
  var elStageEmpty = byId('stage-empty');
  var elThoughtBubble = byId('thought-bubble');
  var elThoughtActor = byId('thought-actor');
  var elThoughtText = byId('thought-text');
  var elBadgeHost = byId('badge-toast-host');
  var elOpeningOverlay = byId('opening-overlay');
  var elOpeningStage = byId('opening-stage');
  var elOpeningLock = byId('opening-lock');
  var elOpeningCount = byId('opening-count');
  var elOpeningPlacements = byId('opening-placements');
  var elOpeningCaption = byId('opening-caption');
  var elNotify = byId('notify-banner');
  var elRecordingBadge = byId('recording-badge');
  var elDrawer = byId('detail-drawer');
  var elBtnDrawerClose = byId('btn-drawer-close');
  var elTabTimeline = byId('tab-timeline');
  var elTabDetails = byId('tab-details');
  var elTabBoard = byId('tab-board');
  var elPanelTimeline = byId('panel-timeline');
  var elPanelDetails = byId('panel-details');
  var elPanelBoard = byId('panel-board');
  var elTimelineList = byId('timeline-list');
  var elTimelineCount = byId('timeline-count');
  var elFrameDetails = byId('frame-details');
  var elBoardRoster = byId('board-roster');
  var elSlider = byId('timeline-slider');
  var elFrameLabel = byId('frame-label');
  var elBtnPlay = byId('btn-play');
  var elSpeedSelect = byId('speed-select');
    var elHudLevel = byId('hud-level');
    var elHudStatus = byId('hud-status');
    var elHudPhase = byId('hud-phase');
    var elHudGridHp = byId('hud-grid-hp');
  var elHudSims = byId('hud-sims');
  var elHudScore = byId('hud-score');
  var elHudTags = byId('hud-tags');
  var elHudModel = byId('hud-model');
  var elHudStepCount = byId('hud-step-count');
  var elHudSeq = byId('hud-seq');
  var elHudStep = byId('hud-step');
  var elHudCmd = byId('hud-cmd');
  var elHudDesc = byId('hud-desc');

  var replayPayload = initialPayload;
  var importedPayload = null;
  var activePayload = initialPayload;
  var frames = asList(initialPayload.frames).filter(isObj);
  var boards = asList(initialPayload.boards);
  var overview = isObj(initialPayload.overview) ? initialPayload.overview : {};
  var currentScenarioKey = 'current';
  var currentFrameIdx = 0;
  var viewMode = 'single';
  var isPlaying = false;
  var isRecording = false;
  var playbackSpeed = 1.0;
  var playAccumulator = 0;
  var soundEnabled = true;
  var hasAudioGesture = false;
  var currentThought = null;
  var timelineItems = [];
  var badgeTimer = null;
  var frameTimer = null;
  var lastPlan = null;
  var timeFrozen = false;
  var detailTab = 'timeline';
  var glFailed = false;
  var renderer = null;
  var sceneBoards = [];
  var quadBoardsReady = false;
  var SINGLE_CAMERA = { yaw: Math.PI / 4, elev: 0.66, dist: 20.4, zoom: 1.0 };
  var QUAD_PRESETS = [
    { name: '等距视角', yaw: Math.PI / 4, elev: 0.66, dist: 20.4, zoom: 1.0 },
    { name: '俯视视角', yaw: 0, elev: 1.5, dist: 20.4, zoom: 1.0 },
    { name: '正面视角', yaw: Math.PI / 2, elev: 0.5, dist: 20.4, zoom: 1.0 },
    { name: '侧面视角', yaw: 0, elev: 0.5, dist: 20.4, zoom: 1.0 }
  ];
  var quadYawOffset = 0;
  var singleCamera = { yaw: SINGLE_CAMERA.yaw, elev: SINGLE_CAMERA.elev, zoom: SINGLE_CAMERA.zoom };

  var ease = {
    outCubic: function (t) { return 1 - Math.pow(1 - t, 3); },
    inOutCubic: function (t) { return t < 0.5 ? 4 * t * t * t : 1 - Math.pow(-2 * t + 2, 3) / 2; },
    outExpo: function (t) { return t === 1 ? 1 : 1 - Math.pow(2, -10 * t); },
    outBack: function (t) { var c1 = 1.70158, c3 = c1 + 1; return 1 + c3 * Math.pow(t - 1, 3) + c1 * Math.pow(t - 1, 2); },
    clamp01: function (t) { return Math.max(0, Math.min(1, t)); },
    lerpAngle: function (a, b, t) {
      var diff = ((b - a + Math.PI) % (Math.PI * 2)) - Math.PI;
      if (diff < -Math.PI) diff += Math.PI * 2;
      return a + diff * t;
    }
  };

  var audioCtx = null;
  function ensureAudio() {
    if (!soundEnabled) return null;
    if (!audioCtx) {
      var AC = window.AudioContext || window.webkitAudioContext;
      if (AC) { try { audioCtx = new AC(); } catch (error) { audioCtx = null; } }
    }
    if (audioCtx && audioCtx.state === 'suspended') audioCtx.resume().catch(function () {});
    return audioCtx;
  }
  function playSfx(type) {
    if (!soundEnabled || !hasAudioGesture) return;
    var ctx = ensureAudio();
    if (!ctx) return;
    var now = ctx.currentTime;
    var osc = ctx.createOscillator();
    var gain = ctx.createGain();
    osc.connect(gain);
    gain.connect(ctx.destination);
    if (type === 'hop') {
      osc.type = 'triangle'; osc.frequency.setValueAtTime(220, now); osc.frequency.exponentialRampToValueAtTime(420, now + 0.08);
      gain.gain.setValueAtTime(0.08, now); gain.gain.exponentialRampToValueAtTime(0.001, now + 0.09); osc.start(now); osc.stop(now + 0.1);
    } else if (type === 'land') {
      osc.type = 'sine'; osc.frequency.setValueAtTime(140, now); osc.frequency.exponentialRampToValueAtTime(60, now + 0.06);
      gain.gain.setValueAtTime(0.09, now); gain.gain.exponentialRampToValueAtTime(0.001, now + 0.07); osc.start(now); osc.stop(now + 0.08);
    } else if (type === 'charge') {
      osc.type = 'sine'; osc.frequency.setValueAtTime(260, now); osc.frequency.exponentialRampToValueAtTime(560, now + 0.12);
      gain.gain.setValueAtTime(0.05, now); gain.gain.exponentialRampToValueAtTime(0.001, now + 0.13); osc.start(now); osc.stop(now + 0.14);
    } else if (type === 'punch') {
      osc.type = 'sawtooth'; osc.frequency.setValueAtTime(190, now); osc.frequency.exponentialRampToValueAtTime(42, now + 0.17);
      gain.gain.setValueAtTime(0.18, now); gain.gain.exponentialRampToValueAtTime(0.001, now + 0.19); osc.start(now); osc.stop(now + 0.2);
    } else if (type === 'bump') {
      osc.type = 'square'; osc.frequency.setValueAtTime(135, now); osc.frequency.exponentialRampToValueAtTime(38, now + 0.14);
      gain.gain.setValueAtTime(0.16, now); gain.gain.exponentialRampToValueAtTime(0.001, now + 0.16); osc.start(now); osc.stop(now + 0.17);
    } else if (type === 'mortar') {
      osc.type = 'square'; osc.frequency.setValueAtTime(290, now); osc.frequency.exponentialRampToValueAtTime(75, now + 0.22);
      gain.gain.setValueAtTime(0.11, now); gain.gain.exponentialRampToValueAtTime(0.001, now + 0.24); osc.start(now); osc.stop(now + 0.25);
    } else if (type === 'boom') {
      osc.type = 'sawtooth'; osc.frequency.setValueAtTime(120, now); osc.frequency.exponentialRampToValueAtTime(32, now + 0.26);
      gain.gain.setValueAtTime(0.17, now); gain.gain.exponentialRampToValueAtTime(0.001, now + 0.28); osc.start(now); osc.stop(now + 0.29);
    } else if (type === 'splash') {
      osc.type = 'sine'; osc.frequency.setValueAtTime(540, now); osc.frequency.exponentialRampToValueAtTime(160, now + 0.24);
      gain.gain.setValueAtTime(0.14, now); gain.gain.exponentialRampToValueAtTime(0.001, now + 0.26); osc.start(now); osc.stop(now + 0.27);
    } else if (type === 'win') {
      osc.disconnect(); gain.disconnect();
      [523.25, 659.25, 783.99, 1046.5].forEach(function (freq, idx) {
        var o = ctx.createOscillator();
        var g = ctx.createGain();
        o.type = 'triangle'; o.connect(g); g.connect(ctx.destination);
        o.frequency.setValueAtTime(freq, now + idx * 0.08);
        g.gain.setValueAtTime(0.09, now + idx * 0.08);
        g.gain.exponentialRampToValueAtTime(0.001, now + idx * 0.08 + 0.22);
        o.start(now + idx * 0.08); o.stop(now + idx * 0.08 + 0.24);
      });
      return;
    }
  }

  var DIR_INFO = {
    north: { dx: 0, dy: -1, yaw: Math.PI, label: '北', arrow: '↑' },
    east: { dx: 1, dy: 0, yaw: Math.PI / 2, label: '东', arrow: '→' },
    south: { dx: 0, dy: 1, yaw: 0, label: '南', arrow: '↓' },
    west: { dx: -1, dy: 0, yaw: -Math.PI / 2, label: '西', arrow: '←' }
  };
  function inBounds(x, y) { return isInt(x) && isInt(y) && x >= 0 && x < 6 && y >= 0 && y < 6; }
  function terrainAt(state, x, y) {
    if (!state || !Array.isArray(state.terrain)) return 'plain';
    var column = state.terrain[x];
    if (!Array.isArray(column)) return 'plain';
    return normalizeTerrainKey(column[y]);
  }
  function terrainChar(value) {
    var key = normalizeTerrainKey(value);
    var info = lookup(TERRAIN_INFO, key);
    return info ? info.char : 'P';
  }
  function terrainGridFromState(state) {
    var grid = [];
    for (var y = 0; y < 6; y++) {
      var row = [];
      for (var x = 0; x < 6; x++) row.push(terrainChar(terrainAt(state, x, y)));
      grid.push(row);
    }
    return grid;
  }
  function terrainSignature(state) {
    var grid = terrainGridFromState(state);
    return grid.map(function (row) { return row.join(''); }).join('|');
  }
  function terrainSummary(state) {
    var groups = { water: [], mountain: [], building: [], forest: [], cracked: [], cracked_mountain: [], chasm: [] };
    for (var x = 0; x < 6; x++) {
      for (var y = 0; y < 6; y++) {
        var key = terrainAt(state, x, y);
        if (lookup(groups, key)) groups[key].push('(' + x + ',' + y + ')');
      }
    }
    return Object.keys(groups).filter(function (key) { return groups[key].length > 0; }).map(function (key) {
      var info = lookup(TERRAIN_INFO, key);
      return (info ? info.label : key) + '=' + groups[key].join(',');
    });
  }
  function unitsFromState(state) {
    return state && Array.isArray(state.units) ? state.units.filter(isObj) : [];
  }
  function unitAt(state, x, y) {
    var units = unitsFromState(state);
    for (var i = 0; i < units.length; i++) {
      if (isObj(units[i].pos) && units[i].pos.x === x && units[i].pos.y === y) return units[i];
    }
    return null;
  }
  function unitById(state, id) {
    var units = unitsFromState(state);
    for (var i = 0; i < units.length; i++) { if (units[i].id === id) return units[i]; }
    return null;
  }
  function unitAssetKind(unit) {
    var kind = txt(unit && unit.kind).toLowerCase();
    if (kind === 'enemy_melee' || kind === 'enemy_projectile') return kind;
    if (unit && unit.side === 'enemy') {
      var enemyKind = normalizeEnemyKind(unit.enemy_kind);
      if (enemyKind === 'spitter' || enemyKind === 'artillery_bug') return 'enemy_projectile';
      if (enemyKind === 'melee_bug' || enemyKind === 'webber') return 'enemy_melee';
      var intentKind = isObj(unit.intent) ? snakeKey(unit.intent.kind) : '';
      return intentKind === 'projectile' || intentKind === 'artillery' ? 'enemy_projectile' : 'enemy_melee';
    }
    var weapon = effectiveWeapon(unit);
    if (weapon === 'artillery') return 'mech_b';
    if (weapon === 'cannon') return 'mech_c';
    if (weapon) return 'mech_a';
    if (kind === 'mech_a' || kind === 'mech_b' || kind === 'mech_c') return kind;
    return 'mech_a';
  }
  function unitKindLabel(unit) {
    if (!isObj(unit)) return 'Unit';
    var kind = txt(unit.kind).toLowerCase();
    if (kind === 'enemy' || unit.side === 'enemy') return enemyKindLabel(unit);
    var label = weaponLabel(effectiveWeapon(unit));
    if (!label) {
      if (kind === 'mech_a') label = 'Punch';
      else if (kind === 'mech_b') label = 'Artillery';
      else if (kind === 'mech_c') label = 'Cannon';
    }
    if (label) return label + ' Mech';
    return kind || 'Unit';
  }
  function terrainStandableKey(key) {
    return key === 'plain' || key === 'forest' || key === 'cracked';
  }
  function unitIsMech(unit) {
    return !!unit && (unit.side === 'mech' || txt(unit.kind).toLowerCase().indexOf('mech_') === 0);
  }
  function enemyCanTraverse(state, actor, x, y) {
    if (!inBounds(x, y)) return false;
    var traits = normalizeTraitList(actor.traits);
    if (traits.indexOf('flying') >= 0 || traits.indexOf('leap') >= 0) return true;
    var terrain = terrainAt(state, x, y);
    if (!terrainStandableKey(terrain)) return false;
    var occupant = unitAt(state, x, y);
    return !(occupant && unitIsMech(occupant));
  }
  function enemyMoveTiles(state, actor) {
    var tiles = {};
    if (!isObj(actor) || !isObj(actor.pos) || !inBounds(actor.pos.x, actor.pos.y)) return tiles;
    var statuses = normalizeStatusList(actor.statuses);
    if (actor.disabled || statuses.indexOf('FROZEN') >= 0) return tiles;
    if (statuses.indexOf('WEBBED') >= 0) {
      tiles[actor.pos.x + ',' + actor.pos.y] = true;
      return tiles;
    }
    var traits = normalizeTraitList(actor.traits);
    var flying = traits.indexOf('flying') >= 0;
    var maxRange = Math.max(0, num(actor.move_range) === null ? 3 : num(actor.move_range));
    var startKey = actor.pos.x + ',' + actor.pos.y;
    var distances = {};
    distances[startKey] = 0;
    var queue = [{ x: actor.pos.x, y: actor.pos.y }];
    while (queue.length) {
      var current = queue.shift();
      var distance = distances[current.x + ',' + current.y];
      if (distance >= maxRange) continue;
      [DIR_INFO.north, DIR_INFO.east, DIR_INFO.south, DIR_INFO.west].forEach(function (dir) {
        var nx = current.x + dir.dx;
        var ny = current.y + dir.dy;
        if (!inBounds(nx, ny)) return;
        var key = nx + ',' + ny;
        if (distances[key] !== undefined) return;
        if (!enemyCanTraverse(state, actor, nx, ny)) return;
        distances[key] = distance + 1;
        queue.push({ x: nx, y: ny });
      });
    }
    Object.keys(distances).forEach(function (key) {
      var parts = key.split(',');
      var x = parseInt(parts[0], 10), y = parseInt(parts[1], 10);
      if (key !== startKey && unitAt(state, x, y)) return;
      var terrain = terrainAt(state, x, y);
      var validLanding = flying ? (terrain === 'plain' || terrain === 'forest' || terrain === 'cracked' || terrain === 'water' || terrain === 'chasm') : terrainStandableKey(terrain);
      if (validLanding) tiles[key] = true;
    });
    return tiles;
  }
  function intentOrigin(state, unit) {
    if (!isObj(unit) || !isObj(unit.pos)) return null;
    var current = { x: unit.pos.x, y: unit.pos.y };
    if (!inBounds(current.x, current.y)) return null;
    var moveTo = isObj(unit.intent) ? coord(unit.intent.move_to) : null;
    if (!moveTo || coordEq(moveTo, current)) return current;
    if (unit.disabled || (isInt(unit.hp) && unit.hp <= 0)) return current;
    var statuses = normalizeStatusList(unit.statuses);
    if (statuses.indexOf('FROZEN') >= 0 || statuses.indexOf('WEBBED') >= 0) return current;
    var landings = enemyMoveTiles(state, unit);
    return landings[moveTo.x + ',' + moveTo.y] ? moveTo : current;
  }
  function computeIntent(state, unit) {
    if (!isObj(unit) || !isObj(unit.pos) || !isObj(unit.intent)) return null;
    if (!inBounds(unit.pos.x, unit.pos.y)) return null;
    var kindKey = snakeKey(unit.intent.kind);
    if (kindKey !== 'melee' && kindKey !== 'projectile' && kindKey !== 'artillery') return null;
    var dirKey = snakeKey(unit.intent.dir);
    var dir = lookup(DIR_INFO, dirKey);
    if (!dir) {
      if (kindKey !== 'artillery') return null;
      dirKey = 'north';
      dir = DIR_INFO.north;
    }
    var current = { x: unit.pos.x, y: unit.pos.y };
    var origin = intentOrigin(state, unit) || current;
    var moveTo = !coordEq(origin, current) ? origin : null;
    var push = !!unit.intent.push;
    var attackOff = unit.intent.attack === false;
    if (attackOff) {
      return { kind: kindKey, attack: false, dirKey: dirKey, dir: dir, origin: origin, from: current, moveTo: moveTo, path: [], target: null, hitType: 'none', targetUnitId: null, targetSide: null, threat: null, push: push };
    }
    if (kindKey === 'artillery') {
      var targetCoord = coord(unit.intent.target);
      if (!targetCoord || !inBounds(targetCoord.x, targetCoord.y)) {
        return { kind: 'artillery', attack: true, dirKey: dirKey, dir: dir, origin: origin, from: current, moveTo: moveTo, path: [], target: null, hitType: 'none', targetUnitId: null, targetSide: null, threat: null, push: push };
      }
      var hitType = 'plain', targetUnitId = null, targetSide = null, threat = null;
      var occ = unitAt(state, targetCoord.x, targetCoord.y);
      if (occ && occ.id !== unit.id) {
        hitType = 'unit';
        targetUnitId = occ.id;
        targetSide = occ.side;
        threat = occ.side === 'mech' ? 'MECH' : 'FRIENDLY';
      } else {
        var tile = terrainAt(state, targetCoord.x, targetCoord.y);
        if (tile === 'building') { hitType = 'building'; threat = 'BUILDING'; }
        else if (tile === 'mountain' || tile === 'cracked_mountain') hitType = 'mountain';
        else hitType = tile;
      }
      return { kind: 'artillery', attack: true, dirKey: dirKey, dir: dir, origin: origin, from: current, moveTo: moveTo, path: [targetCoord], target: targetCoord, hitType: hitType, targetUnitId: targetUnitId, targetSide: targetSide, threat: threat, push: push };
    }
    if (kindKey === 'projectile') {
      var cur = origin;
      var path = [];
      var result = null;
      while (true) {
        var next = { x: cur.x + dir.dx, y: cur.y + dir.dy };
        if (!inBounds(next.x, next.y)) { result = { target: cur, hitType: 'edge', targetUnitId: null, targetSide: null, threat: null }; break; }
        path.push(next);
        var other = unitAt(state, next.x, next.y);
        if (other && other.id !== unit.id) {
          result = { target: next, hitType: 'unit', targetUnitId: other.id, targetSide: other.side, threat: other.side === 'mech' ? 'MECH' : 'FRIENDLY' };
          break;
        }
        var terrain = terrainAt(state, next.x, next.y);
        if (terrain === 'building') { result = { target: next, hitType: 'building', targetUnitId: null, targetSide: null, threat: 'BUILDING' }; break; }
        if (terrain === 'mountain' || terrain === 'cracked_mountain') { result = { target: next, hitType: 'mountain', targetUnitId: null, targetSide: null, threat: null }; break; }
        cur = next;
      }
      return { kind: 'projectile', attack: true, dirKey: dirKey, dir: dir, origin: origin, from: current, moveTo: moveTo, path: path, target: result.target, hitType: result.hitType, targetUnitId: result.targetUnitId, targetSide: result.targetSide, threat: result.threat };
    }
    var target = { x: origin.x + dir.dx, y: origin.y + dir.dy };
    if (!inBounds(target.x, target.y)) return { kind: 'melee', attack: true, dirKey: dirKey, dir: dir, origin: origin, from: current, moveTo: moveTo, path: [], target: null, hitType: 'edge', targetUnitId: null, targetSide: null, threat: null };
    var occupant = unitAt(state, target.x, target.y);
    var meleeHitType = 'plain', meleeUnitId = null, meleeSide = null, meleeThreat = null;
    if (occupant && occupant.id !== unit.id) {
      meleeHitType = 'unit';
      meleeUnitId = occupant.id;
      meleeSide = occupant.side;
      meleeThreat = occupant.side === 'mech' ? 'MECH' : 'FRIENDLY';
    } else if (terrainAt(state, target.x, target.y) === 'building') {
      meleeHitType = 'building';
      meleeThreat = 'BUILDING';
    } else if (terrainAt(state, target.x, target.y) === 'mountain' || terrainAt(state, target.x, target.y) === 'cracked_mountain') {
      meleeHitType = 'mountain';
    }
    return { kind: 'melee', attack: true, dirKey: dirKey, dir: dir, origin: origin, from: current, moveTo: moveTo, path: [target], target: target, hitType: meleeHitType, targetUnitId: meleeUnitId, targetSide: meleeSide, threat: meleeThreat };
  }
  function intentSummary(state, unit) {
    var info = computeIntent(state, unit);
    if (!info) return '无意图';
    var prefix = info.moveTo ? '移动 ' + coordText(info.moveTo) + ' → ' : '';
    if (info.attack === false) return prefix ? prefix + '不攻击' : '不攻击';
    if (info.kind === 'artillery') {
      var artilleryBase = '火炮 ' + (unit.intent.damage || 0) + ' 伤';
      if (!info.target) return prefix + artilleryBase + '（无目标）';
      artilleryBase += ' → ' + coordText(info.target);
      if (info.hitType === 'unit') artilleryBase += ' ' + info.targetUnitId;
      else if (info.hitType === 'building') artilleryBase += ' 建筑';
      else if (info.hitType === 'mountain') artilleryBase += ' 山脉阻挡';
      if (info.push) artilleryBase += ' (push)';
      return prefix + artilleryBase;
    }
    var base = (info.kind === 'projectile' ? '远程' : '近战') + ' ' + info.dir.arrow + ' ' + (unit.intent.damage || 0) + ' 伤';
    if (info.target) {
      if (info.hitType === 'unit') base += ' → ' + info.targetUnitId + ' ' + coordText(info.target);
      else if (info.hitType === 'building') base += ' → 建筑 ' + coordText(info.target);
      else if (info.hitType === 'mountain') base += ' → 山脉阻挡 ' + coordText(info.target);
      else if (info.hitType === 'edge') base += ' → 边界';
      else base += ' → ' + coordText(info.target);
    }
    return prefix + base;
  }

  function showNotify(message, isError) {
    if (!elNotify) return;
    elNotify.textContent = txt(message);
    elNotify.className = 'notify-banner' + (isError ? ' notify-error' : '');
    elNotify.classList.remove('hidden');
    clearTimeout(showNotify.timer);
    showNotify.timer = setTimeout(function () { elNotify.classList.add('hidden'); }, isError ? 4200 : 2800);
  }

  var HAS_THREE = typeof THREE !== 'undefined' && !!THREE;
  var TILE_SIZE = 1.0;
  var TILE_GAP = 0.05;
  var OPENING_DROP_HEIGHT = 2.7;
  var VOX_SCALE = TILE_SIZE / 12.0;
  var SHARED_BOX = HAS_THREE ? new THREE.BoxGeometry(1, 1, 1) : null;
  var TILE_ASSET_KEYS = { P: 'tile_plain', W: 'tile_water', B: 'tile_building', M: 'tile_mountain', F: 'tile_forest', R: 'tile_cracked', C: 'tile_cracked_mountain', H: 'tile_chasm' };
  var TERRAIN_OVERLAY_COLORS = { forest: 0x22c55e, cracked: 0xb45309, cracked_mountain: 0x9ca3af, chasm: 0x0f172a };
  var TILE_STATUS_COLORS = { SMOKE: 0x94a3b8, FIRE: 0xf97316, ACID: 0x84cc16 };
  function noop() {}

  function hazardAffectedTiles(hazard) {
    if (!isObj(hazard)) return [];
    var kind = snakeKey(hazard.kind);
    var tiles = [];
    if (kind === 'airstrike') {
      asList(hazard.targets).forEach(function (target) {
        var c = coord(target);
        if (c && inBounds(c.x, c.y)) tiles.push(c);
      });
    } else if (kind === 'tidal_wave') {
      var axis = snakeKey(hazard.axis);
      var index = parseInt(hazard.index, 10);
      if (isInt(index) && index >= 0 && index < 6) {
        if (axis === 'row') {
          for (var x = 0; x < 6; x++) tiles.push({ x: x, y: index });
        } else if (axis === 'column') {
          for (var y = 0; y < 6; y++) tiles.push({ x: index, y: y });
        }
      }
    }
    return tiles;
  }
  function hazardLabelText(hazard) {
    if (!isObj(hazard)) return '';
    var kind = snakeKey(hazard.kind);
    var turn = isInt(hazard.turn) ? hazard.turn : '?';
    if (kind === 'airstrike') {
      var targets = asList(hazard.targets).map(function (target) { return coordText(target); }).filter(function (text) { return text !== '—'; });
      return 'turn ' + turn + ' Airstrike[' + targets.join(', ') + '] Dmg=' + (hazard.damage !== undefined ? hazard.damage : 1) + (hazard.lethal ? ' LETHAL' : '');
    }
    if (kind === 'tidal_wave') {
      var axis = snakeKey(hazard.axis) === 'column' ? 'Column' : 'Row';
      return 'turn ' + turn + ' TidalWave[' + axis + ' ' + (hazard.index !== undefined ? hazard.index : '?') + ']';
    }
    return 'turn ' + turn + ' ' + (txt(hazard.kind) || 'Hazard');
  }
  function coordListText(values) {
    return asList(values).map(function (value) { return coordText(value); }).filter(function (text) { return text !== '—'; }).join(', ');
  }

  function gridToWorld(gx, gy) {
    return { x: (gx - 2.5) * (TILE_SIZE + TILE_GAP), z: (gy - 2.5) * (TILE_SIZE + TILE_GAP) };
  }
  function disposeObject(root) {
    if (!root || !root.traverse) return;
    root.traverse(function (node) {
      if (node.material) {
        var mats = Array.isArray(node.material) ? node.material : [node.material];
        mats.forEach(function (mat) { if (mat && mat.dispose) mat.dispose(); });
      }
    });
  }
  var TEAM_COLOR_PALETTES = {
    steel_blue: { key: 'steel_blue', label: 'P1 战术钢蓝', team_base: '#4d6b85', team_light: '#6787a3', team_dark: '#364d61' },
    rust_crimson: { key: 'rust_crimson', label: 'P2 锈红军团', team_base: '#8a413b', team_light: '#a6564f', team_dark: '#662c28' },
    ochre_amber: { key: 'ochre_amber', label: 'P3 荒漠赭黄', team_base: '#a68646', team_light: '#bfa05e', team_dark: '#7d6230' },
    olive_teal: { key: 'olive_teal', label: 'P4 侦察橄榄', team_base: '#4d705c', team_light: '#658a75', team_dark: '#365242' }
  };
  var TEAM_COLOR_ALIASES = {
    p1: 'steel_blue', '1': 'steel_blue', player1: 'steel_blue', player_1: 'steel_blue', blue: 'steel_blue', steel_blue: 'steel_blue', nato: 'steel_blue', default: 'steel_blue',
    p2: 'rust_crimson', '2': 'rust_crimson', player2: 'rust_crimson', player_2: 'rust_crimson', red: 'rust_crimson', crimson: 'rust_crimson', rust_crimson: 'rust_crimson', pact: 'rust_crimson',
    p3: 'ochre_amber', '3': 'ochre_amber', player3: 'ochre_amber', player_3: 'ochre_amber', yellow: 'ochre_amber', amber: 'ochre_amber', ochre: 'ochre_amber', ochre_amber: 'ochre_amber', desert: 'ochre_amber',
    p4: 'olive_teal', '4': 'olive_teal', player4: 'olive_teal', player_4: 'olive_teal', green: 'olive_teal', olive: 'olive_teal', teal: 'olive_teal', olive_teal: 'olive_teal', recon: 'olive_teal'
  };
  var activeTeamColorKey = 'steel_blue';
  function normalizeHexColor(value) {
    var s = txt(value).trim();
    if (/^#[0-9a-fA-F]{6}$/.test(s)) return s.toLowerCase();
    if (/^#[0-9a-fA-F]{3}$/.test(s)) {
      return ('#' + s[1] + s[1] + s[2] + s[2] + s[3] + s[3]).toLowerCase();
    }
    return '';
  }
  function shiftHexTone(hex, delta) {
    var clean = normalizeHexColor(hex);
    if (!clean) return '#4d6b85';
    var r = parseInt(clean.slice(1, 3), 16);
    var g = parseInt(clean.slice(3, 5), 16);
    var b = parseInt(clean.slice(5, 7), 16);
    var clampByte = function (v) { return Math.max(0, Math.min(255, Math.round(v))); };
    var nr = clampByte(delta >= 0 ? r + (255 - r) * delta : r * (1 + delta));
    var ng = clampByte(delta >= 0 ? g + (255 - g) * delta : g * (1 + delta));
    var nb = clampByte(delta >= 0 ? b + (255 - b) * delta : b * (1 + delta));
    var toHex = function (v) { return (v < 16 ? '0' : '') + v.toString(16); };
    return '#' + toHex(nr) + toHex(ng) + toHex(nb);
  }
  function resolveTeamPalette(spec, fallbackKey) {
    if (isObj(spec)) {
      var objBase = normalizeHexColor(spec.team_base || spec.base || spec.color);
      if (objBase) {
        return {
          key: txt(spec.key) || objBase,
          label: txt(spec.label) || objBase,
          team_base: objBase,
          team_light: normalizeHexColor(spec.team_light || spec.light) || shiftHexTone(objBase, 0.22),
          team_dark: normalizeHexColor(spec.team_dark || spec.dark) || shiftHexTone(objBase, -0.28)
        };
      }
    }
    if (typeof spec === 'number' && isFinite(spec)) {
      var numAlias = lookup(TEAM_COLOR_ALIASES, String(Math.floor(spec)));
      if (numAlias && lookup(TEAM_COLOR_PALETTES, numAlias)) return TEAM_COLOR_PALETTES[numAlias];
    }
    if (typeof spec === 'string' && spec.trim()) {
      var hex = normalizeHexColor(spec);
      if (hex) {
        return {
          key: hex,
          label: hex,
          team_base: hex,
          team_light: shiftHexTone(hex, 0.22),
          team_dark: shiftHexTone(hex, -0.28)
        };
      }
      var normKey = snakeKey(spec);
      var alias = lookup(TEAM_COLOR_ALIASES, normKey);
      if (alias && lookup(TEAM_COLOR_PALETTES, alias)) return TEAM_COLOR_PALETTES[alias];
    }
    var fb = fallbackKey || activeTeamColorKey || 'steel_blue';
    if (typeof fb === 'string' && fb !== spec) return resolveTeamPalette(fb, 'steel_blue');
    return TEAM_COLOR_PALETTES.steel_blue;
  }
  function extractExplicitTeamSpec(unit) {
    if (!isObj(unit)) return null;
    var fields = ['team_color', 'teamColor', 'team_palette', 'teamPalette', 'team', 'team_id', 'teamId', 'player_id', 'playerId', 'player', 'color'];
    for (var i = 0; i < fields.length; i++) {
      var val = unit[fields[i]];
      if (val !== undefined && val !== null && val !== '') return val;
    }
    return null;
  }
  function resolveUnitTeamPalette(unitOrSpec) {
    if (isObj(unitOrSpec)) {
      var explicit = extractExplicitTeamSpec(unitOrSpec);
      if (explicit !== null) return resolveTeamPalette(explicit, activeTeamColorKey);
      if (unitOrSpec.team_base || unitOrSpec.base) return resolveTeamPalette(unitOrSpec, activeTeamColorKey);
      return resolveTeamPalette(activeTeamColorKey, 'steel_blue');
    }
    if (unitOrSpec !== undefined && unitOrSpec !== null && unitOrSpec !== '') {
      return resolveTeamPalette(unitOrSpec, activeTeamColorKey);
    }
    return resolveTeamPalette(activeTeamColorKey, 'steel_blue');
  }
  function applyTeamPaletteToObject(root, palette) {
    if (!root || !root.traverse || !palette) return;
    var tmpCol = new THREE.Color();
    root.traverse(function (node) {
      if (!node || !node.isInstancedMesh || !node.userData || !Array.isArray(node.userData.teamSlots) || !node.userData.teamSlots.length) return;
      var slots = node.userData.teamSlots;
      for (var i = 0; i < slots.length; i++) {
        var entry = slots[i];
        var hex = palette[entry.slot];
        if (!hex) continue;
        tmpCol.set(hex);
        node.setColorAt(entry.index, tmpCol);
      }
      if (node.instanceColor) node.instanceColor.needsUpdate = true;
    });
    if (root.userData) root.userData.teamPaletteKey = palette.key;
  }
  function buildInstancedFromList(voxels, size, scale, castShadow, opts) {
    var group = new THREE.Group();
    var matte = [];
    var emissive = [];
    asList(voxels).forEach(function (v) {
      if (!Array.isArray(v) || v.length < 4) return;
      if (v.length >= 5 && v[4] === 1) emissive.push(v);
      else matte.push(v);
    });
    var cx = (size[0] - 1) / 2;
    var cz = (size[2] - 1) / 2;
    var dummy = new THREE.Object3D();
    var col = new THREE.Color();
    var o = isObj(opts) ? opts : {};
    function addLayer(list, isEmissive) {
      if (!list.length) return;
      var layerOpacity = isEmissive ? o.emissiveOpacity : o.matteOpacity;
      var isTransparent = !!(o.transparent || (typeof layerOpacity === 'number' && layerOpacity < 1));
      var matOpts = { color: 0xffffff };
      if (isTransparent) {
        matOpts.transparent = true;
        matOpts.opacity = typeof layerOpacity === 'number' ? layerOpacity : (typeof o.opacity === 'number' ? o.opacity : 0.7);
        if (o.depthWrite === false) matOpts.depthWrite = false;
      }
      var mat = isEmissive
        ? new THREE.MeshBasicMaterial(matOpts)
        : new THREE.MeshLambertMaterial(matOpts);
      var im = new THREE.InstancedMesh(SHARED_BOX, mat, list.length);
      im.castShadow = castShadow && !isEmissive && !isTransparent;
      im.receiveShadow = !isEmissive && !isTransparent;
      if (typeof o.renderOrder === 'number') im.renderOrder = o.renderOrder;
      var teamPalette = o.teamPalette || null;
      var teamSlots = [];
      for (var i = 0; i < list.length; i++) {
        var v = list[i];
        dummy.position.set((v[0] - cx) * scale, (v[1] + 0.5) * scale, (v[2] - cz) * scale);
        dummy.scale.setScalar(scale);
        dummy.updateMatrix();
        im.setMatrixAt(i, dummy.matrix);
        var teamSlot = v.length >= 6 && typeof v[5] === 'string' ? v[5] : '';
        var hexColor = (teamSlot && teamPalette && teamPalette[teamSlot]) ? teamPalette[teamSlot] : v[3];
        if (teamSlot) teamSlots.push({ index: i, slot: teamSlot });
        col.set(hexColor);
        im.setColorAt(i, col);
      }
      im.instanceMatrix.needsUpdate = true;
      if (im.instanceColor) im.instanceColor.needsUpdate = true;
      im.userData.isEmissiveLayer = isEmissive;
      if (teamSlots.length) im.userData.teamSlots = teamSlots;
      group.add(im);
    }
    addLayer(matte, false);
    addLayer(emissive, true);
    return group;
  }
  function createVoxelOverlay(assetKey, scaleFactor, castShadow, opts) {
    var data = ASSETS[assetKey];
    if (!data || !Array.isArray(data.voxels) || !data.voxels.length) return null;
    return buildInstancedFromList(data.voxels, data.size || [12, 12, 12], VOX_SCALE * (scaleFactor || 1.0), !!castShadow, opts);
  }
  function createTerrainTile(typeChar, gx, gy) {
    var data = ASSETS[TILE_ASSET_KEYS[typeChar] || 'tile_plain'] || ASSETS.tile_plain;
    if (!data) return new THREE.Group();
    var castShadow = typeChar === 'B' || typeChar === 'M' || typeChar === 'C' || typeChar === 'F';
    var group = buildInstancedFromList(data.voxels, data.size, VOX_SCALE, castShadow);
    var pos = gridToWorld(gx, gy);
    group.position.set(pos.x, -4 * VOX_SCALE, pos.z);
    return group;
  }
  function createArticulatedUnit(kind, unitOrTeam) {
    var data = ASSETS[kind] || ASSETS.enemy_melee || ASSETS.mech_a;
    var unitRoot = new THREE.Group();
    var bodyPivot = new THREE.Group();
    bodyPivot.name = 'bodyPivot';
    unitRoot.add(bodyPivot);
    var uScale = VOX_SCALE * 0.88;
    var isPlayerMech = kind === 'mech_a' || kind === 'mech_b' || kind === 'mech_c';
    var teamPalette = isPlayerMech ? resolveUnitTeamPalette(unitOrTeam) : null;
    var voxOpts = teamPalette ? { teamPalette: teamPalette } : undefined;
    if (!data) {
      var fallback = new THREE.Mesh(SHARED_BOX, new THREE.MeshLambertMaterial({ color: 0x94a3b8 }));
      fallback.scale.setScalar(0.55);
      fallback.position.y = 0.3;
      bodyPivot.add(fallback);
    } else if (kind === 'mech_a') {
      var bodyVox = [];
      var fistVox = [];
      asList(data.voxels).forEach(function (v) {
        if (v[0] <= 2 && v[2] >= 5 && v[1] >= 4 && v[1] <= 6) fistVox.push(v);
        else bodyVox.push(v);
      });
      bodyPivot.add(buildInstancedFromList(bodyVox, data.size, uScale, true, voxOpts));
      var fistGroup = buildInstancedFromList(fistVox, data.size, uScale, true, voxOpts);
      fistGroup.name = 'fist';
      bodyPivot.add(fistGroup);
    } else if (kind === 'mech_b') {
      var hullVox = [];
      var barrelVox = [];
      asList(data.voxels).forEach(function (v) {
        var isBarrelSteel = !v[5] && (v[3] === '#434a54' || v[3] === '#2b3038' || v[3] === '#5d6673' || v[3] === '#7c8694' || v[3] === '#4d5461' || v[3] === '#383e48' || v[3] === '#3f4652' || v[3] === '#272c35');
        if (v[1] >= 7 && v[2] >= 6 && isBarrelSteel) barrelVox.push(v);
        else hullVox.push(v);
      });
      bodyPivot.add(buildInstancedFromList(hullVox, data.size, uScale, true, voxOpts));
      var barrelGroup = buildInstancedFromList(barrelVox, data.size, uScale, true, voxOpts);
      barrelGroup.name = 'barrel';
      bodyPivot.add(barrelGroup);
    } else if (kind === 'mech_c') {
      var tankHullVox = [];
      var tankBarrelVox = [];
      asList(data.voxels).forEach(function (v) {
        var isCannonSteel = !v[5] && (v[3] === '#434a54' || v[3] === '#2b3038' || v[3] === '#5d6673' || v[3] === '#7c8694' || v[3] === '#4d5461' || v[3] === '#383e48' || v[3] === '#626c7a');
        if (v[1] >= 5 && v[2] >= 7 && isCannonSteel) tankBarrelVox.push(v);
        else tankHullVox.push(v);
      });
      bodyPivot.add(buildInstancedFromList(tankHullVox, data.size, uScale, true, voxOpts));
      var tankBarrelGroup = buildInstancedFromList(tankBarrelVox, data.size, uScale, true, voxOpts);
      tankBarrelGroup.name = 'barrel';
      bodyPivot.add(tankBarrelGroup);
    } else if (kind === 'enemy_projectile') {
      var enemyBodyVox = [];
      var sacVox = [];
      asList(data.voxels).forEach(function (v) {
        if (v[1] >= 5 && v[4] === 1) sacVox.push(v);
        else enemyBodyVox.push(v);
      });
      bodyPivot.add(buildInstancedFromList(enemyBodyVox, data.size, uScale, true));
      var sacGroup = buildInstancedFromList(sacVox, data.size, uScale, false);
      sacGroup.name = 'sac';
      bodyPivot.add(sacGroup);
    } else {
      bodyPivot.add(buildInstancedFromList(data.voxels, data.size, uScale, true, voxOpts));
    }
    var flashMat = new THREE.MeshBasicMaterial({ color: 0xffffff, transparent: true, opacity: 0.0 });
    var flashBox = new THREE.Mesh(new THREE.BoxGeometry(0.68, 0.72, 0.68), flashMat);
    flashBox.position.y = 0.36;
    flashBox.name = 'hitFlash';
    bodyPivot.add(flashBox);
    return unitRoot;
  }
  function createDangerMarker(info) {
    var g = new THREE.Group();
    if (!info || info.attack === false || !info.target) return g;
    var pos = gridToWorld(info.target.x, info.target.y);
    if (info.kind === 'artillery') {
      var artFrame = asList(ASSETS.vfx_melee_intent && ASSETS.vfx_melee_intent.voxels).filter(function (v) { return v[1] === 0; });
      if (artFrame.length) {
        var frame = buildInstancedFromList(artFrame, ASSETS.vfx_melee_intent.size, VOX_SCALE, false);
        frame.position.set(pos.x, 0.015, pos.z);
        g.add(frame);
      }
      if (info.push) {
        [{ dx: 0, dy: -1 }, { dx: 1, dy: 0 }, { dx: 0, dy: 1 }, { dx: -1, dy: 0 }].forEach(function (step) {
          var nx = info.target.x + step.dx;
          var ny = info.target.y + step.dy;
          if (!inBounds(nx, ny)) return;
          var p2 = gridToWorld(nx, ny);
          var pushMesh = createVoxelOverlay('vfx_artillery_push', 0.92, false);
          if (pushMesh) {
            pushMesh.position.set(p2.x, 0.02, p2.z);
            pushMesh.rotation.y = Math.atan2(step.dx, step.dy);
            g.add(pushMesh);
          } else {
            var cube = makeSimpleCube(0.1, 0xf97316, p2.x, 0.08, p2.z, true);
            cube.material.transparent = true;
            cube.material.opacity = 0.75;
            g.add(cube);
          }
        });
      }
      return g;
    }
    if (info.kind === 'projectile') {
      var path = asList(info.path);
      if (!path.length) return g;
      var yaw = Math.atan2(info.dir.dx, info.dir.dy);
      path.forEach(function (tile, index) {
        var p = gridToWorld(tile.x, tile.y);
        var chev = buildInstancedFromList(ASSETS.vfx_projectile_intent && ASSETS.vfx_projectile_intent.voxels, ASSETS.vfx_projectile_intent ? ASSETS.vfx_projectile_intent.size : [6, 1, 11], VOX_SCALE * 0.9, false);
        chev.position.set(p.x, 0.02, p.z);
        chev.rotation.y = yaw;
        chev.userData.phase = (index + 1) * 0.7;
        g.add(chev);
      });
      if (info.hitType === 'unit' || info.hitType === 'building') {
        var frameOnly = asList(ASSETS.vfx_melee_intent && ASSETS.vfx_melee_intent.voxels).filter(function (v) { return v[1] === 0; });
        if (frameOnly.length) {
          var frame = buildInstancedFromList(frameOnly, ASSETS.vfx_melee_intent.size, VOX_SCALE, false);
          frame.position.set(pos.x, 0.015, pos.z);
          g.add(frame);
        }
      }
      return g;
    }
    if (info.hitType !== 'unit' && info.hitType !== 'building') return g;
    var frameVox = asList(ASSETS.vfx_melee_intent && ASSETS.vfx_melee_intent.voxels).filter(function (v) { return v[1] === 0; });
    var arrowVox = asList(ASSETS.vfx_melee_intent && ASSETS.vfx_melee_intent.voxels).filter(function (v) { return v[1] > 0; });
    if (frameVox.length) {
      var frame2 = buildInstancedFromList(frameVox, ASSETS.vfx_melee_intent.size, VOX_SCALE, false);
      frame2.position.set(pos.x, 0.015, pos.z);
      g.add(frame2);
    }
    if (arrowVox.length) {
      var arrow = buildInstancedFromList(arrowVox, ASSETS.vfx_melee_intent.size, VOX_SCALE, false);
      arrow.position.set(pos.x, 0.16, pos.z);
      arrow.name = 'hoverArrow';
      g.add(arrow);
    }
    return g;
  }
  function makeSimpleCube(size, color, x, y, z, emissive) {
    var mat = emissive ? new THREE.MeshBasicMaterial({ color: color }) : new THREE.MeshLambertMaterial({ color: color });
    var m = new THREE.Mesh(SHARED_BOX, mat);
    m.scale.setScalar(size);
    m.position.set(x, y, z);
    return m;
  }
  function createOpeningGhostRing(x, z) {
    var group = new THREE.Group();
    var color = 0x38bdf8;
    function bar(w, h, d, px, py, pz) {
      var cube = makeSimpleCube(1, color, px, py, pz, true);
      cube.scale.set(w, h, d);
      group.add(cube);
    }
    bar(0.86, 0.05, 0.06, x, 0.04, z - 0.45);
    bar(0.86, 0.05, 0.06, x, 0.04, z + 0.45);
    bar(0.06, 0.05, 0.86, x - 0.45, 0.04, z);
    bar(0.06, 0.05, 0.86, x + 0.45, 0.04, z);
    bar(0.05, 0.62, 0.05, x - 0.45, 0.31, z - 0.45);
    bar(0.05, 0.62, 0.05, x + 0.45, 0.31, z - 0.45);
    bar(0.05, 0.62, 0.05, x - 0.45, 0.31, z + 0.45);
    bar(0.05, 0.62, 0.05, x + 0.45, 0.31, z + 0.45);
    return group;
  }

  function VoxelBoardScene() {
    this.scene = new THREE.Scene();
    this.camera = new THREE.OrthographicCamera(-5, 5, 5, -5, 0.1, 100);
    this.camYaw = SINGLE_CAMERA.yaw;
    this.camElev = SINGLE_CAMERA.elev;
    this.camDist = SINGLE_CAMERA.dist;
    this.camZoom = SINGLE_CAMERA.zoom;
    this.loadedTerrainSig = '';
    this.emptyFlag = false;
    this.unitMeshes = new Map();
    this.activeTweens = [];
    this.particles = [];
    this.tempProps = [];
    this.hitstop = 0;
    this.shakeTime = 0;
    this.shakeAmp = 0;
    this.shakeDur = 0.24;
    this.shakeDir = { x: 1, z: 1 };
    this.seqToken = 0;
    this.currentState = null;
    this.ghostGroup = new THREE.Group();
    this.ghostMeshes = new Map();
    this.openingTimeline = null;
    this.openingToken = 0;
    this.openingFinalState = null;
    this.openingStepMove = null;
    this.debugAction = null;
    this.openingDebugInfo = { active: false, stage: null, elapsedMs: 0, totalMs: 0 };

    var hemi = new THREE.HemisphereLight(0xeef2f7, 0x526072, 0.78);
    this.scene.add(hemi);
    var sun = new THREE.DirectionalLight(0xfff7ed, 0.56);
    sun.position.set(8, 15, 7);
    sun.castShadow = true;
    sun.shadow.mapSize.width = 512;
    sun.shadow.mapSize.height = 512;
    var d = 6.5;
    sun.shadow.camera.left = -d;
    sun.shadow.camera.right = d;
    sun.shadow.camera.top = d;
    sun.shadow.camera.bottom = -d;
    sun.shadow.bias = -0.001;
    this.scene.add(sun);
    var rim = new THREE.DirectionalLight(0x93c5fd, 0.20);
    rim.position.set(-7, 6, -8);
    this.scene.add(rim);

    this.boardRoot = new THREE.Group();
    this.scene.add(this.boardRoot);
    this.terrainGroup = new THREE.Group();
    this.unitsGroup = new THREE.Group();
    this.markersGroup = new THREE.Group();
    this.fxGroup = new THREE.Group();
    this.boardRoot.add(this.terrainGroup, this.ghostGroup, this.unitsGroup, this.markersGroup, this.fxGroup);
    this.updateCamera(1);
  }

  VoxelBoardScene.prototype.updateCamera = function (aspect) {
    var frustum = 6.7 / this.camZoom;
    this.camera.left = (-frustum * aspect) / 2;
    this.camera.right = (frustum * aspect) / 2;
    this.camera.top = frustum / 2;
    this.camera.bottom = -frustum / 2;
    var cosE = Math.cos(this.camElev);
    var sinE = Math.sin(this.camElev);
    this.camera.position.set(Math.cos(this.camYaw) * this.camDist * cosE, sinE * this.camDist + 0.2, Math.sin(this.camYaw) * this.camDist * cosE);
    this.camera.lookAt(0, 0.2, 0);
    this.camera.updateProjectionMatrix();
  };

  VoxelBoardScene.prototype.loadTerrain = function (grid) {
    var sig = asList(grid).map(function (row) { return asList(row).join(''); }).join('|');
    if (sig === this.loadedTerrainSig) return;
    while (this.terrainGroup.children.length) {
      var old = this.terrainGroup.children[0];
      this.terrainGroup.remove(old);
      disposeObject(old);
    }
    for (var y = 0; y < 6; y++) {
      for (var x = 0; x < 6; x++) {
        var row = asList(grid[y]);
        this.terrainGroup.add(createTerrainTile(row[x] || 'P', x, y));
      }
    }
    this.loadedTerrainSig = sig;
  };

  VoxelBoardScene.prototype.syncState = function (state) {
    if (!state) return;
    this.emptyFlag = false;
    this.boardRoot.visible = true;
    this.loadTerrain(terrainGridFromState(state));
    this.commitState(state);
  };

  VoxelBoardScene.prototype.setEmpty = function (isEmpty) {
    this.boardRoot.visible = !isEmpty;
    this.emptyFlag = isEmpty;
    this.debugAction = null;
    if (!isEmpty) return;
    this.cancelAnimations();
    for (var i = this.particles.length - 1; i >= 0; i--) {
      this.fxGroup.remove(this.particles[i].mesh);
    }
    this.particles = [];
    Array.from(this.unitMeshes.values()).forEach(function (mesh) {
      this.unitsGroup.remove(mesh);
      disposeObject(mesh);
    }, this);
    this.unitMeshes.clear();
    while (this.fxGroup.children.length) this.fxGroup.remove(this.fxGroup.children[0]);
    this.clearMarkers();
    this.currentState = null;
  };

  VoxelBoardScene.prototype.clearMarkers = function () {
    while (this.markersGroup.children.length) {
      var old = this.markersGroup.children[0];
      this.markersGroup.remove(old);
      disposeObject(old);
    }
  };

  VoxelBoardScene.prototype.clearGhosts = function () {
    var self = this;
    Array.from(this.ghostMeshes.keys()).forEach(function (id) { self.removeGhost(id); });
  };
  VoxelBoardScene.prototype.removeGhost = function (id) {
    var entry = this.ghostMeshes.get(id);
    if (!entry) return;
    if (entry.mesh) { this.ghostGroup.remove(entry.mesh); disposeObject(entry.mesh); }
    if (entry.ring) { this.ghostGroup.remove(entry.ring); disposeObject(entry.ring); }
    this.ghostMeshes.delete(id);
  };
  VoxelBoardScene.prototype.addGhost = function (placement) {
    if (!isObj(placement)) return;
    var id = txt(placement.unit_id);
    var pos = coord(placement.pos);
    if (!id || !pos) return;
    if (this.ghostMeshes.has(id)) return;
    var snapshot = isObj(placement.unit) ? placement.unit : { id: id, side: 'mech', kind: 'mech_a', pos: pos };
    var kind = unitAssetKind(snapshot);
    var mesh = createArticulatedUnit(kind, snapshot);
    mesh.userData = { id: id, kind: kind, ghost: true, gx: pos.x, gy: pos.y, snapshotKind: kind, explicitTeam: extractExplicitTeamSpec(snapshot) !== null, teamPaletteKey: resolveUnitTeamPalette(snapshot).key };
    var p = gridToWorld(pos.x, pos.y);
    mesh.position.set(p.x, 0, p.z);
    mesh.rotation.y = 0;
    mesh.traverse(function (node) {
      if (!node.material) return;
      var mats = Array.isArray(node.material) ? node.material : [node.material];
      mats.forEach(function (mat) {
        if (!mat) return;
        mat.transparent = true;
        mat.opacity = Math.min(mat.opacity === undefined ? 1 : mat.opacity, 0.34);
        mat.depthWrite = false;
      });
    });
    var ring = createOpeningGhostRing(p.x, p.z);
    this.ghostGroup.add(mesh);
    this.ghostGroup.add(ring);
    this.ghostMeshes.set(id, { mesh: mesh, ring: ring, pos: { x: pos.x, y: pos.y }, kind: kind, snapshot: snapshot });
  };
  VoxelBoardScene.prototype.cancelOpening = function (syncFinal) {
    var had = !!this.openingTimeline || this.ghostMeshes.size > 0;
    this.openingToken += 1;
    this.openingTimeline = null;
    this.openingStepMove = null;
    this.clearGhosts();
    if (this.openingDebugInfo) {
      this.openingDebugInfo = { active: false, stage: this.openingDebugInfo.stage || null, elapsedMs: 0, totalMs: 0 };
    }
    if (syncFinal && isObj(this.openingFinalState)) {
      this.resetVisualPose();
      this.syncState(this.openingFinalState);
    }
    this.openingFinalState = null;
    return had;
  };
  VoxelBoardScene.prototype.resetVisualPose = function () {
    this.activeTweens = [];
    this.openingStepMove = null;
    this.openingRepositionInfo = null;
    this.openingHandoffInfo = null;
    this.debugAction = null;
    this.hitstop = 0;
    this.shakeTime = 0;
    this.shakeAmp = 0;
    this.boardRoot.position.set(0, 0, 0);
    while (this.fxGroup.children.length) this.fxGroup.remove(this.fxGroup.children[0]);
    this.particles = [];
    this.tempProps = [];
    this.unitMeshes.forEach(function (mesh) { this.resetMeshPose(mesh); }, this);
  };
  VoxelBoardScene.prototype.animateOpeningReposition = function (mesh, toGx, toGy, dur, onDone) {
    if (!mesh) { if (onDone) onDone(); return; }
    var startX = mesh.position.x;
    var startZ = mesh.position.z;
    var dst = gridToWorld(toGx, toGy);
    if (Math.abs(dst.x - startX) < 0.004 && Math.abs(dst.z - startZ) < 0.004) {
      mesh.position.set(dst.x, 0, dst.z);
      mesh.userData.gx = toGx;
      mesh.userData.gy = toGy;
      if (onDone) onDone();
      return;
    }
    var startYaw = mesh.rotation.y;
    var moveYaw = Math.atan2(dst.x - startX, dst.z - startZ);
    mesh.userData.motion = 'move';
    this.addTween(Math.max(0.12, dur), function (t) {
      var e = ease.inOutCubic(t);
      mesh.position.x = startX + (dst.x - startX) * e;
      mesh.position.z = startZ + (dst.z - startZ) * e;
      mesh.position.y = Math.sin(t * Math.PI) * 0.06;
      mesh.rotation.y = ease.lerpAngle(startYaw, moveYaw, e);
    }, function () {
      mesh.position.set(dst.x, 0, dst.z);
      mesh.userData.gx = toGx;
      mesh.userData.gy = toGy;
      mesh.userData.lastYaw = moveYaw;
      mesh.userData.motion = null;
      if (onDone) onDone();
    });
  };
  VoxelBoardScene.prototype.fadeOpeningUnit = function (mesh, dur, onDone) {
    if (!mesh) { if (onDone) onDone(); return; }
    var startScale = mesh.scale.x || 1;
    mesh.userData.motion = 'fade';
    this.addTween(Math.max(0.12, dur), function (t) {
      mesh.scale.setScalar(Math.max(0.01, startScale * (1 - ease.outCubic(t))));
      mesh.position.y = -0.05 * t;
    }, function () {
      mesh.scale.setScalar(0.01);
      mesh.userData.motion = null;
      if (onDone) onDone();
    });
  };
  VoxelBoardScene.prototype.beginOpeningReposition = function (opening, duration) {
    var self = this;
    var movers = openingRepositionMovers(opening);
    var items = [];
    movers.forEach(function (mover) {
      var mesh = self.unitMeshes.get(mover.id);
      if (!mesh) return;
      if (mover.pos && mesh.userData.gx === mover.pos.x && mesh.userData.gy === mover.pos.y) return;
      var item = {
        mesh: mesh, fade: !mover.pos,
        sx: mesh.position.x, sz: mesh.position.z,
        startYaw: mesh.rotation.y, startScale: mesh.scale.x || 1
      };
      if (mover.pos) {
        var dst = gridToWorld(mover.pos.x, mover.pos.y);
        item.tx = dst.x;
        item.tz = dst.z;
        item.gx = mover.pos.x;
        item.gy = mover.pos.y;
        item.yaw = Math.atan2(dst.x - item.sx, dst.z - item.sz);
      }
      items.push(item);
    });
    this.openingRepositionInfo = { items: items };
    this.updateOpeningReposition(0);
  };
  VoxelBoardScene.prototype.updateOpeningReposition = function (t) {
    var info = this.openingRepositionInfo;
    if (!info || !info.items.length) return;
    var count = info.items.length;
    info.items.forEach(function (item, index) {
      var mesh = item.mesh;
      if (!mesh) return;
      var local = Math.max(0, Math.min(1, (t * count - index - 0.15) / 0.70));
      if (item.fade) {
        mesh.scale.setScalar(Math.max(0.01, item.startScale * (1 - ease.outCubic(local))));
        mesh.position.y = -0.05 * local;
        return;
      }
      var e = ease.inOutCubic(local);
      mesh.position.x = item.sx + (item.tx - item.sx) * e;
      mesh.position.z = item.sz + (item.tz - item.sz) * e;
      mesh.position.y = Math.sin(local * Math.PI) * 0.06;
      mesh.rotation.y = ease.lerpAngle(item.startYaw, item.yaw, e);
      if (local > 0 && local < 1) mesh.userData.motion = 'move';
      else if (local >= 1) {
        mesh.userData.gx = item.gx;
        mesh.userData.gy = item.gy;
        mesh.userData.lastYaw = item.yaw;
        mesh.userData.motion = null;
      }
    });
  };
  VoxelBoardScene.prototype.beginOpeningHandoffMove = function (opening, finalState, duration) {
    var self = this;
    var movers = openingHandoffMovers(opening, finalState);
    var items = [];
    movers.forEach(function (mover) {
      var mesh = self.unitMeshes.get(mover.id);
      if (!mesh || !mover.pos) return;
      if (mesh.userData.gx === mover.pos.x && mesh.userData.gy === mover.pos.y) return;
      var dst = gridToWorld(mover.pos.x, mover.pos.y);
      items.push({
        mesh: mesh,
        sx: mesh.position.x, sz: mesh.position.z,
        tx: dst.x, tz: dst.z,
        gx: mover.pos.x, gy: mover.pos.y,
        startYaw: mesh.rotation.y,
        yaw: Math.atan2(dst.x - mesh.position.x, dst.z - mesh.position.z)
      });
    });
    this.openingHandoffInfo = { items: items };
    this.updateOpeningHandoffMove(0);
  };
  VoxelBoardScene.prototype.updateOpeningHandoffMove = function (t) {
    var info = this.openingHandoffInfo;
    if (!info || !info.items.length) return;
    var count = info.items.length;
    info.items.forEach(function (item, index) {
      var mesh = item.mesh;
      if (!mesh) return;
      var local = Math.max(0, Math.min(1, (t * count - index - 0.15) / 0.70));
      var e = ease.inOutCubic(local);
      mesh.position.x = item.sx + (item.tx - item.sx) * e;
      mesh.position.z = item.sz + (item.tz - item.sz) * e;
      mesh.position.y = Math.sin(local * Math.PI) * 0.06;
      mesh.rotation.y = ease.lerpAngle(item.startYaw, item.yaw, e);
      if (local > 0 && local < 1) mesh.userData.motion = 'move';
      else if (local >= 1) {
        mesh.userData.gx = item.gx;
        mesh.userData.gy = item.gy;
        mesh.userData.lastYaw = item.yaw;
        mesh.userData.motion = null;
      }
    });
  };
  VoxelBoardScene.prototype.startOpeningStepMove = function (actorId, from, to, playAudio) {
    var mesh = this.unitMeshes.get(txt(actorId));
    if (!mesh || !from || !to) { this.openingStepMove = null; return; }
    var f = gridToWorld(from.x, from.y);
    var d = gridToWorld(to.x, to.y);
    this.openingStepMove = {
      id: txt(actorId), mesh: mesh, fx: f.x, fz: f.z, dx: d.x, dz: d.z,
      fromYaw: mesh.rotation.y,
      yaw: Math.atan2(d.x - f.x, d.z - f.z),
      to: { x: to.x, y: to.y }
    };
    mesh.position.set(f.x, 0, f.z);
    mesh.userData.gx = from.x;
    mesh.userData.gy = from.y;
    mesh.userData.motion = 'move';
    if (playAudio) playSfx('hop');
  };
  VoxelBoardScene.prototype.updateOpeningStepMove = function (t) {
    var info = this.openingStepMove;
    if (!info || !info.mesh) return;
    var e = ease.inOutCubic(t);
    info.mesh.position.x = info.fx + (info.dx - info.fx) * e;
    info.mesh.position.z = info.fz + (info.dz - info.fz) * e;
    info.mesh.position.y = Math.sin(t * Math.PI) * 0.16;
    info.mesh.rotation.y = ease.lerpAngle(info.fromYaw, info.yaw, e);
  };
  VoxelBoardScene.prototype.finishOpeningStepMove = function (actorId, to) {
    var info = this.openingStepMove;
    var mesh = info && info.mesh ? info.mesh : this.unitMeshes.get(txt(actorId));
    this.openingStepMove = null;
    if (!mesh || !to) return;
    var p = gridToWorld(to.x, to.y);
    mesh.position.set(p.x, 0, p.z);
    mesh.userData.gx = to.x;
    mesh.userData.gy = to.y;
    mesh.userData.motion = null;
    this.resetMeshPose(mesh);
  };
  VoxelBoardScene.prototype.startOpeningDrop = function (placements, playAudio) {
    var self = this;
    var list = asList(placements);
    this.openingDrop = { items: [], landed: false, playAudio: !!playAudio };
    list.forEach(function (placement) {
      var id = txt(placement && placement.unit_id);
      var pos = coord(placement && placement.pos);
      if (!id || !pos) return;
      var snapshot = isObj(placement.unit) ? placement.unit : { id: id, side: 'mech', kind: 'mech_a', pos: pos };
      var kind = unitAssetKind(snapshot);
      self.removeGhost(id);
      var mesh = self.unitMeshes.get(id);
      if (mesh && mesh.userData.kind !== kind) {
        self.unitsGroup.remove(mesh);
        disposeObject(mesh);
        self.unitMeshes.delete(id);
        mesh = null;
      }
      if (!mesh) {
        mesh = createArticulatedUnit(kind, snapshot);
        mesh.userData = { id: id, kind: kind, gx: pos.x, gy: pos.y, idlePhase: Math.random() * 6.28, lastYaw: 0, hp: snapshot.hp, maxHp: snapshot.max_hp, explicitTeam: extractExplicitTeamSpec(snapshot) !== null, teamPaletteKey: resolveUnitTeamPalette(snapshot).key };
        self.unitsGroup.add(mesh);
        self.unitMeshes.set(id, mesh);
      } else {
        self.resetMeshPose(mesh);
        var dropPal = resolveUnitTeamPalette(snapshot);
        mesh.userData.explicitTeam = extractExplicitTeamSpec(snapshot) !== null;
        if (mesh.userData.teamPaletteKey !== dropPal.key) applyTeamPaletteToObject(mesh, dropPal);
      }
      var p = gridToWorld(pos.x, pos.y);
      mesh.position.set(p.x, OPENING_DROP_HEIGHT, p.z);
      mesh.rotation.y = 0;
      mesh.scale.setScalar(snapshot.disabled ? 0.76 : 1);
      mesh.userData.gx = pos.x;
      mesh.userData.gy = pos.y;
      mesh.userData.lastYaw = 0;
      mesh.userData.hp = snapshot.hp;
      mesh.userData.maxHp = snapshot.max_hp;
      self.openingDrop.items.push({ id: id, mesh: mesh, pos: { x: pos.x, y: pos.y }, pivot: mesh.getObjectByName('bodyPivot') });
    });
  };
  VoxelBoardScene.prototype.updateOpeningDrop = function (t) {
    if (!this.openingDrop) return;
    var fall = 0.78;
    var p = Math.min(1, Math.max(0, t / fall));
    var y = OPENING_DROP_HEIGHT * (1 - p * p);
    var landed = t >= fall;
    var landT = landed ? Math.min(1, (t - fall) / (1 - fall)) : 0;
    var squash = landed ? Math.sin(landT * Math.PI) : 0;
    for (var i = 0; i < this.openingDrop.items.length; i++) {
      var item = this.openingDrop.items[i];
      if (!item.mesh) continue;
      item.mesh.position.y = landed ? 0 : y;
      if (item.pivot) item.pivot.scale.set(1 + 0.16 * squash, 1 - 0.24 * squash, 1 + 0.16 * squash);
    }
    if (landed && !this.openingDrop.landed) {
      this.openingDrop.landed = true;
      for (var j = 0; j < this.openingDrop.items.length; j++) {
        var it = this.openingDrop.items[j];
        if (!it.mesh) continue;
        var wp = gridToWorld(it.pos.x, it.pos.y);
        this.spawnParticles(wp.x, 0.04, wp.z, 0xcbd5e1, 7, 1.15, 1.1, 0.04, 0.07);
      }
      this.triggerShake(0.10, 0.16, 1, 1);
      if (this.openingDrop.playAudio) playSfx('land');
    }
  };
  VoxelBoardScene.prototype.finishOpeningDrop = function () {
    if (!this.openingDrop) return;
    this.openingDrop.items.forEach(function (item) {
      var mesh = item.mesh;
      if (!mesh) return;
      var p = gridToWorld(item.pos.x, item.pos.y);
      mesh.position.set(p.x, 0, p.z);
      if (item.pivot) item.pivot.scale.set(1, 1, 1);
      mesh.userData.gx = item.pos.x;
      mesh.userData.gy = item.pos.y;
    });
    this.openingDrop = null;
  };
  VoxelBoardScene.prototype.playBuildingImpact = function (target, playAudio) {
    var p = coord(target);
    if (!p) return;
    var pos = gridToWorld(p.x, p.y);
    this.triggerShake(0.16, 0.22, 1, 1);
    this.spawnVoxelProp('vfx_impact_burst', p.x, p.y, 0.04, 0.42, 0.95);
    this.spawnParticles(pos.x, 0.35, pos.z, 0xf97316, 16, 2.4, 3.2, 0.06, 0.11);
    if (playAudio) playSfx('boom');
  };
  VoxelBoardScene.prototype.playOpeningAttack = function (info, playAudio) {
    if (!isObj(info) || !info.hasAttack) return;
    var actorMesh = this.unitMeshes.get(txt(info.actorId));
    if (!actorMesh) return;
    if (!info.target) return;
    var from = isObj(info.origin) ? info.origin : { x: actorMesh.userData.gx, y: actorMesh.userData.gy };
    if (info.kindKey === 'melee') {
      this.animateEnemyMelee(actorMesh, [info.target.x, info.target.y], playAudio, noop);
    } else {
      this.animateEnemyProjectile(actorMesh, [from.x, from.y], [info.target.x, info.target.y], playAudio, noop);
    }
  };
  VoxelBoardScene.prototype.playOpeningImpact = function (info, playAudio) {
    this.hitstop = 0;
    if (!isObj(info) || !info.hasAttack) return;
    if (asList(info.victims).length) this.animateVictims(info.victims, playAudio, noop);
    if (info.buildingHit && info.target) this.playBuildingImpact(info.target, playAudio);
    if (asList(info.terrainChanges).length) {
      this.spawnTerrainImpactEffects(info.terrainChanges, info.target ? [info.target.x, info.target.y] : null, playAudio);
    }
  };
  VoxelBoardScene.prototype.isOpeningActive = function () {
    return !!(this.openingTimeline && this.openingTimeline.active);
  };

  VoxelBoardScene.prototype.cancelAnimations = function () {
    this.seqToken += 1;
    this.cancelOpening(false);
    this.openingFinalState = null;
    this.openingDrop = null;
    this.debugAction = null;
    this.activeTweens = [];
    this.hitstop = 0;
    this.shakeTime = 0;
    this.shakeAmp = 0;
    this.boardRoot.position.set(0, 0, 0);
    for (var i = this.tempProps.length - 1; i >= 0; i--) this.fxGroup.remove(this.tempProps[i].mesh);
    this.tempProps = [];
    this.unitMeshes.forEach(function (mesh) { this.resetMeshPose(mesh); }, this);
  };

  VoxelBoardScene.prototype.resetMeshPose = function (mesh) {
    if (!mesh) return;
    mesh.userData.motion = null;
    mesh.position.y = 0;
    var pivot = mesh.getObjectByName('bodyPivot');
    if (!pivot) return;
    pivot.position.set(0, 0, 0);
    pivot.rotation.set(0, 0, 0);
    pivot.scale.set(1, 1, 1);
    var fist = pivot.getObjectByName('fist');
    if (fist) fist.position.set(0, 0, 0);
    var barrel = pivot.getObjectByName('barrel');
    if (barrel) barrel.position.set(0, 0, 0);
    var sac = pivot.getObjectByName('sac');
    if (sac) sac.scale.set(1, 1, 1);
    var fl = pivot.getObjectByName('hitFlash');
    if (fl) fl.material.opacity = 0;
  };

  VoxelBoardScene.prototype.commitState = function (state) {
    this.emptyFlag = false;
    this.boardRoot.visible = true;
    var units = unitsFromState(state);
    var seen = {};
    var self = this;
    units.forEach(function (unit) {
      var id = txt(unit.id);
      if (!id) return;
      seen[id] = true;
      var kind = unitAssetKind(unit);
      var mesh = self.unitMeshes.get(id);
      var createdMesh = false;
      if (mesh && mesh.userData.kind !== kind) {
        self.unitsGroup.remove(mesh);
        disposeObject(mesh);
        self.unitMeshes.delete(id);
        mesh = null;
      }
      if (!mesh) {
        mesh = createArticulatedUnit(kind, unit);
        mesh.userData = { id: id, kind: kind, gx: 0, gy: 0, idlePhase: Math.random() * 6.28, lastYaw: 0, hp: unit.hp, explicitTeam: extractExplicitTeamSpec(unit) !== null, teamPaletteKey: resolveUnitTeamPalette(unit).key };
        self.unitsGroup.add(mesh);
        self.unitMeshes.set(id, mesh);
        createdMesh = true;
      } else {
        var unitPal = resolveUnitTeamPalette(unit);
        mesh.userData.explicitTeam = extractExplicitTeamSpec(unit) !== null;
        if (mesh.userData.teamPaletteKey !== unitPal.key) applyTeamPaletteToObject(mesh, unitPal);
      }
      var pos = coord(unit.pos);
      if (pos) {
        var p = gridToWorld(pos.x, pos.y);
        mesh.position.set(p.x, 0, p.z);
        mesh.userData.gx = pos.x;
        mesh.userData.gy = pos.y;
      }
      self.resetMeshPose(mesh);
      mesh.position.y = unit.submerged ? -0.22 : 0;
      mesh.scale.setScalar(unit.disabled ? 0.76 : 1);
      var yaw = createdMesh ? 0 : (mesh.userData.lastYaw || 0);
      if (createdMesh && isObj(unit.intent) && lookup(DIR_INFO, txt(unit.intent.dir))) yaw = DIR_INFO[txt(unit.intent.dir)].yaw;
      mesh.rotation.y = yaw;
      mesh.userData.lastYaw = yaw;
      mesh.userData.hp = unit.hp;
      mesh.userData.maxHp = unit.max_hp;
    });
    Array.from(this.unitMeshes.entries()).forEach(function (entry) {
      if (seen[entry[0]]) return;
      self.unitsGroup.remove(entry[1]);
      disposeObject(entry[1]);
      self.unitMeshes.delete(entry[0]);
    });
    this.currentState = state;
    this.rebuildMarkers(state);
  };

  VoxelBoardScene.prototype.rebuildMarkers = function (state) {
    this.clearMarkers();
    if (!state) return;
    var deploying = isDeployState(state);
    var terminal = isTerminalStatus(state.status);
    if (!terminal) {
      unitsFromState(state).forEach(function (unit) {
        if (unit.side !== 'enemy') return;
        var info = computeIntent(state, unit);
        if (!info || info.attack === false || !info.target) return;
        if (info.hitType === 'edge') return;
        if (info.kind === 'projectile') {
          if (!asList(info.path).length) return;
        } else if (info.kind === 'artillery') {
          if (!info.target) return;
        } else if (info.hitType !== 'unit' && info.hitType !== 'building') {
          return;
        }
        var intentMarker = createDangerMarker(info);
        intentMarker.name = 'intent-marker';
        this.markersGroup.add(intentMarker);
      }, this);
    }
    var self = this;
    coordMapEntries(state.tile_statuses).forEach(function (entry) {
      var statuses = toValueList(entry.value).map(normalizeStatusKey);
      statuses.forEach(function (status) {
        var statusPos = gridToWorld(entry.pos.x, entry.pos.y);
        var mesh = null;
        if (status === 'SMOKE') {
          mesh = createVoxelOverlay('vfx_status_smoke', 1.04, false, {
            transparent: true,
            matteOpacity: 0.52,
            emissiveOpacity: 0.24,
            depthWrite: false,
            renderOrder: 6
          });
          if (mesh) {
            mesh.position.set(statusPos.x, 0.02, statusPos.z);
            mesh.userData.animKind = 'smoke';
            mesh.userData.baseY = 0.02;
          }
        } else if (status === 'FIRE') {
          mesh = createVoxelOverlay('vfx_status_fire', 0.96, false);
          if (mesh) {
            mesh.position.set(statusPos.x, 0.01, statusPos.z);
            mesh.userData.animKind = 'fire';
          }
        } else if (status === 'ACID') {
          mesh = createVoxelOverlay('vfx_status_acid', 0.98, false);
          if (mesh) {
            mesh.position.set(statusPos.x, 0.01, statusPos.z);
            mesh.userData.animKind = 'acid';
            mesh.userData.baseY = 0.01;
          }
        }
        if (!mesh) {
          var statusColor = lookup(TILE_STATUS_COLORS, status);
          if (statusColor === undefined) return;
          mesh = makeSimpleCube(0.17, statusColor, statusPos.x, 0.14, statusPos.z, true);
          mesh.material.transparent = true;
          mesh.material.opacity = 0.78;
        }
        mesh.name = 'tile-status-' + status;
        self.markersGroup.add(mesh);
      });
    });
    coordMapEntries(state.building_hp).forEach(function (entry) {
      var hp = entry.value;
      if (!isInt(hp) || hp <= 1) return;
      var hpPos = gridToWorld(entry.pos.x, entry.pos.y);
      var hpMesh = createVoxelOverlay('vfx_building_reinforced', 1.0, false);
      if (hpMesh) {
        hpMesh.position.set(hpPos.x, 0.0, hpPos.z);
        hpMesh.userData.animKind = 'pulse';
      } else {
        hpMesh = makeSimpleCube(0.12, 0xf59e0b, hpPos.x, 0.22, hpPos.z, true);
        hpMesh.material.transparent = true;
        hpMesh.material.opacity = 0.85;
      }
      hpMesh.name = 'building-hp';
      self.markersGroup.add(hpMesh);
    });
    if (deploying) {
      asList(state.deploy_zone).forEach(function (zoneValue) {
        var zone = coord(zoneValue);
        if (!zone || !inBounds(zone.x, zone.y)) return;
        var zonePos = gridToWorld(zone.x, zone.y);
        var zoneMesh = createVoxelOverlay('vfx_deploy_zone', 1.0, false);
        if (zoneMesh) {
          zoneMesh.position.set(zonePos.x, 0.015, zonePos.z);
          zoneMesh.userData.animKind = 'deploy';
          zoneMesh.userData.baseY = 0.015;
        } else {
          zoneMesh = makeSimpleCube(0.15, 0x38bdf8, zonePos.x, 0.04, zonePos.z, true);
          zoneMesh.material.transparent = true;
          zoneMesh.material.opacity = 0.75;
        }
        zoneMesh.name = 'deploy-zone';
        self.markersGroup.add(zoneMesh);
      });
    }
    asList(state.active_spawns).forEach(function (spawn) {
      if (!isObj(spawn)) return;
      var spawnPosValue = coord(spawn.pos);
      if (!spawnPosValue || !inBounds(spawnPosValue.x, spawnPosValue.y)) return;
      var spawnPos = gridToWorld(spawnPosValue.x, spawnPosValue.y);
      var spawnMesh = createVoxelOverlay('vfx_spawn_burrow', 0.98, false);
      if (spawnMesh) {
        spawnMesh.position.set(spawnPos.x, 0.01, spawnPos.z);
        spawnMesh.userData.animKind = 'spawn';
      } else {
        spawnMesh = makeSimpleCube(0.14, 0xa855f7, spawnPos.x, 0.12, spawnPos.z, true);
        spawnMesh.material.transparent = true;
        spawnMesh.material.opacity = 0.8;
      }
      spawnMesh.name = 'active-spawn';
      self.markersGroup.add(spawnMesh);
    });
    if (!terminal) {
      asList(state.pending_hazards).forEach(function (hazard) {
        var kind = snakeKey(hazard && hazard.kind);
        if (kind !== 'airstrike' && kind !== 'tidal_wave') return;
        var axis = snakeKey(hazard && hazard.axis);
        var tideYaw = axis === 'column' ? (Math.PI / 2) : 0;
        hazardAffectedTiles(hazard).forEach(function (tile) {
          var hazardPos = gridToWorld(tile.x, tile.y);
          var hazardMesh = null;
          if (kind === 'airstrike' && ASSETS.vfx_hazard_airstrike) {
            var gAir = new THREE.Group();
            var airVoxels = asList(ASSETS.vfx_hazard_airstrike.voxels);
            var airSize = ASSETS.vfx_hazard_airstrike.size || [12, 10, 12];
            var frameVox = airVoxels.filter(function (v) { return v[1] === 0; });
            var beaconVox = airVoxels.filter(function (v) { return v[1] > 0; });
            if (frameVox.length) {
              var frameMesh = buildInstancedFromList(frameVox, airSize, VOX_SCALE, false);
              frameMesh.position.set(hazardPos.x, 0.015, hazardPos.z);
              gAir.add(frameMesh);
            }
            if (beaconVox.length) {
              var beaconMesh = buildInstancedFromList(beaconVox, airSize, VOX_SCALE, false);
              beaconMesh.position.set(hazardPos.x, 0.16, hazardPos.z);
              beaconMesh.name = 'hoverArrow';
              gAir.add(beaconMesh);
            }
            hazardMesh = gAir;
          } else if (kind === 'tidal_wave') {
            hazardMesh = createVoxelOverlay('vfx_hazard_tidal_wave', 1.0, false, {
              transparent: true,
              matteOpacity: 0.88,
              emissiveOpacity: 0.95
            });
            if (hazardMesh) {
              hazardMesh.position.set(hazardPos.x, 0.01, hazardPos.z);
              hazardMesh.rotation.y = tideYaw;
              hazardMesh.userData.animKind = 'tide';
              hazardMesh.userData.baseY = 0.01;
            }
          }
          if (!hazardMesh) {
            var color = kind === 'airstrike' ? 0xef4444 : 0x0ea5e9;
            hazardMesh = makeSimpleCube(0.2, color, hazardPos.x, 0.07, hazardPos.z, true);
            hazardMesh.material.transparent = true;
            hazardMesh.material.opacity = 0.5;
          }
          hazardMesh.name = 'hazard-' + kind;
          self.markersGroup.add(hazardMesh);
        });
      });
    }
    unitsFromState(state).forEach(function (unit) {
      var uPos = coord(unit.pos);
      if (!uPos || !inBounds(uPos.x, uPos.y) || unit.hp <= 0) return;
      var uStatuses = normalizeStatusList(unit.statuses);
      var wp = gridToWorld(uPos.x, uPos.y);
      if (uStatuses.indexOf('SHIELD') !== -1) {
        var shieldMesh = createVoxelOverlay('vfx_unit_shield', 1.02, false, {
          transparent: true,
          emissiveOpacity: 0.30,
          depthWrite: false,
          renderOrder: 5
        });
        if (shieldMesh) {
          shieldMesh.position.set(wp.x, 0.02, wp.z);
          shieldMesh.name = 'unit-status-SHIELD';
          shieldMesh.userData.animKind = 'pulse';
          self.markersGroup.add(shieldMesh);
        }
      }
      if (uStatuses.indexOf('WEBBED') !== -1) {
        var webMesh = createVoxelOverlay('vfx_unit_web', 0.96, false);
        if (webMesh) {
          webMesh.position.set(wp.x, 0.015, wp.z);
          webMesh.name = 'unit-status-WEBBED';
          self.markersGroup.add(webMesh);
        }
      }
    });
  };

  VoxelBoardScene.prototype.schedule = function (delaySec, fn) {
    var tok = this.seqToken;
    var rem = delaySec;
    var wrapped = function (dt) {
      if (tok !== this.seqToken) return true;
      rem -= dt;
      wrapped._debug.rem = rem;
      if (rem <= 0) { fn(); return true; }
      return false;
    }.bind(this);
    wrapped._debug = { kind: 'schedule', delay: delaySec, rem: rem };
    this.activeTweens.push(wrapped);
  };

  VoxelBoardScene.prototype.addTween = function (durSec, onUpdate, onDone) {
    var self = this;
    var tok = this.seqToken;
    var t = 0;
    var wrapped = function (dt) {
      if (tok !== self.seqToken) return true;
      t = Math.min(1, t + dt / Math.max(0.001, durSec));
      wrapped._debug.t = t;
      onUpdate(t);
      if (t >= 1) { if (onDone) onDone(); return true; }
      return false;
    };
    wrapped._debug = { kind: 'tween', dur: durSec, t: 0 };
    this.activeTweens.push(wrapped);
  };

  VoxelBoardScene.prototype.triggerShake = function (amp, dur, dx, dz) {
    this.shakeAmp = amp;
    this.shakeTime = dur;
    this.shakeDur = dur || 0.24;
    this.shakeDir = { x: dx || 1, z: dz || 1 };
  };

  VoxelBoardScene.prototype.spawnParticles = function (wx, wy, wz, color, count, speed, upward, scaleMin, scaleMax) {
    if (scaleMin === undefined) scaleMin = 0.06;
    if (scaleMax === undefined) scaleMax = 0.13;
    for (var i = 0; i < count; i++) {
      var sz = scaleMin + Math.random() * (scaleMax - scaleMin);
      var cube = makeSimpleCube(sz, color, wx, wy, wz, true);
      var angle = Math.random() * Math.PI * 2;
      var spd = (0.35 + Math.random() * 0.95) * speed;
      this.fxGroup.add(cube);
      this.particles.push({
        mesh: cube,
        vx: Math.cos(angle) * spd,
        vy: upward * (0.55 + Math.random() * 0.7),
        vz: Math.sin(angle) * spd,
        rx: (Math.random() - 0.5) * 10,
        ry: (Math.random() - 0.5) * 10,
        life: 0.45 + Math.random() * 0.35,
        age: 0,
        baseScale: sz
      });
    }
  };

  VoxelBoardScene.prototype.spawnVoxelProp = function (assetKey, gx, gy, yOffset, dur, popScale) {
    var data = ASSETS[assetKey];
    if (!data) return;
    var prop = buildInstancedFromList(data.voxels, data.size, VOX_SCALE * (popScale || 1.0), false);
    var pos = gridToWorld(gx, gy);
    prop.position.set(pos.x, yOffset, pos.z);
    prop.scale.set(0.01, 0.01, 0.01);
    this.fxGroup.add(prop);
    this.tempProps.push({ mesh: prop, age: 0, dur: dur });
  };

  VoxelBoardScene.prototype.flashUnit = function (mesh) {
    if (!mesh) return;
    var fl = mesh.getObjectByName('hitFlash');
    if (!fl) return;
    this.addTween(0.18, function (t) { fl.material.opacity = (1 - t) * 0.85; }, function () { fl.material.opacity = 0; });
  };


  VoxelBoardScene.prototype.animateMoveHop = function (mesh, toGx, toGy, playAudio, onDone) {
    if (!mesh) { if (onDone) onDone(); return; }
    var startX = mesh.position.x;
    var startZ = mesh.position.z;
    var dst = gridToWorld(toGx, toGy);
    var dist = Math.hypot(dst.x - startX, dst.z - startZ);
    if (dist < 0.04) { if (onDone) onDone(); return; }
    var startYaw = mesh.rotation.y;
    var moveYaw = Math.atan2(dst.x - startX, dst.z - startZ);
    var pivot = mesh.getObjectByName('bodyPivot');
    var self = this;
    mesh.userData.motion = 'move';
    this.addTween(0.11, function (t) {
      mesh.rotation.y = ease.lerpAngle(startYaw, moveYaw, ease.outCubic(t));
      pivot.scale.set(1 + 0.14 * t, 1 - 0.22 * t, 1 + 0.14 * t);
    }, function () {
      mesh.userData.lastYaw = moveYaw;
      if (playAudio) playSfx('hop');
      self.spawnParticles(startX, 0.05, startZ, 0xdbeafe, 6, 1.0, 1.2, 0.04, 0.07);
      self.addTween(0.30, function (t) {
        var e = ease.inOutCubic(t);
        mesh.position.x = startX + (dst.x - startX) * e;
        mesh.position.z = startZ + (dst.z - startZ) * e;
        var arc = Math.sin(t * Math.PI);
        mesh.position.y = arc * 0.58;
        pivot.scale.set(1 - 0.08 * arc, 1 + 0.18 * arc, 1 - 0.08 * arc);
        pivot.rotation.x = Math.sin(t * Math.PI) * 0.22;
      }, function () {
        mesh.position.set(dst.x, 0, dst.z);
        mesh.userData.gx = toGx;
        mesh.userData.gy = toGy;
        mesh.userData.lastYaw = moveYaw;
        mesh.userData.motion = null;
        if (playAudio) playSfx('land');
        self.spawnParticles(dst.x, 0.04, dst.z, 0xcbd5e1, 7, 1.2, 1.1, 0.04, 0.07);
        self.addTween(0.15, function (t) {
          var s = Math.sin(t * Math.PI);
          pivot.scale.set(1 + 0.18 * s, 1 - 0.24 * s, 1 + 0.18 * s);
          pivot.rotation.x = 0;
        }, function () {
          pivot.scale.set(1, 1, 1);
          if (onDone) onDone();
        });
      });
    });
  };

  VoxelBoardScene.prototype.animateWaterSink = function (victimMesh, splashGrid, playAudio, onDone) {
    if (!victimMesh) { if (onDone) onDone(); return; }
    var self = this;
    var sx = victimMesh.position.x;
    var sz = victimMesh.position.z;
    var dst = gridToWorld(splashGrid[0], splashGrid[1]);
    var pivot = victimMesh.getObjectByName('bodyPivot');
    this.flashUnit(victimMesh);
    victimMesh.userData.motion = 'knockback';
    this.addTween(0.28, function (t) {
      var e = ease.outCubic(t);
      victimMesh.position.x = sx + (dst.x - sx) * e;
      victimMesh.position.z = sz + (dst.z - sz) * e;
      victimMesh.position.y = Math.sin(t * Math.PI) * 0.72 - t * 0.15;
      pivot.rotation.x = t * Math.PI * 1.1;
      pivot.rotation.z = t * 0.7;
    }, function () {
      if (playAudio) playSfx('splash');
      self.triggerShake(0.12, 0.20, 0.6, 0.6);
      self.spawnVoxelProp('vfx_water_splash', splashGrid[0], splashGrid[1], -0.06, 0.62, 1.0);
      victimMesh.userData.gx = splashGrid[0];
      victimMesh.userData.gy = splashGrid[1];
      victimMesh.userData.motion = null;
      self.spawnParticles(dst.x, 0.18, dst.z, 0x38bdf8, 20, 2.3, 4.2, 0.06, 0.11);
      self.spawnParticles(dst.x, 0.22, dst.z, 0xecfeff, 10, 1.9, 4.8, 0.05, 0.09);
      self.addTween(0.26, function (t) {
        victimMesh.position.y = -0.15 - t * 0.75;
        var s = Math.max(0.01, 1 - t * 0.9);
        pivot.scale.setScalar(s);
      }, function () { if (onDone) onDone(); });
    });
  };

  VoxelBoardScene.prototype.animateMountainBump = function (victimMesh, bumpGrid, playAudio, onDone) {
    if (!victimMesh) { if (onDone) onDone(); return; }
    var self = this;
    var sx = victimMesh.position.x;
    var sz = victimMesh.position.z;
    var rock = gridToWorld(bumpGrid[0], bumpGrid[1]);
    var midX = sx + (rock.x - sx) * 0.58;
    var midZ = sz + (rock.z - sz) * 0.58;
    var pivot = victimMesh.getObjectByName('bodyPivot');
    this.flashUnit(victimMesh);
    victimMesh.userData.motion = 'bump';
    this.addTween(0.14, function (t) {
      victimMesh.position.x = sx + (midX - sx) * ease.outCubic(t);
      victimMesh.position.z = sz + (midZ - sz) * ease.outCubic(t);
      victimMesh.position.y = Math.sin(t * Math.PI) * 0.22;
      pivot.scale.set(1 + 0.15 * t, 1 - 0.12 * t, 1 - 0.15 * t);
    }, function () {
      if (playAudio) playSfx('bump');
      self.hitstop = 0.065;
      self.triggerShake(0.18, 0.22, rock.x - sx, rock.z - sz);
      self.spawnParticles(rock.x, 0.35, rock.z, 0xcbd5e1, 18, 2.6, 3.6, 0.06, 0.12);
      self.spawnParticles(midX, 0.28, midZ, 0x9333ea, 16, 2.4, 3.2, 0.07, 0.12);
      self.addTween(0.20, function (t) {
        victimMesh.position.x = midX + (sx - midX) * ease.outCubic(t);
        victimMesh.position.z = midZ + (sz - midZ) * ease.outCubic(t);
        pivot.scale.setScalar(Math.max(0.01, 1 - t));
        pivot.rotation.z = t * 1.4;
      }, function () {
        victimMesh.userData.motion = null;
        if (onDone) onDone();
      });
    });
  };

  VoxelBoardScene.prototype.animateKnockbackSlide = function (victimMesh, toGrid, onDone) {
    if (!victimMesh) { if (onDone) onDone(); return; }
    var self = this;
    var sx = victimMesh.position.x;
    var sz = victimMesh.position.z;
    var dst = gridToWorld(toGrid[0], toGrid[1]);
    var pivot = victimMesh.getObjectByName('bodyPivot');
    this.flashUnit(victimMesh);
    victimMesh.userData.motion = 'knockback';
    this.addTween(0.26, function (t) {
      var e = ease.outCubic(t);
      victimMesh.position.x = sx + (dst.x - sx) * e;
      victimMesh.position.z = sz + (dst.z - sz) * e;
      victimMesh.position.y = Math.sin(t * Math.PI) * 0.28;
      pivot.rotation.x = -Math.sin(t * Math.PI) * 0.35;
    }, function () {
      victimMesh.position.set(dst.x, 0, dst.z);
      victimMesh.userData.gx = toGrid[0];
      victimMesh.userData.gy = toGrid[1];
      victimMesh.userData.motion = null;
      pivot.rotation.set(0, 0, 0);
      self.spawnParticles(dst.x, 0.05, dst.z, 0xdbeafe, 6, 1.1, 1.2, 0.04, 0.07);
      if (onDone) onDone();
    });
  };

  VoxelBoardScene.prototype.animateShatter = function (victimMesh, playAudio, onDone) {
    if (!victimMesh) { if (onDone) onDone(); return; }
    var pivot = victimMesh.getObjectByName('bodyPivot');
    this.flashUnit(victimMesh);
    this.addTween(0.22, function (t) {
      pivot.scale.setScalar(Math.max(0.01, 1 - t));
      pivot.rotation.y = t * 0.9;
    }, function () { if (onDone) onDone(); });
  };

  VoxelBoardScene.prototype.animatePunch = function (actorMesh, targetGrid, playAudio, onImpact) {
    if (!actorMesh) { if (onImpact) onImpact(); return; }
    var self = this;
    var pivot = actorMesh.getObjectByName('bodyPivot');
    var fist = pivot.getObjectByName('fist');
    var targetPos = gridToWorld(targetGrid[0], targetGrid[1]);
    var startYaw = actorMesh.rotation.y;
    var atkYaw = Math.atan2(targetPos.x - actorMesh.position.x, targetPos.z - actorMesh.position.z);
    var dx = targetPos.x - actorMesh.position.x;
    var dz = targetPos.z - actorMesh.position.z;
    if (playAudio) playSfx('charge');
    this.addTween(0.18, function (t) {
      var e = ease.outCubic(t);
      actorMesh.rotation.y = ease.lerpAngle(startYaw, atkYaw, e);
      pivot.rotation.y = -0.38 * e;
      pivot.rotation.x = -0.14 * e;
      pivot.position.z = -0.12 * e;
      if (fist) fist.position.z = -0.14 * e;
    }, function () {
      actorMesh.userData.lastYaw = atkYaw;
      self.addTween(0.11, function (t) {
        var e = ease.outExpo(t);
        pivot.rotation.y = -0.38 + 0.62 * e;
        pivot.rotation.x = -0.14 + 0.34 * e;
        pivot.position.z = -0.12 + 0.34 * e;
        if (fist) fist.position.z = -0.14 + 0.56 * e;
      }, function () {
        if (playAudio) playSfx('punch');
        self.hitstop = 0.065;
        self.triggerShake(0.16, 0.22, dx, dz);
        self.spawnVoxelProp('vfx_impact_burst', targetGrid[0], targetGrid[1], 0.06, 0.42, 0.92);
        self.spawnParticles(targetPos.x, 0.32, targetPos.z, 0xf97316, 16, 2.5, 3.0, 0.06, 0.11);
        self.addTween(0.24, function (t) {
          var e = ease.outCubic(t);
          pivot.rotation.y = 0.24 * (1 - e);
          pivot.rotation.x = 0.20 * (1 - e);
          pivot.position.z = 0.22 * (1 - e);
          if (fist) fist.position.z = 0.42 * (1 - e);
        }, function () {
          pivot.rotation.set(0, 0, 0);
          pivot.position.set(0, 0, 0);
          if (fist) fist.position.set(0, 0, 0);
        });
        if (onImpact) onImpact();
      });
    });
  };

  VoxelBoardScene.prototype.animateMortar = function (actorMesh, fromGrid, targetGrid, playAudio, onImpact) {
    if (!actorMesh) { if (onImpact) onImpact(); return; }
    var self = this;
    var pivot = actorMesh.getObjectByName('bodyPivot');
    var barrel = pivot.getObjectByName('barrel');
    var p0 = gridToWorld(fromGrid[0], fromGrid[1]);
    var p1 = gridToWorld(targetGrid[0], targetGrid[1]);
    var startYaw = actorMesh.rotation.y;
    var atkYaw = Math.atan2(p1.x - p0.x, p1.z - p0.z);
    this.addTween(0.16, function (t) {
      actorMesh.rotation.y = ease.lerpAngle(startYaw, atkYaw, ease.outCubic(t));
      pivot.scale.set(1 + 0.08 * t, 1 - 0.12 * t, 1 + 0.08 * t);
    }, function () {
      actorMesh.userData.lastYaw = atkYaw;
      if (playAudio) playSfx('mortar');
      self.spawnParticles(p0.x, 0.72, p0.z, 0xe2e8f0, 10, 1.5, 2.4, 0.05, 0.09);
      self.addTween(0.24, function (t) {
        var s = Math.sin(t * Math.PI);
        pivot.scale.set(1 + 0.16 * s, 1 - 0.22 * s, 1 + 0.16 * s);
        pivot.position.z = -0.14 * s;
        if (barrel) barrel.position.y = -0.12 * s;
      }, function () {
        pivot.scale.set(1, 1, 1);
        pivot.position.set(0, 0, 0);
        if (barrel) barrel.position.set(0, 0, 0);
      });
      var shell = makeSimpleCube(0.17, 0xfacc15, p0.x, 0.72, p0.z, true);
      self.fxGroup.add(shell);
      var smokeTimer = 0;
      self.addTween(0.46, function (t) {
        var x = p0.x + (p1.x - p0.x) * t;
        var z = p0.z + (p1.z - p0.z) * t;
        var y = 0.65 + Math.sin(t * Math.PI) * 2.55 - t * 0.45;
        shell.position.set(x, y, z);
        shell.rotation.x += 0.22;
        shell.rotation.z += 0.18;
        smokeTimer += 1;
        if (smokeTimer % 2 === 0) self.spawnParticles(x, y, z, 0xf1f5f9, 1, 0.25, 0.3, 0.05, 0.08);
      }, function () {
        self.fxGroup.remove(shell);
        if (playAudio) playSfx('boom');
        self.hitstop = 0.065;
        self.triggerShake(0.18, 0.26, 1, 1);
        self.spawnVoxelProp('vfx_impact_burst', targetGrid[0], targetGrid[1], 0.04, 0.46, 1.05);
        self.spawnParticles(p1.x, 0.25, p1.z, 0xf97316, 20, 2.9, 3.6, 0.06, 0.12);
        self.spawnParticles(p1.x, 0.25, p1.z, 0xfacc15, 10, 2.2, 4.0, 0.05, 0.09);
        if (onImpact) onImpact();
      });
    });
  };

  function attackDirection(start, target) {
    if (!start || !target) return null;
    var dx = target.x - start.x;
    var dy = target.y - start.y;
    if (!dx && !dy) return { dx: 0, dy: 0 };
    if (dx === 0) return { dx: 0, dy: dy < 0 ? -1 : 1 };
    if (dy === 0) return { dx: dx < 0 ? -1 : 1, dy: 0 };
    if (Math.abs(dx) >= Math.abs(dy)) return { dx: dx < 0 ? -1 : 1, dy: 0 };
    return { dx: 0, dy: dy < 0 ? -1 : 1 };
  }

  function traceRayHit(state, start, dir) {
    if (!state || !start || !dir || (!dir.dx && !dir.dy)) return { hitType: 'none', coord: null, targetUnitId: null };
    var cur = { x: start.x, y: start.y };
    while (true) {
      var next = { x: cur.x + dir.dx, y: cur.y + dir.dy };
      if (!inBounds(next.x, next.y)) return { hitType: 'edge', coord: cur, targetUnitId: null };
      var other = unitAt(state, next.x, next.y);
      if (other) return { hitType: 'unit', coord: next, targetUnitId: other.id };
      var terrain = terrainAt(state, next.x, next.y);
      if (terrain === 'building') return { hitType: 'building', coord: next, targetUnitId: null };
      if (terrain === 'mountain' || terrain === 'cracked_mountain') return { hitType: 'mountain', coord: next, targetUnitId: null };
      cur = next;
    }
  }

  function laserRayEnd(state, start, target) {
    if (!start || !target) return null;
    if (start.x !== target.x && start.y !== target.y) return { x: target.x, y: target.y };
    var dir = attackDirection(start, target);
    if (!dir || (!dir.dx && !dir.dy)) return { x: start.x, y: start.y };
    var cur = { x: start.x, y: start.y };
    var end = null;
    while (true) {
      var next = { x: cur.x + dir.dx, y: cur.y + dir.dy };
      if (!inBounds(next.x, next.y)) break;
      end = next;
      var terrain = terrainAt(state, next.x, next.y);
      if (terrain === 'mountain' || terrain === 'cracked_mountain') break;
      cur = next;
    }
    return end || { x: start.x, y: start.y };
  }

  function isTerminalStatus(status) {
    var key = txt(status).toUpperCase();
    return key === 'WIN' || key === 'LOSE' || key === 'CIRCUIT_BROKEN';
  }

  function isDeployState(state) {
    if (!isObj(state)) return false;
    return snakeKey(state.phase) === 'deploying' || state.turn === 0;
  }

  function cloneState(value) {
    try { return JSON.parse(JSON.stringify(value)); } catch (error) { return null; }
  }
  function prefersReducedMotion() {
    try {
      if (!window.matchMedia) return false;
      return window.matchMedia('(prefers-reduced-motion: reduce)').matches;
    } catch (error) { return false; }
  }
  function openingScale() { return prefersReducedMotion() ? 0.5 : 1; }
  function openingTagsKey(state) {
    return asList(state && state.tags).map(String).sort().join('|');
  }
  function openingUnitMap(state) {
    var map = {};
    unitsFromState(state).forEach(function (unit) {
      var id = txt(unit && unit.id);
      if (id) map[id] = unit;
    });
    return map;
  }
  function openingSameCoord(a, b) {
    var ca = coord(a), cb = coord(b);
    return !!ca && !!cb && ca.x === cb.x && ca.y === cb.y;
  }
  function canonicalValue(value) {
    if (Array.isArray(value)) return value.map(canonicalValue);
    if (isObj(value)) {
      var out = {};
      Object.keys(value).sort().forEach(function (key) { out[key] = canonicalValue(value[key]); });
      return out;
    }
    return value;
  }
  function openingStateKey(state, ignoreStatus) {
    var copy = cloneState(state);
    if (!copy) return '';
    if (ignoreStatus) delete copy.status;
    return JSON.stringify(canonicalValue(copy));
  }
  function validateOpening(opening, finalState) {
    if (!isObj(opening)) return { ok: false, reason: 'opening missing' };
    if (!isInt(opening.version) || (opening.version !== 1 && opening.version !== 2)) return { ok: false, reason: 'unsupported opening version' };
    if (!looksLikeBoardState(opening.state_before_opening)) return { ok: false, reason: 'state_before_opening invalid' };
    if (!looksLikeBoardState(opening.state_after_opening)) return { ok: false, reason: 'state_after_opening invalid' };
    if (!looksLikeBoardState(finalState)) return { ok: false, reason: 'final snapshot missing' };
    if (!Array.isArray(opening.initial_enemies) || !Array.isArray(opening.placements) || !Array.isArray(opening.steps)) {
      return { ok: false, reason: 'opening arrays invalid' };
    }
    var finalStatus = txt(opening.final_status).toUpperCase();
    if (!finalStatus || finalStatus !== txt(finalState.status).toUpperCase()) {
      return { ok: false, reason: 'final_status mismatch' };
    }
    if (txt(opening.state_after_opening.status).toUpperCase() !== finalStatus) {
      return { ok: false, reason: 'state_after_opening status mismatch' };
    }
    var before = opening.state_before_opening;
    var beforeUnits = unitsFromState(before);
    var beforeById = openingUnitMap(before);
    var beforeEnemies = beforeUnits.filter(function (unit) { return unit.side === 'enemy'; });
    var seenEnemies = {};
    for (var i = 0; i < opening.initial_enemies.length; i++) {
      var enemy = opening.initial_enemies[i];
      if (!isObj(enemy)) return { ok: false, reason: 'initial enemy invalid' };
      var enemyId = txt(enemy.unit_id);
      if (!enemyId || seenEnemies[enemyId]) return { ok: false, reason: 'initial enemy id invalid' };
      var enemyPos = coord(enemy.pos);
      if (!enemyPos || !inBounds(enemyPos.x, enemyPos.y)) return { ok: false, reason: 'initial enemy position invalid' };
      if (!isInt(enemy.hp) || !isInt(enemy.max_hp) || enemy.hp < 0 || enemy.max_hp <= 0 || enemy.hp > enemy.max_hp) {
        return { ok: false, reason: 'initial enemy hp invalid' };
      }
      var enemyUnit = beforeById[enemyId];
      if (enemyUnit) {
        if (enemyUnit.side !== 'enemy') return { ok: false, reason: 'initial enemy side mismatch' };
        if (!isInt(enemyUnit.hp) || enemyUnit.hp !== enemy.hp || !isInt(enemyUnit.max_hp) || enemyUnit.max_hp !== enemy.max_hp) {
          return { ok: false, reason: 'initial enemy hp mismatch' };
        }
        if (enemy.enemy_kind !== undefined && enemy.enemy_kind !== null
          && normalizeEnemyKind(enemy.enemy_kind) !== normalizeEnemyKind(enemyUnit.enemy_kind)) {
          return { ok: false, reason: 'initial enemy kind mismatch' };
        }
      }
      seenEnemies[enemyId] = true;
    }
    for (var j = 0; j < beforeEnemies.length; j++) {
      if (!seenEnemies[txt(beforeEnemies[j].id)]) return { ok: false, reason: 'initial enemy set mismatch' };
    }
    var placedIds = {};
    var placedPositions = {};
    for (var k = 0; k < opening.placements.length; k++) {
      var placement = opening.placements[k];
      if (!isObj(placement) || !isObj(placement.unit)) return { ok: false, reason: 'placement invalid' };
      var placedId = txt(placement.unit_id);
      var placedPos = coord(placement.pos);
      if (!placedId || !placedPos || !inBounds(placedPos.x, placedPos.y)) return { ok: false, reason: 'placement position invalid' };
      if (txt(placement.unit.id) !== placedId || !openingSameCoord(placement.unit.pos, placedPos)) {
        return { ok: false, reason: 'placement unit mismatch' };
      }
      var posKey = placedPos.x + ',' + placedPos.y;
      if (placedIds[placedId] || placedPositions[posKey]) return { ok: false, reason: 'duplicate placement' };
      var placedBefore = beforeById[placedId];
      if (!placedBefore || placedBefore.side !== 'mech' || !openingSameCoord(placedBefore.pos, placedPos)) {
        return { ok: false, reason: 'placement missing from state' };
      }
      placedIds[placedId] = true;
      placedPositions[posKey] = true;
    }
    for (var m = 0; m < beforeUnits.length; m++) {
      var mech = beforeUnits[m];
      if (mech.side === 'mech' && isInt(mech.hp) && mech.hp > 0 && !mech.disabled && !placedIds[txt(mech.id)]) {
        return { ok: false, reason: 'active mech without placement' };
      }
    }
    var effective = before;
    for (var n = 0; n < opening.steps.length; n++) {
      var step = opening.steps[n];
      if (!isObj(step)) return { ok: false, reason: 'step invalid' };
      var actorId = txt(step.actor_id);
      if (!actorId) return { ok: false, reason: 'step actor invalid' };
      if (step.intent !== null && step.intent !== undefined && !isObj(step.intent)) {
        return { ok: false, reason: 'step intent invalid' };
      }
      var result = txt(step.result);
      if (result === 'skipped') {
        if (!txt(step.skip_reason)) return { ok: false, reason: 'step skip_reason missing' };
        continue;
      }
      if (result !== 'resolved') return { ok: false, reason: 'step result invalid' };
      if (!isObj(step.diff) || !looksLikeBoardState(step.state_after)) {
        return { ok: false, reason: 'step state invalid' };
      }
      var arrays = ['damage', 'displacements', 'deaths', 'terrain_changes', 'unit_status_changes', 'tile_status_changes', 'spawned_units'];
      for (var a = 0; a < arrays.length; a++) {
        var field = step.diff[arrays[a]];
        if (field !== undefined && !Array.isArray(field)) return { ok: false, reason: 'step diff invalid' };
      }
      if (!unitById(effective, actorId)) return { ok: false, reason: 'step actor missing from effective state' };
      effective = step.state_after;
    }
    var afterOpening = opening.state_after_opening;
    var terminalOpen = finalStatus !== 'PLAYING';
    if (openingStateKey(effective, terminalOpen) !== openingStateKey(afterOpening, terminalOpen)) {
      return { ok: false, reason: 'step chain does not match state_after_opening' };
    }
    var afterMap = openingUnitMap(afterOpening);
    var finalMap = openingUnitMap(finalState);
    var afterIds = Object.keys(afterMap);
    var finalIds = Object.keys(finalMap);
    if (afterIds.length !== finalIds.length) return { ok: false, reason: 'final units mismatch' };
    for (var u = 0; u < afterIds.length; u++) {
      var uid = afterIds[u];
      var afterUnit = afterMap[uid];
      var finUnit = finalMap[uid];
      if (!finUnit) return { ok: false, reason: 'final units mismatch' };
      if (txt(finUnit.side) !== txt(afterUnit.side) || txt(finUnit.kind) !== txt(afterUnit.kind)) {
        return { ok: false, reason: 'final unit kind mismatch' };
      }
      if (!isInt(finUnit.hp) || !isInt(afterUnit.hp) || finUnit.hp !== afterUnit.hp
        || !isInt(finUnit.max_hp) || !isInt(afterUnit.max_hp) || finUnit.max_hp !== afterUnit.max_hp) {
        return { ok: false, reason: 'final unit hp mismatch' };
      }
      if (normalizeEnemyKind(finUnit.enemy_kind) !== normalizeEnemyKind(afterUnit.enemy_kind)) {
        return { ok: false, reason: 'final unit kind mismatch' };
      }
      if (txt(finUnit.side) === 'mech' && !openingSameCoord(finUnit.pos, afterUnit.pos)) {
        return { ok: false, reason: 'final mech position mismatch' };
      }
    }
    if (terrainSignature(finalState) !== terrainSignature(afterOpening)) return { ok: false, reason: 'final terrain mismatch' };
    if (num(finalState.grid_hp) !== null && num(afterOpening.grid_hp) !== null && finalState.grid_hp !== afterOpening.grid_hp) {
      return { ok: false, reason: 'final grid hp mismatch' };
    }
    if (openingTagsKey(finalState) !== openingTagsKey(afterOpening)) return { ok: false, reason: 'final tags mismatch' };
    return { ok: true, opening: opening };
  }
  function sanitizeOpeningState(state) {
    if (!isObj(state) || !looksLikeBoardState(state)) return state;
    var copy = cloneState(state);
    if (!copy) return state;
    copy.units.forEach(function (unit) {
      if (isObj(unit) && unit.side === 'enemy') unit.intent = null;
    });
    return copy;
  }
  function buildOpeningRevealState(opening, finalState) {
    var before = opening.state_before_opening;
    var reveal = cloneState(before) || {};
    var enemyById = {};
    unitsFromState(before).forEach(function (unit) {
      if (unit.side === 'enemy') enemyById[txt(unit.id)] = unit;
    });
    var units = [];
    asList(opening.initial_enemies).forEach(function (enemy) {
      var id = txt(enemy && enemy.unit_id);
      var pos = coord(enemy && enemy.pos);
      if (!id || !pos) return;
      var base = isObj(enemyById[id]) ? cloneState(enemyById[id]) : null;
      var unit = base || {};
      unit.id = id;
      unit.side = 'enemy';
      unit.kind = 'enemy';
      unit.hp = enemy.hp;
      unit.max_hp = enemy.max_hp;
      unit.pos = { x: pos.x, y: pos.y };
      unit.moved = false;
      unit.acted = false;
      unit.intent = null;
      if (enemy.enemy_kind !== undefined) unit.enemy_kind = enemy.enemy_kind;
      else if (!unit.enemy_kind) unit.enemy_kind = null;
      if (!Array.isArray(unit.traits)) unit.traits = [];
      if (!Array.isArray(unit.statuses)) unit.statuses = [];
      units.push(unit);
    });
    reveal.units = units;
    var zone = Array.isArray(reveal.deploy_zone) ? reveal.deploy_zone
      : (isObj(finalState) && Array.isArray(finalState.deploy_zone) ? finalState.deploy_zone : []);
    if (zone.length) {
      reveal.deploy_zone = zone;
      reveal.phase = 'DEPLOYING';
    }
    return reveal;
  }
  function buildOpeningDroppedState(opening) {
    var dropped = sanitizeOpeningState(opening.state_before_opening);
    if (!isObj(dropped)) return dropped;
    var initialById = {};
    asList(opening.initial_enemies).forEach(function (enemy) {
      initialById[txt(enemy.unit_id)] = enemy;
    });
    var known = {};
    dropped.units.forEach(function (unit) {
      if (!isObj(unit) || unit.side !== 'enemy') return;
      var id = txt(unit.id);
      known[id] = true;
      var initial = initialById[id];
      if (!initial) return;
      var pos = coord(initial.pos);
      if (pos) unit.pos = { x: pos.x, y: pos.y };
      if (initial.enemy_kind !== undefined) unit.enemy_kind = initial.enemy_kind;
    });
    asList(opening.initial_enemies).forEach(function (enemy) {
      var id = txt(enemy.unit_id);
      if (!id || known[id]) return;
      var pos = coord(enemy.pos);
      if (!pos) return;
      dropped.units.push({
        id: id,
        side: 'enemy',
        kind: 'enemy',
        hp: isInt(enemy.hp) ? enemy.hp : 1,
        max_hp: isInt(enemy.max_hp) ? enemy.max_hp : 1,
        pos: { x: pos.x, y: pos.y },
        moved: false,
        acted: false,
        intent: null,
        enemy_kind: enemy.enemy_kind !== undefined ? enemy.enemy_kind : null,
        traits: [],
        statuses: []
      });
    });
    return dropped;
  }
  function buildOpeningStepPlan(prevState, step) {
    var intent = isObj(step.intent) ? step.intent : {};
    var actorId = txt(step.actor_id);
    var actor = unitById(prevState, actorId);
    var start = actor ? coord(actor.pos) : null;
    var baseState = prevState;
    var stateAfter = isObj(step.state_after) ? step.state_after : null;
    var diff = isObj(step.diff) ? step.diff : {};
    var afterActor = stateAfter ? unitById(stateAfter, actorId) : null;
    var afterPos = afterActor ? coord(afterActor.pos) : null;
    var stepDisp = null;
    asList(diff.displacements).forEach(function (entry) {
      if (!isObj(entry) || txt(entry.unit_id) !== actorId) return;
      var from = coord(entry.from), to = coord(entry.to);
      if (from && to && !coordEq(from, to)) stepDisp = { from: from, to: to };
    });
    var landing = start;
    if (stepDisp && start && coordEq(stepDisp.from, start)) landing = stepDisp.to;
    else if (afterPos && start && !coordEq(afterPos, start)) landing = afterPos;
    else if (!afterPos && start) {
      var wanted = coord(intent.move_to);
      if (wanted && inBounds(wanted.x, wanted.y) && !coordEq(wanted, start)) landing = wanted;
    }
    var origin = landing;
    var move = start && landing && !coordEq(start, landing) ? { from: start, to: landing } : null;
    var kindKey = snakeKey(intent.kind);
    if (kindKey !== 'melee' && kindKey !== 'projectile' && kindKey !== 'artillery') kindKey = '';
    if (!kindKey && actor) {
      var weapon = effectiveWeapon(actor);
      if (weapon === 'artillery') kindKey = 'artillery';
      else if (weapon === 'cannon' || weapon === 'laser') kindKey = 'projectile';
      else kindKey = 'melee';
    }
    var dir = lookup(DIR_INFO, snakeKey(intent.dir));
    if (!dir) dir = { dx: 0, dy: -1, yaw: Math.PI, label: '北', arrow: '↑' };
    var attackAllowed = intent.attack !== false;
    var target = null;
    if (origin && kindKey && attackAllowed) {
      if (kindKey === 'artillery') {
        var artTarget = coord(intent.target);
        if (!artTarget) artTarget = { x: origin.x + dir.dx, y: origin.y + dir.dy };
        if (inBounds(artTarget.x, artTarget.y)) target = { x: artTarget.x, y: artTarget.y };
      } else if (kindKey === 'projectile') {
        prevState = dedupeStateActor(baseState, actorId, landing);
        var hit = traceRayHit(prevState, origin, dir);
        if (hit && hit.coord && inBounds(hit.coord.x, hit.coord.y)) {
          if (!(hit.hitType === 'edge' && hit.coord.x === origin.x && hit.coord.y === origin.y)) {
            if (hit.hitType !== 'edge') target = { x: hit.coord.x, y: hit.coord.y };
          }
        }
      } else {
        var meleeTarget = { x: origin.x + dir.dx, y: origin.y + dir.dy };
        if (inBounds(meleeTarget.x, meleeTarget.y)) target = meleeTarget;
      }
    }
    var effects = target ? attackEffectsFor(baseState, stateAfter, diff, actorId, target, kindKey, null) : { victims: [], terrainChanges: [], buildingHit: false };
    var hasAttack = !!(attackAllowed && target && attackEffectsValid(effects));
    var victims = hasAttack ? effects.victims : [];
    var maxVictim = 0.15;
    victims.forEach(function (victim) {
      if (victim.outcome === 'water') maxVictim = Math.max(maxVictim, 0.58);
      else if (victim.outcome === 'bump') maxVictim = Math.max(maxVictim, 0.38);
      else if (victim.outcome === 'slide') maxVictim = Math.max(maxVictim, 0.30);
      else if (victim.killed || victim.outcome === 'shatter') maxVictim = Math.max(maxVictim, 0.24);
      else maxVictim = Math.max(maxVictim, 0.20);
    });
    var attackDur = hasAttack ? (kindKey === 'melee' ? 0.29 : 0.53) : 0;
    var impactDur = hasAttack ? maxVictim + 0.12 : 0;
    return {
      actorId: actorId,
      actorKind: actor ? unitAssetKind(actor) : null,
      kindKey: kindKey,
      intent: intent,
      start: start,
      origin: origin,
      landing: landing,
      move: move,
      moveDur: move ? 0.42 : 0,
      target: hasAttack ? target : null,
      hasAttack: hasAttack,
      dir: dir,
      diff: diff,
      victims: victims,
      terrainChanges: hasAttack ? effects.terrainChanges : [],
      buildingHit: hasAttack && effects.buildingHit,
      attackDur: attackDur,
      impactDur: impactDur
    };
  }
  function openingRepositionMovers(opening) {
    var beforeById = openingUnitMap(opening.state_before_opening);
    var movers = [];
    asList(opening.initial_enemies).forEach(function (enemy) {
      var id = txt(enemy && enemy.unit_id);
      if (!id) return;
      var unit = beforeById[id];
      if (!unit) { movers.push({ id: id, pos: null }); return; }
      var pos = coord(enemy.pos);
      if (!pos || !openingSameCoord(unit.pos, pos)) movers.push({ id: id, pos: coord(unit.pos) });
    });
    return movers;
  }
  function openingRepositionNeeded(opening) {
    return openingRepositionMovers(opening).length > 0;
  }
  function openingHandoffMovers(opening, finalState) {
    var finalMap = openingUnitMap(finalState);
    var movers = [];
    unitsFromState(opening.state_after_opening).forEach(function (unit) {
      if (!isObj(unit) || unit.side !== 'enemy') return;
      var id = txt(unit.id);
      var fin = finalMap[id];
      if (!fin) return;
      var pos = coord(fin.pos);
      if (pos && !openingSameCoord(unit.pos, pos)) movers.push({ id: id, pos: pos });
    });
    return movers;
  }
  function openingHandoffMoveNeeded(opening, finalState) {
    return openingHandoffMovers(opening, finalState).length > 0;
  }
  function openingSchedule(opening, finalState) {
    var scale = openingScale();
    var repositionMovers = openingRepositionMovers(opening);
    var handoffMovers = openingHandoffMovers(opening, finalState);
    var repositionUnit = 0.30 * scale;
    var handoffUnit = 0.26 * scale;
    var schedule = {
      reveal: 0.62 * scale,
      placement: 0.42 * scale,
      drop: 0.62 * scale,
      land: 0.18 * scale,
      repositionUnit: repositionUnit,
      reposition: repositionMovers.length ? Math.max(0.55 * scale, repositionUnit * repositionMovers.length + 0.10 * scale) : 0,
      repositionCount: repositionMovers.length,
      skipped: 0.20 * scale,
      settle: 0.12 * scale,
      openingSettle: 0.10 * scale,
      handoffUnit: handoffUnit,
      handoffMove: handoffMovers.length ? Math.max(0.42 * scale, handoffUnit * handoffMovers.length + 0.10 * scale) : 0,
      handoffCount: handoffMovers.length,
      handoff: 0.22 * scale,
      steps: []
    };
    var effective = opening.state_before_opening;
    asList(opening.steps).forEach(function (step, index) {
      if (step.result === 'resolved') {
        var info = buildOpeningStepPlan(effective, step);
        schedule.steps.push({
          kind: 'resolved',
          index: index,
          actorId: txt(step.actor_id),
          info: info,
          hasAttack: info.hasAttack,
          move: info.moveDur * scale,
          attack: info.hasAttack ? info.attackDur * scale : 0,
          impact: info.hasAttack ? info.impactDur * scale : 0,
          settle: schedule.settle
        });
        effective = step.state_after;
      } else {
        schedule.steps.push({
          kind: 'skipped',
          index: index,
          actorId: txt(step.actor_id),
          skipReason: txt(step.skip_reason)
        });
      }
    });
    return schedule;
  }
  function openingDurationMs(schedule, placementCount) {
    var total = schedule.reveal + schedule.placement * placementCount + schedule.drop + schedule.land
      + schedule.reposition + schedule.openingSettle + schedule.handoffMove + schedule.handoff;
    schedule.steps.forEach(function (step) {
      total += step.kind === 'resolved' ? step.move + step.attack + step.impact + step.settle : schedule.skipped;
    });
    return Math.round(total * 1000);
  }
  function openingBoundaries(opening, schedule) {
    var time = 0;
    var list = [];
    function add(key, name, duration, extra) {
      var start = time;
      time += duration;
      var entry = { key: key, name: name, startMs: Math.round(start * 1000), endMs: Math.round(time * 1000) };
      if (extra) Object.keys(extra).forEach(function (k) { entry[k] = extra[k]; });
      list.push(entry);
    }
    add('reveal', '虫群现身', schedule.reveal, {});
    opening.placements.forEach(function (placement, index) {
      add('placement', '部署轮廓', schedule.placement, { placementIndex: index, unitId: txt(placement.unit_id) });
    });
    add('drop', '空降降落', schedule.drop, {});
    add('landed', '空降完成', schedule.land, {});
    if (schedule.reposition > 0) add('reposition', '虫群就位', schedule.reposition, { count: schedule.repositionCount || 0 });
    schedule.steps.forEach(function (step) {
      if (step.kind === 'resolved') {
        if (step.move > 0) add('step-move', '行动移动', step.move, { stepIndex: step.index, actorId: step.actorId, attackKind: step.info.kindKey });
        if (step.hasAttack) {
          add('step-attack', '开局行动', step.attack, { stepIndex: step.index, actorId: step.actorId, attackKind: step.info.kindKey });
          add('step-impact', '命中', step.impact, { stepIndex: step.index, actorId: step.actorId, attackKind: step.info.kindKey });
        }
        add('step-settle', '结算', step.settle, { stepIndex: step.index, actorId: step.actorId, attackKind: step.info.kindKey });
      } else {
        add('step-skipped', '跳过', schedule.skipped, { stepIndex: step.index, actorId: step.actorId, skipReason: step.skipReason });
      }
    });
    add('opening-settle', '开局结算', schedule.openingSettle, {});
    if (schedule.handoffMove > 0) add('handoff-move', '回合交接', schedule.handoffMove, { count: schedule.handoffCount || 0 });
    add('handoff', '交接完成', schedule.handoff, {});
    return list;
  }

  function applyDiffToState(beforeState, diff) {
    if (!isObj(beforeState) || !isObj(diff)) return beforeState;
    var state = JSON.parse(JSON.stringify(beforeState));
    if (!Array.isArray(state.units)) state.units = [];
    asList(diff.terrain_changes).forEach(function (change) {
      var p = coord(change && change.pos);
      if (!p || !inBounds(p.x, p.y) || !Array.isArray(state.terrain) || !Array.isArray(state.terrain[p.x])) return;
      state.terrain[p.x][p.y] = normalizeTerrainKey(change.after);
    });
    if (num(diff.grid_hp_after) !== null) state.grid_hp = diff.grid_hp_after;
    asList(diff.tile_status_changes).forEach(function (change) {
      var p = coord(change && change.pos);
      if (!p || !inBounds(p.x, p.y)) return;
      if (!isObj(state.tile_statuses)) state.tile_statuses = {};
      var after = toValueList(change.after).map(normalizeStatusKey).filter(function (item) { return item.length > 0; });
      var key = p.x + ',' + p.y;
      if (after.length) state.tile_statuses[key] = after;
      else delete state.tile_statuses[key];
    });
    asList(diff.unit_status_changes).forEach(function (change) {
      var unit = unitById(state, txt(change && change.unit_id));
      if (!unit) return;
      var after = change.after !== undefined ? change.after : change.statuses_after;
      unit.statuses = toValueList(after).map(normalizeStatusKey).filter(function (item) { return item.length > 0; });
    });
    asList(diff.damage).forEach(function (entry) {
      var unit = unitById(state, txt(entry && entry.unit_id));
      if (!unit) return;
      if (isInt(entry.hp_after)) unit.hp = entry.hp_after;
      var to = coord(entry.to);
      if (to) unit.pos = to;
    });
    asList(diff.displacements).forEach(function (entry) {
      var unit = unitById(state, txt(entry && entry.unit_id));
      var to = coord(entry && entry.to);
      if (unit && to) unit.pos = to;
    });
    asList(diff.deaths).forEach(function (entry) {
      var id = txt(entry && entry.unit_id);
      if (!id) return;
      state.units = state.units.filter(function (unit) { return txt(unit && unit.id) !== id; });
    });
    asList(diff.spawned_units).forEach(function (entry) {
      if (!isObj(entry)) return;
      var id = txt(entry.unit_id);
      var p = coord(entry.pos);
      if (!id || !p || unitById(state, id)) return;
      var hp = isInt(entry.hp) ? entry.hp : 1;
      state.units.push({ id: id, side: txt(entry.side) || 'enemy', kind: txt(entry.kind) || 'enemy', hp: hp, max_hp: hp, pos: p, moved: false, acted: false, intent: null, weapon: null, enemy_kind: entry.enemy_kind || null, traits: asList(entry.traits), statuses: [], submerged: false, disabled: false });
    });
    return state;
  }

  function diffHasChanges(diff) {
    if (!isObj(diff)) return false;
    if (asList(diff.terrain_changes).length || asList(diff.tile_status_changes).length || asList(diff.damage).length || asList(diff.displacements).length || asList(diff.deaths).length || asList(diff.unit_status_changes).length || asList(diff.spawned_units).length) return true;
    return num(diff.grid_hp_before) !== null && num(diff.grid_hp_after) !== null && diff.grid_hp_before !== diff.grid_hp_after;
  }

  VoxelBoardScene.prototype.animateCannon = function (actorMesh, fromGrid, targetGrid, playAudio, onImpact) {
    if (!actorMesh) { if (onImpact) onImpact(); return; }
    var self = this;
    var pivot = actorMesh.getObjectByName('bodyPivot');
    var barrel = pivot ? pivot.getObjectByName('barrel') : null;
    var p0 = gridToWorld(fromGrid[0], fromGrid[1]);
    var p1 = gridToWorld(targetGrid[0], targetGrid[1]);
    var startYaw = actorMesh.rotation.y;
    var atkYaw = Math.atan2(p1.x - p0.x, p1.z - p0.z);
    if (playAudio) playSfx('charge');
    this.addTween(0.12, function (t) {
      actorMesh.rotation.y = ease.lerpAngle(startYaw, atkYaw, ease.outCubic(t));
      pivot.position.z = 0.08 * ease.outCubic(t);
    }, function () {
      actorMesh.userData.lastYaw = atkYaw;
      if (playAudio) playSfx('mortar');
      if (barrel) barrel.position.z = -0.10;
      var beam = makeSimpleCube(0.12, 0xfff59d, p0.x, 0.42, p0.z, true);
      self.fxGroup.add(beam);
      var distance = Math.hypot(p1.x - p0.x, p1.z - p0.z);
      self.addTween(0.16, function (t) {
        var x = p0.x + (p1.x - p0.x) * t;
        var z = p0.z + (p1.z - p0.z) * t;
        beam.position.set(x, 0.42, z);
        beam.scale.set(0.12, 0.12, Math.max(0.12, distance));
      }, function () {
        self.fxGroup.remove(beam);
        self.hitstop = 0.05;
        self.triggerShake(0.1, 0.16, p1.x - p0.x, p1.z - p0.z);
        self.spawnVoxelProp('vfx_impact_burst', targetGrid[0], targetGrid[1], 0.05, 0.42, 0.95);
        self.spawnParticles(p1.x, 0.3, p1.z, 0xfff59d, 16, 2.4, 3.0, 0.06, 0.11);
        self.addTween(0.16, function (t) {
          pivot.position.z = 0.08 * (1 - t);
          if (barrel) barrel.position.z = -0.10 * (1 - t);
        }, function () {
          pivot.position.set(0, 0, 0);
          if (barrel) barrel.position.set(0, 0, 0);
        });
        if (onImpact) onImpact();
      });
    });
  };

  VoxelBoardScene.prototype.animateGrapple = function (actorMesh, targetGrid, playAudio, onImpact) {
    if (!actorMesh) { if (onImpact) onImpact(); return; }
    var self = this;
    var pivot = actorMesh.getObjectByName('bodyPivot');
    var p0 = gridToWorld(actorMesh.userData.gx, actorMesh.userData.gy);
    var p1 = gridToWorld(targetGrid[0], targetGrid[1]);
    var startYaw = actorMesh.rotation.y;
    var atkYaw = Math.atan2(p1.x - p0.x, p1.z - p0.z);
    if (playAudio) playSfx('charge');
    this.addTween(0.16, function (t) {
      actorMesh.rotation.y = ease.lerpAngle(startYaw, atkYaw, ease.outCubic(t));
      if (pivot) pivot.position.z = 0.04 * ease.outCubic(t);
    }, function () {
      actorMesh.userData.lastYaw = atkYaw;
      if (playAudio) playSfx('mortar');
      var distance = Math.hypot(p1.x - p0.x, p1.z - p0.z);
      var tether = makeSimpleCube(0.08, 0x84cc16, (p0.x + p1.x) / 2, 0.46, (p0.z + p1.z) / 2, true);
      tether.rotation.y = atkYaw;
      tether.scale.set(0.08, 0.08, Math.max(0.08, distance));
      tether.material.transparent = true;
      self.fxGroup.add(tether);
      self.spawnParticles(p1.x, 0.35, p1.z, 0x84cc16, 10, 1.8, 2.2, 0.05, 0.09);
      self.addTween(0.24, function (t) {
        tether.material.opacity = 1 - t;
        tether.scale.x = 0.08 * (1 - t * 0.4);
      }, function () {
        self.fxGroup.remove(tether);
        if (pivot) pivot.position.set(0, 0, 0);
        if (onImpact) onImpact();
      });
    });
  };

  VoxelBoardScene.prototype.animateSmokePulse = function (actorMesh, targetGrid, playAudio, onImpact) {
    var self = this;
    var pivot = actorMesh ? actorMesh.getObjectByName('bodyPivot') : null;
    var targetPos = gridToWorld(targetGrid[0], targetGrid[1]);
    if (playAudio) playSfx('charge');
    this.addTween(0.18, function (t) {
      if (pivot) pivot.scale.set(1 + 0.10 * t, 1 - 0.08 * t, 1 + 0.10 * t);
    }, function () {
      if (pivot) pivot.scale.set(1, 1, 1);
      if (playAudio) playSfx('bump');
      self.spawnParticles(targetPos.x, 0.34, targetPos.z, 0x94a3b8, 22, 2.2, 2.8, 0.07, 0.13);
      self.spawnParticles(targetPos.x, 0.42, targetPos.z, 0xcbd5e1, 12, 1.5, 2.2, 0.06, 0.11);
      if (onImpact) onImpact();
    });
  };

  VoxelBoardScene.prototype.spawnTerrainImpactEffects = function (changes, skipGrid, playAudio) {
    var self = this;
    asList(changes).forEach(function (change) {
      var p = coord(change && change.pos);
      if (!p || !inBounds(p.x, p.y)) return;
      if (skipGrid && skipGrid[0] === p.x && skipGrid[1] === p.y) return;
      var pos = gridToWorld(p.x, p.y);
      self.spawnVoxelProp('vfx_impact_burst', p.x, p.y, 0.04, 0.42, 0.9);
      self.spawnParticles(pos.x, 0.3, pos.z, 0xf97316, 12, 2.2, 2.8, 0.05, 0.1);
      if (playAudio) playSfx('boom');
    });
  };

  VoxelBoardScene.prototype.animateEnemyProjectile = function (shooterMesh, fromGrid, toGrid, playAudio, onImpact) {
    var self = this;
    var p0 = gridToWorld(fromGrid[0], fromGrid[1]);
    var p1 = gridToWorld(toGrid[0], toGrid[1]);
    var fire = function () {
      if (playAudio) playSfx('charge');
      self.addTween(0.24, function (t) {
        if (!shooterMesh) return;
        var pivot = shooterMesh.getObjectByName('bodyPivot');
        pivot.scale.set(1 + 0.14 * t, 1 - 0.12 * t, 1 + 0.14 * t);
        pivot.position.z = -0.10 * t;
      }, function () {
        if (shooterMesh) {
          var pivot = shooterMesh.getObjectByName('bodyPivot');
          pivot.scale.set(1, 1, 1);
          pivot.position.set(0, 0, 0);
        }
        if (playAudio) playSfx('mortar');
        var bolt = makeSimpleCube(0.18, 0x4ade80, p0.x, 0.34, p0.z, true);
        self.fxGroup.add(bolt);
        var trailStep = 0;
        self.addTween(0.28, function (t) {
          var x = p0.x + (p1.x - p0.x) * t;
          var z = p0.z + (p1.z - p0.z) * t;
          bolt.position.set(x, 0.34, z);
          bolt.rotation.x += 0.3;
          trailStep += 1;
          if (trailStep % 2 === 0) self.spawnParticles(x, 0.34, z, 0x4ade80, 1, 0.3, 0.3, 0.05, 0.08);
        }, function () {
          self.fxGroup.remove(bolt);
          if (playAudio) playSfx('boom');
          self.hitstop = 0.07;
          self.triggerShake(0.16, 0.24, p1.x - p0.x, p1.z - p0.z);
          self.spawnParticles(p1.x, 0.32, p1.z, 0x4ade80, 22, 2.8, 3.6, 0.06, 0.12);
          self.spawnParticles(p1.x, 0.28, p1.z, 0x9333ea, 14, 2.2, 3.0, 0.06, 0.11);
          if (onImpact) onImpact();
        });
      });
    };
    if (shooterMesh) {
      var aimYaw = Math.atan2(p1.x - p0.x, p1.z - p0.z);
      var startYaw = shooterMesh.rotation.y;
      var delta = ((aimYaw - startYaw + Math.PI) % (Math.PI * 2)) - Math.PI;
      if (delta < -Math.PI) delta += Math.PI * 2;
      if (Math.abs(delta) >= 0.02) {
        var turnDur = 0.12 + Math.min(0.12, Math.abs(delta) / Math.PI * 0.12);
        self.addTween(turnDur, function (t) {
          shooterMesh.rotation.y = startYaw + delta * ease.inOutCubic(t);
        }, function () {
          shooterMesh.rotation.y = aimYaw;
          shooterMesh.userData.lastYaw = aimYaw;
          fire();
        });
        return;
      }
      shooterMesh.rotation.y = aimYaw;
      shooterMesh.userData.lastYaw = aimYaw;
    }
    fire();
  };

  VoxelBoardScene.prototype.animateEnemyMelee = function (shooterMesh, targetGrid, playAudio, onImpact) {
    if (!shooterMesh) { if (onImpact) onImpact(); return; }
    var self = this;
    var pivot = shooterMesh.getObjectByName('bodyPivot');
    var targetPos = gridToWorld(targetGrid[0], targetGrid[1]);
    var startYaw = shooterMesh.rotation.y;
    var atkYaw = Math.atan2(targetPos.x - shooterMesh.position.x, targetPos.z - shooterMesh.position.z);
    if (playAudio) playSfx('charge');
    this.addTween(0.16, function (t) {
      shooterMesh.rotation.y = ease.lerpAngle(startYaw, atkYaw, ease.outCubic(t));
      pivot.rotation.x = -0.12 * t;
      pivot.position.z = -0.12 * t;
    }, function () {
      shooterMesh.userData.lastYaw = atkYaw;
      self.addTween(0.12, function (t) {
        pivot.rotation.x = -0.12 + 0.34 * t;
        pivot.position.z = -0.12 + 0.34 * t;
      }, function () {
        if (playAudio) playSfx('bump');
        self.triggerShake(0.14, 0.20, targetPos.x - shooterMesh.position.x, targetPos.z - shooterMesh.position.z);
        self.spawnParticles(targetPos.x, 0.30, targetPos.z, 0xfb7185, 12, 2.0, 2.8, 0.05, 0.10);
        if (onImpact) onImpact();
        self.addTween(0.22, function (t) {
          pivot.rotation.x = 0.22 * (1 - t);
          pivot.position.z = 0.22 * (1 - t);
        }, function () {
          pivot.rotation.set(0, 0, 0);
          pivot.position.set(0, 0, 0);
        });
      });
    });
  };

  VoxelBoardScene.prototype.animateEnemyMove = function (mesh, toGx, toGy, playAudio, onDone) {
    if (!mesh) { if (onDone) onDone(); return; }
    var startX = mesh.position.x;
    var startZ = mesh.position.z;
    var dst = gridToWorld(toGx, toGy);
    var dist = Math.hypot(dst.x - startX, dst.z - startZ);
    if (dist < 0.04) {
      mesh.position.set(dst.x, 0, dst.z);
      mesh.userData.gx = toGx;
      mesh.userData.gy = toGy;
      if (onDone) onDone();
      return;
    }
    mesh.userData.motion = 'enemy-move';
    var startYaw = mesh.rotation.y;
    var moveYaw = Math.atan2(dst.x - startX, dst.z - startZ);
    var pivot = mesh.getObjectByName('bodyPivot');
    var self = this;
    var steps = Math.max(1, Math.round(dist / (TILE_SIZE + TILE_GAP) * 1.5));
    var turnDelta = ease.lerpAngle(startYaw, moveYaw, 1) - startYaw;
    var turnDur = 0.14 + Math.min(0.16, Math.abs(turnDelta) / Math.PI * 0.16);
    var dur = 0.18 + Math.min(0.24, dist * 0.16);
    this.addTween(turnDur, function (t) {
      mesh.rotation.y = ease.lerpAngle(startYaw, moveYaw, ease.inOutCubic(t));
      if (pivot) pivot.scale.set(1 - 0.06 * t, 1 + 0.08 * t, 1 - 0.06 * t);
    }, function () {
      mesh.userData.lastYaw = moveYaw;
      if (playAudio) playSfx('hop');
      self.addTween(dur, function (t) {
        var e = ease.inOutCubic(t);
        mesh.position.x = startX + (dst.x - startX) * e;
        mesh.position.z = startZ + (dst.z - startZ) * e;
        var gait = Math.abs(Math.sin(t * Math.PI * steps * 2));
        mesh.position.y = gait * 0.05;
        if (pivot) {
          pivot.rotation.z = Math.sin(t * Math.PI * steps * 2) * 0.16;
          pivot.rotation.x = -Math.sin(t * Math.PI) * 0.08;
          pivot.scale.set(1 - 0.04 * gait, 1 + 0.05 * gait, 1 - 0.04 * gait);
        }
      }, function () {
        mesh.position.set(dst.x, 0, dst.z);
        mesh.userData.gx = toGx;
        mesh.userData.gy = toGy;
        mesh.userData.lastYaw = moveYaw;
        mesh.userData.motion = null;
        if (pivot) {
          pivot.rotation.set(0, 0, 0);
          pivot.scale.set(1, 1, 1);
        }
        self.spawnParticles(dst.x, 0.05, dst.z, 0x94a3b8, 5, 0.9, 0.9, 0.03, 0.06);
        if (onDone) onDone();
      });
    });
  };

  VoxelBoardScene.prototype.animateEnemyTurns = function (state, playAudio, onDone) {
    var self = this;
    var list = unitsFromState(state).filter(function (unit) {
      if (!isObj(unit) || unit.side !== 'enemy' || !isObj(unit.intent)) return false;
      return !!lookup(DIR_INFO, txt(unit.intent.dir));
    }).map(function (unit, index) { return { unit: unit, index: index }; }).sort(function (a, b) {
      var ao = num(a.unit.intent.order);
      var bo = num(b.unit.intent.order);
      if (ao === null) ao = 9999;
      if (bo === null) bo = 9999;
      return ao - bo || a.index - b.index;
    });
    var index = 0;
    var next = function () {
      while (index < list.length) {
        var unit = list[index].unit;
        index += 1;
        var dir = lookup(DIR_INFO, txt(unit.intent.dir));
        var mesh = self.unitMeshes.get(txt(unit.id));
        if (!dir || !mesh) continue;
        var targetYaw = dir.yaw;
        var startYaw = mesh.rotation.y;
        var delta = ((targetYaw - startYaw + Math.PI) % (Math.PI * 2)) - Math.PI;
        if (delta < -Math.PI) delta += Math.PI * 2;
        if (Math.abs(delta) < 0.02) {
          mesh.rotation.y = targetYaw;
          mesh.userData.lastYaw = targetYaw;
          continue;
        }
        var dur = 0.16 + Math.min(0.14, Math.abs(delta) / Math.PI * 0.14);
        self.addTween(dur, function (t) {
          mesh.rotation.y = startYaw + delta * ease.inOutCubic(t);
        }, function () {
          mesh.rotation.y = targetYaw;
          mesh.userData.lastYaw = targetYaw;
          self.schedule(0.04, next);
        });
        return;
      }
      if (onDone) onDone();
    };
    next();
  };

  VoxelBoardScene.prototype.animateEnemySpawn = function (unit, playAudio, onDone) {
    var id = txt(unit && unit.id);
    var pos = coord(unit && unit.pos);
    if (!id || !pos) { if (onDone) onDone(); return; }
    if (this.unitMeshes.has(id)) { if (onDone) onDone(); return; }
    var kind = unitAssetKind(unit);
    var mesh = createArticulatedUnit(kind, unit);
    var yaw = isObj(unit.intent) && lookup(DIR_INFO, txt(unit.intent.dir)) ? DIR_INFO[txt(unit.intent.dir)].yaw : 0;
    mesh.userData = { id: id, kind: kind, gx: pos.x, gy: pos.y, idlePhase: Math.random() * 6.28, lastYaw: yaw, hp: unit.hp, maxHp: unit.max_hp, explicitTeam: extractExplicitTeamSpec(unit) !== null, teamPaletteKey: resolveUnitTeamPalette(unit).key };
    var p = gridToWorld(pos.x, pos.y);
    var baseY = unit.submerged ? -0.22 : 0;
    var baseScale = unit.disabled ? 0.76 : 1;
    mesh.position.set(p.x, baseY - 0.55, p.z);
    mesh.rotation.y = yaw;
    mesh.scale.setScalar(0.15);
    this.unitsGroup.add(mesh);
    this.unitMeshes.set(id, mesh);
    var self = this;
    this.spawnParticles(p.x, 0.08, p.z, 0xa855f7, 8, 1.6, 2.0, 0.04, 0.08);
    this.addTween(0.34, function (t) {
      mesh.position.y = baseY - 0.55 * (1 - ease.outCubic(t));
      mesh.scale.setScalar(Math.max(0.01, baseScale * ease.outBack(t)));
    }, function () {
      mesh.position.set(p.x, baseY, p.z);
      mesh.scale.setScalar(baseScale);
      self.spawnParticles(p.x, 0.06, p.z, 0x94a3b8, 8, 1.3, 1.4, 0.04, 0.07);
      if (playAudio) playSfx('land');
      if (onDone) onDone();
    });
  };

  VoxelBoardScene.prototype.restorePreviewUnits = function (beforeState, actorId, playAudio, restoreYaws, onDone) {
    var self = this;
    var units = unitsFromState(beforeState).map(function (unit, index) { return { unit: unit, index: index }; }).sort(function (a, b) {
      var pa = a.unit.side === 'enemy' ? 0 : 1;
      var pb = b.unit.side === 'enemy' ? 0 : 1;
      if (pa !== pb) return pa - pb;
      var ia = txt(a.unit.id);
      var ib = txt(b.unit.id);
      if (ia < ib) return -1;
      if (ia > ib) return 1;
      return a.index - b.index;
    });
    var index = 0;
    var applyYaw = function (unit, mesh) {
      var id = txt(unit.id);
      var yaw = restoreYaws && restoreYaws[id] !== undefined ? restoreYaws[id] : (isObj(unit.intent) && lookup(DIR_INFO, txt(unit.intent.dir)) ? DIR_INFO[txt(unit.intent.dir)].yaw : 0);
      mesh.rotation.y = yaw;
      mesh.userData.lastYaw = yaw;
    };
    var next = function () {
      while (index < units.length) {
        var unit = units[index].unit;
        index += 1;
        var id = txt(unit.id);
        if (!id) continue;
        var pos = coord(unit.pos);
        if (!pos) continue;
        var mesh = self.unitMeshes.get(id);
        if (!mesh) {
          var kind = unitAssetKind(unit);
          mesh = createArticulatedUnit(kind, unit);
          var yaw = restoreYaws && restoreYaws[id] !== undefined ? restoreYaws[id] : (isObj(unit.intent) && lookup(DIR_INFO, txt(unit.intent.dir)) ? DIR_INFO[txt(unit.intent.dir)].yaw : 0);
          mesh.userData = { id: id, kind: kind, gx: pos.x, gy: pos.y, idlePhase: Math.random() * 6.28, lastYaw: yaw, hp: unit.hp, maxHp: unit.max_hp, explicitTeam: extractExplicitTeamSpec(unit) !== null, teamPaletteKey: resolveUnitTeamPalette(unit).key };
          var p = gridToWorld(pos.x, pos.y);
          mesh.position.set(p.x, unit.submerged ? -0.22 : 0, p.z);
          mesh.rotation.y = yaw;
          var baseScale = unit.disabled ? 0.76 : 1;
          mesh.scale.setScalar(0.01);
          self.unitsGroup.add(mesh);
          self.unitMeshes.set(id, mesh);
          self.flashUnit(mesh);
          self.spawnParticles(p.x, 0.28, p.z, 0x7dd3fc, 10, 1.6, 2.2, 0.04, 0.08);
          self.debugAction = { phase: 'restore', actorId: id };
          self.addTween(0.3, function (t) {
            mesh.scale.setScalar(Math.max(0.01, baseScale * ease.outBack(t)));
          }, function () {
            mesh.scale.setScalar(baseScale);
            self.schedule(0.04, next);
          });
          return;
        }
        if (mesh.userData.gx === pos.x && mesh.userData.gy === pos.y) {
          applyYaw(unit, mesh);
          continue;
        }
        self.debugAction = { phase: 'restore', actorId: id };
        var done = function (unitRef, meshRef) {
          return function () {
            applyYaw(unitRef, meshRef);
            self.schedule(0.06, next);
          };
        }(unit, mesh);
        if (id === actorId) {
          self.animateMoveHop(mesh, pos.x, pos.y, false, done);
        } else if (unit.side === 'enemy') {
          self.animateEnemyMove(mesh, pos.x, pos.y, false, done);
        } else {
          self.animateKnockbackSlide(mesh, [pos.x, pos.y], done);
        }
        return;
      }
      self.debugAction = null;
      if (onDone) onDone();
    };
    next();
  };

  VoxelBoardScene.prototype.animateVictims = function (victims, playAudio, onDone) {
    var list = asList(victims);
    if (!list.length) { this.schedule(0.08, onDone || noop); return; }
    var self = this;
    var maxDur = 0.15;
    list.forEach(function (v) {
      var mesh = self.unitMeshes.get(v.unitId);
      if (!mesh) return;
      var dest = v.to && inBounds(v.to.x, v.to.y) ? [v.to.x, v.to.y] : (v.from && inBounds(v.from.x, v.from.y) ? [v.from.x, v.from.y] : null);
      if (v.outcome === 'water' && v.to) {
        self.animateWaterSink(mesh, dest, playAudio, noop);
        maxDur = Math.max(maxDur, 0.58);
      } else if (v.outcome === 'bump' && dest) {
        self.animateMountainBump(mesh, dest, playAudio, noop);
        maxDur = Math.max(maxDur, 0.38);
      } else if (v.outcome === 'slide' && dest) {
        self.animateKnockbackSlide(mesh, dest, noop);
        maxDur = Math.max(maxDur, 0.30);
      } else if (v.killed || v.outcome === 'shatter') {
        self.animateShatter(mesh, playAudio, noop);
        maxDur = Math.max(maxDur, 0.24);
      } else {
        self.flashUnit(mesh);
        maxDur = Math.max(maxDur, 0.20);
      }
    });
    this.schedule(maxDur + 0.05, onDone || noop);
  };

  VoxelBoardScene.prototype.applyPlan = function (plan, animate, playAudio, hooks) {
    this.cancelAnimations();
    var displayState = plan && isObj(plan.displayState) ? plan.displayState : null;
    if (!displayState) { this.setEmpty(true); return; }
    this.setEmpty(false);
    if (!animate || !plan || plan.mode === 'plain') { this.syncState(displayState); return; }
    if (plan.mode === 'opening') {
      if (!isObj(plan.opening)) { this.syncState(displayState); return; }
      var openingAfter = isObj(plan.afterState) ? plan.afterState : displayState;
      this.openingFinalState = openingAfter;
      this.openingTimeline = new OpeningTimeline(this, plan, playAudio, hooks);
      return;
    }
    var beforeState = isObj(plan.beforeState) ? plan.beforeState : displayState;
    var afterState = isObj(plan.afterState) ? plan.afterState : null;
    var self = this;
    if (plan.mode === 'sim' || plan.mode === 'act') {
      if (plan.mode === 'act' && !afterState) { this.syncState(displayState); return; }
      this.syncState(beforeState);
      var simStartYaws = {};
      if (plan.mode === 'sim') {
        unitsFromState(beforeState).forEach(function (unit) {
          var id = txt(unit.id);
          var mesh = self.unitMeshes.get(id);
          if (mesh) simStartYaws[id] = mesh.rotation.y;
        });
      }
      var actorMesh = plan.actorId ? this.unitMeshes.get(plan.actorId) : null;
      if (!actorMesh) { this.syncState(displayState); return; }
      var previewState = plan.mode === 'sim' && diffHasChanges(plan.diff) ? applyDiffToState(beforeState, plan.diff) : null;
      var finish = function () {
        if (plan.mode === 'sim') {
          if (previewState) {
            self.syncState(previewState);
            self.schedule(0.55, function () {
              self.restorePreviewUnits(beforeState, plan.actorId, playAudio, simStartYaws, function () {
                self.syncState(beforeState);
              });
            });
          } else {
            self.schedule(0.14, function () { self.syncState(beforeState); });
          }
        } else {
          self.schedule(0.14, function () { self.syncState(afterState || displayState); });
        }
      };
      var runAttack = function () {
        var fromGrid = [actorMesh.userData.gx, actorMesh.userData.gy];
        if (plan.repair && !plan.attack) {
          self.flashUnit(actorMesh);
          self.spawnParticles(actorMesh.position.x, 0.35, actorMesh.position.z, 0x34d399, 12, 1.8, 2.4, 0.05, 0.09);
          finish();
          return;
        }
        if (!plan.attack) { finish(); return; }
        var weapon = plan.weapon || 'punch';
        var finishAttack = function () {
          self.animateVictims(plan.victims, playAudio, finish);
        };
        if (weapon === 'artillery') {
          self.animateMortar(actorMesh, fromGrid, [plan.attack.x, plan.attack.y], playAudio, function () {
            finishAttack();
          });
        } else if (weapon === 'cannon' || weapon === 'laser') {
          var targetHit = plan.hit && plan.hit.coord ? plan.hit.coord : plan.attack;
          if (weapon === 'laser') targetHit = plan.hit && plan.hit.coord ? plan.hit.coord : (laserRayEnd(beforeState, { x: fromGrid[0], y: fromGrid[1] }, plan.attack) || plan.attack);
          else if (plan.hit && plan.hit.hitType === 'edge') targetHit = plan.attack;
          self.animateCannon(actorMesh, fromGrid, [targetHit.x, targetHit.y], playAudio, function () {
            if (weapon === 'laser') self.spawnTerrainImpactEffects(asList(plan.diff && plan.diff.terrain_changes), [targetHit.x, targetHit.y], playAudio);
            finishAttack();
          });
        } else if (weapon === 'grapple') {
          self.animateGrapple(actorMesh, [plan.attack.x, plan.attack.y], playAudio, finishAttack);
        } else if (weapon === 'smoke_pulse') {
          self.animateSmokePulse(actorMesh, [plan.attack.x, plan.attack.y], playAudio, finishAttack);
        } else {
          self.animatePunch(actorMesh, [plan.attack.x, plan.attack.y], playAudio, function () {
            finishAttack();
          });
        }
      };
      var alreadyThere = plan.move && actorMesh.userData.gx === plan.move.x && actorMesh.userData.gy === plan.move.y;
      if (plan.move && !alreadyThere) {
        this.animateMoveHop(actorMesh, plan.move.x, plan.move.y, playAudio, function () {
          self.schedule(0.06, runAttack);
        });
      } else {
        this.schedule(0.05, runAttack);
      }
      return;
    }
    if (plan.mode === 'end' && plan.usedResolution === true && Array.isArray(plan.resolutionSteps)) {
      this.syncState(beforeState);
      var resSteps = plan.resolutionSteps;
      var resIndex = 0;
      var resDebug = function (step, phase) {
        return {
          actorId: step.actorId || step.spawnId || step.hazardKind || 'burn',
          actorKind: step.kind, landing: step.landing || step.pos || null,
          target: step.target || null, hasAttack: !!step.hasAttack, move: step.move || null,
          phase: phase, victims: asList(step.victims).map(function (victim) { return victim.unitId; })
        };
      };
      var finishResolution = function () {
        self.debugAction = null;
        self.schedule(0.14, function () {
          if (afterState) self.syncState(afterState || displayState);
          if (plan.win) {
            self.spawnParticles(0, 0.5, 0, 0x34d399, 26, 3.0, 4.2, 0.06, 0.11);
            if (playAudio) playSfx('win');
          }
        });
      };
      var nextResolutionStep = function () {
        if (resIndex >= resSteps.length) { finishResolution(); return; }
        var step = resSteps[resIndex];
        resIndex += 1;
        if (step.kind === 'hazard') {
          self.debugAction = resDebug(step, 'hazard');
          var tiles = hazardAffectedTiles(step.hazard);
          tiles.forEach(function (tile) {
            var tilePos = coord(tile);
            if (!tilePos) return;
            if (step.hazardKind === 'tidal_wave') self.spawnVoxelProp('vfx_water_splash', tilePos.x, tilePos.y, -0.06, 0.62, 1.0);
            else self.spawnVoxelProp('vfx_impact_burst', tilePos.x, tilePos.y, 0.04, 0.46, 1.0);
            var world = gridToWorld(tilePos.x, tilePos.y);
            if (step.hazardKind === 'tidal_wave') self.spawnParticles(world.x, 0.2, world.z, 0x38bdf8, 14, 2.2, 3.6, 0.05, 0.1);
            else self.spawnParticles(world.x, 0.3, world.z, 0xf97316, 16, 2.6, 3.2, 0.05, 0.1);
          });
          if (tiles.length) self.triggerShake(step.hazardKind === 'tidal_wave' ? 0.16 : 0.22, 0.26, 0.6, 0.6);
          if (playAudio && tiles.length) playSfx(step.hazardKind === 'tidal_wave' ? 'splash' : 'boom');
          self.schedule(0.18, function () {
            if (asList(step.terrainChanges).length) self.spawnTerrainImpactEffects(step.terrainChanges, null, playAudio);
            self.animateVictims(step.victims, playAudio, function () {
              self.syncState(step.afterState);
              self.schedule(0.12, nextResolutionStep);
            });
          });
          return;
        }
        if (step.kind === 'burn') {
          self.debugAction = resDebug(step, 'burn');
          self.animateVictims(step.victims, playAudio, function () {
            self.syncState(step.afterState);
            self.schedule(0.1, nextResolutionStep);
          });
          return;
        }
        if (step.kind === 'start') {
          var startMesh = self.unitMeshes.get(step.actorId);
          if (!startMesh) {
            self.syncState(step.afterState);
            self.schedule(0.08, nextResolutionStep);
            return;
          }
          var applyStartWeb = function (done) {
            var targets = asList(step.webTargets);
            targets.forEach(function (targetId) {
              var targetMesh = self.unitMeshes.get(targetId);
              if (!targetMesh) return;
              var targetPos = targetMesh.position;
              self.spawnParticles(targetPos.x, 0.35, targetPos.z, 0xe2e8f0, 14, 1.8, 2.4, 0.04, 0.09);
              self.flashUnit(targetMesh);
            });
            if (targets.length) self.schedule(0.14, done);
            else done();
          };
          if (step.move && step.landing) {
            self.debugAction = resDebug(step, 'start');
            self.animateEnemyMove(startMesh, step.landing.x, step.landing.y, playAudio, function () {
              self.debugAction = resDebug(step, 'start-web');
              applyStartWeb(function () {
                self.syncState(step.afterState);
                self.schedule(0.1, nextResolutionStep);
              });
            });
          } else {
            self.debugAction = resDebug(step, 'start-web');
            applyStartWeb(function () {
              self.syncState(step.afterState);
              self.schedule(0.1, nextResolutionStep);
            });
          }
          return;
        }
        if (step.kind === 'spawn') {
          if (step.action === 'skipped') {
            self.debugAction = resDebug(step, 'skipped');
            self.schedule(0.08, nextResolutionStep);
            return;
          }
          if (step.action === 'blocked') {
            self.debugAction = resDebug(step, 'spawn-blocked');
            var spawnPos = coord(step.pos);
            if (spawnPos) {
              var world = gridToWorld(spawnPos.x, spawnPos.y);
              self.spawnVoxelProp('vfx_impact_burst', spawnPos.x, spawnPos.y, 0.04, 0.42, 0.9);
              self.spawnParticles(world.x, 0.3, world.z, 0xa855f7, 16, 2.4, 3.0, 0.05, 0.1);
              self.triggerShake(0.14, 0.22, 0.4, 0.4);
            }
            if (playAudio) playSfx('boom');
            self.schedule(0.16, function () {
              self.animateVictims(step.victims, playAudio, function () {
                self.syncState(step.afterState);
                self.schedule(0.12, nextResolutionStep);
              });
            });
            return;
          }
          self.debugAction = resDebug(step, 'spawn');
          self.animateEnemySpawn(step.unit, playAudio, function () {
            self.syncState(step.afterState);
            self.schedule(0.12, nextResolutionStep);
          });
          return;
        }
        if (step.kind === 'enemy' && !step.skipped) {
          var actorMesh = self.unitMeshes.get(step.actorId);
          if (!actorMesh) {
            self.syncState(step.afterState);
            self.schedule(0.08, nextResolutionStep);
            return;
          }
          self.debugAction = resDebug(step, step.move ? 'move' : 'pause');
          var runResolutionAttack = function () {
            if (!step.hasAttack || !step.target || !actorMesh) {
              self.debugAction = resDebug(step, 'pause');
              self.syncState(step.afterState);
              self.schedule(0.1, nextResolutionStep);
              return;
            }
            self.debugAction = resDebug(step, 'attack');
            var onResolutionImpact = function () {
              self.debugAction = resDebug(step, 'impact');
              if (step.buildingHit && step.target) self.playBuildingImpact(step.target, playAudio);
              if (asList(step.terrainChanges).length) {
                self.spawnTerrainImpactEffects(step.terrainChanges, [step.target.x, step.target.y], playAudio);
              }
              self.animateVictims(step.victims, playAudio, function () {
                self.debugAction = resDebug(step, 'pause');
                self.syncState(step.afterState);
                self.schedule(0.12, nextResolutionStep);
              });
            };
            var fromGrid = step.landing ? [step.landing.x, step.landing.y] : [step.start.x, step.start.y];
            if (step.attackKind === 'projectile' || step.attackKind === 'artillery') {
              self.animateEnemyProjectile(actorMesh, fromGrid, [step.target.x, step.target.y], playAudio, onResolutionImpact);
            } else {
              self.animateEnemyMelee(actorMesh, [step.target.x, step.target.y], playAudio, onResolutionImpact);
            }
          };
          if (step.move && step.landing) {
            self.animateEnemyMove(actorMesh, step.landing.x, step.landing.y, playAudio, function () {
              self.debugAction = resDebug(step, 'moved');
              self.schedule(0.08, runResolutionAttack);
            });
          } else {
            self.schedule(0.08, runResolutionAttack);
          }
          return;
        }
        self.schedule(0.04, nextResolutionStep);
      };
      nextResolutionStep();
      return;
    }
    if (plan.mode === 'end') {
      this.syncState(beforeState);
      var actions = asList(plan.endActions);
      var actionIndex = 0;
      var actionDebug = function (action, phase) {
        return {
          actorId: action.actorId, landing: action.landing, target: action.target,
          hasAttack: action.hasAttack, move: action.move, phase: phase,
          victims: asList(action.victims).map(function (victim) { return victim.unitId; })
        };
      };
      var finishEnd = function () {
        var spawns = asList(plan.spawns);
        var spawnIndex = 0;
        var playExtras = function () {
          var extraVictims = asList(plan.endDeaths);
          var extraTerrain = asList(plan.endTerrain);
          var afterExtras = function () {
            var commitEnd = function () {
              self.debugAction = null;
              self.schedule(0.14, function () {
                if (afterState) self.syncState(afterState);
                if (plan.win) {
                  self.spawnParticles(0, 0.5, 0, 0x34d399, 26, 3.0, 4.2, 0.06, 0.11);
                  if (playAudio) playSfx('win');
                }
              });
            };
            commitEnd();
          };
          var playExtraTerrain = function () {
            if (extraTerrain.length) {
              self.spawnTerrainImpactEffects(extraTerrain, null, playAudio);
              self.schedule(0.24, afterExtras);
            } else {
              afterExtras();
            }
          };
          var playExtraVictim = function (index) {
            if (index >= extraVictims.length) { playExtraTerrain(); return; }
            self.animateVictims([extraVictims[index]], playAudio, function () {
              self.schedule(0.10, function () { playExtraVictim(index + 1); });
            });
          };
          playExtraVictim(0);
        };
        var nextSpawn = function () {
          if (spawnIndex >= spawns.length) { playExtras(); return; }
          var spawnUnit = spawns[spawnIndex];
          spawnIndex += 1;
          self.animateEnemySpawn(spawnUnit, playAudio, function () {
            self.schedule(0.04, nextSpawn);
          });
        };
        nextSpawn();
      };
      var nextAction = function () {
        self.debugAction = null;
        if (actionIndex >= actions.length) { finishEnd(); return; }
        var action = actions[actionIndex];
        actionIndex += 1;
        self.debugAction = actionDebug(action, action.move ? 'move' : (action.hasAttack ? 'attack' : 'pause'));
        var runAttack = function () {
          var shooter = self.unitMeshes.get(action.actorId);
          if (!action.hasAttack || !action.target || !shooter) {
            self.debugAction = actionDebug(action, 'pause');
            self.schedule(0.12, nextAction);
            return;
          }
          self.debugAction = actionDebug(action, 'attack');
          var onImpact = function () {
            self.debugAction = actionDebug(action, 'impact');
            if (action.buildingHit && action.target) self.playBuildingImpact(action.target, playAudio);
            if (asList(action.terrainChanges).length) {
              self.spawnTerrainImpactEffects(action.terrainChanges, [action.target.x, action.target.y], playAudio);
            }
            self.animateVictims(action.victims, playAudio, function () {
              self.debugAction = actionDebug(action, 'pause');
              self.schedule(0.24, nextAction);
            });
          };
          var fromGrid = action.landing ? [action.landing.x, action.landing.y] : [action.from.x, action.from.y];
          if (action.kind === 'projectile' || action.kind === 'artillery') {
            self.animateEnemyProjectile(shooter, fromGrid, [action.target.x, action.target.y], playAudio, onImpact);
          } else {
            self.animateEnemyMelee(shooter, [action.target.x, action.target.y], playAudio, onImpact);
          }
        };
        var actorMesh = self.unitMeshes.get(action.actorId);
        if (action.move) {
          if (!actorMesh) { self.schedule(0.06, runAttack); return; }
          self.animateEnemyMove(actorMesh, action.move.to.x, action.move.to.y, playAudio, function () {
            self.debugAction = actionDebug(action, 'moved');
            self.schedule(0.12, runAttack);
          });
        } else {
          self.schedule(0.08, runAttack);
        }
      };
      nextAction();
      return;
    }
    this.syncState(displayState);
  };

  function openingsSafe(placements) {
    return asList(placements).filter(function (placement) {
      return isObj(placement) && isObj(placement.pos) && txt(placement.unit_id);
    });
  }
  function OpeningTimeline(scene, plan, playAudio, hooks) {
    this.scene = scene;
    this.plan = plan;
    this.opening = plan.opening;
    this.playAudio = !!playAudio;
    this.hooks = hooks || {};
    this.schedule = isObj(plan.openingSchedule) ? plan.openingSchedule : openingSchedule(plan.opening, plan.displayState);
    this.totalMs = isInt(plan.openingDurationMs) ? plan.openingDurationMs : openingDurationMs(this.schedule, asList(plan.opening.placements).length);
    this.active = false;
    this.index = 0;
    this.phaseTime = 0;
    this.elapsed = 0;
    this.currentStageState = null;
    this.currentMeta = null;
    this.token = ++scene.openingToken;
    this.phases = this.buildPhases();
    this.start();
  }
  OpeningTimeline.prototype.setStage = function (meta, state) {
    this.currentMeta = meta;
    this.currentStageState = state || null;
    this.scene.openingDebugInfo = { active: this.active, stage: meta, elapsedMs: Math.round(this.elapsed * 1000), totalMs: this.totalMs };
    if (this.hooks && this.hooks.onStage) this.hooks.onStage(meta, state);
  };
  OpeningTimeline.prototype.buildPhases = function () {
    var scene = this.scene;
    var self = this;
    var plan = this.plan;
    var opening = this.opening;
    var schedule = this.schedule;
    var phases = [];
    var revealState = buildOpeningRevealState(opening, plan.displayState);
    var droppedState = buildOpeningDroppedState(opening);
    var beforeSanitized = sanitizeOpeningState(opening.state_before_opening);
    var afterOpeningSanitized = sanitizeOpeningState(opening.state_after_opening);
    var finalState = plan.displayState;
    var placements = asList(opening.placements);
    var stepTotal = schedule.steps.length;
    var revealMeta = { key: 'reveal', name: '虫群现身', placementIndex: -1, enemyCount: asList(opening.initial_enemies).length };
    phases.push({
      key: 'reveal', duration: schedule.reveal, meta: revealMeta,
      enter: function () {
        scene.clearGhosts();
        scene.resetVisualPose();
        scene.syncState(revealState);
        self.setStage(revealMeta, revealState);
      }
    });
    placements.forEach(function (placement, index) {
      var meta = {
        key: 'placement', name: '部署轮廓',
        placementIndex: index, placementTotal: placements.length,
        unitId: txt(placement.unit_id), pos: coord(placement.pos)
      };
      phases.push({
        key: 'placement', duration: schedule.placement, meta: meta,
        enter: function () {
          scene.addGhost(placement);
          self.setStage(meta, revealState);
        }
      });
    });
    var dropMeta = { key: 'drop', name: '空降降落', placementIndex: placements.length - 1 };
    phases.push({
      key: 'drop', duration: schedule.drop, meta: dropMeta,
      enter: function () {
        scene.startOpeningDrop(openingsSafe(placements), self.playAudio);
        self.setStage(dropMeta, revealState);
      },
      update: function (t) { scene.updateOpeningDrop(t); },
      exit: function () {
        scene.finishOpeningDrop();
        scene.resetVisualPose();
        scene.syncState(droppedState);
      }
    });
    var landedMeta = { key: 'landed', name: '空降完成', placementIndex: placements.length - 1 };
    phases.push({
      key: 'landed', duration: schedule.land, meta: landedMeta,
      enter: function () { self.setStage(landedMeta, droppedState); }
    });
    if (schedule.reposition > 0) {
      var repositionMeta = { key: 'reposition', name: '虫群就位' };
      phases.push({
        key: 'reposition', duration: schedule.reposition, meta: repositionMeta,
        enter: function () {
          scene.beginOpeningReposition(opening, schedule.reposition);
          self.setStage(repositionMeta, droppedState);
        },
        update: function (t) { scene.updateOpeningReposition(t); },
        exit: function () {
          scene.resetVisualPose();
          scene.syncState(beforeSanitized);
          self.setStage(repositionMeta, beforeSanitized);
        }
      });
    }
    var effective = opening.state_before_opening;
    schedule.steps.forEach(function (stepSchedule) {
      var step = opening.steps[stepSchedule.index];
      if (stepSchedule.kind === 'skipped') {
        var skipMeta = {
          key: 'step-skipped', name: '跳过', actorId: stepSchedule.actorId,
          skipReason: stepSchedule.skipReason, stepIndex: stepSchedule.index, stepTotal: stepTotal
        };
        phases.push({
          key: 'step-skipped', duration: schedule.skipped, meta: skipMeta,
          enter: function () { self.setStage(skipMeta, sanitizeOpeningState(effective)); }
        });
        return;
      }
      var prev = effective;
      var prevSanitized = sanitizeOpeningState(prev);
      var afterSanitized = sanitizeOpeningState(step.state_after);
      var info = stepSchedule.info;
      var moveFrom = info.start || null;
      var landing = info.landing || info.origin || null;
      var stageState = landing && info.move ? sanitizeOpeningState(dedupeStateActor(prev, stepSchedule.actorId, landing)) : prevSanitized;
      if (stepSchedule.move > 0 && info.move && moveFrom && landing) {
        var moveMeta = {
          key: 'step-move', name: '行动移动', actorId: stepSchedule.actorId,
          attackKind: info.kindKey, intent: info.intent,
          from: moveFrom, to: landing,
          stepIndex: stepSchedule.index, stepTotal: stepTotal
        };
        phases.push({
          key: 'step-move', duration: stepSchedule.move, meta: moveMeta,
          enter: function () {
            self.setStage(moveMeta, prevSanitized);
            scene.startOpeningStepMove(stepSchedule.actorId, moveFrom, landing, self.playAudio);
          },
          update: function (t) { scene.updateOpeningStepMove(t); },
          exit: function () { scene.finishOpeningStepMove(stepSchedule.actorId, landing); }
        });
      }
      if (info.hasAttack) {
        var attackMeta = {
          key: 'step-attack', name: '开局行动', actorId: stepSchedule.actorId,
          attackKind: info.kindKey, intent: info.intent,
          stepIndex: stepSchedule.index, stepTotal: stepTotal
        };
        phases.push({
          key: 'step-attack', duration: stepSchedule.attack, meta: attackMeta,
          enter: function () {
            self.setStage(attackMeta, stageState);
            scene.playOpeningAttack(info, self.playAudio);
          }
        });
        var impactMeta = {
          key: 'step-impact', name: '命中', actorId: stepSchedule.actorId,
          attackKind: info.kindKey, stepIndex: stepSchedule.index, stepTotal: stepTotal
        };
        phases.push({
          key: 'step-impact', duration: stepSchedule.impact, meta: impactMeta,
          enter: function () {
            self.setStage(impactMeta, stageState);
            scene.playOpeningImpact(info, self.playAudio);
          }
        });
      }
      var settleMeta = {
        key: 'step-settle', name: '结算', actorId: stepSchedule.actorId,
        stepIndex: stepSchedule.index, stepTotal: stepTotal
      };
      phases.push({
        key: 'step-settle', duration: stepSchedule.settle, meta: settleMeta,
        enter: function () { self.setStage(settleMeta, stageState); },
        exit: function () {
          scene.resetVisualPose();
          scene.syncState(afterSanitized);
        }
      });
      effective = step.state_after;
    });
    var openingSettleMeta = { key: 'opening-settle', name: '开局结算' };
    phases.push({
      key: 'opening-settle', duration: schedule.openingSettle, meta: openingSettleMeta,
      enter: function () {
        scene.resetVisualPose();
        scene.syncState(afterOpeningSanitized);
        self.setStage(openingSettleMeta, afterOpeningSanitized);
      }
    });
    if (schedule.handoffMove > 0) {
      var handoffMoveMeta = { key: 'handoff-move', name: '回合交接' };
      phases.push({
        key: 'handoff-move', duration: schedule.handoffMove, meta: handoffMoveMeta,
        enter: function () {
          scene.beginOpeningHandoffMove(opening, finalState, schedule.handoffMove);
          self.setStage(handoffMoveMeta, afterOpeningSanitized);
        },
        update: function (t) { scene.updateOpeningHandoffMove(t); },
        exit: function () { scene.resetVisualPose(); }
      });
    }
    var terminal = isTerminalStatus(finalState.status);
    var handoffMeta = {
      key: 'handoff', name: '交接完成', handoff: true,
      terminal: terminal, status: txt(finalState.status).toUpperCase()
    };
    phases.push({
      key: 'handoff', duration: schedule.handoff, meta: handoffMeta,
      enter: function () {
        scene.resetVisualPose();
        scene.syncState(finalState);
        self.setStage(handoffMeta, finalState);
      }
    });
    return phases;
  };
  OpeningTimeline.prototype.start = function () {
    this.active = true;
    if (!this.phases.length) { this.finish(); return; }
    this.scene.openingTimeline = this;
    this.enterPhase(0);
  };
  OpeningTimeline.prototype.enterPhase = function (index) {
    this.index = index;
    this.phaseTime = 0;
    var phase = this.phases[index];
    if (!phase) { this.finish(); return; }
    phase._entered = true;
    if (phase.enter) phase.enter();
    if (!this.active) return;
    this.scene.openingDebugInfo = { active: true, stage: phase.meta || this.currentMeta, elapsedMs: Math.round(this.elapsed * 1000), totalMs: this.totalMs };
  };
  OpeningTimeline.prototype.tick = function (dt) {
    if (!this.active) return;
    if (this.token !== this.scene.openingToken) { this.active = false; return; }
    var remaining = Math.max(0, dt);
    var guard = 0;
    while (this.active && guard < 256) {
      guard += 1;
      var phase = this.phases[this.index];
      if (!phase) { this.finish(); return; }
      if (!phase._entered) this.enterPhase(this.index);
      if (!this.active) return;
      var dur = Math.max(0, phase.duration || 0);
      if (dur > 0) {
        var step = Math.min(remaining, dur - this.phaseTime);
        this.phaseTime += step;
        remaining -= step;
        this.elapsed += step;
        var t = Math.min(1, Math.max(0, this.phaseTime / dur));
        if (phase.update) phase.update(t, this);
        if (this.phaseTime < dur - 1e-9) {
          this.scene.openingDebugInfo = { active: true, stage: phase.meta || this.currentMeta, elapsedMs: Math.round(this.elapsed * 1000), totalMs: this.totalMs };
          return;
        }
      }
      if (phase.exit) phase.exit(this);
      if (!this.active) return;
      this.index += 1;
      if (this.index >= this.phases.length) { this.finish(); return; }
      this.enterPhase(this.index);
      if (!this.active) return;
      if (remaining <= 0) {
        this.scene.openingDebugInfo = { active: true, stage: this.currentMeta, elapsedMs: Math.round(this.elapsed * 1000), totalMs: this.totalMs };
        return;
      }
    }
  };
  OpeningTimeline.prototype.finish = function () {
    if (this._done) return;
    this._done = true;
    this.active = false;
    if (this.scene.openingTimeline === this) this.scene.openingTimeline = null;
    this.scene.openingDebugInfo = { active: false, stage: this.currentMeta, elapsedMs: this.totalMs, totalMs: this.totalMs };
    if (this.hooks && this.hooks.onComplete) this.hooks.onComplete(this.currentMeta);
  };

  VoxelBoardScene.prototype.tick = function (dt, elapsed) {
    if (this.shakeTime > 0) {
      this.shakeTime = Math.max(0, this.shakeTime - dt);
      var decay = this.shakeTime / (this.shakeDur || 0.24);
      this.boardRoot.position.x = (Math.random() - 0.5) * this.shakeAmp * decay * 1.4;
      this.boardRoot.position.z = (Math.random() - 0.5) * this.shakeAmp * decay * 1.4;
    } else {
      this.boardRoot.position.set(0, 0, 0);
    }
    if (this.hitstop > 0) {
      this.hitstop = Math.max(0, this.hitstop - dt);
      if (this.openingTimeline) this.openingTimeline.tick(dt);
      return;
    }
    for (var i = this.activeTweens.length - 1; i >= 0; i--) {
      if (this.activeTweens[i](dt)) this.activeTweens.splice(i, 1);
    }
    if (this.activeTweens.length === 0 && !this.emptyFlag) {
      this.unitMeshes.forEach(function (mesh) {
        var pivot = mesh.getObjectByName('bodyPivot');
        if (!pivot) return;
        var ph = mesh.userData.idlePhase || 0;
        var b = Math.sin(elapsed * 3.6 + ph);
        pivot.scale.set(1 - b * 0.022, 1 + b * 0.032, 1 - b * 0.022);
        var isEnemy = txt(mesh.userData.kind).indexOf('enemy_') === 0;
        pivot.rotation.z = isEnemy ? Math.sin(elapsed * 2.6 + ph * 0.7) * 0.05 : 0;
        pivot.rotation.x = isEnemy ? Math.sin(elapsed * 2.0 + ph * 1.2) * 0.035 : 0;
        var sac = pivot.getObjectByName('sac');
        if (sac) {
          var sp = 1 + Math.sin(elapsed * 6.0 + ph) * 0.08;
          sac.scale.set(sp, sp, sp);
        }
      });
    }
    if (this.openingTimeline) this.openingTimeline.tick(dt);
    this.markersGroup.children.forEach(function (marker, idx) {
      var arrow = marker.getObjectByName('hoverArrow');
      if (arrow) arrow.position.y = 0.16 + Math.sin(elapsed * 5.2 + idx) * 0.09;
      var ak = marker.userData && marker.userData.animKind;
      if (ak === 'smoke') {
        var baseY = marker.userData.baseY || 0.02;
        marker.position.y = baseY + Math.sin(elapsed * 1.4 + idx * 1.3) * 0.035;
        var s = 1.0 + Math.sin(elapsed * 1.1 + idx) * 0.035;
        marker.scale.set(s, 1.0 + Math.cos(elapsed * 1.3 + idx) * 0.04, s);
      } else if (ak === 'fire') {
        var fy = 0.92 + Math.sin(elapsed * 9.5 + idx * 1.7) * 0.10;
        var fxz = 0.97 + Math.cos(elapsed * 7.2 + idx) * 0.04;
        marker.scale.set(fxz, fy, fxz);
      } else if (ak === 'acid') {
        var aBase = marker.userData.baseY || 0.01;
        marker.position.y = aBase + Math.sin(elapsed * 3.0 + idx) * 0.012;
      } else if (ak === 'tide') {
        var tBase = marker.userData.baseY || 0.01;
        marker.position.y = tBase + Math.sin(elapsed * 3.6 + idx * 0.6) * 0.025;
      } else if (ak === 'spawn') {
        var sp = 0.97 + Math.sin(elapsed * 4.2 + idx) * 0.04;
        marker.scale.set(sp, 0.96 + Math.sin(elapsed * 4.2 + idx) * 0.06, sp);
      } else if (ak === 'deploy') {
        var dBase = marker.userData.baseY || 0.015;
        marker.position.y = dBase + Math.sin(elapsed * 2.8 + idx) * 0.018;
      } else if (ak === 'pulse') {
        var ps = 1.0 + Math.sin(elapsed * 3.2 + idx) * 0.025;
        marker.scale.set(ps, ps, ps);
      }
      marker.children.forEach(function (child) {
        if (child.userData.phase !== undefined) {
          child.position.y = 0.02 + Math.max(0, Math.sin(elapsed * 6.5 - child.userData.phase)) * 0.06;
        }
      });
    });
    for (var j = this.tempProps.length - 1; j >= 0; j--) {
      var tp = this.tempProps[j];
      tp.age += dt;
      var p = tp.age / tp.dur;
      if (p >= 1) {
        this.fxGroup.remove(tp.mesh);
        this.tempProps.splice(j, 1);
      } else if (p < 0.28) {
        tp.mesh.scale.setScalar(Math.max(0.01, ease.outBack(p / 0.28)));
      } else {
        tp.mesh.scale.setScalar(Math.max(0.01, 1 - ease.outCubic((p - 0.28) / 0.72)));
      }
    }
    for (var k = this.particles.length - 1; k >= 0; k--) {
      var pt = this.particles[k];
      pt.age += dt;
      if (pt.age >= pt.life) {
        this.fxGroup.remove(pt.mesh);
        this.particles.splice(k, 1);
      } else {
        pt.vy -= 10.5 * dt;
        pt.mesh.position.x += pt.vx * dt;
        pt.mesh.position.y = Math.max(0.02, pt.mesh.position.y + pt.vy * dt);
        pt.mesh.position.z += pt.vz * dt;
        pt.mesh.rotation.x += pt.rx * dt;
        pt.mesh.rotation.y += pt.ry * dt;
        var s = pt.baseScale * (1 - pt.age / pt.life);
        pt.mesh.scale.setScalar(Math.max(0.005, s));
      }
    }
  };


  function actionParts(payload) {
    var parts = [];
    var move = coord(payload && payload.move);
    var attack = coord(payload && payload.attack);
    if (move) parts.push('move ' + coordText(move));
    if (attack) parts.push('attack ' + coordText(attack));
    if (payload && payload.repair) parts.push('repair');
    return parts;
  }
  function placementsText(value) {
    var placements = isObj(value) ? value : {};
    return Object.keys(placements).sort().map(function (id) {
      var p = coord(placements[id]);
      return id + '=' + (p ? p.x + ',' + p.y : coordText(placements[id]));
    }).join(', ');
  }
  function enumListText(value) {
    var list = toValueList(value).map(function (item) { return txt(item); }).filter(Boolean);
    return list.length ? list.join(', ') : 'none';
  }
  function appendDiffExtraBits(bits, diff) {
    if (!isObj(diff)) return;
    var terrainChanges = asList(diff.terrain_changes);
    if (terrainChanges.length) bits.push('地形：' + terrainChanges.map(function (change) { return coordText(change.pos) + ' ' + txt(change.before) + '→' + txt(change.after); }).join('、'));
    var statusChanges = asList(diff.unit_status_changes);
    if (statusChanges.length) bits.push('状态：' + statusChanges.map(function (change) {
      var beforeValue = change.before !== undefined ? change.before : change.statuses_before;
      var afterValue = change.after !== undefined ? change.after : change.statuses_after;
      return txt(change.unit_id) + ' [' + enumListText(beforeValue) + ']→[' + enumListText(afterValue) + ']';
    }).join('、'));
    var tileChanges = asList(diff.tile_status_changes);
    if (tileChanges.length) bits.push('地块状态：' + tileChanges.map(function (change) { return coordText(change.pos) + ' [' + enumListText(change.before) + ']→[' + enumListText(change.after) + ']'; }).join('、'));
    var spawned = asList(diff.spawned_units);
    if (spawned.length) bits.push('出现：' + spawned.map(function (entry) {
      var label = txt(entry.unit_id);
      if (entry.enemy_kind) label += '(' + enemyKindLabel({ side: 'enemy', enemy_kind: entry.enemy_kind }) + ')';
      else if (entry.kind) label += '(' + txt(entry.kind) + ')';
      return label + ' ' + coordText(entry.pos);
    }).join('、'));
  }
  function engineLabelSubtitle(eventType, payload) {
    var unit = txt(payload && payload.unit_id);
    var parts = actionParts(payload);
    if (eventType === 'sim') return [unit ? 'SIM · ' + unit : 'SIM', parts.length ? parts.join(', ') : 'no action specified'];
    if (eventType === 'act') return [unit ? 'ACT · ' + unit : 'ACT', parts.length ? parts.join(', ') : 'no action specified'];
    if (eventType === 'end') {
      var outcome = txt(payload && payload.outcome);
      return ['END · turn', outcome ? 'outcome ' + outcome : 'turn resolved'];
    }
    if (eventType === 'undo') return [unit ? 'UNDO · ' + unit : 'UNDO', 'move undone'];
    if (eventType === 'deploy') {
      var placementText = placementsText(payload && payload.placements);
      return ['DEPLOY', placementText || 'deploy positions'];
    }
    if (eventType === 'error') {
      var endpoint = txt(payload && payload.endpoint);
      return [endpoint ? 'ERROR · ' + endpoint : 'ERROR', preview((payload && payload.message) || 'request rejected', 100)];
    }
    if (eventType === 'circuit_break') {
      var reason = txt(payload && payload.reason);
      return ['CIRCUIT BREAK', preview((payload && payload.message) || reason || 'session terminated', 100)];
    }
    return [eventType ? eventType.replace(/_/g, ' ').toUpperCase() : 'ENGINE EVENT', preview((payload && payload.message) || 'engine event', 100)];
  }
  function piLabelSubtitle(kind, data) {
    if (kind === 'assistant') {
      var toolNames = [];
      asList(data.tool_calls).forEach(function (call) {
        var name = txt(isObj(call) && call.name);
        if (name && toolNames.indexOf(name) < 0) toolNames.push(name);
      });
      var calls = toolNames.length ? 'calls ' + toolNames.join(', ') : '';
      var previewText = preview(data.text || data.thinking || '', 88);
      return ['Model response', [calls, previewText].filter(Boolean).join(' · ') || 'empty response'];
    }
    if (kind === 'tool_result') {
      var name2 = txt(data.tool_name) || txt(isObj(data.tool_call) && data.tool_call.name);
      return [name2 ? 'Tool result · ' + name2 : 'Tool result', data.is_error ? 'error' : 'completed'];
    }
    if (kind === 'user') return ['User prompt', preview(data.text || 'prompt', 100)];
    if (kind === 'session_header') return ['Session started', txt(data.session_id) || 'pi session'];
    var label = kind ? kind.replace(/_/g, ' ').replace(/\b\w/g, function (c) { return c.toUpperCase(); }) : 'pi event';
    return [label, txt(data.raw_type) || 'model event'];
  }
  function commandText(argumentsValue) {
    if (typeof argumentsValue === 'string') return argumentsValue;
    if (Array.isArray(argumentsValue)) return argumentsValue.filter(function (item) { return typeof item === 'string'; }).join(' ');
    var args = isObj(argumentsValue) ? argumentsValue : {};
    var keys = ['command', 'cmd'];
    for (var i = 0; i < keys.length; i++) {
      var value = args[keys[i]];
      if (typeof value === 'string') return value;
      if (Array.isArray(value)) return value.filter(function (item) { return typeof item === 'string'; }).join(' ');
    }
    return '';
  }
  function commandForEvent(eventType, payload, unitId) {
    var parts = ['itb', eventType];
    if (eventType === 'sim' || eventType === 'act') {
      if (unitId) parts.push(unitId);
      var move = coord(payload.move);
      var attack = coord(payload.attack);
      if (move) parts.push('--move', move.x + ',' + move.y);
      if (attack) parts.push('--attack', attack.x + ',' + attack.y);
      if (payload.repair) parts.push('--repair');
      if (payload.thought) parts.push('--thought', JSON.stringify(payload.thought));
      return parts.join(' ');
    }
    if (eventType === 'undo') {
      if (unitId) parts.push(unitId);
      return parts.join(' ');
    }
    if (eventType === 'deploy') {
      var placements = isObj(payload.placements) ? payload.placements : {};
      Object.keys(placements).sort().forEach(function (id) {
        var p = coord(placements[id]);
        if (p) parts.push('--pos', id + '=' + p.x + ',' + p.y);
      });
      if (payload.thought) parts.push('--thought', JSON.stringify(payload.thought));
      return parts.join(' ');
    }
    if (eventType === 'end') {
      if (payload.thought) parts.push('--thought', JSON.stringify(payload.thought));
      return parts.join(' ');
    }
    return parts.join(' ');
  }
  function frameCommand(frame) {
    if (!isObj(frame)) return '';
    if (frame.stream === 'engine' && isObj(frame.engine)) {
      var eventCommandType = txt(frame.engine.event_type);
      var eventCommandPayload = isObj(frame.engine.payload) ? frame.engine.payload : {};
      if (eventCommandType === 'sim' || eventCommandType === 'act' || eventCommandType === 'end' || eventCommandType === 'undo' || eventCommandType === 'deploy') {
        return commandForEvent(eventCommandType, eventCommandPayload, txt(eventCommandPayload.unit_id));
      }
    }
    if (isObj(frame.linked_tool_call)) {
      var linkedCmd = commandText(frame.linked_tool_call.arguments);
      if (linkedCmd) return linkedCmd;
    }
    if (isObj(frame.pi)) {
      if (isObj(frame.pi.tool_call)) {
        var toolCmd = commandText(frame.pi.tool_call.arguments);
        if (toolCmd) return toolCmd;
      }
      if (frame.kind === 'assistant') {
        var calls = asList(frame.pi.tool_calls);
        if (calls.length) {
          var first = isObj(calls[0]) ? calls[0] : {};
          var firstCmd = commandText(first.arguments);
          if (firstCmd) return firstCmd;
        }
      }
    }
    if (frame.stream === 'engine' && isObj(frame.engine)) {
      var type = txt(frame.engine.event_type);
      var payload = isObj(frame.engine.payload) ? frame.engine.payload : {};
      if (type === 'sim' || type === 'act' || type === 'end' || type === 'undo' || type === 'deploy') return commandForEvent(type, payload, txt(payload.unit_id));
      if (type === 'error') return 'itb ' + (txt(payload.endpoint) || 'request');
      if (type === 'circuit_break') return 'circuit_break · ' + (txt(payload.reason) || 'terminal');
      return 'itb ' + (type || 'event');
    }
    if (frame.stream === 'pi') {
      return 'pi · ' + (txt(frame.kind) || 'event');
    }
    return txt(frame.kind).replace(/_/g, ' ') || 'replay frame';
  }
  function frameDescription(frame) {
    if (!isObj(frame)) return '';
    if (frame.stream === 'engine' && isObj(frame.engine)) {
      var type = txt(frame.engine.event_type);
      var payload = isObj(frame.engine.payload) ? frame.engine.payload : {};
      if (type === 'error') return preview(payload.message || 'request rejected', 260);
      if (type === 'circuit_break') return preview(payload.message || payload.reason || 'session terminated', 260);
      var bits = [];
      var parts = actionParts(payload);
      if (parts.length) bits.push(parts.join(', '));
      if (type === 'deploy') {
        var deployed = placementsText(payload.placements);
        if (deployed) bits.push('部署：' + deployed);
      }
      if (type === 'undo' && txt(payload.unit_id)) bits.push('撤销：' + txt(payload.unit_id));
      var diff = isObj(payload.diff) ? payload.diff : null;
      if (diff) {
        var damage = asList(diff.damage);
        if (damage.length) bits.push('伤害：' + damage.map(function (entry) { return txt(entry.unit_id) + ' -' + (entry.damage || 0) + ' HP' + (entry.killed ? '（击毁）' : ''); }).join('、'));
        var displacements = asList(diff.displacements);
        if (displacements.length) bits.push('位移：' + displacements.map(function (entry) { return txt(entry.unit_id) + ' ' + coordText(entry.from) + '→' + coordText(entry.to); }).join('、'));
        if (diff.grid_hp_before !== undefined && diff.grid_hp_after !== undefined && diff.grid_hp_before !== diff.grid_hp_after) bits.push('电网 HP ' + diff.grid_hp_before + '→' + diff.grid_hp_after);
        var tags = asList(payload.new_tags).length ? asList(payload.new_tags) : asList(diff.tags);
        if (tags.length) bits.push('标签：' + tags.join(', '));
        if (diff.threat_building_before !== undefined && diff.threat_building_after !== undefined && diff.threat_building_before !== diff.threat_building_after) bits.push('建筑威胁 ' + diff.threat_building_before + '→' + diff.threat_building_after);
        appendDiffExtraBits(bits, diff);
      }
      if (payload.thought) bits.push('思考：' + preview(payload.thought, 120));
      if (payload.outcome) bits.push('结算：' + payload.outcome);
      if (type === 'sim') bits.unshift('SIM 预测（不提交真实棋局）');
      return bits.join(' · ') || frame.subtitle || frame.label || '';
    }
    if (frame.stream === 'pi' && isObj(frame.pi)) {
      var d = frame.pi;
      if (frame.kind === 'assistant') {
        var text = txt(d.thinking) || txt(d.text);
        var calls2 = asList(d.tool_calls).map(function (call) { return isObj(call) ? txt(call.name) || 'tool' : 'tool'; });
        return [text ? preview(text, 160) : '', calls2.length ? '调用：' + calls2.join(', ') : ''].filter(Boolean).join(' · ') || '模型响应';
      }
      if (frame.kind === 'tool_result') return (d.is_error ? '工具失败：' : '工具输出：') + preview(d.output || '', 200);
      if (frame.kind === 'user') return preview(d.text || '', 220);
      if (frame.kind === 'session_header') return 'pi 会话 ' + (txt(d.session_id) || '');
      return preview(d.raw_type || frame.subtitle || frame.label, 180);
    }
    return preview(frame.subtitle || frame.label || '', 200);
  }
  function firstMechId(state) {
    var units = unitsFromState(state);
    for (var i = 0; i < units.length; i++) {
      if (units[i].side === 'mech') return txt(units[i].id) || null;
    }
    return null;
  }
  function frameThought(frame, state) {
    if (!isObj(frame)) return null;
    if (frame.stream === 'engine' && isObj(frame.engine)) {
      var type = txt(frame.engine.event_type);
      var payload = isObj(frame.engine.payload) ? frame.engine.payload : {};
      if ((type === 'act' || type === 'end' || type === 'deploy') && txt(payload.thought)) {
        return { actorId: txt(payload.unit_id) || firstMechId(state), actor: txt(payload.unit_id) || firstMechId(state) || 'model', text: txt(payload.thought) };
      }
      return null;
    }
    if (frame.stream === 'pi' && frame.kind === 'assistant' && isObj(frame.pi)) {
      var thought = txt(frame.pi.thinking) || txt(frame.pi.text);
      if (thought) {
        var mechId = firstMechId(state);
        if (mechId) return { actorId: mechId, actor: txt(frame.pi.model) || mechId, text: thought };
      }
    }
    return null;
  }
  function stepVector(dx, dy) {
    if (!dx && !dy) return null;
    if (Math.abs(dx) >= Math.abs(dy)) return { dx: dx < 0 ? -1 : 1, dy: 0 };
    return { dx: 0, dy: dy < 0 ? -1 : 1 };
  }
  function manhattanDistance(a, b) {
    if (!a || !b) return 99;
    return Math.abs(a.x - b.x) + Math.abs(a.y - b.y);
  }
  function gridHpDropped(diff) {
    var before = num(diff && diff.grid_hp_before);
    var after = num(diff && diff.grid_hp_after);
    return before !== null && after !== null && after < before;
  }
  function buildingHpAt(state, pos) {
    if (!isObj(state) || !pos) return null;
    var entries = coordMapEntries(state.building_hp);
    for (var i = 0; i < entries.length; i++) {
      if (coordEq(entries[i].pos, pos)) {
        var value = entries[i].value;
        return isInt(value) ? value : num(value);
      }
    }
    return null;
  }
  function attackEffectsFor(beforeState, afterState, diff, actorId, target, kind, used) {
    var effects = { victims: [], terrainChanges: [], buildingHit: false, damage: [], deaths: [], displacements: [] };
    var victimMap = {};
    function addVictim(id) {
      if (!id) return null;
      if (!victimMap[id]) {
        victimMap[id] = { unitId: id, from: null, to: null, displaced: false, killed: false, damage: null };
        effects.victims.push(victimMap[id]);
      }
      return victimMap[id];
    }
    function consume(bucket, idx) {
      if (used && used[bucket]) used[bucket][idx] = true;
    }
    if (!target || !isObj(diff)) return effects;
    var near = function (c) {
      if (!c) return false;
      if (coordEq(c, target)) return true;
      return kind === 'artillery' && manhattanDistance(c, target) <= 1;
    };
    asList(diff.damage).forEach(function (entry, idx) {
      if (!isObj(entry) || (used && used.damage && used.damage[idx])) return;
      var id = txt(entry.unit_id);
      if (!id || id === actorId) return;
      var from = coord(entry.from);
      if (!near(from)) return;
      var victim = addVictim(id);
      victim.damage = entry;
      victim.killed = !!entry.killed;
      victim.from = victim.from || from;
      if (coord(entry.to)) victim.to = coord(entry.to);
      effects.damage.push(entry);
      consume('damage', idx);
    });
    asList(diff.deaths).forEach(function (entry, idx) {
      if (!isObj(entry) || (used && used.deaths && used.deaths[idx])) return;
      var id = txt(entry.unit_id);
      var pos = coord(entry.pos);
      if (!id || !near(pos)) return;
      var victim = addVictim(id);
      victim.killed = true;
      victim.from = victim.from || pos;
      effects.deaths.push(entry);
      consume('deaths', idx);
    });
    asList(diff.displacements).forEach(function (entry, idx) {
      if (!isObj(entry) || (used && used.disp && used.disp[idx])) return;
      var id = txt(entry.unit_id);
      var from = coord(entry.from);
      var to = coord(entry.to);
      if (!id || id === actorId || !from || !to) return;
      if (coordEq(from, to) || !near(from)) return;
      var victim = addVictim(id);
      victim.from = victim.from || from;
      victim.to = to;
      victim.displaced = true;
      effects.displacements.push(entry);
      consume('disp', idx);
    });
    asList(diff.terrain_changes).forEach(function (change, idx) {
      if (!isObj(change) || (used && used.terrain && used.terrain[idx])) return;
      var p = coord(change.pos);
      if (!p) return;
      var matches = coordEq(p, target) || (kind === 'artillery' && manhattanDistance(p, target) <= 2);
      if (!matches) return;
      effects.terrainChanges.push(change);
      consume('terrain', idx);
    });
    if (beforeState && terrainAt(beforeState, target.x, target.y) === 'building') {
      var beforeHp = buildingHpAt(beforeState, target);
      var afterHp = afterState ? buildingHpAt(afterState, target) : null;
      if (beforeHp !== null && afterHp !== null && afterHp < beforeHp) effects.buildingHit = true;
      else if (beforeHp !== null && afterState && afterHp === null) effects.buildingHit = true;
      else if (effects.terrainChanges.some(function (change) { return coordEq(coord(change.pos), target); })) effects.buildingHit = true;
      else if (beforeHp === null && gridHpDropped(diff)) effects.buildingHit = true;
    }
    effects.victims.forEach(function (v) {
      if (!v.from) {
        var original = beforeState ? unitById(beforeState, v.unitId) : null;
        v.from = original ? coord(original.pos) : null;
      }
      var hadTo = !!v.to;
      if (!v.to && v.from) {
        var push = null;
        if (kind === 'artillery' && target && !coordEq(v.from, target)) push = stepVector(v.from.x - target.x, v.from.y - target.y);
        if (push) {
          var dest = { x: v.from.x + push.dx, y: v.from.y + push.dy };
          if (inBounds(dest.x, dest.y)) v.to = dest;
        }
      }
      if (!v.to) v.to = v.from;
      if (!hadTo && v.displaced) v.displaced = false;
      var terrain = v.to && beforeState ? terrainAt(beforeState, v.to.x, v.to.y) : 'plain';
      if (v.killed) {
        if (terrain === 'water' || terrain === 'chasm') v.outcome = 'water';
        else if (terrain === 'mountain' || terrain === 'cracked_mountain' || terrain === 'building') v.outcome = 'bump';
        else if (v.to && v.from && !coordEq(v.to, v.from)) v.outcome = 'shatter';
        else v.outcome = 'shatter';
      } else if (v.displaced && v.to) {
        v.outcome = terrain === 'water' || terrain === 'chasm' ? 'water' : 'slide';
      } else {
        v.outcome = 'hit';
      }
    });
    return effects;
  }
  function attackEffectsValid(effects) {
    return !!(effects && (effects.victims.length || effects.terrainChanges.length || effects.buildingHit));
  }
  function dedupeStateActor(state, actorId, landing) {
    if (!isObj(state) || !landing) return state;
    var copy = cloneState(state);
    if (!copy) return state;
    var actor = unitById(copy, actorId);
    if (actor) actor.pos = { x: landing.x, y: landing.y };
    return copy;
  }
  function resolveAttackTarget(state, actorId, landing, intent, kind, dir) {
    if (!landing || !kind) return null;
    if (kind === 'artillery') {
      var targetCoord = coord(intent && intent.target);
      if (!targetCoord) targetCoord = { x: landing.x + dir.dx, y: landing.y + dir.dy };
      return inBounds(targetCoord.x, targetCoord.y) ? { x: targetCoord.x, y: targetCoord.y } : null;
    }
    if (kind === 'projectile') {
      var hit = traceRayHit(state, landing, dir);
      if (!hit || !hit.coord || hit.hitType === 'edge') return null;
      return inBounds(hit.coord.x, hit.coord.y) ? { x: hit.coord.x, y: hit.coord.y } : null;
    }
    var target = { x: landing.x + dir.dx, y: landing.y + dir.dy };
    return inBounds(target.x, target.y) ? target : null;
  }
  function computeVictims(beforeState, payload, diff) {
    var victims = [];
    if (!beforeState || !isObj(payload)) return victims;
    var actorId = txt(payload.unit_id);
    var actorBefore = unitById(beforeState, actorId);
    var actorKind = actorBefore ? unitAssetKind(actorBefore) : '';
    var actorWeapon = actorBefore ? effectiveWeapon(actorBefore) : '';
    var actorPos = coord(payload.move) || (actorBefore ? coord(actorBefore.pos) : null);
    var center = coord(payload.attack);
    function findVictim(id) {
      for (var i = 0; i < victims.length; i++) if (victims[i].unitId === id) return victims[i];
      return null;
    }
    asList(diff && diff.displacements).forEach(function (entry) {
      if (!isObj(entry) || txt(entry.unit_id) === actorId) return;
      var from = coord(entry.from), to = coord(entry.to);
      var v = findVictim(txt(entry.unit_id));
      if (!v) { v = { unitId: txt(entry.unit_id), from: from, to: to, displaced: true, killed: false, damage: null }; victims.push(v); }
      else { v.from = v.from || from; v.to = v.to || to; v.displaced = true; }
    });
    asList(diff && diff.damage).forEach(function (entry) {
      if (!isObj(entry) || txt(entry.unit_id) === actorId) return;
      var id = txt(entry.unit_id);
      var v = findVictim(id);
      if (!v) { v = { unitId: id, from: coord(entry.from), to: coord(entry.to), displaced: false, killed: false, damage: null }; victims.push(v); }
      v.damage = entry;
      v.killed = !!entry.killed;
      v.from = v.from || coord(entry.from);
      if (coord(entry.to)) v.to = coord(entry.to);
    });
    asList(diff && diff.deaths).forEach(function (entry) {
      if (!isObj(entry) || txt(entry.unit_id) === actorId) return;
      var v = findVictim(txt(entry.unit_id));
      if (!v) { v = { unitId: txt(entry.unit_id), from: coord(entry.pos), to: null, displaced: false, killed: true, damage: null }; victims.push(v); }
      v.killed = true;
      v.from = v.from || coord(entry.pos);
    });
    victims.forEach(function (v) {
      if (!v.from) {
        var original = unitById(beforeState, v.unitId);
        v.from = original ? coord(original.pos) : null;
      }
      if (!v.to && v.from) {
        var push = null;
        if (actorWeapon === 'artillery') {
          if (center && !coordEq(v.from, center)) push = stepVector(v.from.x - center.x, v.from.y - center.y);
        } else if (actorWeapon === 'punch' || actorWeapon === 'cannon' || actorWeapon === 'smoke_pulse') {
          if (actorPos && !coordEq(v.from, actorPos)) push = stepVector(v.from.x - actorPos.x, v.from.y - actorPos.y);
        }
        if (push) {
          var dest = { x: v.from.x + push.dx, y: v.from.y + push.dy };
          if (inBounds(dest.x, dest.y)) v.to = dest;
        }
      }
      if (!v.to) v.to = v.from;
      var terrain = v.to ? terrainAt(beforeState, v.to.x, v.to.y) : 'plain';
      if (v.killed) {
        if (terrain === 'water' || terrain === 'chasm') v.outcome = 'water';
        else if (terrain === 'mountain' || terrain === 'cracked_mountain' || terrain === 'building') v.outcome = 'bump';
        else if (v.to && v.from && !coordEq(v.to, v.from)) {
          var occupant = unitAt(beforeState, v.to.x, v.to.y);
          v.outcome = occupant && occupant.id !== v.unitId ? 'bump' : 'shatter';
        } else v.outcome = 'shatter';
      } else if (v.displaced && v.to) {
        v.outcome = terrain === 'water' || terrain === 'chasm' ? 'water' : 'slide';
      } else {
        v.outcome = 'hit';
      }
    });
    return victims;
  }
  function computeEnemyShots(beforeState, diff) {
    var shots = [];
    if (!beforeState) return shots;
    var enemies = unitsFromState(beforeState).filter(function (unit) { return unit.side === 'enemy' && isObj(unit.intent); });
    enemies = enemies.map(function (unit, index) { return { unit: unit, index: index }; }).sort(function (a, b) {
      var ao = num(a.unit.intent.order), bo = num(b.unit.intent.order);
      if (ao === null) ao = 9999;
      if (bo === null) bo = 9999;
      return ao - bo || a.index - b.index;
    });
    enemies.forEach(function (entry) {
      var unit = entry.unit;
      var info = computeIntent(beforeState, unit);
      if (!info || !info.target) return;
      var target = info.target;
      var relevant = false;
      var victimId = null;
      var killed = false;
      var buildingHit = false;
      asList(diff && diff.damage).forEach(function (damage) {
        if (!isObj(damage)) return;
        if (coordEq(coord(damage.from), target)) {
          relevant = true;
          victimId = txt(damage.unit_id) || null;
          killed = !!damage.killed;
        }
      });
      var hpBefore = num(diff && diff.grid_hp_before);
      var hpAfter = num(diff && diff.grid_hp_after);
      if (!relevant && info.kind === 'artillery') {
        asList(diff && diff.displacements).forEach(function (displacement) {
          if (!isObj(displacement)) return;
          var from = coord(displacement.from);
          if (!from) return;
          var distance = Math.abs(from.x - target.x) + Math.abs(from.y - target.y);
          if (distance <= 1) {
            relevant = true;
            if (!victimId) victimId = txt(displacement.unit_id) || null;
          }
        });
      }
      if (!relevant && info.hitType === 'building' && hpBefore !== null && hpAfter !== null && hpAfter < hpBefore) {
        relevant = true;
        buildingHit = true;
      }
      if (!relevant) return;
      shots.push({
        actorId: txt(unit.id),
        kind: snakeKey(unit.intent.kind) === 'artillery' ? 'artillery' : (snakeKey(unit.intent.kind) === 'projectile' ? 'projectile' : 'melee'),
        from: { x: unit.pos.x, y: unit.pos.y },
        to: { x: target.x, y: target.y },
        victimId: victimId,
        killed: killed,
        buildingHit: buildingHit
      });
    });
    return shots;
  }
  function computeEnemyMoves(beforeState, diff) {
    var moves = [];
    asList(diff && diff.displacements).forEach(function (entry) {
      if (!isObj(entry)) return;
      var id = txt(entry.unit_id);
      var from = coord(entry.from);
      var to = coord(entry.to);
      if (!id || !from || !to) return;
      if (from.x === to.x && from.y === to.y) return;
      var unit = unitById(beforeState, id);
      if (!unit || unit.side !== 'enemy') return;
      moves.push({ unitId: id, from: from, to: to });
    });
    return moves;
  }
  function collectRemainingEffect(store, id) {
    if (!id) return null;
    if (!store.map[id]) {
      store.map[id] = { unitId: id, from: null, to: null, displaced: false, killed: false, damage: null };
      store.list.push(store.map[id]);
    }
    return store.map[id];
  }
  function finalizeVictimOutcome(v, beforeState) {
    if (!v.from) {
      var original = unitById(beforeState, v.unitId);
      v.from = original ? coord(original.pos) : null;
    }
    if (!v.to) v.to = v.from;
    var terrain = v.to && beforeState ? terrainAt(beforeState, v.to.x, v.to.y) : 'plain';
    if (v.killed) {
      if (terrain === 'water' || terrain === 'chasm') v.outcome = 'water';
      else if (terrain === 'mountain' || terrain === 'cracked_mountain' || terrain === 'building') v.outcome = 'bump';
      else if (v.to && v.from && !coordEq(v.to, v.from)) v.outcome = 'shatter';
      else v.outcome = 'shatter';
    } else if (v.displaced && v.to) {
      v.outcome = terrain === 'water' || terrain === 'chasm' ? 'water' : 'slide';
    } else {
      v.outcome = 'hit';
    }
  }
  function victimsFromResolutionDiff(beforeState, afterState, diff, hazardKind) {
    var victims = [];
    var map = {};
    function add(id) {
      if (!id) return null;
      if (!map[id]) {
        map[id] = { unitId: id, from: null, to: null, displaced: false, killed: false, damage: null };
        victims.push(map[id]);
      }
      return map[id];
    }
    asList(diff && diff.damage).forEach(function (entry) {
      if (!isObj(entry)) return;
      var id = txt(entry.unit_id);
      if (!id) return;
      var victim = add(id);
      var beforeUnit = unitById(beforeState, id);
      var afterUnit = unitById(afterState, id);
      victim.damage = entry;
      victim.killed = !!entry.killed;
      victim.from = beforeUnit ? coord(beforeUnit.pos) : coord(entry.from);
      victim.to = afterUnit ? coord(afterUnit.pos) : (coord(entry.to) || victim.from);
    });
    asList(diff && diff.deaths).forEach(function (entry) {
      if (!isObj(entry)) return;
      var id = txt(entry.unit_id);
      if (!id) return;
      var victim = add(id);
      var beforeUnit = unitById(beforeState, id);
      victim.killed = true;
      if (!victim.from) victim.from = beforeUnit ? coord(beforeUnit.pos) : coord(entry.pos);
      if (!victim.to) victim.to = coord(entry.pos) || victim.from;
    });
    asList(diff && diff.displacements).forEach(function (entry) {
      if (!isObj(entry)) return;
      var id = txt(entry.unit_id);
      var from = coord(entry.from), to = coord(entry.to);
      if (!id || !from || !to) return;
      var victim = add(id);
      victim.from = from;
      victim.to = to;
      victim.displaced = true;
    });
    victims.forEach(function (victim) {
      if (!victim.from) {
        var original = unitById(beforeState, victim.unitId);
        victim.from = original ? coord(original.pos) : null;
      }
      if (!victim.to) victim.to = victim.from;
      var terrainState = afterState || beforeState;
      var terrain = victim.to ? terrainAt(terrainState, victim.to.x, victim.to.y) : 'plain';
      if (victim.killed) {
        if (hazardKind === 'tidal_wave' || terrain === 'water' || terrain === 'chasm') victim.outcome = 'water';
        else if (terrain === 'mountain' || terrain === 'cracked_mountain' || terrain === 'building') victim.outcome = 'bump';
        else if (victim.outcome !== 'shatter') victim.outcome = 'shatter';
      } else if (victim.displaced && victim.to && victim.from && !coordEq(victim.to, victim.from)) {
        victim.outcome = terrain === 'water' || terrain === 'chasm' ? 'water' : 'slide';
      } else {
        victim.outcome = 'hit';
      }
    });
    return victims;
  }
  function validateEndResolution(resolution, finalState) {
    if (!isObj(resolution)) return { ok: false, reason: 'resolution missing' };
    if (!isInt(resolution.version) || (resolution.version !== 1 && resolution.version !== 2)) return { ok: false, reason: 'unsupported resolution version' };
    if (!Array.isArray(resolution.steps) || !looksLikeBoardState(resolution.state_before_resolution) || !looksLikeBoardState(finalState)) {
      return { ok: false, reason: 'resolution state or steps invalid' };
    }
    for (var i = 0; i < resolution.steps.length; i++) {
      var step = resolution.steps[i];
      if (!isObj(step)) return { ok: false, reason: 'resolution step invalid' };
      var kind = snakeKey(step.kind), result = snakeKey(step.result);
      if (kind === 'hazard' || kind === 'burn') {
        if (result !== 'resolved' || !looksLikeBoardState(step.state_after) || !isObj(step.diff)) {
          return { ok: false, reason: 'resolution ' + kind + ' step invalid' };
        }
      } else if (kind === 'enemy') {
        if (!txt(step.actor_id)) return { ok: false, reason: 'resolution enemy actor invalid' };
        if (result === 'resolved') {
          if (!looksLikeBoardState(step.state_after) || !isObj(step.diff)) return { ok: false, reason: 'resolution enemy state invalid' };
        } else if (result !== 'skipped') {
          return { ok: false, reason: 'resolution enemy result invalid' };
        }
      } else if (kind === 'spawn') {
        if (!txt(step.unit_id)) return { ok: false, reason: 'resolution spawn id invalid' };
        if (result === 'spawned' || result === 'blocked') {
          if (!looksLikeBoardState(step.state_after) || !isObj(step.diff)) return { ok: false, reason: 'resolution spawn state invalid' };
        } else if (result !== 'skipped') {
          return { ok: false, reason: 'resolution spawn result invalid' };
        }
      } else if (kind === 'start') {
        if (!txt(step.actor_id) || result !== 'resolved' || !looksLikeBoardState(step.state_after) || !isObj(step.diff)) {
          return { ok: false, reason: 'resolution start step invalid' };
        }
      } else {
        return { ok: false, reason: 'resolution step kind invalid' };
      }
    }
    return { ok: true, resolution: resolution };
  }
  function buildEndResolutionPlan(beforeState, finalState, payload) {
    var resolution = payload && payload.resolution;
    var validation = validateEndResolution(resolution, finalState);
    if (!validation.ok) return validation;
    var effective = resolution.state_before_resolution;
    var outSteps = [];
    for (var i = 0; i < resolution.steps.length; i++) {
      var raw = resolution.steps[i];
      var kind = snakeKey(raw.kind), result = snakeKey(raw.result);
      var diff = isObj(raw.diff) ? raw.diff : {};
      if (kind === 'hazard') {
        var hazardKind = snakeKey(raw.hazard && raw.hazard.kind);
        var afterHazard = raw.state_after;
        outSteps.push({
          kind: 'hazard', hazardKind: hazardKind, hazard: raw.hazard,
          beforeState: effective, afterState: afterHazard, diff: diff,
          victims: victimsFromResolutionDiff(effective, afterHazard, diff, hazardKind),
          terrainChanges: asList(diff.terrain_changes), tileChanges: asList(diff.tile_status_changes)
        });
        effective = afterHazard;
        continue;
      }
      if (kind === 'enemy' && result === 'skipped') {
        outSteps.push({ kind: 'enemy', actorId: txt(raw.actor_id), skipped: true, skipReason: txt(raw.skip_reason), intent: raw.intent, beforeState: effective });
        continue;
      }
      if (kind === 'burn') {
        var afterBurn = raw.state_after;
        outSteps.push({ kind: 'burn', beforeState: effective, afterState: afterBurn, diff: diff, victims: victimsFromResolutionDiff(effective, afterBurn, diff, '') });
        effective = afterBurn;
        continue;
      }
      if (kind === 'start' && result === 'resolved') {
        var startId = txt(raw.actor_id);
        var afterStart = raw.state_after;
        var startBefore = unitById(effective, startId);
        var startAfter = unitById(afterStart, startId);
        var startFrom = startBefore ? coord(startBefore.pos) : null;
        var startLanding = startAfter ? coord(startAfter.pos) : startFrom;
        var startMove = startFrom && startLanding && !coordEq(startFrom, startLanding) ? { from: startFrom, to: startLanding } : null;
        var webTargets = [];
        unitsFromState(afterStart).forEach(function (unit) {
          if (!isObj(unit) || unit.side !== 'mech') return;
          var statuses = normalizeStatusList(unit.statuses);
          if (statuses.indexOf('WEBBED') < 0) return;
          var beforeUnit = unitById(effective, txt(unit.id));
          var beforeStatuses = beforeUnit ? normalizeStatusList(beforeUnit.statuses) : [];
          if (beforeStatuses.indexOf('WEBBED') < 0) webTargets.push(txt(unit.id));
        });
        outSteps.push({
          kind: 'start', actorId: startId, intent: isObj(raw.intent) ? raw.intent : {},
          beforeState: effective, afterState: afterStart, diff: diff,
          start: startFrom, landing: startLanding, move: startMove, webTargets: webTargets
        });
        effective = afterStart;
        continue;
      }
      if (kind === 'spawn') {
        var spawnId = txt(raw.unit_id);
        var spawnPos = coord(raw.pos);
        if (result === 'skipped') {
          outSteps.push({ kind: 'spawn', action: 'skipped', spawnId: spawnId, pos: spawnPos, skipReason: txt(raw.skip_reason), beforeState: effective });
          continue;
        }
        var afterSpawn = raw.state_after;
        if (result === 'spawned') {
          var unitAfter = unitById(afterSpawn, spawnId);
          if (!unitAfter) return { ok: false, reason: 'spawned unit missing from state_after' };
          var animUnit = cloneState(unitAfter);
          var finalUnit = unitById(finalState, spawnId);
          if (finalUnit && isObj(finalUnit.intent)) animUnit.intent = finalUnit.intent;
          outSteps.push({ kind: 'spawn', action: 'spawned', spawnId: spawnId, pos: spawnPos, unit: animUnit, beforeState: effective, afterState: afterSpawn, diff: diff });
          effective = afterSpawn;
        } else {
          outSteps.push({
            kind: 'spawn', action: 'blocked', spawnId: spawnId, pos: spawnPos,
            occupantId: txt(raw.occupant_id), beforeState: effective, afterState: afterSpawn, diff: diff,
            victims: victimsFromResolutionDiff(effective, afterSpawn, diff, '')
          });
          effective = afterSpawn;
        }
        continue;
      }
      if (kind === 'enemy' && result === 'resolved') {
        var actorId = txt(raw.actor_id);
        var afterEnemy = raw.state_after;
        var actorBefore = unitById(effective, actorId);
        var actorAfter = unitById(afterEnemy, actorId);
        var from = actorBefore ? coord(actorBefore.pos) : null;
        var landing = actorAfter ? coord(actorAfter.pos) : from;
        var move = from && landing && !coordEq(from, landing) ? { from: from, to: landing } : null;
        var intent = isObj(raw.intent) ? raw.intent : {};
        var kindKey = snakeKey(intent.kind);
        if (kindKey !== 'melee' && kindKey !== 'projectile' && kindKey !== 'artillery') {
          kindKey = actorBefore && normalizeEnemyKind(actorBefore.enemy_kind) === 'spitter' ? 'projectile' : 'melee';
        }
        var dir = lookup(DIR_INFO, snakeKey(intent.dir)) || DIR_INFO.north;
        var sim = dedupeStateActor(effective, actorId, landing || from);
        var attackAllowed = intent.attack !== false;
        var target = attackAllowed && (landing || from) ? resolveAttackTarget(sim, actorId, landing || from, intent, kindKey, dir) : null;
        var probe = target ? attackEffectsFor(effective, afterEnemy, diff, actorId, target, kindKey, null) : null;
        var hasAttack = !!(target && attackEffectsValid(probe));
        var effects = hasAttack ? attackEffectsFor(effective, afterEnemy, diff, actorId, target, kindKey, null) : { victims: [], terrainChanges: [], buildingHit: false, damage: [], deaths: [], displacements: [] };
        outSteps.push({
          kind: 'enemy', actorId: actorId, skipped: false, intent: intent, attackKind: kindKey, dir: dir,
          beforeState: effective, afterState: afterEnemy, diff: diff,
          start: from, landing: landing, move: move, hasAttack: hasAttack,
          target: hasAttack ? target : null, victims: effects.victims,
          terrainChanges: hasAttack ? effects.terrainChanges : [], buildingHit: hasAttack && effects.buildingHit
        });
        effective = afterEnemy;
        continue;
      }
      return { ok: false, reason: 'unsupported resolution step' };
    }
    return { ok: true, steps: outSteps, beforeState: resolution.state_before_resolution, resolvedState: effective };
  }
  function computeEndActions(beforeState, afterState, diff) {
    var actions = [];
    var used = { damage: {}, deaths: {}, disp: {}, terrain: {} };
    var simState = cloneState(beforeState) || beforeState;
    var enemies = unitsFromState(beforeState).filter(function (unit) {
      return isObj(unit) && unit.side === 'enemy' && isObj(unit.intent);
    }).map(function (unit, index) { return { unit: unit, index: index }; }).sort(function (a, b) {
      var ao = num(a.unit.intent.order);
      var bo = num(b.unit.intent.order);
      if (ao === null) ao = 9999;
      if (bo === null) bo = 9999;
      return ao - bo || a.index - b.index;
    });
    enemies.forEach(function (entry) {
      var unit = entry.unit;
      var id = txt(unit.id);
      var intent = unit.intent;
      var from = coord(unit.pos);
      if (!id || !from) return;
      var actorDisp = null, actorDispIdx = -1;
      asList(diff && diff.displacements).forEach(function (d, idx) {
        if (!isObj(d) || used.disp[idx]) return;
        if (txt(d.unit_id) !== id) return;
        var df = coord(d.from), dt = coord(d.to);
        if (!df || !dt || coordEq(df, dt)) return;
        if (!actorDisp) { actorDisp = { from: df, to: dt }; actorDispIdx = idx; }
      });
      var moveTo = coord(intent.move_to);
      var landing = from;
      var move = null;
      if (moveTo && inBounds(moveTo.x, moveTo.y) && !coordEq(moveTo, from)) {
        if (actorDisp && (coordEq(actorDisp.from, from) || coordEq(actorDisp.to, moveTo))) {
          landing = moveTo;
          move = { from: from, to: moveTo };
          used.disp[actorDispIdx] = true;
        }
      } else if (actorDisp && !moveTo && coordEq(actorDisp.from, from)) {
        landing = actorDisp.to;
        move = { from: from, to: actorDisp.to };
        used.disp[actorDispIdx] = true;
      }
      var simActor = unitById(simState, id);
      if (!simActor) return;
      simActor.pos = { x: landing.x, y: landing.y };
      var kindKey = snakeKey(intent.kind);
      if (kindKey !== 'melee' && kindKey !== 'projectile' && kindKey !== 'artillery') kindKey = '';
      if (!kindKey) {
        var weapon = effectiveWeapon(unit);
        if (weapon === 'artillery') kindKey = 'artillery';
        else if (weapon === 'cannon' || weapon === 'laser') kindKey = 'projectile';
        else kindKey = 'melee';
      }
      var dir = lookup(DIR_INFO, snakeKey(intent.dir));
      if (!dir) dir = DIR_INFO.north;
      var attackAllowed = intent.attack !== false;
      var target = attackAllowed ? resolveAttackTarget(simState, id, landing, intent, kindKey, dir) : null;
      var probe = target ? attackEffectsFor(beforeState, afterState, diff, id, target, kindKey, null) : null;
      var hasAttack = !!(target && attackEffectsValid(probe));
      var effects = { victims: [], terrainChanges: [], buildingHit: false, damage: [], deaths: [], displacements: [] };
      if (hasAttack) effects = attackEffectsFor(beforeState, afterState, diff, id, target, kindKey, used);
      var aliveAfter = !!unitById(afterState, id);
      if (!aliveAfter && !move && !hasAttack) return;
      if (hasAttack) {
        simState = applyDiffToState(simState, {
          damage: effects.damage,
          deaths: effects.deaths,
          displacements: effects.displacements,
          terrain_changes: effects.terrainChanges
        });
      }
      var simAfter = unitById(simState, id);
      if (simAfter) simAfter.pos = { x: landing.x, y: landing.y };
      actions.push({
        actorId: id,
        order: num(intent.order),
        kind: kindKey,
        from: from,
        landing: landing,
        move: move,
        hasAttack: hasAttack,
        target: hasAttack ? target : null,
        dir: dir,
        victims: effects.victims,
        terrainChanges: hasAttack ? effects.terrainChanges : [],
        buildingHit: hasAttack && effects.buildingHit,
        intent: intent
      });
    });
    var remaining = { list: [], map: {} };
    asList(diff && diff.damage).forEach(function (entry, idx) {
      if (!isObj(entry) || used.damage[idx]) return;
      var id = txt(entry.unit_id);
      if (!id) return;
      var victim = collectRemainingEffect(remaining, id);
      victim.damage = entry;
      victim.killed = !!entry.killed;
      var from = coord(entry.from);
      if (from) victim.from = victim.from || from;
      if (coord(entry.to)) victim.to = coord(entry.to);
    });
    asList(diff && diff.deaths).forEach(function (entry, idx) {
      if (!isObj(entry) || used.deaths[idx]) return;
      var id = txt(entry.unit_id);
      if (!id) return;
      var pos = coord(entry.pos);
      var victim = collectRemainingEffect(remaining, id);
      victim.killed = true;
      if (pos) victim.from = victim.from || pos;
    });
    asList(diff && diff.displacements).forEach(function (entry, idx) {
      if (!isObj(entry) || used.disp[idx]) return;
      var id = txt(entry.unit_id);
      if (!id) return;
      var from = coord(entry.from);
      var to = coord(entry.to);
      if (!from || !to || coordEq(from, to)) return;
      var victim = collectRemainingEffect(remaining, id);
      victim.from = victim.from || from;
      victim.to = to;
      victim.displaced = true;
    });
    remaining.list.forEach(function (victim) { finalizeVictimOutcome(victim, beforeState); });
    var remainingTerrain = [];
    asList(diff && diff.terrain_changes).forEach(function (change, idx) {
      if (!isObj(change) || used.terrain[idx]) return;
      remainingTerrain.push(change);
    });
    var shots = actions.filter(function (action) { return action.hasAttack; }).map(function (action) {
      return {
        actorId: action.actorId, kind: action.kind, from: action.landing, to: action.target,
        victimId: action.victims.length ? action.victims[0].unitId : null,
        killed: action.victims.some(function (victim) { return victim.killed; }),
        buildingHit: action.buildingHit
      };
    });
    var moves = actions.filter(function (action) { return !!action.move; }).map(function (action) {
      return { unitId: action.actorId, from: action.move.from, to: action.move.to };
    });
    return { actions: actions, remainingVictims: remaining.list, remainingTerrain: remainingTerrain, shots: shots, moves: moves };
  }
  function computeEndDeaths(beforeState, diff, shots) {
    var covered = {};
    asList(shots).forEach(function (shot) {
      if (isObj(shot) && shot.killed && shot.victimId) covered[shot.victimId] = true;
    });
    var victims = [];
    asList(diff && diff.deaths).forEach(function (entry) {
      if (!isObj(entry)) return;
      var id = txt(entry.unit_id);
      var pos = coord(entry.pos);
      if (!id || !pos || covered[id]) return;
      var terrain = terrainAt(beforeState, pos.x, pos.y);
      var outcome = 'shatter';
      if (terrain === 'water' || terrain === 'chasm') outcome = 'water';
      else if (terrain === 'mountain' || terrain === 'cracked_mountain' || terrain === 'building') outcome = 'bump';
      victims.push({ unitId: id, from: pos, to: pos, killed: true, outcome: outcome, displaced: false, damage: null });
    });
    return victims;
  }
  function computeEndSpawns(afterState, diff) {
    var spawns = [];
    asList(diff && diff.spawned_units).forEach(function (entry) {
      if (!isObj(entry)) return;
      var unit = unitById(afterState, txt(entry.unit_id));
      if (unit && coord(unit.pos)) spawns.push(unit);
    });
    return spawns;
  }
  function buildPlanForFrame(frame, index) {
    var plan = { frame: frame, mode: 'plain', displayState: null, hudState: null, beforeState: null, afterState: null, actorId: null, actorKind: null, weapon: null, repair: false, start: null, hit: null, move: null, attack: null, victims: [], shots: [], enemyMoves: [], endActions: [], endDeaths: [], endTerrain: [], spawns: [], win: false, diff: null, opening: null, openingError: null, openingFallback: null, openingSchedule: null, openingDurationMs: 0, openingBoundaries: [], usedResolution: false, resolutionSteps: [], resolutionError: null };
    var bi = frame && isInt(frame.board_index) && frame.board_index >= 0 && frame.board_index < boards.length ? frame.board_index : null;
    var displayState = bi !== null && boards[bi] && isObj(boards[bi].state) ? boards[bi].state : null;
    plan.displayState = displayState;
    if (!frame || frame.stream !== 'engine' || !isObj(frame.engine) || !displayState) {
      plan.beforeState = displayState;
      return plan;
    }
    var ev = frame.engine;
    var type = txt(ev.event_type);
    var payload = isObj(ev.payload) ? ev.payload : {};
    var diff = isObj(payload.diff) ? payload.diff : {};
    if (type === 'sim') {
      plan.mode = 'sim';
      plan.beforeState = displayState;
      plan.diff = diff;
      plan.actorId = txt(payload.unit_id) || null;
      var simActor = unitById(displayState, plan.actorId);
      plan.actorKind = simActor ? unitAssetKind(simActor) : null;
      plan.weapon = simActor ? effectiveWeapon(simActor) : null;
      plan.repair = !!payload.repair;
      plan.move = coord(payload.move);
      plan.attack = coord(payload.attack);
      plan.start = plan.move || (simActor ? coord(simActor.pos) : null);
      if ((plan.weapon === 'cannon' || plan.weapon === 'laser') && plan.attack && plan.start) {
        plan.hit = plan.weapon === 'laser'
          ? { hitType: 'laser', coord: laserRayEnd(displayState, plan.start, plan.attack), targetUnitId: null }
          : traceRayHit(displayState, plan.start, attackDirection(plan.start, plan.attack));
      }
      plan.victims = computeVictims(displayState, payload, diff);
      return plan;
    }
    var prevState = null;
    if (bi !== null && bi > 0 && boards[bi - 1] && isObj(boards[bi - 1].state)) prevState = boards[bi - 1].state;
    if ((type === 'act' || type === 'end') && frame.board_changed === true && prevState) {
      plan.beforeState = prevState;
      plan.afterState = displayState;
      plan.diff = diff;
      if (type === 'act') {
        plan.mode = 'act';
        plan.actorId = txt(payload.unit_id) || null;
        var actor = unitById(prevState, plan.actorId);
        plan.actorKind = actor ? unitAssetKind(actor) : null;
        plan.weapon = actor ? effectiveWeapon(actor) : null;
        plan.repair = !!payload.repair;
        plan.move = coord(payload.move);
        plan.attack = coord(payload.attack);
        plan.start = plan.move || (actor ? coord(actor.pos) : null);
        if ((plan.weapon === 'cannon' || plan.weapon === 'laser') && plan.attack && plan.start) {
          plan.hit = plan.weapon === 'laser'
            ? { hitType: 'laser', coord: laserRayEnd(prevState, plan.start, plan.attack), targetUnitId: null }
            : traceRayHit(prevState, plan.start, attackDirection(plan.start, plan.attack));
        }
        plan.victims = computeVictims(prevState, payload, diff);
        if (!plan.actorId || !plan.actorKind) plan.mode = 'plain';
      } else {
        plan.mode = 'end';
        var resolutionPlan = payload.resolution !== undefined
          ? buildEndResolutionPlan(prevState, displayState, payload)
          : { ok: false, reason: 'resolution missing' };
        if (resolutionPlan.ok) {
          plan.usedResolution = true;
          plan.resolutionSteps = resolutionPlan.steps;
        } else {
          plan.resolutionError = resolutionPlan.reason || 'resolution invalid';
          var endActions = computeEndActions(prevState, displayState, diff);
          plan.endActions = endActions.actions;
          plan.shots = endActions.shots;
          plan.enemyMoves = endActions.moves;
          plan.endDeaths = endActions.remainingVictims;
          plan.endTerrain = endActions.remainingTerrain;
          plan.spawns = computeEndSpawns(displayState, diff);
        }
        plan.win = txt(payload.outcome) === 'WIN' || txt(displayState.status) === 'WIN';
      }
      return plan;
    }
    if (type === 'deploy') {
      if (payload.opening !== undefined) {
        if (payload.opening === null) {
          plan.openingError = 'opening missing';
        } else {
          var validation = validateOpening(payload.opening, displayState);
          if (validation.ok && frame.board_changed === true) {
            plan.mode = 'opening';
            plan.opening = validation.opening;
            plan.beforeState = validation.opening.state_before_opening;
            plan.afterState = displayState;
            plan.diff = diff;
            plan.openingSchedule = openingSchedule(validation.opening, displayState);
            plan.openingDurationMs = openingDurationMs(plan.openingSchedule, validation.opening.placements.length);
            plan.openingBoundaries = openingBoundaries(validation.opening, plan.openingSchedule);
            plan.hudState = buildOpeningRevealState(validation.opening, displayState);
          } else if (!validation.ok) {
            plan.openingError = validation.reason;
          } else {
            plan.openingError = 'event snapshot missing';
          }
          if (plan.openingError) plan.openingFallback = plan.openingError;
        }
      }
      plan.beforeState = prevState || displayState;
      plan.afterState = displayState;
      return plan;
    }
    plan.beforeState = prevState || displayState;
    plan.afterState = displayState;
    return plan;
  }
  function frameHoldMs(frame, plan) {
    if (!isObj(frame)) return 900;
    if (frame.stream !== 'engine' || !isObj(frame.engine)) return 900;
    var type = txt(frame.engine.event_type);
    var payload = isObj(frame.engine.payload) ? frame.engine.payload : {};
    if (type === 'sim') return 2450;
    if (type === 'act') return coord(payload.attack) ? 2750 : coord(payload.move) ? 1700 : 1300;
    if (type === 'end') {
      if (plan && Array.isArray(plan.resolutionSteps) && plan.resolutionSteps.length) {
        return Math.max(2400, 800 + plan.resolutionSteps.length * 850);
      }
      var actionCount = plan && Array.isArray(plan.endActions) ? plan.endActions.length : 0;
      return Math.max(2000, 700 + actionCount * 1100);
    }
    if (type === 'deploy') return 1900;
    if (type === 'undo') return 1400;
    if (type === 'error' || type === 'circuit_break') return 1500;
    return 1200;
  }
  function frameBadgeText(frame, plan) {
    if (!isObj(frame) || frame.stream !== 'engine' || !isObj(frame.engine)) return '';
    var payload = isObj(frame.engine.payload) ? frame.engine.payload : {};
    var type = txt(frame.engine.event_type);
    var tags = asList(payload.new_tags);
    if (!tags.length && isObj(payload.diff)) tags = asList(payload.diff.tags);
    if (type === 'end' && (txt(payload.outcome) === 'WIN' || plan.win)) {
      var score = num(overview.total_score);
      return 'WIN' + (score !== null ? ' · ' + score + ' PTS' : '');
    }
    if (tags.length) return (type === 'sim' ? 'SIM 预测 · ' : '') + tags.join(' · ');
    var deaths = isObj(payload.diff) ? asList(payload.diff.deaths) : [];
    if (deaths.length) return '击毁 · ' + deaths.map(function (d) { return txt(d.unit_id); }).join(' · ');
    return '';
  }


  function looksLikeBoardState(state) {
    if (!isObj(state)) return false;
    var terrain = state.terrain;
    var units = state.units;
    if (!Array.isArray(terrain) || terrain.length !== 6 || !Array.isArray(units)) return false;
    for (var i = 0; i < terrain.length; i++) {
      if (!Array.isArray(terrain[i]) || terrain[i].length !== 6) return false;
    }
    return true;
  }
  var COMPACT_HEADER_RE = /^\[TURN (\d+)\/(\d+) \| GRID_HP: (\d+)\/(\d+) \| STATUS: ([A-Z_]+)(?: \| PHASE: ([A-Z_]+))?\]$/;
  var COMPACT_TERRAIN_RE = /^TERRAIN: (.+)$/;
  var COMPACT_MECH_RE = /^- (.+?) \(([^(),]+), HP=(\d+)(?:\/(\d+))?, Move=(\d+)\) at \((\d+),(\d+)\) \[([A-Z_]+)\](.*)$/;
  var COMPACT_ENEMY_RE = /^(\d+)\. (.+?) \(([^(),]+), HP=(\d+)(?:\/(\d+))?, Dmg=(-?\d+)\) at \((\d+),(\d+)\)(?: EnemyKind=([A-Za-z0-9_]+))? -> Intent: (.+) \[(SAFE|THREAT: [A-Z]+!)\](.*)$/;
  var COMPACT_EVENT_SEQ_RE = /^\[event_seq=\d+\]$/;
  function parseCompactCoordSequence(values) {
    var leftover = values.replace(/\((\d+),(\d+)\)/g, '').replace(/,/g, '').trim();
    if (leftover) return null;
    var coords = [];
    var re = /\((\d+),(\d+)\)/g;
    var m;
    while ((m = re.exec(values))) {
      var x = parseInt(m[1], 10), y = parseInt(m[2], 10);
      if (!inBounds(x, y)) return null;
      coords.push({ x: x, y: y });
    }
    return coords;
  }
  function parseCompactTerrain(text) {
    var terrain = [];
    for (var x = 0; x < 6; x++) { var column = []; for (var y = 0; y < 6; y++) column.push('plain'); terrain.push(column); }
    if (text === 'none') return terrain;
    var labels = { Water: 'water', Mountain: 'mountain', Building: 'building', Forest: 'forest', Cracked: 'cracked', CrackedMountain: 'cracked_mountain', Chasm: 'chasm' };
    var chunks = text.split(' | ');
    var seen = {};
    for (var i = 0; i < chunks.length; i++) {
      var chunk = chunks[i];
      var eq = chunk.indexOf('=');
      if (eq < 0) return null;
      var label = chunk.slice(0, eq).trim();
      var key = lookup(labels, label);
      if (!key || seen[key]) return null;
      seen[key] = true;
      var coords = parseCompactCoordSequence(chunk.slice(eq + 1));
      if (!coords || !coords.length) return null;
      for (var j = 0; j < coords.length; j++) terrain[coords[j].x][coords[j].y] = key;
    }
    return terrain;
  }
  function parseCompactTraits(raw) {
    var parts = raw.split(',').map(function (part) { return part.trim(); });
    if (!parts.length || parts.some(function (part) { return !part; })) return null;
    var values = [];
    parts.forEach(function (part) {
      var key = part.toLowerCase().replace(/_/g, '');
      var value = key === 'flying' ? 'flying' : (key === 'armor' ? 'armor' : (key === 'leap' ? 'leap' : part.toLowerCase()));
      if (values.indexOf(value) < 0) values.push(value);
    });
    var order = ['flying', 'armor', 'leap'];
    values.sort(function (a, b) { var ia = order.indexOf(a), ib = order.indexOf(b); if (ia < 0) ia = order.length; if (ib < 0) ib = order.length; return ia - ib || a.localeCompare(b); });
    return values;
  }
  function parseCompactStatuses(raw) {
    var parts = raw.split(',').map(function (part) { return part.trim(); });
    if (!parts.length || parts.some(function (part) { return !part; })) return null;
    var values = [];
    var order = ['SHIELD', 'FROZEN', 'ON_FIRE', 'ACID', 'WEBBED'];
    for (var i = 0; i < parts.length; i++) {
      var key = parts[i].toUpperCase().replace(/ /g, '_');
      if (key === 'ONFIRE') key = 'ON_FIRE';
      if (order.indexOf(key) < 0) return null;
      if (values.indexOf(key) < 0) values.push(key);
    }
    values.sort(function (a, b) { return order.indexOf(a) - order.indexOf(b); });
    return values;
  }
  function parseUnitSuffixTokens(text, allowSubmerged) {
    var remaining = text;
    var submerged = false;
    var traits = [];
    var statuses = [];
    if (allowSubmerged && remaining.indexOf(' [SUBMERGED]') === 0) {
      submerged = true;
      remaining = remaining.slice(' [SUBMERGED]'.length);
    }
    if (remaining.indexOf(' [Traits: ') === 0) {
      var end = remaining.indexOf(']');
      if (end < 0) return null;
      traits = parseCompactTraits(remaining.slice(' [Traits: '.length, end));
      if (!traits) return null;
      remaining = remaining.slice(end + 1);
    }
    if (remaining.indexOf(' [Status: ') === 0) {
      var endStatus = remaining.indexOf(']');
      if (endStatus < 0) return null;
      statuses = parseCompactStatuses(remaining.slice(' [Status: '.length, endStatus));
      if (!statuses) return null;
      remaining = remaining.slice(endStatus + 1);
    }
    if (remaining) return null;
    return { submerged: submerged, traits: traits, statuses: statuses };
  }
  function compactKindForWeapon(unitId, weaponKey) {
    if (weaponKey === 'punch') return 'mech_a';
    if (weaponKey === 'artillery') return 'mech_b';
    if (weaponKey === 'cannon') return 'mech_c';
    var id = txt(unitId).toLowerCase();
    if (id.slice(-2) === '_a') return 'mech_a';
    if (id.slice(-2) === '_b') return 'mech_b';
    if (id.slice(-2) === '_c') return 'mech_c';
    return 'mech_c';
  }
  function directionBetween(px, py, tx, ty) {
    var dx = tx - px, dy = ty - py;
    if (dx === 0 && dy < 0) return 'north';
    if (dx === 0 && dy > 0) return 'south';
    if (dy === 0 && dx > 0) return 'east';
    if (dy === 0 && dx < 0) return 'west';
    return 'north';
  }
  function parseCompactBuildingsHp(text) {
    var leftover = text.replace(/\((\d+),(\d+)\)=(\d+)/g, '').replace(/,/g, '').trim();
    if (leftover) return null;
    var re = /\((\d+),(\d+)\)=(\d+)/g;
    var m, output = {}, count = 0;
    while ((m = re.exec(text))) {
      count += 1;
      var x = parseInt(m[1], 10), y = parseInt(m[2], 10), hp = parseInt(m[3], 10);
      if (!inBounds(x, y) || hp < 1) return null;
      var key = x + ',' + y;
      if (output[key] !== undefined) return null;
      output[key] = hp;
    }
    return count ? output : null;
  }
  function parseCompactTileStatus(text) {
    var labels = { Smoke: 'SMOKE', Fire: 'FIRE', Acid: 'ACID' };
    var collected = {};
    var seen = {};
    var order = ['SMOKE', 'FIRE', 'ACID'];
    var chunks = text.split(' | ');
    for (var i = 0; i < chunks.length; i++) {
      var eq = chunks[i].indexOf('=');
      if (eq < 0) return null;
      var status = lookup(labels, chunks[i].slice(0, eq).trim());
      if (!status || seen[status]) return null;
      seen[status] = true;
      var coords = parseCompactCoordSequence(chunks[i].slice(eq + 1));
      if (!coords || !coords.length) return null;
      coords.forEach(function (c) { var key = c.x + ',' + c.y; if (!collected[key]) collected[key] = []; if (collected[key].indexOf(status) < 0) collected[key].push(status); });
    }
    Object.keys(collected).forEach(function (key) { collected[key].sort(function (a, b) { return order.indexOf(a) - order.indexOf(b); }); });
    return collected;
  }
  function parseCompactDeployZone(text) {
    if (text.trim() === '(none)') return [];
    var coords = parseCompactCoordSequence(text);
    return coords && coords.length ? coords : null;
  }
  function parseCompactActiveBurrows(text) {
    var leftover = text.replace(/\((\d+),(\d+)\)(?::([A-Za-z0-9_]+))?/g, '').replace(/,/g, '').trim();
    if (leftover) return null;
    var re = /\((\d+),(\d+)\)(?::([A-Za-z0-9_]+))?/g;
    var m, output = [];
    while ((m = re.exec(text))) {
      var x = parseInt(m[1], 10), y = parseInt(m[2], 10);
      if (!inBounds(x, y)) return null;
      var entry = { pos: { x: x, y: y } };
      if (m[3] !== undefined) entry.enemy_kind = normalizeEnemyKind(m[3]);
      output.push(entry);
    }
    return output.length ? output : null;
  }
  function parseCompactHazardPreview(text) {
    var items = text.split(';').map(function (item) { return item.trim(); });
    if (!items.length || items.some(function (item) { return !item; })) return null;
    var hazards = [];
    for (var i = 0; i < items.length; i++) {
      var air = /^turn\s+(\d+)\s+Airstrike\[(.*?)\]\s+Dmg=(\d+)(\s+LETHAL)?$/.exec(items[i]);
      if (air) {
        var targets = parseCompactCoordSequence(air[2]);
        if (!targets || !targets.length) return null;
        hazards.push({ kind: 'airstrike', turn: parseInt(air[1], 10), targets: targets, damage: parseInt(air[3], 10), lethal: !!air[4] });
        continue;
      }
      var tidal = /^turn\s+(\d+)\s+TidalWave\[\s*(Row|Column)\s+(\d+)\s*\]$/.exec(items[i]);
      if (tidal) {
        var index = parseInt(tidal[3], 10);
        if (index >= 6) return null;
        hazards.push({ kind: 'tidal_wave', turn: parseInt(tidal[1], 10), axis: tidal[2].toLowerCase(), index: index });
        continue;
      }
      return null;
    }
    return hazards;
  }
  function parseCompactStatus(output) {
    var lines = txt(output).split(/\r?\n/).map(function (line) { return line.trim(); }).filter(Boolean);
    if (lines.length < 5) return null;
    var header = lines[0].match(COMPACT_HEADER_RE);
    var terrainMatch = lines[1].match(COMPACT_TERRAIN_RE);
    if (!header || !terrainMatch) return null;
    var terrain = parseCompactTerrain(terrainMatch[1]);
    if (!terrain) return null;
    var mechsIndex = lines.indexOf('MECHS:', 2);
    if (mechsIndex <= 1) return null;
    var prefixMap = { 'BUILDINGS_HP: ': 'buildings_hp', 'TILE STATUS: ': 'tile_status', 'DEPLOY ZONE: ': 'deploy_zone', 'ACTIVE BURROWS: ': 'active_burrows', 'HAZARD PREVIEW: ': 'hazard_preview' };
    var optional = {};
    for (var li = 2; li < mechsIndex; li++) {
      var matched = false;
      var prefixKeys = Object.keys(prefixMap);
      for (var pi = 0; pi < prefixKeys.length; pi++) {
        var prefix = prefixKeys[pi];
        if (lines[li].indexOf(prefix) === 0) {
          var pkey = prefixMap[prefix];
          if (optional[pkey] !== undefined) return null;
          optional[pkey] = lines[li].slice(prefix.length).trim();
          matched = true;
          break;
        }
      }
      if (!matched) return null;
    }
    var enemyIndex = lines.indexOf('ENEMIES (resolve in order):', mechsIndex + 1);
    if (enemyIndex < 0) return null;
    var mechLines = lines.slice(mechsIndex + 1, enemyIndex);
    var enemyLines = lines.slice(enemyIndex + 1);
    if (enemyLines.length && COMPACT_EVENT_SEQ_RE.test(enemyLines[enemyLines.length - 1])) enemyLines = enemyLines.slice(0, -1);
    if (!mechLines.length || !enemyLines.length) return null;
    var units = [];
    for (var i = 0; i < mechLines.length; i++) {
      var line = mechLines[i];
      if (line === '- none') continue;
      var match = line.match(COMPACT_MECH_RE);
      if (!match) return null;
      var hp = parseInt(match[3], 10);
      var maxHp = match[4] !== undefined ? parseInt(match[4], 10) : hp;
      var x = parseInt(match[6], 10), y = parseInt(match[7], 10);
      var marker = match[8];
      if (maxHp <= 0 || hp < 0 || hp > maxHp || !inBounds(x, y)) return null;
      if (['READY', 'ACTED', 'MOVED', 'DISABLED', 'DEPLOYING'].indexOf(marker) < 0) return null;
      var suffix = parseUnitSuffixTokens(match[9], true);
      if (!suffix) return null;
      var weaponKey = normalizeWeaponKey(match[2]);
      var mechUnit = {
        id: match[1], side: 'mech', kind: compactKindForWeapon(match[1], weaponKey), hp: hp, max_hp: maxHp,
        pos: { x: x, y: y }, acted: marker === 'ACTED' || marker === 'DISABLED', intent: null
      };
      if (marker === 'MOVED') mechUnit.moved = true;
      if (marker === 'DISABLED') mechUnit.disabled = true;
      if (suffix.submerged) mechUnit.submerged = true;
      if (suffix.traits.length) mechUnit.traits = suffix.traits;
      if (suffix.statuses.length) mechUnit.statuses = suffix.statuses;
      if (weaponKey !== 'punch' && weaponKey !== 'artillery') mechUnit.weapon = weaponKey;
      units.push(mechUnit);
    }
    for (var j = 0; j < enemyLines.length; j++) {
      var enemyLine = enemyLines[j];
      if (enemyLine === '- none') continue;
      var em = enemyLine.match(COMPACT_ENEMY_RE);
      if (!em) return null;
      var ehp = parseInt(em[4], 10);
      var emax = em[5] !== undefined ? parseInt(em[5], 10) : ehp;
      var ex = parseInt(em[7], 10), ey = parseInt(em[8], 10);
      if (emax <= 0 || ehp < 0 || ehp > emax || !inBounds(ex, ey)) return null;
      var enemyKindName = em[3].toLowerCase();
      if (['melee', 'projectile', 'artillery'].indexOf(enemyKindName) < 0) return null;
      var enemySuffix = parseUnitSuffixTokens(em[12], false);
      if (!enemySuffix) return null;
      var intent = null;
      if (em[10] !== 'none') {
        if (em[10].indexOf('Artillery') === 0) {
          if (em[10] === 'Artillery (no target)') {
            intent = { order: parseInt(em[1], 10), kind: 'artillery', damage: parseInt(em[6], 10), dir: 'north' };
          } else {
            var artilleryMatch = /^Artillery target \((-?\d+),(-?\d+)\)( \(push\))?$/.exec(em[10]);
            if (!artilleryMatch) return null;
            var tx = parseInt(artilleryMatch[1], 10), ty = parseInt(artilleryMatch[2], 10);
            if (!inBounds(tx, ty)) return null;
            intent = { order: parseInt(em[1], 10), kind: 'artillery', damage: parseInt(em[6], 10), dir: directionBetween(ex, ey, tx, ty), target: { x: tx, y: ty } };
            if (artilleryMatch[3] || em[10].indexOf(' (push)') >= 0) intent.push = true;
          }
        } else {
          var direction = em[10].split(' ')[0].toLowerCase();
          if (!lookup(DIR_INFO, direction)) return null;
          intent = { order: parseInt(em[1], 10), kind: enemyKindName, damage: parseInt(em[6], 10), dir: direction };
        }
      }
      var enemyUnit = {
        id: em[2], side: 'enemy', kind: 'enemy', hp: ehp, max_hp: emax, pos: { x: ex, y: ey }, acted: false, intent: intent
      };
      if (em[9]) enemyUnit.enemy_kind = normalizeEnemyKind(em[9]);
      if (enemySuffix.traits.length) enemyUnit.traits = enemySuffix.traits;
      if (enemySuffix.statuses.length) enemyUnit.statuses = enemySuffix.statuses;
      units.push(enemyUnit);
    }
    var state = {
      turn: parseInt(header[1], 10), max_turns: parseInt(header[2], 10), grid_hp: parseInt(header[3], 10), grid_hp_max: parseInt(header[4], 10),
      status: header[5], tags: [], terrain: terrain, units: units
    };
    if (header[6]) {
      var phase = header[6].toUpperCase();
      if (phase !== 'DEPLOYING' && phase !== 'COMBAT') return null;
      state.phase = phase;
    }
    if (optional.buildings_hp !== undefined) { var buildingHp = parseCompactBuildingsHp(optional.buildings_hp); if (!buildingHp) return null; state.building_hp = buildingHp; }
    if (optional.tile_status !== undefined) { var tileStatuses = parseCompactTileStatus(optional.tile_status); if (!tileStatuses) return null; state.tile_statuses = tileStatuses; }
    if (optional.deploy_zone !== undefined) { var deployZone = parseCompactDeployZone(optional.deploy_zone); if (!deployZone) return null; state.deploy_zone = deployZone; }
    if (optional.active_burrows !== undefined) { var activeSpawns = parseCompactActiveBurrows(optional.active_burrows); if (!activeSpawns) return null; state.active_spawns = activeSpawns; }
    if (optional.hazard_preview !== undefined) { var pendingHazards = parseCompactHazardPreview(optional.hazard_preview); if (!pendingHazards) return null; state.pending_hazards = pendingHazards; }
    return looksLikeBoardState(state) ? state : null;
  }
  function extractInitialStateJs(piData) {
    if (!isObj(piData)) return null;
    var command = commandText(isObj(piData.tool_call) ? piData.tool_call.arguments : null).toLowerCase();
    if (command.indexOf('status') < 0) return null;
    var output = txt(piData.output).replace(/^\s+/, '');
    if (output.charAt(0) === '{') {
      var parsed = null;
      try { parsed = JSON.parse(output); } catch (error) { return null; }
      if (!isObj(parsed) || parsed.ok === false) return null;
      return looksLikeBoardState(parsed.state) ? parsed.state : null;
    }
    return parseCompactStatus(output);
  }
  function computeOverview(meta, score, framesArr, boardsArr) {
    meta = isObj(meta) ? meta : {};
    score = isObj(score) ? score : {};
    var latestState = {};
    for (var i = framesArr.length - 1; i >= 0; i--) {
      var boardIndex = framesArr[i].board_index;
      if (isInt(boardIndex) && boardIndex >= 0 && boardIndex < boardsArr.length) {
        latestState = isObj(boardsArr[boardIndex].state) ? boardsArr[boardIndex].state : {};
        break;
      }
    }
    var engineFrames = framesArr.filter(function (frame) { return frame.stream === 'engine'; });
    var eventTypes = engineFrames.map(function (frame) { return isObj(frame.engine) ? txt(frame.engine.event_type) : ''; });
    var simFallback = eventTypes.filter(function (type) { return type === 'sim'; }).length;
    var illegalFallback = eventTypes.filter(function (type) { return type === 'error'; }).length;
    var simCalls = isInt(score.sim_calls) ? score.sim_calls : simFallback;
    var illegalCalls = isInt(score.illegal_calls) ? score.illegal_calls : illegalFallback;
    var tags;
    if (Array.isArray(score.tags)) tags = score.tags.map(String);
    else if (Array.isArray(latestState.tags)) tags = latestState.tags.map(String);
    else {
      tags = [];
      engineFrames.forEach(function (frame) {
        asList(isObj(frame.engine) ? frame.engine.tags : []).forEach(function (tag) { if (typeof tag === 'string' && tags.indexOf(tag) < 0) tags.push(tag); });
      });
    }
    var units = asList(latestState.units);
    var mechsAliveFallback = units.filter(function (unit) {
      if (!isObj(unit) || unit.side !== 'mech' || unit.disabled) return false;
      return isInt(unit.hp) ? unit.hp > 0 : true;
    }).length;
    var enemiesAliveFallback = units.filter(function (unit) { return unit.side === 'enemy'; }).length;
    var mechIds = {};
    boardsArr.forEach(function (board) {
      var state = isObj(board) && isObj(board.state) ? board.state : null;
      if (!state) return;
      asList(state.units).forEach(function (unit) {
        if (isObj(unit) && unit.side === 'mech') {
          var id = txt(unit.id);
          if (id) mechIds[id] = true;
        }
      });
    });
    var mechsTotalFallback = Object.keys(mechIds).length || mechsAliveFallback;
    var status = txt(score.status) || txt(latestState.status) || 'UNKNOWN';
    var win = typeof score.win === 'boolean' ? score.win : status === 'WIN';
    function pick(source, key, fallback) { return source[key] === undefined || source[key] === null ? fallback : source[key]; }
    return {
      level_id: txt(score.level_id) || txt(meta.level_id),
      level_name: txt(latestState.level_name) || txt(score.level_name),
      model_name: txt(score.model_name) || txt(meta.model_name),
      seed: score.seed !== undefined ? score.seed : meta.seed,
      session_id: txt(score.session_id) || txt(meta.session_id),
      status: status,
      win: win,
      grid_hp: isInt(score.grid_hp) ? score.grid_hp : latestState.grid_hp,
      grid_hp_max: isInt(score.grid_hp_max) ? score.grid_hp_max : latestState.grid_hp_max,
      mechs_alive: isInt(score.mechs_alive) ? score.mechs_alive : mechsAliveFallback,
      mechs_total: isInt(score.mechs_total) ? score.mechs_total : mechsTotalFallback,
      enemies_alive: isInt(score.enemies_alive) ? score.enemies_alive : enemiesAliveFallback,
      tags: tags,
      sim_calls: simCalls,
      illegal_calls: illegalCalls,
      turns_used: isInt(score.turns_used) ? score.turns_used : latestState.turn,
      max_turns: isInt(score.max_turns) ? score.max_turns : latestState.max_turns,
      total_score: isInt(score.total_score) ? score.total_score : null,
      score_available: Object.keys(score).length > 0,
      engine_events: engineFrames.length,
      pi_entries: framesArr.filter(function (frame) { return frame.stream === 'pi'; }).length,
      duration_s: meta.duration_s,
      l3_triggered: !!meta.l3_triggered,
      l3_reason: txt(meta.l3_reason),
      clock_offset_ms: pick(meta, 'clock_offset_ms', null)
    };
  }
  function buildPayloadFromRecords(records, title) {
    if (!Array.isArray(records)) throw new Error('replay records must be a list');
    var metaData = {};
    var summaryData = {};
    records.forEach(function (record) {
      if (!isObj(record)) return;
      var stream = record.stream, kind = record.kind;
      if (!Object.keys(metaData).length && (stream === 'meta' || kind === 'replay_meta')) metaData = isObj(record.data) ? record.data : {};
      if (!Object.keys(summaryData).length && (stream === 'summary' || kind === 'replay_summary')) summaryData = isObj(record.data) ? record.data : {};
    });
    var score = isObj(summaryData.score) ? summaryData.score : null;
    var framesArr = [];
    var boardsArr = [];
    var contexts = [];
    var callContext = {};
    var lastContext = null;
    var latestBoardIndex = null;
    var initialBoardIndex = null;
    records.forEach(function (record) {
      if (!isObj(record)) return;
      var stream = txt(record.stream), kind = txt(record.kind);
      if (stream === 'meta' || stream === 'summary' || kind === 'replay_meta' || kind === 'replay_summary') return;
      var data = isObj(record.data) ? record.data : {};
      var frameNo = framesArr.length + 1;
      var frame = {
        frame: frameNo, replay_seq: record.replay_seq, stream: stream || 'unknown', kind: kind || 'event', label: kind || 'event', subtitle: '',
        ts_ms: record.ts_ms, raw_ts_ms: record.raw_ts_ms, event_seq: record.event_seq, anchor: record.anchor,
        linked_tool_call_id: record.linked_tool_call_id, linked_tool_call: null, board_index: latestBoardIndex,
        board_changed: false, engine: null, pi: null, agent_context_index: null
      };
      if (stream === 'engine') {
        var eventType = txt(data.event_type) || 'event';
        var payload = isObj(data.payload) ? data.payload : {};
        var ls = engineLabelSubtitle(eventType, payload);
        frame.label = ls[0];
        frame.subtitle = ls[1];
        var eng = {};
        Object.keys(data).forEach(function (key) { if (key !== 'board_snapshot') eng[key] = data[key]; });
        frame.engine = eng;
        if (isObj(data.linked_tool_call)) frame.linked_tool_call = data.linked_tool_call;
        var callId = txt(record.linked_tool_call_id);
        var contextIndex = callId && callContext[callId] !== undefined ? callContext[callId] : lastContext;
        frame.agent_context_index = contextIndex === undefined ? null : contextIndex;
        var snapshot = data.board_snapshot;
        if (looksLikeBoardState(snapshot)) {
          boardsArr.push({ state: snapshot, origin: 'event', event_seq: data.event_seq !== undefined ? data.event_seq : record.event_seq, frame: frameNo });
          latestBoardIndex = boardsArr.length - 1;
          frame.board_index = latestBoardIndex;
          frame.board_changed = true;
        }
      } else if (stream === 'pi') {
        var pls = piLabelSubtitle(kind, data);
        frame.label = pls[0];
        frame.subtitle = pls[1];
        var piData = {};
        Object.keys(data).forEach(function (key) { if (key !== 'cwd') piData[key] = data[key]; });
        frame.pi = piData;
        if (kind === 'assistant') {
          var toolCalls = asList(data.tool_calls);
          if (txt(data.thinking) || txt(data.text) || toolCalls.length) {
            var ctxIndex = contexts.length;
            contexts.push({ index: ctxIndex, frame: frameNo, thinking: txt(data.thinking) || null, text: txt(data.text) || null, tool_calls: toolCalls });
            toolCalls.forEach(function (call) { var id = txt(isObj(call) ? call.id : ''); if (id) callContext[id] = ctxIndex; });
            lastContext = ctxIndex;
            frame.agent_context_index = ctxIndex;
          } else if (lastContext !== null) {
            frame.agent_context_index = lastContext;
          }
        } else if (kind === 'tool_result') {
          if (isObj(data.tool_call)) frame.linked_tool_call = data.tool_call;
          var resultCallId = txt(data.tool_call_id) || txt(record.linked_tool_call_id);
          var resultContext = resultCallId && callContext[resultCallId] !== undefined ? callContext[resultCallId] : lastContext;
          frame.agent_context_index = resultContext === undefined ? null : resultContext;
          if (latestBoardIndex === null && initialBoardIndex === null) {
            var initial = extractInitialStateJs(data);
            if (initial) {
              boardsArr.push({ state: initial, origin: 'status', event_seq: frame.event_seq, frame: frameNo });
              initialBoardIndex = boardsArr.length - 1;
              latestBoardIndex = initialBoardIndex;
              frame.board_index = initialBoardIndex;
            }
          }
        }
      } else {
        frame.label = kind || 'record';
        frame.subtitle = 'replay record';
      }
      if (frame.board_index === null && latestBoardIndex !== null) frame.board_index = latestBoardIndex;
      framesArr.push(frame);
    });
    if (!framesArr.length) throw new Error('replay has no playable frames');
    if (initialBoardIndex !== null) {
      framesArr.forEach(function (frame) { if (frame.board_index === null) frame.board_index = initialBoardIndex; });
    }
    var metaView = {};
    Object.keys(metaData).forEach(function (key) { if (key !== 'engine_events_path' && key !== 'pi_session_path') metaView[key] = metaData[key]; });
    var summaryView = {};
    Object.keys(summaryData).forEach(function (key) { if (key !== 'parse_errors') summaryView[key] = summaryData[key]; });
    if (Array.isArray(summaryData.parse_errors) && summaryData.parse_errors.length) summaryView.parse_error_count = summaryData.parse_errors.length;
    var ov = computeOverview(metaView, score, framesArr, boardsArr);
    return { schema_version: 1, title: txt(title) || 'ITB Replay', meta: metaView, summary: summaryView, overview: ov, contexts: contexts, frames: framesArr, boards: boardsArr };
  }
  function normalizeImportedPayload(payloadValue, filename) {
    if (!isObj(payloadValue)) throw new Error('回放 JSON 不是对象');
    if (!Array.isArray(payloadValue.frames) || !payloadValue.frames.length) throw new Error('回放 JSON 缺少可播放帧');
    payloadValue.title = txt(payloadValue.title) || txt(filename) || 'ITB Replay';
    payloadValue.frames = payloadValue.frames.filter(isObj);
    if (!payloadValue.frames.length) throw new Error('回放 JSON 缺少可播放帧');
    if (!Array.isArray(payloadValue.boards)) payloadValue.boards = [];
    payloadValue.boards = payloadValue.boards.filter(isObj);
    if (!isObj(payloadValue.meta)) payloadValue.meta = {};
    if (!isObj(payloadValue.summary)) payloadValue.summary = {};
    var computed = computeOverview(payloadValue.meta, payloadValue.summary.score, payloadValue.frames, payloadValue.boards);
    payloadValue.overview = Object.assign(computed, isObj(payloadValue.overview) ? payloadValue.overview : {});
    if (!Array.isArray(payloadValue.contexts)) payloadValue.contexts = [];
    return payloadValue;
  }
  function parseImportedText(text, filename) {
    var trimmed = txt(text).trim();
    if (!trimmed) throw new Error('文件为空');
    var records = null;
    if (trimmed.charAt(0) === '{' || trimmed.charAt(0) === '[') {
      var parsed = null;
      try { parsed = JSON.parse(trimmed); } catch (error) { parsed = null; }
      if (parsed !== null) {
        if (Array.isArray(parsed)) records = parsed;
        else if (isObj(parsed) && Array.isArray(parsed.frames)) return normalizeImportedPayload(parsed, filename);
        else if (isObj(parsed) && (parsed.stream || parsed.kind)) records = [parsed];
        else throw new Error('JSON 不是有效的回放数据');
      }
    }
    if (!records) {
      records = [];
      trimmed.split(/\r?\n/).forEach(function (line) {
        var stripped = line.trim();
        if (!stripped) return;
        try {
          var obj = JSON.parse(stripped);
          if (isObj(obj)) records.push(obj);
        } catch (error) { return; }
      });
    }
    if (!records.length) throw new Error('未找到可解析的 JSONL 回放记录');
    return buildPayloadFromRecords(records, filename || 'ITB Replay');
  }


  function buildTimelineList() {
    clear(elTimelineList);
    timelineItems = [];
    frames.forEach(function (frame, index) {
      var button = el('button', 'timeline-item');
      button.type = 'button';
      button.setAttribute('data-index', String(index));
      var number = el('span', 'timeline-index', String(index + 1));
      var main = el('div', 'timeline-main');
      var labelRow = el('div', 'timeline-label-row');
      var dot = el('span', 'stream-dot ' + (frame.stream === 'engine' ? 'engine' : frame.stream === 'pi' ? 'pi' : 'other'));
      var label = el('span', 'timeline-label', txt(frame.label) || txt(frame.kind) || 'event');
      labelRow.appendChild(dot);
      labelRow.appendChild(label);
      main.appendChild(labelRow);
      main.appendChild(el('div', 'timeline-sub', txt(frame.subtitle) || frameDescription(frame)));
      var seq = el('span', 'timeline-seq', isInt(frame.event_seq) ? '#' + frame.event_seq : (isInt(frame.replay_seq) ? 'r' + frame.replay_seq : ''));
      button.appendChild(number);
      button.appendChild(main);
      button.appendChild(seq);
      button.addEventListener('click', function () {
        setPlaying(false);
        var target = frames[index];
        var hasOpening = !!(target && target.stream === 'engine' && isObj(target.engine)
          && txt(target.engine.event_type) === 'deploy' && isObj(target.engine.payload)
          && target.engine.payload.opening !== undefined);
        if (hasOpening) goToFrame(index, { animate: true, forceAnimate: true, replayCurrent: true });
        else goToFrame(index, { animate: false, force: true });
      });
      elTimelineList.appendChild(button);
      timelineItems.push(button);
    });
    elTimelineCount.textContent = String(frames.length);
    updateTimelineActive();
  }
  function updateTimelineActive() {
    timelineItems.forEach(function (item, index) {
      var active = index === currentFrameIdx;
      item.classList.toggle('is-active', active);
      if (active) item.setAttribute('aria-current', 'step');
      else item.removeAttribute('aria-current');
    });
    if (elDrawer && elDrawer.classList.contains('open') && detailTab === 'timeline' && timelineItems[currentFrameIdx] && timelineItems[currentFrameIdx].scrollIntoView) {
      timelineItems[currentFrameIdx].scrollIntoView({ block: 'nearest' });
    }
  }
  function setDetailTab(tab) {
    if (tab !== 'timeline' && tab !== 'details' && tab !== 'board') return;
    detailTab = tab;
    [[elTabTimeline, 'timeline'], [elTabDetails, 'details'], [elTabBoard, 'board']].forEach(function (pair) {
      var active = pair[1] === tab;
      pair[0].classList.toggle('is-active', active);
      pair[0].setAttribute('aria-selected', active ? 'true' : 'false');
    });
    elPanelTimeline.classList.toggle('hidden', tab !== 'timeline');
    elPanelDetails.classList.toggle('hidden', tab !== 'details');
    elPanelBoard.classList.toggle('hidden', tab !== 'board');
    if (tab === 'timeline') updateTimelineActive();
  }
  function toggleDrawer(open) {
    var next = open === undefined ? !elDrawer.classList.contains('open') : !!open;
    elDrawer.classList.toggle('open', next);
    elBtnTimeline.setAttribute('aria-expanded', next ? 'true' : 'false');
    elBtnTimeline.classList.toggle('is-on', next);
    document.body.classList.toggle('drawer-open', next);
    if (next) updateTimelineActive();
  }
  function detailSection(title) {
    var section = el('section', 'detail-section');
    section.appendChild(el('h3', '', title));
    return section;
  }
  function detailList(items) {
    var list = el('ul', 'detail-list');
    items.forEach(function (item) {
      var li = el('li');
      if (Array.isArray(item)) {
        li.appendChild(el('strong', '', item[0]));
        li.appendChild(document.createTextNode(item[1] || ''));
      } else {
        li.textContent = item;
      }
      list.appendChild(li);
    });
    return list;
  }
  function rawDetails(summary, data) {
    var details = el('details', 'detail-raw');
    details.appendChild(el('summary', '', summary));
    details.appendChild(el('pre', 'detail-pre', prettyJson(data)));
    return details;
  }
  function renderFrameDetails(frame) {
    clear(elFrameDetails);
    if (!isObj(frame)) { elFrameDetails.appendChild(el('div', 'detail-empty', '没有帧数据。')); return; }
    var badges = el('div', 'detail-badges');
    if (frame.stream === 'engine') badges.appendChild(el('span', 'badge engine', 'ENGINE'));
    else if (frame.stream === 'pi') badges.appendChild(el('span', 'badge model', 'MODEL'));
    else badges.appendChild(el('span', 'badge', streamLabel(frame.stream)));
    if (frame.kind) badges.appendChild(el('span', 'badge', String(frame.kind).replace(/_/g, ' ').toUpperCase()));
    if (isInt(frame.event_seq)) badges.appendChild(el('span', 'badge engine', 'event_seq=' + frame.event_seq));
    if (isObj(frame.linked_tool_call) && frame.linked_tool_call.name) badges.appendChild(el('span', 'badge model', txt(frame.linked_tool_call.name)));
    elFrameDetails.appendChild(badges);
    elFrameDetails.appendChild(el('h2', 'detail-label', txt(frame.label) || txt(frame.kind) || 'event'));
    elFrameDetails.appendChild(el('p', 'detail-subtitle', txt(frame.subtitle) || frameDescription(frame)));
    elFrameDetails.appendChild(el('div', 'detail-command', frameCommand(frame)));
    if (frame.stream === 'engine' && isObj(frame.engine)) {
      var payload = isObj(frame.engine.payload) ? frame.engine.payload : {};
      var eventType = txt(frame.engine.event_type);
      if (txt(payload.thought)) {
        var thought = el('div', 'detail-section');
        thought.appendChild(el('h3', '', '模型思考 / 行动说明'));
        thought.appendChild(el('div', 'thought-callout', payload.thought));
        elFrameDetails.appendChild(thought);
      }
      if (eventType === 'error' || eventType === 'circuit_break') {
        var errSection = detailSection(eventType === 'error' ? '请求错误' : '熔断 / 终止');
        var items = [];
        if (txt(payload.endpoint)) items.push(['接口：', payload.endpoint]);
        if (txt(payload.reason)) items.push(['原因：', payload.reason]);
        if (txt(payload.message)) items.push(['消息：', payload.message]);
        if (txt(payload.raw_body)) items.push(['请求体：', payload.raw_body]);
        if (payload.raw_body !== undefined) errSection.appendChild(el('pre', 'detail-pre is-error', txt(payload.raw_body)));
        errSection.appendChild(detailList(items));
        elFrameDetails.appendChild(errSection);
      }
      if (isObj(payload.diff)) {
        var diff = payload.diff;
        var diffSection = detailSection('棋盘差异 diff');
        var diffItems = [];
        asList(diff.damage).forEach(function (entry) {
          if (!isObj(entry)) return;
          diffItems.push([txt(entry.unit_id) + '：', ' -' + (entry.damage || 0) + ' HP（' + entry.hp_before + '→' + entry.hp_after + '）' + (entry.killed ? ' · 击毁' : '') + ' · ' + coordText(entry.from)]);
        });
        asList(diff.displacements).forEach(function (entry) {
          if (!isObj(entry)) return;
          diffItems.push([txt(entry.unit_id) + '：', ' 位移 ' + coordText(entry.from) + ' → ' + coordText(entry.to)]);
        });
        asList(diff.deaths).forEach(function (entry) {
          if (!isObj(entry)) return;
          diffItems.push([txt(entry.unit_id) + '：', ' 阵亡于 ' + coordText(entry.pos)]);
        });
        if (diff.grid_hp_before !== undefined) diffItems.push(['电网 HP：', ' ' + diff.grid_hp_before + ' → ' + diff.grid_hp_after]);
        var diffTags = asList(payload.new_tags).length ? asList(payload.new_tags) : asList(diff.tags);
        if (diffTags.length) diffItems.push(['新标签：', ' ' + diffTags.join(', ')]);
        if (diff.threat_building_before !== undefined) diffItems.push(['威胁建筑：', ' ' + diff.threat_building_before + ' → ' + diff.threat_building_after + (asList(diff.threat_ids_before).length || asList(diff.threat_ids_after).length ? '（' + asList(diff.threat_ids_before).join(', ') + ' → ' + asList(diff.threat_ids_after).join(', ') + '）' : '')]);
        asList(diff.terrain_changes).forEach(function (change) {
          if (!isObj(change)) return;
          diffItems.push([coordText(change.pos) + ' 地形：', ' ' + txt(change.before) + ' → ' + txt(change.after)]);
        });
        asList(diff.unit_status_changes).forEach(function (change) {
          if (!isObj(change)) return;
          var beforeValue = change.before !== undefined ? change.before : change.statuses_before;
          var afterValue = change.after !== undefined ? change.after : change.statuses_after;
          diffItems.push([txt(change.unit_id) + ' 状态：', ' [' + enumListText(beforeValue) + '] → [' + enumListText(afterValue) + ']']);
        });
        asList(diff.tile_status_changes).forEach(function (change) {
          if (!isObj(change)) return;
          diffItems.push([coordText(change.pos) + ' 地块状态：', ' [' + enumListText(change.before) + '] → [' + enumListText(change.after) + ']']);
        });
        asList(diff.spawned_units).forEach(function (entry) {
          if (!isObj(entry)) return;
          var spawnLabel = txt(entry.unit_id);
          if (entry.enemy_kind) spawnLabel += ' (' + enemyKindLabel({ side: 'enemy', enemy_kind: entry.enemy_kind }) + ')';
          else if (entry.kind) spawnLabel += ' (' + txt(entry.kind) + ')';
          diffItems.push([spawnLabel + ' 出现：', ' ' + coordText(entry.pos)]);
        });
        if (!diffItems.length) diffItems.push(['无棋盘差异', '（预演或未改变棋局）']);
        diffSection.appendChild(detailList(diffItems));
        elFrameDetails.appendChild(diffSection);
      }
      if (txt(payload.outcome)) {
        var outcomeSection = detailSection('回合结算');
        outcomeSection.appendChild(detailList([['结果：', ' ' + payload.outcome]]));
        elFrameDetails.appendChild(outcomeSection);
      }
      if (eventType === 'deploy' && isObj(payload.placements)) {
        var deploySection = detailSection('部署位置');
        var deployItems = Object.keys(payload.placements).sort().map(function (id) { return [id + '：', ' ' + coordText(payload.placements[id])]; });
        deploySection.appendChild(detailList(deployItems.length ? deployItems : [['部署：', '无']]));
        elFrameDetails.appendChild(deploySection);
      }
      if (eventType === 'undo' && txt(payload.unit_id)) {
        var undoSection = detailSection('撤销移动');
        undoSection.appendChild(detailList([['单位：', ' ' + payload.unit_id]]));
        elFrameDetails.appendChild(undoSection);
      }
      elFrameDetails.appendChild(rawDetails('查看引擎原始 JSON', frame.engine));
    } else if (frame.stream === 'pi' && isObj(frame.pi)) {
      var pi = frame.pi;
      if (frame.kind === 'assistant') {
        if (txt(pi.thinking)) {
          var thinkSection = detailSection('模型思考');
          var thinkPre = el('div', 'detail-pre', pi.thinking);
          thinkSection.appendChild(thinkPre);
          elFrameDetails.appendChild(thinkSection);
        }
        if (txt(pi.text)) {
          var textSection = detailSection('模型输出');
          textSection.appendChild(el('div', 'thought-callout', pi.text));
          elFrameDetails.appendChild(textSection);
        }
        var calls = asList(pi.tool_calls);
        if (calls.length) {
          var callsSection = detailSection('工具调用');
          calls.forEach(function (call) {
            if (!isObj(call)) return;
            callsSection.appendChild(el('div', 'detail-subtitle', (txt(call.name) || 'tool') + (call.id ? ' · ' + call.id : '')));
            var cmd = commandText(call.arguments);
            callsSection.appendChild(el('div', 'detail-command', cmd || prettyJson(call.arguments)));
          });
          elFrameDetails.appendChild(callsSection);
        }
        var metaItems = [];
        if (txt(pi.model)) metaItems.push(['模型：', ' ' + pi.model]);
        if (txt(pi.provider)) metaItems.push(['提供方：', ' ' + pi.provider]);
        if (txt(pi.stop_reason)) metaItems.push(['停止原因：', ' ' + pi.stop_reason]);
        if (isObj(pi.usage)) metaItems.push(['用量：', ' ' + prettyJson(pi.usage)]);
        if (metaItems.length) {
          var metaSection = detailSection('模型元数据');
          metaSection.appendChild(detailList(metaItems));
          elFrameDetails.appendChild(metaSection);
        }
      } else if (frame.kind === 'tool_result') {
        var toolSection = detailSection('工具输出');
        var toolItems = [];
        if (txt(pi.tool_name)) toolItems.push(['工具：', ' ' + pi.tool_name]);
        if (isObj(frame.linked_tool_call)) {
          var cmd2 = commandText(frame.linked_tool_call.arguments);
          if (cmd2) toolItems.push(['命令：', ' ' + cmd2]);
        }
        if (toolItems.length) toolSection.appendChild(detailList(toolItems));
        toolSection.appendChild(el('pre', 'detail-pre' + (pi.is_error ? ' is-error' : ''), txt(pi.output) || '（无输出）'));
        elFrameDetails.appendChild(toolSection);
      } else if (frame.kind === 'user') {
        var userSection = detailSection('用户输入');
        userSection.appendChild(el('div', 'detail-pre', txt(pi.text) || ''));
        elFrameDetails.appendChild(userSection);
      } else if (frame.kind === 'session_header') {
        var headerSection = detailSection('会话');
        headerSection.appendChild(detailList([['会话 ID：', ' ' + txt(pi.session_id)], ['版本：', ' ' + txt(pi.version)]]));
        elFrameDetails.appendChild(headerSection);
      }
      elFrameDetails.appendChild(rawDetails('查看模型事件原始 JSON', frame.pi));
    } else {
      var fallback = detailSection('帧信息');
      fallback.appendChild(detailList([['流：', ' ' + streamLabel(frame.stream)], ['类型：', ' ' + txt(frame.kind)], ['描述：', ' ' + frameDescription(frame)]]));
      elFrameDetails.appendChild(fallback);
    }
    if (Array.isArray(frame.agent_context_index) || isInt(frame.agent_context_index)) {
      var contextSection = detailSection('上下文关联');
      contextSection.appendChild(detailList([['agent_context_index：', ' ' + frame.agent_context_index], ['linked_tool_call_id：', ' ' + (txt(frame.linked_tool_call_id) || '—')]]));
      elFrameDetails.appendChild(contextSection);
    }
  }
  function renderBoardRoster(state) {
    clear(elBoardRoster);
    if (!isObj(state)) {
      elBoardRoster.appendChild(el('div', 'detail-empty', '当前帧没有棋盘快照。继续播放或导入包含棋盘快照的回放。'));
      return;
    }
    var overviewRow = el('div', 'roster-overview');
    var statusBadge = el('span', 'badge good', txt(state.status) || 'UNKNOWN');
    var gridBadge = el('span', 'badge', '电网 ' + (state.grid_hp !== undefined ? state.grid_hp + '/' + state.grid_hp_max : '—'));
    var turnBadge = el('span', 'badge', '回合 ' + (state.turn !== undefined ? state.turn + '/' + state.max_turns : '—'));
    overviewRow.appendChild(statusBadge);
    var statePhase = snakeKey(state.phase);
    if (statePhase === 'deploying' || state.turn === 0) overviewRow.appendChild(el('span', 'badge warn', 'DEPLOYING · 部署阶段'));
    overviewRow.appendChild(gridBadge);
    overviewRow.appendChild(turnBadge);
    elBoardRoster.appendChild(overviewRow);
    var tagRow = el('div', 'tag-row');
    renderTags(tagRow, state.tags);
    elBoardRoster.appendChild(tagRow);
    function appendSection(title, items) {
      if (!items.length) return;
      var section = el('div', 'roster-section');
      section.appendChild(el('div', 'roster-section-title', title));
      var chips = el('div', 'roster-chips');
      items.forEach(function (item) { chips.appendChild(el('span', 'roster-chip', item)); });
      section.appendChild(chips);
      elBoardRoster.appendChild(section);
    }
    appendSection('地形', terrainSummary(state));
    var tileEntries = coordMapEntries(state.tile_statuses).map(function (entry) {
      return (lookup(TERRAIN_INFO, terrainAt(state, entry.pos.x, entry.pos.y)) ? '' : '') + coordText(entry.pos) + ':' + normalizeStatusList(entry.value).join(',');
    });
    if (tileEntries.length) appendSection('地块状态', tileEntries);
    var buildingHpEntries = coordMapEntries(state.building_hp).map(function (entry) { return coordText(entry.pos) + '=' + entry.value; });
    if (buildingHpEntries.length) appendSection('建筑耐久', buildingHpEntries);
    var terminal = isTerminalStatus(state.status);
    if (isDeployState(state) && Array.isArray(state.deploy_zone)) {
      var deployText = coordListText(state.deploy_zone);
      appendSection('部署区域', [deployText || '(none)']);
    }
    if (asList(state.active_spawns).length) {
      appendSection('地洞预告', asList(state.active_spawns).map(function (spawn) {
        if (!isObj(spawn)) return '';
        var spawnPos = coord(spawn.pos);
        if (!spawnPos) return '';
        var spawnLabel = coordText(spawnPos);
        var spawnKind = txt(spawn.enemy_kind);
        if (spawnKind) {
          var kindLabel = enemyKindLabel({ side: 'enemy', enemy_kind: spawnKind });
          if (kindLabel) spawnLabel += ':' + kindLabel;
        }
        return spawnLabel;
      }).filter(Boolean));
    }
    if (!terminal && asList(state.pending_hazards).length) appendSection('灾害预告', asList(state.pending_hazards).map(hazardLabelText).filter(Boolean));
    if (!terminal && asList(state.hazards).length) {
      var currentTurn = isInt(state.turn) ? state.turn : 0;
      var pendingLabels = {};
      asList(state.pending_hazards).forEach(function (hazard) { pendingLabels[hazardLabelText(hazard)] = true; });
      var plannedHazards = asList(state.hazards).filter(function (hazard) {
        if (!isObj(hazard)) return false;
        var turn = num(hazard.turn);
        if (turn !== null && turn < currentTurn) return false;
        return !pendingLabels[hazardLabelText(hazard)];
      });
      if (plannedHazards.length) appendSection('灾害计划', plannedHazards.map(hazardLabelText).filter(Boolean));
    }
    var units = unitsFromState(state);
    [['mech', '机甲'], ['enemy', '敌方单位']].forEach(function (group) {
      var groupUnits = units.filter(function (unit) { return unit.side === group[0]; });
      var wrap = el('div', 'roster-group');
      var title = el('div', 'roster-group-title');
      title.appendChild(el('span', '', group[1]));
      title.appendChild(el('span', 'count-pill', String(groupUnits.length)));
      wrap.appendChild(title);
      if (!groupUnits.length) {
        wrap.appendChild(el('div', 'detail-empty', '无'));
      }
      var list = el('div', 'roster-units');
      groupUnits.forEach(function (unit) {
        var card = el('div', 'roster-unit' + (unit.side === 'enemy' ? ' enemy' : '') + (unit.disabled ? ' disabled' : ''));
        var row = el('div', 'roster-row');
        row.appendChild(el('span', 'roster-name', txt(unit.id) || 'unit'));
        row.appendChild(el('span', 'roster-pos', coordText(unit.pos)));
        card.appendChild(row);
        var meta = el('div', 'roster-meta');
        meta.appendChild(el('strong', '', unitKindLabel(unit)));
        var readiness = unit.disabled ? '已瘫痪' : (unit.submerged ? '已浸水' : (unit.acted ? '已行动' : (unit.moved ? '已移动 · 待行动' : '待命')));
        meta.appendChild(document.createTextNode(' · ' + readiness));
        card.appendChild(meta);
        if (unit.move_origin) card.appendChild(el('div', 'roster-meta', '移动起点 ' + coordText(unit.move_origin) + ' · 可撤销'));
        var supportTraits = normalizeTraitList(unit.traits);
        var supportStatuses = normalizeStatusList(unit.statuses);
        if (supportTraits.length) card.appendChild(el('div', 'roster-meta', '特性：' + supportTraits.join(', ')));
        if (supportStatuses.length) card.appendChild(el('div', 'roster-meta', '状态：' + supportStatuses.join(', ')));
        var hpRow = el('div', 'hp-row');
        hpRow.appendChild(el('span', '', 'HP ' + (unit.hp !== undefined ? unit.hp + '/' + unit.max_hp : '—')));
        var bar = el('span', 'hp-bar');
        var fill = el('span');
        fill.style.width = hpPercent(unit.hp, unit.max_hp) + '%';
        bar.appendChild(fill);
        hpRow.appendChild(bar);
        card.appendChild(hpRow);
        if (unit.side === 'enemy') card.appendChild(el('div', 'roster-meta', intentSummary(state, unit)));
        list.appendChild(card);
      });
      wrap.appendChild(list);
      elBoardRoster.appendChild(wrap);
    });
  }


  var quadZoom = 1.0;
  var lastTime = performance.now();
  var elapsed = 0;

  function tagsUpTo(index) {
    var collected = [];
    frames.forEach(function (frame, i) {
      if (i > index || !isObj(frame) || frame.stream !== 'engine' || !isObj(frame.engine)) return;
      var payload = isObj(frame.engine.payload) ? frame.engine.payload : {};
      var list = asList(payload.new_tags);
      if (!list.length && isObj(payload.diff)) list = asList(payload.diff.tags);
      list.forEach(function (tag) { if (typeof tag === 'string' && collected.indexOf(tag) < 0) collected.push(tag); });
    });
    return collected;
  }
  function updateHeader(payloadValue) {
    var title = txt(payloadValue && payloadValue.title) || 'ITB Replay';
    document.title = title;
    elTitle.textContent = title;
    var ov = isObj(payloadValue && payloadValue.overview) ? payloadValue.overview : {};
    var modelBits = [txt(ov.model_name), txt(ov.level_name)].filter(Boolean).join(' · ');
    elHudModel.textContent = modelBits || '3D Voxel Replay';
  }
  function payloadForScenarioKey(key) {
    if (key === 'current') return replayPayload;
    if (key === 'imported') return importedPayload;
    if (key.indexOf('demo:') === 0) {
      var id = key.slice(5);
      for (var i = 0; i < demoScenarios.length; i++) {
        if (demoScenarios[i].id === id) return demoScenarios[i].payload;
      }
    }
    return null;
  }
  function populateScenarioSelect() {
    clear(elScenarioSelect);
    var currentLabel = '当前回放';
    var currentLevel = txt(overview.level_id);
    if (currentLevel) currentLabel += ' · ' + currentLevel;
    var currentOption = document.createElement('option');
    currentOption.value = 'current';
    currentOption.textContent = currentLabel;
    elScenarioSelect.appendChild(currentOption);
    if (demoScenarios.length) {
      var group = document.createElement('optgroup');
      group.label = '内置演示关卡';
      demoScenarios.forEach(function (scenario) {
        var option = document.createElement('option');
        option.value = 'demo:' + scenario.id;
        option.textContent = txt(scenario.title) || scenario.id;
        group.appendChild(option);
      });
      elScenarioSelect.appendChild(group);
    }
    if (importedPayload) {
      var importOption = document.createElement('option');
      importOption.value = 'imported';
      importOption.textContent = importOptionLabel || '导入的回放';
      elScenarioSelect.appendChild(importOption);
    }
    if (!payloadForScenarioKey(currentScenarioKey)) currentScenarioKey = 'current';
    elScenarioSelect.value = currentScenarioKey;
  }
  function loadScenario(key) {
    var next = payloadForScenarioKey(key);
    if (!next) return;
    currentScenarioKey = key;
    activePayload = next;
    frames = asList(next.frames).filter(isObj);
    boards = asList(next.boards).filter(isObj);
    overview = isObj(next.overview) ? next.overview : {};
    currentFrameIdx = 0;
    isPlaying = false;
    playAccumulator = 0;
    currentThought = null;
    clearTimeout(badgeTimer);
    clear(elBadgeHost);
    elThoughtBubble.style.opacity = '0';
    updateHeader(next);
    populateScenarioSelect();
    updatePlayButton();
    buildTimelineList();
    handleResize();
    goToFrame(0, { animate: false, force: true });
  }
  function updateViewModeButtons() {
    var single = viewMode === 'single';
    elBtnSingle.classList.toggle('is-active', single);
    elBtnQuad.classList.toggle('is-active', !single);
    elBtnSingle.setAttribute('aria-pressed', single ? 'true' : 'false');
    elBtnQuad.setAttribute('aria-pressed', single ? 'false' : 'true');
  }
  function updatePlayButton() {
    elBtnPlay.textContent = isPlaying ? '⏸ 暂停' : '▶ 播放';
  }
  function markAudioGesture() {
    hasAudioGesture = true;
    ensureAudio();
  }
  function initRenderer() {
    if (!HAS_THREE) {
      glFailed = true;
      setStageError('three.js 未内联，无法初始化 3D 场景。');
      return;
    }
    try {
      renderer = new THREE.WebGLRenderer({ canvas: canvas, antialias: true, alpha: true, preserveDrawingBuffer: true });
      renderer.setPixelRatio(Math.min(window.devicePixelRatio || 1, 2));
      renderer.shadowMap.enabled = true;
      renderer.shadowMap.type = THREE.PCFSoftShadowMap;
      sceneBoards = [new VoxelBoardScene()];
      applySingleCamera();
      handleResize();
    } catch (error) {
      glFailed = true;
      renderer = null;
      sceneBoards = [];
      setStageError('WebGL 初始化失败：' + (error && error.message || error));
    }
  }
  function setStageError(message) {
    if (!elStageEmpty) return;
    var titleNode = elStageEmpty.querySelector('strong');
    var pNode = elStageEmpty.querySelector('p');
    if (titleNode) titleNode.textContent = '3D 渲染不可用';
    if (pNode) pNode.textContent = message;
    elStageEmpty.classList.remove('hidden');
  }
  function ensureQuadBoards() {
    if (!renderer || !HAS_THREE) return;
    while (sceneBoards.length < 4) sceneBoards.push(new VoxelBoardScene());
    quadBoardsReady = true;
  }
  function applySingleCamera() {
    var board = sceneBoards[0];
    if (!board) return;
    board.camYaw = singleCamera.yaw;
    board.camElev = singleCamera.elev;
    board.camZoom = singleCamera.zoom;
    board.camDist = SINGLE_CAMERA.dist;
  }
  function applyQuadPresets() {
    for (var i = 0; i < 4; i++) {
      var board = sceneBoards[i];
      if (!board) continue;
      var preset = QUAD_PRESETS[i];
      board.camYaw = preset.yaw + quadYawOffset;
      board.camElev = preset.elev;
      board.camDist = preset.dist;
      board.camZoom = preset.zoom * quadZoom;
    }
  }
  function handleResize() {
    if (!renderer) return;
    var width = stageWrap.clientWidth || window.innerWidth;
    var height = stageWrap.clientHeight || 400;
    renderer.setSize(width, height, false);
    if (viewMode === 'single') {
      if (sceneBoards[0]) sceneBoards[0].updateCamera(width / Math.max(1, height));
    } else {
      var halfAspect = (width / 2) / Math.max(1, height / 2);
      for (var i = 0; i < 4; i++) if (sceneBoards[i]) sceneBoards[i].updateCamera(halfAspect);
    }
  }
  function setViewMode(mode) {
    if (isRecording) return;
    if (mode !== 'single' && mode !== 'quad') return;
    if (viewMode === 'single' && mode === 'quad' && sceneBoards[0]) {
      singleCamera.yaw = sceneBoards[0].camYaw;
      singleCamera.elev = sceneBoards[0].camElev;
      singleCamera.zoom = sceneBoards[0].camZoom;
    }
    viewMode = mode;
    updateViewModeButtons();
    if (mode === 'quad') {
      if (renderer) { ensureQuadBoards(); applyQuadPresets(); }
      elSingleHud.classList.add('hidden');
      elQuadOverlay.classList.remove('hidden');
    } else {
      if (renderer) applySingleCamera();
      elSingleHud.classList.remove('hidden');
      elQuadOverlay.classList.add('hidden');
    }
    handleResize();
    if (frames.length) goToFrame(currentFrameIdx, { animate: false, force: true });
  }
  function rotateAllCameras(delta) {
    if (isRecording) return;
    if (viewMode === 'single') {
      if (!sceneBoards[0]) return;
      sceneBoards[0].camYaw += delta;
      singleCamera.yaw = sceneBoards[0].camYaw;
      handleResize();
    } else {
      quadYawOffset += delta;
      if (renderer) { applyQuadPresets(); handleResize(); }
    }
  }
  function resetCameras() {
    if (isRecording) return;
    if (viewMode === 'single') {
      singleCamera = { yaw: SINGLE_CAMERA.yaw, elev: SINGLE_CAMERA.elev, zoom: SINGLE_CAMERA.zoom };
      if (renderer) { applySingleCamera(); handleResize(); }
    } else {
      quadYawOffset = 0;
      quadZoom = 1.0;
      if (renderer) { applyQuadPresets(); handleResize(); }
    }
  }
  function updateHud(frame, plan) {
    var state = plan && isObj(plan.displayState) ? plan.displayState : null;
    var levelId = txt(overview.level_id), levelName = txt(overview.level_name);
    elHudLevel.textContent = (levelId || 'ITB Replay') + (levelName && levelName !== levelId ? ' · ' + levelName : '');
    var status = state ? txt(state.status) : '';
    if (!status) status = txt(overview.status) || 'UNKNOWN';
    setStatusPill(elHudStatus, status);
    var hudPhase = state ? snakeKey(state.phase) : '';
    if (elHudPhase) {
      var deploying = hudPhase === 'deploying' || (state && state.turn === 0);
      elHudPhase.textContent = deploying ? 'DEPLOYING' : '';
      elHudPhase.classList.toggle('hidden', !deploying);
    }
    elHudGridHp.textContent = state && state.grid_hp !== undefined ? String(state.grid_hp) + '/' + String(state.grid_hp_max) : (num(overview.grid_hp) !== null ? String(overview.grid_hp) + '/' + String(overview.grid_hp_max) : '—');
    var simFrames = frames.filter(function (f) { return f && f.stream === 'engine' && isObj(f.engine) && txt(f.engine.event_type) === 'sim'; });
    var simCount = 0;
    for (var i = 0; i <= currentFrameIdx && i < frames.length; i++) {
      var f = frames[i];
      if (f && f.stream === 'engine' && isObj(f.engine) && txt(f.engine.event_type) === 'sim') simCount += 1;
    }
    if (!simFrames.length && isInt(overview.sim_calls)) simCount = overview.sim_calls;
    elHudSims.textContent = String(simCount);
    elHudScore.textContent = num(overview.total_score) !== null ? String(overview.total_score) : '—';
    renderTags(elHudTags, state && Array.isArray(state.tags) ? state.tags : tagsUpTo(currentFrameIdx));
    elHudModel.textContent = txt(overview.model_name) || '—';
    elHudStepCount.textContent = frames.length ? (currentFrameIdx + 1) + ' / ' + frames.length : '0 / 0';
    var seq = null;
    if (frame && isObj(frame.engine) && isInt(frame.engine.event_seq)) seq = frame.engine.event_seq;
    else if (frame && isInt(frame.event_seq)) seq = frame.event_seq;
    elHudSeq.textContent = seq !== null ? '[event_seq=' + seq + ']' : '[event_seq=—]';
    elHudStep.textContent = frame ? 'STEP ' + (currentFrameIdx + 1) + ' / ' + frames.length + ' · ' + streamLabel(frame.stream) + (frame.kind ? ' · ' + String(frame.kind).replace(/_/g, ' ').toUpperCase() : '') : 'STEP 0 / 0';
    elHudCmd.textContent = frame ? frameCommand(frame) : '—';
    elHudDesc.textContent = frame ? frameDescription(frame) : '没有可播放帧。';
  }
  function updateThoughtBubbleContent(frame, state) {
    currentThought = frameThought(frame, state);
    if (currentThought) {
      elThoughtActor.textContent = currentThought.actor || '';
      elThoughtText.textContent = currentThought.text || '';
    } else {
      elThoughtActor.textContent = '';
      elThoughtText.textContent = '';
      elThoughtBubble.style.opacity = '0';
    }
  }
  function updateThoughtBubblePosition() {
    if (!renderer || viewMode !== 'single' || isRecording || !currentThought || !sceneBoards[0]) {
      if (elThoughtBubble) elThoughtBubble.style.opacity = '0';
      return;
    }
    var mesh = sceneBoards[0].unitMeshes.get(currentThought.actorId);
    if (!mesh) { elThoughtBubble.style.opacity = '0'; return; }
    var v = new THREE.Vector3();
    mesh.getWorldPosition(v);
    v.y += 1.12;
    v.project(sceneBoards[0].camera);
    if (v.z < -1 || v.z > 1) { elThoughtBubble.style.opacity = '0'; return; }
    var rect = stageWrap.getBoundingClientRect();
    var sx = (v.x * 0.5 + 0.5) * rect.width;
    var sy = (-v.y * 0.5 + 0.5) * rect.height;
    elThoughtBubble.style.left = Math.max(132, Math.min(rect.width - 132, sx)) + 'px';
    elThoughtBubble.style.top = Math.max(78, Math.min(rect.height - 24, sy)) + 'px';
    elThoughtBubble.style.opacity = '1';
  }
  function updateQuadHud(frame, state) {
    var status = state ? txt(state.status) : (txt(overview.status) || 'UNKNOWN');
    var grid = state && state.grid_hp !== undefined ? state.grid_hp + '/' + state.grid_hp_max : (num(overview.grid_hp) !== null ? overview.grid_hp + '/' + overview.grid_hp_max : '—');
    var score = num(overview.total_score) !== null ? String(overview.total_score) : '—';
    for (var i = 0; i < 4; i++) {
      var nameNode = byId('q-name-' + i);
      if (nameNode) nameNode.textContent = QUAD_PRESETS[i].name;
      var statusNode = byId('q-status-' + i);
      if (statusNode) statusNode.textContent = status === 'WIN' ? 'WIN' : 'STEP ' + (currentFrameIdx + 1) + '/' + frames.length;
      var thoughtNode = byId('q-thought-' + i);
      if (thoughtNode) thoughtNode.textContent = currentThought ? currentThought.text : (frame ? frameCommand(frame) : '—');
      var metricsNode = byId('q-metrics-' + i);
      if (metricsNode) metricsNode.textContent = '电网 ' + grid + ' · 分 ' + score + ' · ' + status;
    }
  }
  function updateAllForFrame(frame, plan) {
    var state = plan && isObj(plan.hudState) ? plan.hudState : (plan && isObj(plan.displayState) ? plan.displayState : null);
    updateHud(frame, { displayState: state });
    renderFrameDetails(frame);
    renderBoardRoster(state);
    updateTimelineActive();
    updateThoughtBubbleContent(frame, state);
    updateQuadHud(frame, state);
  }
  function skipReasonLabel(reason) {
    var map = { dead: '已死亡', disabled: '已瘫痪', frozen: '冻结', smoke: '烟雾', no_intent: '无意图' };
    return lookup(map, snakeKey(reason)) || txt(reason) || '跳过';
  }
  function intentBriefText(intent) {
    if (!isObj(intent)) return '无意图';
    var kind = snakeKey(intent.kind);
    var kindLabel = kind === 'melee' ? '近战' : (kind === 'projectile' ? '远程' : (kind === 'artillery' ? '火炮' : '攻击'));
    var dir = lookup(DIR_INFO, snakeKey(intent.dir));
    var bits = [];
    var moveTo = coord(intent.move_to);
    if (moveTo) bits.push('移动 ' + coordText(moveTo));
    if (intent.attack === false) {
      bits.push('不攻击');
      return bits.join(' → ');
    }
    bits.push(kindLabel + (dir ? ' ' + dir.arrow : '') + ' ' + (isInt(intent.damage) ? intent.damage : 0) + ' 伤');
    if (intent.target) bits.push('→ ' + coordText(intent.target));
    if (intent.push) bits.push('push');
    return bits.join(' ');
  }
  function openingStageTitle(stage) {
    if (!isObj(stage)) return '开局';
    var key = txt(stage.key);
    if (key === 'step-move') return '行动移动 · ' + txt(stage.actorId);
    if (key === 'step-attack') return '开局行动 · ' + txt(stage.actorId);
    if (key === 'step-impact') return '命中 · ' + txt(stage.actorId);
    if (key === 'step-settle') return '结算 · ' + txt(stage.actorId);
    if (key === 'step-skipped') return '跳过 · ' + txt(stage.actorId);
    return txt(stage.name) || '开局';
  }
  function openingStageCaption(plan, stage) {
    if (!plan || !plan.opening || !isObj(stage)) return '';
    var opening = plan.opening;
    var key = txt(stage.key);
    if (key === 'reveal') {
      var list = asList(opening.initial_enemies).map(function (enemy) {
        var label = enemyKindLabel({ side: 'enemy', enemy_kind: enemy.enemy_kind }) || 'Enemy';
        return label + ' ' + coordText(enemy.pos);
      });
      return '虫群现身 · ' + list.join(' · ');
    }
    if (key === 'placement') {
      var pl = opening.placements[stage.placementIndex] || {};
      var unit = isObj(pl.unit) ? pl.unit : {};
      return '部署轮廓 · ' + txt(pl.unit_id) + ' · ' + (unitKindLabel(unit) || 'Unit') + ' → ' + coordText(pl.pos)
        + ' · ' + (stage.placementIndex + 1) + '/' + opening.placements.length;
    }
    if (key === 'drop') return '空降 · ' + opening.placements.length + ' 台机甲从上方坠落';
    if (key === 'landed') return '空降完成 · 全部机甲落地就位';
    if (key === 'reposition') return '虫群就位 · 进入开局站位';
    if (key === 'step-skipped') return '跳过 · ' + txt(stage.actorId) + ' · ' + skipReasonLabel(stage.skipReason);
    if (key === 'step-move') return '行动移动 · ' + txt(stage.actorId) + ' · ' + coordText(stage.from) + ' → ' + coordText(stage.to);
    if (key === 'step-attack') return '开局行动 · ' + txt(stage.actorId) + ' · ' + intentBriefText(stage.intent);
    if (key === 'step-impact') return '命中结算 · ' + txt(stage.actorId);
    if (key === 'step-settle') return '结算 · ' + txt(stage.actorId);
    if (key === 'opening-settle') return '开局结算 · 虫群行动完成';
    if (key === 'handoff-move') return '回合交接 · 下一轮站位调整';
    if (key === 'handoff') {
      if (stage.terminal) return txt(stage.status) + ' · 终端结果 · 无可用操作';
      return '回合交接完成 · 下一轮敌方意图已刷新';
    }
    return txt(stage.name);
  }
  function setOpeningLock(locked) {
    var value = !!locked;
    if (document.body) document.body.classList.toggle('opening-locked', value);
    if (stageWrap && stageWrap.dataset) stageWrap.dataset.controlsLocked = value ? 'true' : 'false';
    if (elOpeningLock) elOpeningLock.classList.toggle('hidden', !value);
  }
  function setTerminalFrame(terminal) {
    if (document.body) document.body.classList.toggle('terminal-frame', !!terminal);
  }
  function hideOpeningOverlay() {
    if (elOpeningOverlay) {
      elOpeningOverlay.classList.add('hidden');
      elOpeningOverlay.classList.remove('is-terminal');
    }
    if (elOpeningPlacements) clear(elOpeningPlacements);
    if (elOpeningCaption) elOpeningCaption.textContent = '';
    setOpeningLock(false);
    setTerminalFrame(false);
  }
  function updateOpeningOverlay(plan, stage, state) {
    if (!elOpeningOverlay || !plan || !plan.opening) return;
    var opening = plan.opening;
    var terminal = !!(stage && stage.terminal);
    elOpeningOverlay.classList.remove('hidden');
    elOpeningOverlay.classList.toggle('is-terminal', terminal);
    if (elOpeningStage) elOpeningStage.textContent = openingStageTitle(stage);
    if (elOpeningCount) {
      if (stage && stage.key === 'placement') elOpeningCount.textContent = (stage.placementIndex + 1) + ' / ' + opening.placements.length;
      else if (stage && stage.key === 'handoff') elOpeningCount.textContent = terminal ? txt(stage.status) : '完成';
      else elOpeningCount.textContent = opening.placements.length ? (opening.placements.length + ' 台') : '';
    }
    if (elOpeningPlacements) {
      clear(elOpeningPlacements);
      var showCount = 0;
      if (stage) {
        if (stage.key === 'placement') showCount = stage.placementIndex + 1;
        else if (stage.key !== 'reveal') showCount = opening.placements.length;
      }
      for (var i = 0; i < showCount; i++) {
        var pl = opening.placements[i] || {};
        var unit = isObj(pl.unit) ? pl.unit : {};
        var chip = el('span', 'opening-placement');
        chip.textContent = txt(pl.unit_id) + ' · ' + (unitKindLabel(unit) || 'Unit') + ' → ' + coordText(pl.pos);
        if (stage.key === 'placement') chip.classList.add(i === stage.placementIndex ? 'is-current' : 'is-done');
        else chip.classList.add('is-done');
        elOpeningPlacements.appendChild(chip);
      }
    }
    if (elOpeningCaption) elOpeningCaption.textContent = openingStageCaption(plan, stage);
    setOpeningLock(!(stage && stage.key === 'handoff'));
    setTerminalFrame(terminal);
  }
  function handleOpeningStage(frame, plan, stage, state) {
    if (!isObj(stage)) return;
    var viewState = isObj(state) ? state : (plan && plan.displayState);
    updateHud(frame, { displayState: viewState });
    renderBoardRoster(viewState);
    updateQuadHud(frame, viewState);
    updateOpeningOverlay(plan, stage, viewState);
  }
  function handleOpeningComplete(frame, plan, stage) {
    playAccumulator = 0;
    if (stage && stage.terminal) {
      setOpeningLock(false);
      setTerminalFrame(true);
    } else {
      hideOpeningOverlay();
    }
  }
  function listActiveBoards() {
    return viewMode === 'single' ? [sceneBoards[0]] : sceneBoards.slice(0, 4);
  }
  function anyOpeningActive() {
    return listActiveBoards().some(function (board) { return board && board.isOpeningActive && board.isOpeningActive(); });
  }
  function cancelActiveOpenings() {
    var changed = false;
    listActiveBoards().forEach(function (board) {
      if (board && board.isOpeningActive && board.isOpeningActive()) {
        board.cancelOpening(true);
        changed = true;
      }
    });
    if (!changed) return false;
    hideOpeningOverlay();
    if (lastPlan && isObj(lastPlan.frame)) {
      lastPlan.hudState = lastPlan.displayState;
      updateAllForFrame(lastPlan.frame, lastPlan);
      var statusKey = txt(lastPlan.displayState && lastPlan.displayState.status).toUpperCase();
      setTerminalFrame(statusKey === 'LOSE' || statusKey === 'CIRCUIT_BROKEN');
    }
    return true;
  }
  function openingStateSnapshot() {
    var board = sceneBoards[0];
    var info = board && board.openingDebugInfo ? board.openingDebugInfo : { active: false, stage: null, elapsedMs: 0, totalMs: 0 };
    var plan = lastPlan;
    return {
      active: !!info.active,
      stage: info.stage || null,
      elapsedMs: info.elapsedMs || 0,
      totalMs: info.totalMs || 0,
      mode: plan ? plan.mode : null,
      hasOpening: !!(plan && plan.opening),
      fallback: plan ? (plan.openingFallback || plan.openingError || null) : null,
      controlsLocked: !!(stageWrap && stageWrap.dataset && stageWrap.dataset.controlsLocked === 'true'),
      boundaries: plan && Array.isArray(plan.openingBoundaries) ? plan.openingBoundaries : [],
      timeFrozen: timeFrozen
    };
  }

  function spawnBadgeForFrame(frame, plan) {
    clearTimeout(badgeTimer);
    clear(elBadgeHost);
    var text = frameBadgeText(frame, plan);
    if (!text || viewMode !== 'single' || isRecording) return;
    var delay = plan.mode === 'act' ? ((plan.weapon === 'artillery' || plan.weapon === 'cannon') ? 1150 : 900) : plan.mode === 'end' ? 780 : 120;
    badgeTimer = setTimeout(function () {
      if (isRecording || viewMode !== 'single') return;
      clear(elBadgeHost);
      elBadgeHost.appendChild(el('div', 'badge-popup', '★ ' + text));
    }, delay / Math.max(0.25, playbackSpeed));
  }
  function goToFrame(index, options) {
    options = options || {};
    clearTimeout(badgeTimer);
    if (!frames.length) {
      currentFrameIdx = 0;
      if (renderer && sceneBoards[0]) sceneBoards[0].setEmpty(true);
      hideOpeningOverlay();
      currentThought = null;
      elThoughtBubble.style.opacity = '0';
      elSlider.max = '0';
      elSlider.value = '0';
      elFrameLabel.textContent = '0 / 0';
      elStageEmpty.classList.toggle('hidden', !glFailed);
      var emptyPlan = { displayState: null, mode: 'plain', victims: [], shots: [], win: false };
      updateAllForFrame(null, emptyPlan);
      return;
    }
    index = clamp(Math.round(index), 0, frames.length - 1);
    var forward = index === currentFrameIdx + 1;
    var animate = options.animate === true;
    if (animate && !options.forceAnimate && !forward && !(options.replayCurrent && index === currentFrameIdx)) animate = false;
    currentFrameIdx = index;
    var frame = frames[index];
    var plan = buildPlanForFrame(frame, index);
    lastPlan = plan;
    var playAudio = animate && soundEnabled && hasAudioGesture && !isRecording;
    var openingPlaying = !!(renderer && plan.mode === 'opening' && animate
      && (viewMode === 'single' ? sceneBoards[0] : true));
    if (!openingPlaying) plan.hudState = plan.displayState;
    var openingHooks = openingPlaying ? {
      onStage: function (stage, state) { handleOpeningStage(frame, plan, stage, state); },
      onComplete: function (stage) { handleOpeningComplete(frame, plan, stage); }
    } : null;
    if (renderer) {
      if (viewMode === 'single') {
        if (sceneBoards[0]) sceneBoards[0].applyPlan(plan, animate, playAudio, openingHooks);
      } else {
        ensureQuadBoards();
        applyQuadPresets();
        for (var i = 0; i < 4; i++) {
          if (sceneBoards[i]) sceneBoards[i].applyPlan(plan, animate, i === 0 ? playAudio : false, i === 0 ? openingHooks : null);
        }
      }
    }
    elSlider.max = String(Math.max(0, frames.length - 1));
    elSlider.value = String(index);
    elFrameLabel.textContent = (index + 1) + ' / ' + frames.length;
    elStageEmpty.classList.toggle('hidden', !(glFailed || !plan.displayState));
    updateAllForFrame(frame, plan);
    if (openingPlaying) {
    } else {
      hideOpeningOverlay();
      var statusKey = txt(plan.displayState && plan.displayState.status).toUpperCase();
      setTerminalFrame(statusKey === 'LOSE' || statusKey === 'CIRCUIT_BROKEN');
    }
    if (animate && !isRecording && plan.mode !== 'opening') spawnBadgeForFrame(frame, plan);
    else { clearTimeout(badgeTimer); clear(elBadgeHost); }
  }
  function setPlaying(value) {
    if (isRecording) return;
    if (anyOpeningActive()) cancelActiveOpenings();
    if (!frames.length) { isPlaying = false; updatePlayButton(); return; }
    var next = !!value;
    if (next && currentFrameIdx >= frames.length - 1) goToFrame(0, { animate: false, force: true });
    isPlaying = next;
    playAccumulator = 0;
    updatePlayButton();
    if (isPlaying) markAudioGesture();
  }
  function nextFrame() {
    if (!frames.length) return;
    setPlaying(false);
    if (currentFrameIdx < frames.length - 1) {
      markAudioGesture();
      goToFrame(currentFrameIdx + 1, { animate: true, forceAnimate: true });
    }
  }
  function prevFrame() {
    if (!frames.length) return;
    setPlaying(false);
    if (currentFrameIdx > 0) goToFrame(currentFrameIdx - 1, { animate: false, force: true });
  }
  function resetReplay() {
    setPlaying(false);
    goToFrame(0, { animate: false, force: true });
  }
  function replayCurrentStep() {
    if (!frames.length) return;
    setPlaying(false);
    markAudioGesture();
    goToFrame(currentFrameIdx, { animate: true, forceAnimate: true, replayCurrent: true });
  }
  function sceneIsBusy() {
    var list = viewMode === 'single' ? [sceneBoards[0]] : sceneBoards.slice(0, 4);
    return list.some(function (board) {
      return board && (board.activeTweens.length > 0 || board.hitstop > 0 || (board.isOpeningActive && board.isOpeningActive()));
    });
  }
  async function waitForSceneIdle(maxMs) {
    var deadline = performance.now() + maxMs;
    while (performance.now() < deadline) {
      if (!sceneIsBusy()) return;
      await wait(60);
    }
  }
  function chooseRecorderMime() {
    if (typeof MediaRecorder === 'undefined') return '';
    var candidates = ['video/webm;codecs=vp9', 'video/webm;codecs=vp8', 'video/webm', 'video/mp4;codecs=avc1.42E01E', 'video/mp4'];
    for (var i = 0; i < candidates.length; i++) {
      try { if (MediaRecorder.isTypeSupported(candidates[i])) return candidates[i]; } catch (error) { return ''; }
    }
    return '';
  }
  function sanitizeFilename(value) {
    var cleaned = txt(value).replace(/[\\/:*?"<>|·]+/g, '_').replace(/\s+/g, '_').replace(/_+/g, '_').replace(/^_+|_+$/g, '');
    return cleaned.slice(0, 90) || 'itb-replay';
  }
  function cleanupRecording(prev) {
    isRecording = false;
    document.body.classList.remove('is-recording');
    if (renderer) renderer.setClearColor(0x000000, 0);
    if (prev && num(prev.speed) !== null) {
      playbackSpeed = prev.speed;
      if (elSpeedSelect) elSpeedSelect.value = String(prev.speed);
    }
    elBtnRecord.disabled = false;
    elBtnRecord.textContent = '● 导出录像';
    handleResize();
    if (prev && isInt(prev.index) && frames.length) {
      currentFrameIdx = clamp(prev.index, 0, frames.length - 1);
      goToFrame(currentFrameIdx, { animate: false, force: true });
    }
    setPlaying(false);
  }
  async function recordReplayVideo() {
    if (isRecording) return { ok: false, error: 'already recording' };
    if (!frames.length) { showNotify('没有可录制的回放帧', true); return { ok: false, error: 'no frames' }; }
    if (!renderer || glFailed) { showNotify('WebGL 未就绪，无法录制', true); return { ok: false, error: 'renderer unavailable' }; }
    if (typeof canvas.captureStream !== 'function' || typeof MediaRecorder === 'undefined') {
      showNotify('当前浏览器不支持画布录像（需要 MediaRecorder 与 canvas.captureStream）', true);
      return { ok: false, error: 'capture unsupported' };
    }
    var mimeType = chooseRecorderMime();
    if (!mimeType) { showNotify('当前浏览器没有可用的视频编码格式', true); return { ok: false, error: 'no supported mime' }; }
    var prev = { index: currentFrameIdx, playing: isPlaying, speed: playbackSpeed };
    isRecording = true;
    isPlaying = false;
    playbackSpeed = 1.0;
    playAccumulator = 0;
    clearTimeout(badgeTimer);
    clear(elBadgeHost);
    elNotify.classList.add('hidden');
    elBtnRecord.disabled = true;
    elBtnRecord.textContent = '● 录制中…';
    document.body.classList.add('is-recording');
    if (renderer) renderer.setClearColor(0x0d121d, 1);
    updatePlayButton();
    await nextFrames(2);
    handleResize();
    goToFrame(0, { animate: false, force: true });
    await wait(300);
    var stream = canvas.captureStream(60);
    var chunks = [];
    var recorder;
    try {
      recorder = new MediaRecorder(stream, { mimeType: mimeType, videoBitsPerSecond: 8000000 });
    } catch (error) {
      stream.getTracks().forEach(function (track) { track.stop(); });
      cleanupRecording(prev);
      showNotify('无法创建录像器：' + (error && error.message || error), true);
      return { ok: false, error: String(error && error.message || error) };
    }
    var stopped = new Promise(function (resolve, reject) {
      recorder.onstop = function () { resolve(); };
      recorder.onerror = function (event) { reject((event && event.error) || new Error('MediaRecorder error')); };
    });
    recorder.ondataavailable = function (event) { if (event.data && event.data.size) chunks.push(event.data); };
    var failure = null;
    try {
      recorder.start(200);
      for (var i = 0; i < frames.length; i++) {
        var planI = buildPlanForFrame(frames[i], i);
        if (i === 0) {
          if (planI && planI.mode === 'opening') goToFrame(0, { animate: true, forceAnimate: true, replayCurrent: true });
        } else {
          goToFrame(i, { animate: true, forceAnimate: true });
        }
        var hold = i === 0 ? 1100 : frameHoldMs(frames[i], planI);
        if (planI && planI.mode === 'opening' && planI.openingDurationMs > 0) {
          hold = Math.max(hold, planI.openingDurationMs + 900);
        }
        await wait(hold);
        await waitForSceneIdle(60000);
      }
      await wait(900);
      if (recorder.state !== 'inactive') recorder.stop();
      await stopped;
    } catch (error) {
      failure = error;
      try { if (recorder.state !== 'inactive') recorder.stop(); await stopped; } catch (stopError) {}
    }
    stream.getTracks().forEach(function (track) { track.stop(); });
    cleanupRecording(prev);
    if (failure || !chunks.length) {
      var message = failure ? (failure.message || String(failure)) : '未捕获到视频帧';
      showNotify('录像失败：' + message, true);
      return { ok: false, error: message };
    }
    var baseType = mimeType.split(';')[0];
    var ext = mimeType.indexOf('mp4') >= 0 ? 'mp4' : 'webm';
    var blob = new Blob(chunks, { type: baseType });
    var filename = sanitizeFilename(txt(activePayload.title) || 'itb-replay') + '-replay.' + ext;
    var url = URL.createObjectURL(blob);
    var anchor = document.createElement('a');
    anchor.href = url;
    anchor.download = filename;
    anchor.style.display = 'none';
    document.body.appendChild(anchor);
    anchor.click();
    setTimeout(function () {
      if (anchor.parentNode) anchor.parentNode.removeChild(anchor);
      URL.revokeObjectURL(url);
    }, 5000);
    window.__ITB_LAST_RECORDING__ = { filename: filename, mime: baseType, bytes: blob.size };
    showNotify('录像已导出：' + filename + '（' + Math.max(1, Math.round(blob.size / 1024)) + ' KB，纯 3D 画布 · 无 UI）');
    return { ok: true, filename: filename, mime: baseType, bytes: blob.size };
  }
  function handleImportFile(file) {
    if (!file) return;
    var reader = new FileReader();
    reader.onload = function () {
      try {
        var imported = parseImportedText(String(reader.result || ''), file.name);
        importedPayload = imported;
        importOptionLabel = '导入 · ' + file.name;
        currentScenarioKey = 'imported';
        loadScenario('imported');
        showNotify('已导入 ' + file.name + '：' + frames.length + ' 帧，' + boards.length + ' 个棋盘快照');
      } catch (error) {
        showNotify('导入失败：' + (error && error.message || error), true);
      }
    };
    reader.onerror = function () { showNotify('读取文件失败', true); };
    reader.readAsText(file);
  }
  function setTeamColor(spec, forceAll) {
    var palette = resolveTeamPalette(spec, 'steel_blue');
    activeTeamColorKey = palette.key;
    if (elTeamColorSelect && lookup(TEAM_COLOR_PALETTES, palette.key)) {
      elTeamColorSelect.value = palette.key;
    }
    sceneBoards.forEach(function (board) {
      if (!board) return;
      board.unitMeshes.forEach(function (mesh) {
        if (!mesh || (!forceAll && mesh.userData && mesh.userData.explicitTeam)) return;
        applyTeamPaletteToObject(mesh, palette);
      });
      board.ghostMeshes.forEach(function (entry) {
        if (!entry || !entry.mesh || (!forceAll && entry.mesh.userData && entry.mesh.userData.explicitTeam)) return;
        applyTeamPaletteToObject(entry.mesh, palette);
      });
    });
    return palette;
  }
  function setUnitTeamColor(unitId, spec) {
    var id = txt(unitId);
    if (!id) return null;
    var palette = resolveTeamPalette(spec, activeTeamColorKey);
    sceneBoards.forEach(function (board) {
      if (!board) return;
      var mesh = board.unitMeshes.get(id);
      if (mesh) {
        if (mesh.userData) mesh.userData.explicitTeam = true;
        applyTeamPaletteToObject(mesh, palette);
      }
      var ghost = board.ghostMeshes.get(id);
      if (ghost && ghost.mesh) {
        if (ghost.mesh.userData) ghost.mesh.userData.explicitTeam = true;
        applyTeamPaletteToObject(ghost.mesh, palette);
      }
    });
    return palette;
  }
  function bindEvents() {
    if (elTeamColorSelect) {
      elTeamColorSelect.value = activeTeamColorKey;
      elTeamColorSelect.addEventListener('change', function () {
        setTeamColor(elTeamColorSelect.value, false);
      });
    }
    elScenarioSelect.addEventListener('change', function () {
      if (isRecording) { elScenarioSelect.value = currentScenarioKey; return; }
      setPlaying(false);
      loadScenario(elScenarioSelect.value);
    });
    elBtnSingle.addEventListener('click', function () { markAudioGesture(); setViewMode('single'); });
    elBtnQuad.addEventListener('click', function () { markAudioGesture(); setViewMode('quad'); });
    elBtnTimeline.addEventListener('click', function () { toggleDrawer(); });
    elBtnDrawerClose.addEventListener('click', function () { toggleDrawer(false); });
    elTabTimeline.addEventListener('click', function () { setDetailTab('timeline'); });
    elTabDetails.addEventListener('click', function () { setDetailTab('details'); });
    elTabBoard.addEventListener('click', function () { setDetailTab('board'); });
    elInputJsonl.addEventListener('change', function (event) {
      var file = event.target.files && event.target.files[0];
      handleImportFile(file);
      event.target.value = '';
    });
    elBtnRecord.addEventListener('click', function () {
      markAudioGesture();
      recordReplayVideo().catch(function (error) { showNotify('录像失败：' + (error && error.message || error), true); });
    });
    elBtnSound.addEventListener('click', function () {
      soundEnabled = !soundEnabled;
      elBtnSound.textContent = soundEnabled ? '音效: 开' : '音效: 关';
      elBtnSound.classList.toggle('is-on', soundEnabled);
      elBtnSound.setAttribute('aria-pressed', soundEnabled ? 'true' : 'false');
      if (soundEnabled) { markAudioGesture(); playSfx('hop'); }
    });
    elBtnPlay.addEventListener('click', function () { markAudioGesture(); setPlaying(!isPlaying); });
    byId('btn-reset').addEventListener('click', resetReplay);
    byId('btn-prev').addEventListener('click', prevFrame);
    byId('btn-next').addEventListener('click', nextFrame);
    byId('btn-replay-step').addEventListener('click', replayCurrentStep);
    byId('btn-cam-left').addEventListener('click', function () { rotateAllCameras(-Math.PI / 4); });
    byId('btn-cam-right').addEventListener('click', function () { rotateAllCameras(Math.PI / 4); });
    byId('btn-cam-reset').addEventListener('click', resetCameras);
    elSlider.addEventListener('input', function () {
      setPlaying(false);
      var idx = parseInt(elSlider.value, 10);
      if (isNaN(idx)) idx = 0;
      var forward = idx === currentFrameIdx + 1;
      goToFrame(idx, { animate: forward });
    });
    elSpeedSelect.addEventListener('change', function () {
      playbackSpeed = parseFloat(elSpeedSelect.value) || 1.0;
    });
    var dragging = false;
    var lastX = 0;
    canvas.addEventListener('pointerdown', function (event) {
      if (isRecording) return;
      dragging = true;
      lastX = event.clientX;
      try { canvas.setPointerCapture(event.pointerId); } catch (error) {}
    });
    window.addEventListener('pointerup', function () { dragging = false; });
    window.addEventListener('pointercancel', function () { dragging = false; });
    window.addEventListener('pointermove', function (event) {
      if (!dragging || isRecording) return;
      var dx = event.clientX - lastX;
      lastX = event.clientX;
      rotateAllCameras(dx * 0.008);
    });
    canvas.addEventListener('wheel', function (event) {
      if (isRecording) return;
      event.preventDefault();
      var factor = event.deltaY > 0 ? 0.93 : 1.07;
      if (viewMode === 'single') {
        if (!sceneBoards[0]) return;
        sceneBoards[0].camZoom = clamp(sceneBoards[0].camZoom * factor, 0.65, 1.75);
        singleCamera.zoom = sceneBoards[0].camZoom;
        handleResize();
      } else {
        quadZoom = clamp(quadZoom * factor, 0.65, 1.75);
        if (renderer) { applyQuadPresets(); handleResize(); }
      }
    }, { passive: false });
    window.addEventListener('resize', handleResize);
    window.addEventListener('keydown', function (event) {
      if (event.metaKey || event.ctrlKey || event.altKey) return;
      var target = event.target;
      var tag = target && target.tagName ? String(target.tagName) : '';
      if (tag === 'INPUT' || tag === 'SELECT' || tag === 'TEXTAREA' || (target && target.isContentEditable)) return;
      if ((event.code === 'Space' || event.code === 'Enter') && tag === 'BUTTON') return;
      if (event.code === 'Space') { event.preventDefault(); markAudioGesture(); setPlaying(!isPlaying); }
      else if (event.code === 'ArrowRight') { event.preventDefault(); nextFrame(); }
      else if (event.code === 'ArrowLeft') { event.preventDefault(); prevFrame(); }
      else if (event.code === 'Home') { event.preventDefault(); resetReplay(); }
      else if (event.code === 'End') { event.preventDefault(); if (frames.length) { setPlaying(false); goToFrame(frames.length - 1, { animate: false, force: true }); } }
      else if (event.key === 'q' || event.key === 'Q') { rotateAllCameras(-Math.PI / 4); }
      else if (event.key === 'e' || event.key === 'E') { rotateAllCameras(Math.PI / 4); }
      else if (event.key === 'r' || event.key === 'R') { resetCameras(); }
      else if (event.key === 'Escape' && elDrawer.classList.contains('open')) { toggleDrawer(false); }
    });
  }
  function tickSceneBoards(dt) {
    if (!renderer) return;
    if (viewMode === 'single') {
      if (sceneBoards[0]) sceneBoards[0].tick(dt, elapsed);
    } else {
      for (var i = 0; i < 4; i++) if (sceneBoards[i]) sceneBoards[i].tick(dt, elapsed);
    }
  }
  function renderStage() {
    if (!renderer) return;
    var width = stageWrap.clientWidth || window.innerWidth;
    var height = stageWrap.clientHeight || 400;
    if (viewMode === 'single') {
      var board = sceneBoards[0];
      if (!board) return;
      renderer.setScissorTest(false);
      renderer.setViewport(0, 0, width, height);
      renderer.render(board.scene, board.camera);
      updateThoughtBubblePosition();
    } else {
      if (sceneBoards.length < 4) return;
      renderer.setScissorTest(true);
      var hw = Math.floor(width / 2), hh = Math.floor(height / 2);
      var rects = [[0, hh, hw, height - hh], [hw, hh, width - hw, height - hh], [0, 0, hw, hh], [hw, 0, width - hw, hh]];
      for (var i = 0; i < 4; i++) {
        var b = sceneBoards[i];
        renderer.setViewport(rects[i][0], rects[i][1], rects[i][2], rects[i][3]);
        renderer.setScissor(rects[i][0], rects[i][1], rects[i][2], rects[i][3]);
        renderer.render(b.scene, b.camera);
      }
      if (elThoughtBubble) elThoughtBubble.style.opacity = '0';
    }
  }
  function animate(now) {
    requestAnimationFrame(animate);
    var rawDt = timeFrozen ? 0 : Math.min(0.25, (now - lastTime) / 1000);
    lastTime = now;
    if (!timeFrozen) elapsed += rawDt;
    var dt = rawDt * playbackSpeed;
    if (!timeFrozen && isPlaying && !isRecording && frames.length) {
      playAccumulator += rawDt * 1000 * playbackSpeed;
      var hold = frameHoldMs(frames[currentFrameIdx], lastPlan);
      if (playAccumulator >= hold && !sceneIsBusy()) {
        playAccumulator = 0;
        if (currentFrameIdx < frames.length - 1) goToFrame(currentFrameIdx + 1, { animate: true, forceAnimate: true });
        else setPlaying(false);
      }
    }
    if (!renderer) return;
    tickSceneBoards(dt);
    renderStage();
  }
  function init() {
    initRenderer();
    updateViewModeButtons();
    populateScenarioSelect();
    bindEvents();
    loadScenario('current');
    requestAnimationFrame(animate);
  }
  var api = {};
  Object.defineProperty(api, 'payload', { get: function () { return activePayload; } });
  Object.defineProperty(api, 'frames', { get: function () { return frames; } });
  Object.defineProperty(api, 'boards', { get: function () { return boards; } });
  Object.defineProperty(api, 'state', { get: function () {
    return { index: currentFrameIdx, viewMode: viewMode, playing: isPlaying, recording: isRecording, renderReady: !!renderer, glFailed: glFailed, assets: Object.keys(ASSETS).length, scenarios: demoScenarios.length, title: txt(activePayload.title) };
  } });
  api.goToFrame = function (index, options) { goToFrame(index, options || {}); };
  api.setViewMode = setViewMode;
  api.play = function () { setPlaying(true); };
  api.pause = function () { setPlaying(false); };
  api.next = nextFrame;
  api.prev = prevFrame;
  api.reset = resetReplay;
  api.replayStep = replayCurrentStep;
  api.loadScenario = loadScenario;
  api.setDetailTab = setDetailTab;
  api.toggleDrawer = toggleDrawer;
  api.recordVideo = function () { markAudioGesture(); return recordReplayVideo(); };
  api.isRecording = function () { return isRecording; };
  api.setTimeFrozen = function (value) { timeFrozen = !!value; lastTime = performance.now(); return timeFrozen; };
  api.advanceTime = function (ms) {
    var value = Math.max(0, Number(ms) || 0);
    var dt = (value / 1000) * playbackSpeed;
    elapsed += dt;
    tickSceneBoards(dt);
    renderStage();
    return openingStateSnapshot();
  };
  api.openingState = openingStateSnapshot;
  api.openingBoundaries = function () {
    var plan = lastPlan;
    return plan && Array.isArray(plan.openingBoundaries) ? plan.openingBoundaries : [];
  };
  api.debugScene = function () {
    var b = sceneBoards[0];
    if (!b) {
      return { units: [], unitInfo: [], ghosts: [], ghostInfo: [], tweens: 0, tweenInfo: [], hitstop: 0, empty: null, currentUnits: [], currentState: [], currentStatus: null, intentMarkers: 0, markers: [], action: null, moving: [], opening: openingStateSnapshot() };
    }
    var stride = TILE_SIZE + TILE_GAP;
    var unitInfo = Array.from(b.unitMeshes.entries()).map(function (entry) {
      var mesh = entry[1];
      return {
        id: entry[0], kind: mesh.userData.kind,
        gx: mesh.userData.gx, gy: mesh.userData.gy,
        fx: Number((mesh.position.x / stride + 2.5).toFixed(3)),
        fz: Number((mesh.position.z / stride + 2.5).toFixed(3)),
        x: Number(mesh.position.x.toFixed(3)), y: Number(mesh.position.y.toFixed(3)), z: Number(mesh.position.z.toFixed(3)),
        yaw: Number(mesh.rotation.y.toFixed(3)),
        motion: mesh.userData.motion || null,
        scale: Number(mesh.scale.x.toFixed(3)), visible: !!mesh.parent
      };
    });
    var movingUnits = unitInfo.filter(function (u) { return !!u.motion; }).map(function (u) { return { id: u.id, motion: u.motion, gx: u.gx, gy: u.gy, fx: u.fx, fz: u.fz }; });
    var ghostInfo = Array.from(b.ghostMeshes.entries()).map(function (entry) {
      var info = entry[1];
      return {
        id: entry[0], kind: info.kind, gx: info.pos.x, gy: info.pos.y,
        x: Number(info.mesh.position.x.toFixed(3)), y: Number(info.mesh.position.y.toFixed(3)), z: Number(info.mesh.position.z.toFixed(3))
      };
    });
    var state = b.currentState;
    var stateUnits = state ? unitsFromState(state).map(function (unit) {
      return {
        id: txt(unit.id), side: txt(unit.side), hp: unit.hp,
        x: isObj(unit.pos) ? unit.pos.x : null, y: isObj(unit.pos) ? unit.pos.y : null,
        intent: isObj(unit.intent)
      };
    }) : [];
    var markers = b.markersGroup.children.map(function (marker) { return marker.name || 'marker'; });
    var intentMarkers = b.markersGroup.children.filter(function (marker) { return marker.name === 'intent-marker'; }).length;
    return {
      units: Array.from(b.unitMeshes.keys()),
      unitInfo: unitInfo,
      ghosts: Array.from(b.ghostMeshes.keys()),
      ghostInfo: ghostInfo,
      tweens: b.activeTweens.length,
      tweenInfo: b.activeTweens.map(function (fn) { return fn._debug || null; }),
      hitstop: b.hitstop,
      empty: b.emptyFlag,
      currentUnits: state ? unitsFromState(state).map(function (u) { return u.id; }) : [],
      currentState: stateUnits,
      currentStatus: state ? txt(state.status) : null,
      intentMarkers: intentMarkers,
      markers: markers,
      action: b.debugAction || null,
      moving: movingUnits,
      opening: openingStateSnapshot()
    };
  };
  api.setTeamColor = setTeamColor;
  api.setUnitTeamColor = setUnitTeamColor;
  api.getTeamColor = function () { return activeTeamColorKey; };
  api.teamPalettes = TEAM_COLOR_PALETTES;
  window.ITB_SET_TEAM_COLOR = setTeamColor;
  window.__ITB_REPLAY__ = api;
  window.__ITB_READY__ = true;
  init();
})();
