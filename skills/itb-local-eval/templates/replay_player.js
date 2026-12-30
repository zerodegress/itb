(function () {
  'use strict';
  const payload = JSON.parse(document.getElementById('replay-data').textContent);
  const frames = Array.isArray(payload.frames) ? payload.frames.filter(isObj) : [];
  const boards = Array.isArray(payload.boards) ? payload.boards : [];
  const contexts = Array.isArray(payload.contexts) ? payload.contexts : [];
  const overview = isObj(payload.overview) ? payload.overview : {};
  const ICONS = {
    play: '<svg viewBox="0 0 24 24" aria-hidden="true"><path d="M8 5l11 7-11 7z" fill="currentColor"/></svg>',
    pause: '<svg viewBox="0 0 24 24" aria-hidden="true"><rect x="6.5" y="5" width="4" height="14" rx="1" fill="currentColor"/><rect x="13.5" y="5" width="4" height="14" rx="1" fill="currentColor"/></svg>',
    prev: '<svg viewBox="0 0 24 24" aria-hidden="true" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M14.5 6 8.5 12l6 6"/><path d="M18.5 6v12"/></svg>',
    next: '<svg viewBox="0 0 24 24" aria-hidden="true" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M9.5 6l6 6-6 6"/><path d="M5.5 6v12"/></svg>',
    restart: '<svg viewBox="0 0 24 24" aria-hidden="true" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M4.5 12a7.5 7.5 0 1 0 2.2-5.3"/><path d="M4.5 4.5v4.8h4.8"/></svg>',
    mech_a: '<svg viewBox="0 0 24 24" aria-hidden="true" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><path d="M12 2.4l2.4 6.2L20.6 11l-6.2 2.4L12 19.6l-2.4-6.2L3.4 11l6.2-2.4L12 2.4z"/><circle cx="12" cy="11" r="1.5" fill="currentColor" stroke="none"/></svg>',
    mech_b: '<svg viewBox="0 0 24 24" aria-hidden="true" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><circle cx="12" cy="12" r="7.2"/><circle cx="12" cy="12" r="2.8"/><path d="M12 1.8v3.2M12 19v3.2M1.8 12H5M19 12h3.2"/></svg>',
    enemy: '<svg viewBox="0 0 24 24" aria-hidden="true" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><path d="M12 2.4l8 4.7v9.8l-8 4.7-8-4.7V7.1z"/><circle cx="9" cy="11" r="1.4" fill="currentColor" stroke="none"/><circle cx="15" cy="11" r="1.4" fill="currentColor" stroke="none"/><path d="M8.4 15.1c1 1.2 2.2 1.8 3.6 1.8s2.6-.6 3.6-1.8"/></svg>',
    water: '<svg viewBox="0 0 24 24" aria-hidden="true" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round"><path d="M2 9c2.2-2 4.3-2 6.5 0s4.3 2 6.5 0 4.3-2 6.5 0"/><path d="M2 15c2.2-2 4.3-2 6.5 0s4.3 2 6.5 0 4.3-2 6.5 0"/></svg>',
    building: '<svg viewBox="0 0 24 24" aria-hidden="true" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><path d="M4 20V9h6v11M10 20V4h7v16M17 20V12h3v8"/><path d="M6.5 12h1M6.5 15h1M13 7h1M13 10.5h1M13 14h1"/></svg>',
    mountain: '<svg viewBox="0 0 24 24" aria-hidden="true" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><path d="M2 20 9 6l4.5 8L16 10l6 10z"/><path d="m6.7 11.5 2.3-2.6 2.3 2.6"/></svg>',
    terminal: '<svg viewBox="0 0 24 24" aria-hidden="true" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><rect x="3.5" y="4.5" width="17" height="15" rx="2.5"/><path d="M7.5 9.5 10 12l-2.5 2.5M13 14.5h3.5"/></svg>',
    think: '<svg viewBox="0 0 24 24" aria-hidden="true" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><path d="M9 18h6M9.8 21h4.4M8 14.2a5.7 5.7 0 1 1 8 0c-.9.7-1.4 1.7-1.4 2.8h-5.2c0-1.1-.5-2.1-1.4-2.8z"/></svg>',
    user: '<svg viewBox="0 0 24 24" aria-hidden="true" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><circle cx="12" cy="8" r="3.6"/><path d="M4.5 20c.8-3.6 3.8-5.6 7.5-5.6s6.7 2 7.5 5.6"/></svg>',
    session: '<svg viewBox="0 0 24 24" aria-hidden="true" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><path d="M4 6.5h16v11H4z"/><path d="M8 10h8M8 13.5h5"/></svg>'
  };
  const DIRS = {
    north: { dx: 0, dy: -1, label: 'North', arrow: '↑' },
    east: { dx: 1, dy: 0, label: 'East', arrow: '→' },
    south: { dx: 0, dy: 1, label: 'South', arrow: '↓' },
    west: { dx: -1, dy: 0, label: 'West', arrow: '←' }
  };
  const BADGE_TONES = { engine: 'engine', model: 'model', warn: 'warn', good: 'good', bad: 'bad' };
  const TAG_CLASSES = { WATER_KILL: 'tag-water', FRIENDLY_FIRE: 'tag-fire', MULTI_SAVE: 'tag-save', BODY_BLOCK: 'tag-body', CHAIN_COMBO: 'tag-combo', CLEAN_HANDS: 'tag-clean' };
  const KIND_LABELS = { engine_sim: 'SIM', engine_act: 'ACT', engine_end: 'END', engine_error: 'ERROR', engine_circuit_break: 'CIRCUIT BREAK', engine_event: 'EVENT', assistant: 'ASSISTANT', tool_result: 'TOOL RESULT', user: 'USER', session_header: 'SESSION' };
  const THREAT_PRIORITY = { safe: 0, building: 1, friendly: 2, mech: 3 };
  const BASE_DELAY_MS = 900;
  let index = 0;
  let timer = null;
  let playing = false;
  function isObj(value) { return value !== null && typeof value === 'object' && !Array.isArray(value); }
  function hasValue(value) { return value !== null && value !== undefined && value !== ''; }
  function txt(value) { return typeof value === 'string' ? value : ''; }
  function lookup(map, key) { return Object.prototype.hasOwnProperty.call(map, key) ? map[key] : undefined; }
  function byId(id) { return document.getElementById(id); }
  function clear(node) { while (node && node.firstChild) node.removeChild(node.firstChild); }
  function el(tag, className, text) {
    const node = document.createElement(tag);
    if (className) node.className = className;
    if (text !== undefined && text !== null) node.textContent = String(text);
    return node;
  }
  function iconSpan(key, className) {
    const span = el('span', className || '');
    span.innerHTML = ICONS[key] || '';
    return span;
  }
  function appendBadge(container, text, tone) {
    const toneClass = BADGE_TONES[tone];
    container.append(el('span', 'badge' + (toneClass ? ' ' + toneClass : ''), text));
  }
  function numText(value) { return typeof value === 'number' && isFinite(value) ? String(value) : '—'; }
  function metricPair(a, b) { return hasValue(a) || hasValue(b) ? numText(a) + '/' + numText(b) : '—'; }
  function formatTime(ms) {
    if (typeof ms !== 'number' || !isFinite(ms)) return '';
    try {
      const date = new Date(ms);
      if (isNaN(date.getTime())) return '';
      return date.toISOString().replace('T', ' ').replace('Z', ' UTC');
    } catch (error) {
      return '';
    }
  }
  function prettyJson(value) {
    try { return JSON.stringify(value, null, 2); } catch (error) { return String(value); }
  }
  function coordText(coord) {
    if (isObj(coord) && hasValue(coord.x) && hasValue(coord.y)) return '(' + numText(coord.x) + ',' + numText(coord.y) + ')';
    if (Array.isArray(coord) && coord.length >= 2) return '(' + numText(coord[0]) + ',' + numText(coord[1]) + ')';
    return '—';
  }
  function listText(items) {
    if (!Array.isArray(items) || !items.length) return '—';
    return items.map(function (item) { return String(item); }).join(', ');
  }
  function sideDot(side) {
    const cls = side === 'mech' ? 'mech' : side === 'enemy' ? 'enemy' : '';
    return el('span', 'side-dot' + (cls ? ' ' + cls : ''));
  }
  function streamClass(stream) { return stream === 'engine' ? 'engine' : stream === 'pi' ? 'model' : 'other'; }
  function streamLabel(stream) { return stream === 'engine' ? 'ENGINE' : stream === 'pi' ? 'MODEL' : stream === 'meta' ? 'META' : stream === 'summary' ? 'SUMMARY' : 'REPLAY'; }
  function kindLabel(kind) {
    return lookup(KIND_LABELS, kind) || (kind ? kind.replace(/_/g, ' ').toUpperCase() : 'EVENT');
  }
  function kindTone(kind) {
    if (kind === 'engine_error' || kind === 'engine_circuit_break') return 'bad';
    if (kind === 'engine_sim') return 'warn';
    if (kind === 'engine_end') return 'good';
    return '';
  }
  function statusLabel(status) {
    const key = typeof status === 'string' ? status.toUpperCase() : '';
    return key || 'UNKNOWN';
  }
  function statusTone(status) {
    const key = typeof status === 'string' ? status.toUpperCase() : '';
    if (key === 'WIN') return 'good';
    if (key === 'LOSE' || key === 'CIRCUIT_BROKEN') return 'bad';
    if (key === 'PLAYING') return 'warn';
    return 'neutral';
  }
  function setStatusPill(node, status) {
    node.className = 'status-pill status-' + statusTone(status);
    node.textContent = statusLabel(status);
  }
  function statusPill(status) {
    return el('span', 'status-pill status-' + statusTone(status), statusLabel(status));
  }
  function tagClass(tag) { return lookup(TAG_CLASSES, tag) || 'tag-unknown'; }
  function renderTags(container, tags) {
    clear(container);
    const list = Array.isArray(tags) ? tags.filter(function (tag) { return typeof tag === 'string' && tag.length > 0; }) : [];
    if (!list.length) { container.append(el('span', 'muted', '—')); return; }
    list.forEach(function (tag) { container.append(el('span', 'tag-chip ' + tagClass(tag), tag)); });
  }
  function threatTone(threat) {
    if (threat === 'BUILDING') return 'building';
    if (threat === 'MECH') return 'mech';
    if (threat === 'FRIENDLY') return 'friendly';
    return 'safe';
  }
  function threatText(threat) {
    if (threat === 'BUILDING') return 'BUILDING!';
    if (threat === 'MECH') return 'MECH!';
    if (threat === 'FRIENDLY') return 'FRIENDLY!';
    return 'SAFE';
  }
  function terrainKey(value) {
    const key = typeof value === 'string' ? value.toLowerCase() : '';
    return key === 'water' || key === 'mountain' || key === 'building' ? key : 'plain';
  }
  function inBounds(x, y) { return typeof x === 'number' && typeof y === 'number' && x >= 0 && x < 6 && y >= 0 && y < 6; }
  function terrainAt(state, x, y) {
    if (!state || !Array.isArray(state.terrain)) return 'plain';
    const column = state.terrain[x];
    if (!Array.isArray(column)) return 'plain';
    return terrainKey(column[y]);
  }
  function unitAt(units, x, y) {
    for (const unit of units) {
      if (isObj(unit) && isObj(unit.pos) && unit.pos.x === x && unit.pos.y === y) return unit;
    }
    return null;
  }
  function computeIntents(state) {
    const units = state && Array.isArray(state.units) ? state.units.filter(isObj) : [];
    const results = [];
    units.forEach(function (unit, unitIndex) {
      if (unit.side !== 'enemy') return;
      const intent = isObj(unit.intent) ? unit.intent : null;
      if (!intent || !isObj(unit.pos)) {
        results.push({ unitId: txt(unit.id) || 'enemy', order: 0, unitIndex: unitIndex, hasIntent: false, kind: 'none', kindLabel: 'None', damage: 0, dirLabel: '—', dirArrow: '', target: null, threat: null, text: 'No intent scheduled' });
        return;
      }
      const knownDir = Object.prototype.hasOwnProperty.call(DIRS, intent.dir);
      const dir = knownDir ? DIRS[intent.dir] : { dx: 0, dy: 0, label: txt(intent.dir) || 'unknown', arrow: '?' };
      const kind = intent.kind === 'projectile' ? 'projectile' : 'melee';
      let target = null;
      let threat = null;
      let text = '';
      if (!knownDir || !hasValue(unit.pos.x) || !hasValue(unit.pos.y)) {
        text = 'Unknown intent direction';
      } else if (kind === 'projectile') {
        let cursor = { x: unit.pos.x, y: unit.pos.y };
        while (true) {
          cursor = { x: cursor.x + dir.dx, y: cursor.y + dir.dy };
          if (!inBounds(cursor.x, cursor.y)) { text = text || dir.label + ' → clear'; break; }
          const other = unitAt(units, cursor.x, cursor.y);
          if (other) {
            target = cursor;
            threat = other.side === 'mech' ? 'MECH' : 'FRIENDLY';
            text = dir.label + ' → ' + (txt(other.id) || 'unit') + ' at (' + cursor.x + ',' + cursor.y + ')';
            break;
          }
          const terrain = terrainAt(state, cursor.x, cursor.y);
          if (terrain === 'building') { target = cursor; threat = 'BUILDING'; text = dir.label + ' → Building (' + cursor.x + ',' + cursor.y + ')'; break; }
          if (terrain === 'mountain') { text = dir.label + ' blocked by Mountain (' + cursor.x + ',' + cursor.y + ')'; break; }
        }
      } else {
        const tx = unit.pos.x + dir.dx;
        const ty = unit.pos.y + dir.dy;
        if (inBounds(tx, ty)) {
          target = { x: tx, y: ty };
          const other = unitAt(units, tx, ty);
          if (other) threat = other.side === 'mech' ? 'MECH' : 'FRIENDLY';
          else if (terrainAt(state, tx, ty) === 'building') threat = 'BUILDING';
          text = dir.label + ' to (' + tx + ',' + ty + ')';
        } else {
          text = dir.label + ' off-board';
        }
      }
      results.push({ unitId: txt(unit.id) || 'enemy', order: typeof intent.order === 'number' && isFinite(intent.order) ? intent.order : 0, unitIndex: unitIndex, hasIntent: true, kind: kind, kindLabel: kind === 'projectile' ? 'Projectile' : 'Melee', damage: intent.damage, dirLabel: dir.label, dirArrow: dir.arrow, target: target, threat: threat, text: text });
    });
    results.sort(function (a, b) {
      if (a.hasIntent !== b.hasIntent) return a.hasIntent ? -1 : 1;
      return (a.order - b.order) || (a.unitIndex - b.unitIndex);
    });
    return results;
  }
  function hpPercent(hp, maxHp) {
    if (typeof hp !== 'number' || typeof maxHp !== 'number' || !isFinite(hp) || !isFinite(maxHp) || maxHp <= 0) return 0;
    return Math.max(0, Math.min(100, Math.round((hp / maxHp) * 100)));
  }
  function buildUnitToken(unit, intent) {
    const side = unit.side === 'mech' ? 'mech' : unit.side === 'enemy' ? 'enemy' : '';
    const token = el('div', 'unit' + (side ? ' unit-' + side : ''));
    const kind = txt(unit.kind);
    const iconKey = side === 'mech' ? (kind === 'mech_b' ? 'mech_b' : 'mech_a') : 'enemy';
    token.append(iconSpan(iconKey, 'unit-icon'));
    token.append(el('span', 'unit-name', txt(unit.id) || kind || 'unit'));
    token.append(el('span', 'unit-hp', 'HP ' + numText(unit.hp) + '/' + numText(unit.max_hp)));
    const bar = el('span', 'hp-bar');
    const fill = el('span');
    fill.style.width = hpPercent(unit.hp, unit.max_hp) + '%';
    bar.append(fill);
    token.append(bar);
    if (side === 'mech' && unit.acted === true) token.append(el('span', 'unit-flag acted-flag', 'ACTED'));
    if (intent) {
      const badge = el('span', 'intent-badge', intent.dirArrow + ' ' + numText(intent.damage));
      badge.title = intent.kindLabel + ' · ' + numText(intent.damage) + ' dmg · ' + intent.text;
      token.append(badge);
    }
    const kindName = side === 'mech' ? (kind === 'mech_b' ? 'Artillery mech' : 'Punch mech') : 'Enemy';
    token.title = (txt(unit.id) || 'unit') + ' · ' + kindName + ' · HP ' + numText(unit.hp) + '/' + numText(unit.max_hp) + (intent ? ' · ' + intent.kindLabel + ' ' + numText(intent.damage) + ' dmg ' + intent.text : '');
    token.setAttribute('aria-label', token.title);
    return token;
  }
  function buildCoords() {
    const row = byId('coord-row');
    const col = byId('coord-col');
    clear(row); clear(col);
    for (let i = 0; i < 6; i++) { row.append(el('span', '', String(i))); col.append(el('span', '', String(i))); }
  }
  function renderStaticChrome() {
    const title = txt(payload.title) || 'ITB Replay';
    document.title = title;
    byId('replay-title').textContent = title;
    byId('replay-subtitle').textContent = 'Engine + agent replay · ' + frames.length + ' frames';
    const chips = byId('header-chips'); clear(chips);
    const defs = [];
    if (hasValue(overview.level_id)) defs.push(['Level', String(overview.level_id) + (hasValue(overview.level_name) ? ' · ' + overview.level_name : '')]);
    if (hasValue(overview.model_name)) defs.push(['Model', String(overview.model_name)]);
    if (hasValue(overview.seed)) defs.push(['Seed', String(overview.seed)]);
    defs.forEach(function (pair) {
      const chip = el('span', 'chip');
      chip.append(el('span', 'chip-key', pair[0]), el('span', 'chip-val', pair[1]));
      chips.append(chip);
    });
    if (!defs.length) chips.append(el('span', 'muted', 'No metadata'));
    setStatusPill(byId('header-status'), overview.status);
    setStatusPill(byId('score-status'), overview.status);
    byId('score-total').textContent = overview.score_available === true && hasValue(overview.total_score) ? String(overview.total_score) : '—';
    byId('metric-grid').textContent = metricPair(overview.grid_hp, overview.grid_hp_max);
    byId('metric-mechs').textContent = metricPair(overview.mechs_alive, overview.mechs_total);
    byId('metric-enemies').textContent = hasValue(overview.enemies_alive) ? String(overview.enemies_alive) : '—';
    byId('metric-turns').textContent = metricPair(overview.turns_used, overview.max_turns);
    byId('metric-sim').textContent = hasValue(overview.sim_calls) ? String(overview.sim_calls) : '—';
    byId('metric-illegal').textContent = hasValue(overview.illegal_calls) ? String(overview.illegal_calls) : '—';
    renderTags(byId('final-tags'), overview.tags);
    byId('timeline-count').textContent = String(frames.length);
    const footer = [frames.length + ' frames', boards.length + ' board snapshots'];
    if (hasValue(overview.engine_events)) footer.push(overview.engine_events + ' engine events');
    if (hasValue(overview.pi_entries)) footer.push(overview.pi_entries + ' model entries');
    if (typeof overview.duration_s === 'number' && isFinite(overview.duration_s)) footer.push(overview.duration_s.toFixed(1) + 's duration');
    if (overview.l3_triggered === true) footer.push('L3 triggered');
    byId('footer-stats').textContent = footer.join(' · ');
  }
  function buildTimeline() {
    const timeline = byId('timeline'); clear(timeline);
    frames.forEach(function (frame, idx) {
      const button = el('button', 'timeline-item');
      button.type = 'button';
      button.dataset.index = String(idx);
      button.setAttribute('aria-label', 'Frame ' + (idx + 1) + ': ' + (txt(frame.label) || 'event'));
      button.append(el('span', 'tl-index', String(idx + 1).padStart(2, '0')));
      const body = el('span', 'tl-body');
      body.append(el('span', 'tl-label', txt(frame.label) || 'event'), el('span', 'tl-subtitle', txt(frame.subtitle) || ' '));
      button.append(body);
      const side = el('span', 'tl-side');
      side.append(el('span', 'tl-stream stream-' + streamClass(frame.stream), streamLabel(frame.stream)));
      if (hasValue(frame.event_seq)) side.append(el('span', 'tl-seq', '#' + frame.event_seq));
      button.append(side);
      button.addEventListener('click', function () { pause(); setFrame(idx); });
      timeline.append(button);
    });
  }
  function activeBoard(frame) {
    if (!isObj(frame) || !hasValue(frame.board_index)) return null;
    const board = boards[frame.board_index];
    if (!isObj(board) || !isObj(board.state)) return null;
    return board;
  }
  function renderBoard(frame, board) {
    const badges = byId('board-badges'); clear(badges);
    const change = byId('board-change');
    const empty = byId('board-empty');
    const shell = byId('board-shell');
    const notes = byId('board-notes');
    const origin = byId('board-origin');
    if (!board) {
      shell.classList.add('hidden');
      notes.classList.add('hidden');
      empty.classList.remove('hidden');
      origin.textContent = '';
      byId('turn-chip').textContent = 'TURN —';
      byId('grid-value').textContent = 'GRID —';
      clear(byId('grid-meter'));
      const status = byId('board-status');
      status.className = 'status-pill status-neutral';
      status.textContent = '—';
      renderTags(byId('board-tags'), []);
      change.className = 'change-pill hidden';
      change.textContent = '';
      clear(byId('board-grid'));
      return;
    }
    shell.classList.remove('hidden');
    notes.classList.remove('hidden');
    empty.classList.add('hidden');
    const state = board.state;
    const intents = computeIntents(state);
    const units = Array.isArray(state.units) ? state.units.filter(isObj) : [];
    const intentsById = new Map();
    intents.forEach(function (intent) { if (intent.hasIntent) intentsById.set(intent.unitId, intent); });
    const targetMarks = {};
    intents.forEach(function (intent) {
      if (!isObj(intent.target)) return;
      const key = intent.target.x + ',' + intent.target.y;
      const info = targetMarks[key] || { tone: 'safe', labels: [] };
      if (intent.threat) {
        const tone = threatTone(intent.threat);
        if (THREAT_PRIORITY[tone] > THREAT_PRIORITY[info.tone]) info.tone = tone;
        info.labels.push(threatText(intent.threat));
      }
      targetMarks[key] = info;
    });
    const grid = byId('board-grid'); clear(grid);
    for (let y = 0; y < 6; y++) {
      for (let x = 0; x < 6; x++) {
        const terrain = terrainAt(state, x, y);
        const tile = el('div', 'tile terrain-' + terrain);
        tile.setAttribute('role', 'gridcell');
        if (terrain !== 'plain') tile.append(iconSpan(terrain, 'terrain-mark'));
        const mark = targetMarks[x + ',' + y];
        if (mark) {
          tile.classList.add('intent-target', 'threat-' + mark.tone);
          tile.title = mark.labels.length ? 'Enemy target: ' + mark.labels.join(' / ') : 'Enemy target';
        }
        const unit = unitAt(units, x, y);
        if (unit) tile.append(buildUnitToken(unit, intentsById.get(txt(unit.id)) || null));
        grid.append(tile);
      }
    }
    byId('turn-chip').textContent = 'TURN ' + numText(state.turn) + '/' + numText(state.max_turns);
    byId('grid-value').textContent = 'GRID ' + numText(state.grid_hp) + '/' + numText(state.grid_hp_max);
    const meter = byId('grid-meter'); clear(meter);
    const segments = typeof state.grid_hp_max === 'number' && isFinite(state.grid_hp_max) ? Math.max(0, Math.min(20, Math.round(state.grid_hp_max))) : 0;
    const lit = typeof state.grid_hp === 'number' && isFinite(state.grid_hp) ? Math.max(0, Math.min(segments, Math.round(state.grid_hp))) : 0;
    for (let i = 0; i < segments; i++) meter.append(el('span', i < lit ? 'on' : ''));
    setStatusPill(byId('board-status'), state.status);
    renderTags(byId('board-tags'), state.tags);
    const eventType = isObj(frame.engine) ? txt(frame.engine.event_type) : '';
    if (frame.board_changed === true) { change.className = 'change-pill updated'; change.textContent = 'BOARD UPDATED'; }
    else if (eventType === 'sim') { change.className = 'change-pill sim'; change.textContent = 'SIM · NOT APPLIED'; }
    else { change.className = 'change-pill hidden'; change.textContent = ''; }
    if (frame.board_changed === true) appendBadge(badges, 'Board updated', 'good');
    if (eventType === 'sim') appendBadge(badges, 'Simulation', 'warn');
    if (board.origin === 'status') appendBadge(badges, 'Initial status', '');
    if (board.origin === 'status') origin.textContent = 'Board: initial status result · frame ' + numText(board.frame);
    else origin.textContent = 'Board: engine event #' + numText(board.event_seq) + ' · frame ' + numText(board.frame);
    const count = byId('intent-count'); count.textContent = String(intents.length);
    const list = byId('intent-list'); clear(list);
    if (!intents.length) {
      list.append(el('div', 'intent-none', 'No active enemy intents.'));
      return;
    }
    intents.forEach(function (intent) {
      const row = el('div', 'intent-row');
      row.append(el('span', 'intent-order', String(intent.order)));
      row.append(el('span', 'intent-unit', intent.unitId));
      row.append(el('span', 'intent-kind', intent.kindLabel));
      row.append(el('span', 'intent-dmg', 'DMG ' + numText(intent.damage)));
      row.append(el('span', 'intent-text', intent.text));
      row.append(el('span', 'threat-pill ' + threatTone(intent.threat), threatText(intent.threat)));
      list.append(row);
    });
  }
  function buildTextBlock(iconKey, label, text, extraClass) {
    const block = el('div', 'text-block' + (extraClass ? ' ' + extraClass : ''));
    const head = el('div', 'text-label');
    if (iconKey) head.append(iconSpan(iconKey, 'text-icon'));
    head.append(el('span', '', label));
    block.append(head, el('div', 'text-body', text));
    return block;
  }
  function buildToolCall(call) {
    const node = el('div', 'tool-call');
    const head = el('div', 'tool-call-head');
    head.append(iconSpan('terminal', 'tool-call-icon'));
    head.append(el('span', 'tool-name', txt(call.name) || 'tool'));
    const id = txt(call.id);
    if (id) head.append(el('span', 'block-note', id));
    node.append(head);
    const args = call.arguments;
    let text;
    if (typeof args === 'string') text = args;
    else if (isObj(args)) text = typeof args.command === 'string' ? args.command : prettyJson(args);
    else if (args === undefined || args === null) text = '{}';
    else text = prettyJson(args);
    node.append(el('pre', 'tool-args', text));
    return node;
  }
  function diffItem() {
    const item = el('div', 'diff-item');
    for (let i = 0; i < arguments.length; i++) {
      const arg = arguments[i];
      if (arg === null || arg === undefined) continue;
      if (arg instanceof Node) item.append(arg);
      else item.append(document.createTextNode(String(arg)));
    }
    return item;
  }
  function appendDiffRow(card, key, items) {
    const row = el('div', 'diff-row');
    row.append(el('div', 'diff-key', key));
    const wrap = el('div', 'diff-items');
    (items && items.length ? items : [el('div', 'diff-empty', '—')]).forEach(function (item) { wrap.append(item); });
    row.append(wrap);
    card.append(row);
  }
  function deltaSpan(before, after) {
    if (typeof before !== 'number' || typeof after !== 'number' || !isFinite(before) || !isFinite(after)) return null;
    const delta = after - before;
    if (delta > 0) return el('span', 'delta-up', '+' + delta);
    if (delta < 0) return el('span', 'delta-down', String(delta));
    return el('span', 'delta-flat', '0');
  }
  function buildActionCard(payload, eventType) {
    const block = el('div', 'content-block');
    const head = el('div', 'block-head');
    const title = eventType === 'end' ? 'Turn resolution' : eventType === 'sim' ? 'Simulated action' : 'Committed action';
    head.append(el('h3', 'block-title', title));
    block.append(head);
    const card = el('div', 'diff-card');
    let rows = 0;
    if (hasValue(payload.unit_id)) {
      appendDiffRow(card, 'Unit', [diffItem(el('span', 'unit-id', String(payload.unit_id)))]);
      rows++;
    }
    if (isObj(payload.move)) { appendDiffRow(card, 'Move', [diffItem(el('span', 'mono', coordText(payload.move)))]); rows++; }
    if (isObj(payload.attack)) { appendDiffRow(card, 'Attack', [diffItem(el('span', 'mono', coordText(payload.attack)))]); rows++; }
    if (hasValue(payload.outcome)) { appendDiffRow(card, 'Outcome', [diffItem(statusPill(payload.outcome))]); rows++; }
    if (!rows) appendDiffRow(card, 'Action', [diffItem(eventType === 'end' ? 'Resolve enemy phase and advance turn' : 'No action fields')]);
    block.append(card);
    return block;
  }
  function buildDiff(payload, eventType) {
    if (!isObj(payload.diff)) return null;
    const diff = payload.diff;
    const predicted = eventType === 'sim';
    const block = el('div', 'content-block');
    const head = el('div', 'block-head');
    head.append(el('h3', 'block-title', predicted ? 'Predicted diff' : 'Diff'));
    if (predicted) head.append(el('span', 'block-note', 'not committed'));
    block.append(head);
    const card = el('div', 'diff-card');
    const gridBefore = diff.grid_hp_before;
    const gridAfter = diff.grid_hp_after;
    const gridItems = [];
    if (hasValue(gridBefore) || hasValue(gridAfter)) gridItems.push(diffItem(el('span', 'mono', numText(gridBefore) + ' → ' + numText(gridAfter)), deltaSpan(gridBefore, gridAfter)));
    if (gridItems.length) appendDiffRow(card, 'Grid HP', gridItems);
    const damage = Array.isArray(diff.damage) ? diff.damage.filter(isObj) : [];
    if (damage.length) {
      appendDiffRow(card, 'Damage', damage.map(function (entry) {
        return diffItem(sideDot(entry.side), el('span', 'unit-id', txt(entry.unit_id) || 'unit'), el('span', 'mono', 'HP ' + numText(entry.hp_before) + ' → ' + numText(entry.hp_after)), typeof entry.damage === 'number' && entry.damage > 0 ? el('span', 'delta-down', '-' + numText(entry.damage)) : el('span', 'delta-flat', '0'), entry.killed === true ? el('span', 'killed-chip', 'KILLED') : null);
      }));
    } else {
      appendDiffRow(card, 'Damage', [el('div', 'diff-empty', 'No damage')]);
    }
    const displacements = Array.isArray(diff.displacements) ? diff.displacements.filter(isObj) : [];
    if (displacements.length) {
      appendDiffRow(card, 'Pushes', displacements.map(function (entry) {
        return diffItem(sideDot(entry.side), el('span', 'unit-id', txt(entry.unit_id) || 'unit'), el('span', 'mono', coordText(entry.from) + ' → ' + coordText(entry.to)));
      }));
    } else {
      appendDiffRow(card, 'Pushes', [el('div', 'diff-empty', 'No pushes')]);
    }
    const deaths = Array.isArray(diff.deaths) ? diff.deaths.filter(isObj) : [];
    if (deaths.length) {
      appendDiffRow(card, 'Casualties', deaths.map(function (entry) {
        return diffItem(sideDot(entry.side), el('span', 'unit-id', txt(entry.unit_id) || 'unit'), el('span', 'mono', 'at ' + coordText(entry.pos)));
      }));
    }
    const threatBefore = diff.threat_building_before;
    const threatAfter = diff.threat_building_after;
    const idsBefore = Array.isArray(diff.threat_ids_before) ? diff.threat_ids_before : [];
    const idsAfter = Array.isArray(diff.threat_ids_after) ? diff.threat_ids_after : [];
    if (hasValue(threatBefore) || hasValue(threatAfter) || idsBefore.length || idsAfter.length) {
      if (threatBefore !== threatAfter || idsBefore.length || idsAfter.length) {
        const threatItems = [];
        if (hasValue(threatBefore) || hasValue(threatAfter)) threatItems.push(diffItem(el('span', 'mono', numText(threatBefore) + ' → ' + numText(threatAfter)), deltaSpan(threatBefore, threatAfter)));
        if (idsBefore.length || idsAfter.length) threatItems.push(diffItem(el('span', 'mono', 'tracked: ' + listText(idsBefore) + ' → ' + listText(idsAfter))));
        appendDiffRow(card, 'Threats', threatItems);
      }
    }
    const tags = Array.isArray(diff.tags) ? diff.tags : Array.isArray(payload.new_tags) ? payload.new_tags : [];
    const tagWrap = el('div', 'diff-tags');
    renderTags(tagWrap, tags);
    appendDiffRow(card, predicted ? 'Pred. tags' : 'New tags', [tagWrap]);
    block.append(card);
    return block;
  }
  function renderEngine(content, frame) {
    const engine = isObj(frame.engine) ? frame.engine : {};
    const payload = isObj(engine.payload) ? engine.payload : {};
    const eventType = txt(engine.event_type) || 'event';
    if (eventType === 'error') {
      const callout = el('div', 'callout error');
      callout.append(el('strong', '', 'Request rejected'));
      callout.append(el('p', '', txt(payload.message) || 'Engine error'));
      if (txt(payload.endpoint)) callout.append(el('p', 'mono', 'Endpoint: ' + payload.endpoint));
      content.append(callout);
    } else if (eventType === 'circuit_break') {
      const callout = el('div', 'callout error');
      callout.append(el('strong', '', 'Circuit breaker tripped'));
      if (txt(payload.message)) callout.append(el('p', '', payload.message));
      if (txt(payload.reason)) callout.append(el('p', 'mono', 'Reason: ' + payload.reason));
      content.append(callout);
    }
    if (eventType === 'sim' || eventType === 'act' || eventType === 'end') {
      content.append(buildActionCard(payload, eventType));
      if (eventType === 'sim') {
        const note = el('div', 'callout warn');
        note.append(el('strong', '', 'Prediction · not applied'));
        note.append(el('p', '', 'The committed board stays as it was; only the action log advances.'));
        content.append(note);
      }
    }
    if (txt(payload.thought)) content.append(buildTextBlock('think', 'Thought', payload.thought, 'thinking'));
    const diffBlock = buildDiff(payload, eventType);
    if (diffBlock) content.append(diffBlock);
    if (isObj(frame.linked_tool_call)) {
      const block = el('div', 'content-block');
      const head = el('div', 'block-head');
      head.append(el('h3', 'block-title', 'Linked tool call'));
      block.append(head, buildToolCall(frame.linked_tool_call));
      content.append(block);
    }
    if (eventType !== 'sim' && eventType !== 'act' && eventType !== 'end' && eventType !== 'error' && eventType !== 'circuit_break') {
      const block = el('div', 'content-block');
      const head = el('div', 'block-head');
      head.append(el('h3', 'block-title', 'Engine payload'));
      block.append(head, el('pre', 'tool-args', prettyJson(payload)));
      content.append(block);
    }
  }
  function renderPi(content, frame) {
    const data = isObj(frame.pi) ? frame.pi : {};
    const kind = txt(frame.kind);
    if (kind === 'assistant' || kind === 'message_assistant') {
      const block = el('div', 'content-block');
      const head = el('div', 'block-head');
      head.append(el('h3', 'block-title', 'Assistant message'));
      block.append(head);
      if (txt(data.model) || txt(data.provider)) {
        const kv = el('div', 'kv-grid');
        if (txt(data.model)) { kv.append(el('span', 'kv-key', 'model'), el('span', 'kv-val', data.model)); }
        if (txt(data.provider)) { kv.append(el('span', 'kv-key', 'provider'), el('span', 'kv-val', data.provider)); }
        block.append(kv);
      }
      if (txt(data.thinking)) block.append(buildTextBlock('think', 'Thinking', data.thinking, 'thinking'));
      if (txt(data.text)) block.append(buildTextBlock('', 'Message', data.text, ''));
      const calls = Array.isArray(data.tool_calls) ? data.tool_calls.filter(isObj) : [];
      if (calls.length) {
        block.append(el('div', 'text-label', 'Tool calls (' + calls.length + ')'));
        calls.forEach(function (call) { block.append(buildToolCall(call)); });
      }
      if (!txt(data.thinking) && !txt(data.text) && !calls.length) block.append(el('div', 'diff-empty', 'Empty assistant message.'));
      if (isObj(data.usage)) {
        const usage = data.usage;
        if (hasValue(usage.input) || hasValue(usage.output)) block.append(el('div', 'block-note', 'tokens in ' + numText(usage.input) + ' · out ' + numText(usage.output)));
      }
      content.append(block);
    } else if (kind === 'tool_result') {
      const block = el('div', 'content-block');
      const head = el('div', 'block-head');
      head.append(el('h3', 'block-title', 'Tool result'));
      const toolName = txt(data.tool_name) || (isObj(data.tool_call) ? txt(data.tool_call.name) : '');
      if (toolName) head.append(el('span', 'tool-name', toolName));
      if (data.is_error === true) head.append(el('span', 'badge bad', 'ERROR'));
      block.append(head);
      if (isObj(frame.linked_tool_call)) block.append(buildToolCall(frame.linked_tool_call));
      const output = data.output;
      let outputText = '';
      if (typeof output === 'string') outputText = output.trimEnd();
      else if (output !== undefined && output !== null) outputText = prettyJson(output);
      if (outputText) block.append(el('pre', 'tool-output' + (data.is_error === true ? ' is-error' : ''), outputText));
      else block.append(el('div', 'diff-empty', 'No output.'));
      content.append(block);
    } else if (kind === 'user') {
      const block = el('div', 'content-block');
      const head = el('div', 'block-head');
      head.append(el('h3', 'block-title', 'User prompt'));
      block.append(head);
      let text = txt(data.text);
      if (!text && typeof data.content === 'string') text = data.content;
      if (!text && Array.isArray(data.content)) {
        text = data.content.map(function (part) { return isObj(part) ? txt(part.text) : txt(part); }).filter(Boolean).join('\n');
      }
      if (text) block.append(buildTextBlock('user', 'Prompt', text, ''));
      else block.append(el('div', 'diff-empty', 'No prompt text.'));
      content.append(block);
    } else if (kind === 'session_header') {
      const block = el('div', 'content-block');
      const head = el('div', 'block-head');
      head.append(el('h3', 'block-title', 'Session header'));
      block.append(head);
      const kv = el('div', 'kv-grid');
      const pairs = [['session', data.session_id], ['version', data.version], ['timestamp', data.timestamp]];
      pairs.forEach(function (pair) { if (hasValue(pair[1])) { kv.append(el('span', 'kv-key', pair[0]), el('span', 'kv-val', String(pair[1]))); } });
      if (kv.firstChild) block.append(kv);
      else block.append(el('div', 'diff-empty', 'No session metadata.'));
      content.append(block);
    } else {
      const block = el('div', 'content-block');
      const head = el('div', 'block-head');
      head.append(el('h3', 'block-title', kind ? kind.replace(/_/g, ' ') : 'Model entry'));
      block.append(head, el('pre', 'tool-args', prettyJson(data)));
      content.append(block);
    }
  }
  function renderGeneric(content, frame) {
    const block = el('div', 'content-block');
    const head = el('div', 'block-head');
    head.append(el('h3', 'block-title', 'Replay record'));
    block.append(head, el('pre', 'tool-args', prettyJson(frame)));
    content.append(block);
  }
  function getContext(contextIndex) {
    if (!hasValue(contextIndex)) return null;
    const context = contexts[contextIndex];
    return isObj(context) ? context : null;
  }
  function buildContextDetails(context, open) {
    const details = el('details', 'context-details');
    if (open) details.open = true;
    details.append(el('summary', '', 'Model context · frame ' + numText(context.frame)));
    const body = el('div', 'context-body');
    if (txt(context.model)) body.append(el('div', 'block-note', 'model: ' + context.model));
    if (txt(context.thinking)) body.append(buildTextBlock('think', 'Thinking', context.thinking, 'thinking'));
    if (txt(context.text)) body.append(buildTextBlock('', 'Message', context.text, ''));
    const calls = Array.isArray(context.tool_calls) ? context.tool_calls.filter(isObj) : [];
    calls.forEach(function (call) { body.append(buildToolCall(call)); });
    if (!body.firstChild) body.append(el('div', 'diff-empty', 'No context content.'));
    details.append(body);
    return details;
  }
  function buildRawDetails(frame) {
    const details = el('details', 'raw-details');
    details.append(el('summary', '', 'Raw frame data'));
    let raw;
    if (frame.stream === 'engine') raw = isObj(frame.engine) ? frame.engine : {};
    else if (frame.stream === 'pi') raw = isObj(frame.pi) ? frame.pi : {};
    else raw = frame;
    details.append(el('pre', '', prettyJson(raw)));
    return details;
  }
  function renderStep(frame) {
    const badges = byId('step-badges'); clear(badges);
    const stream = txt(frame.stream);
    appendBadge(badges, streamLabel(stream), stream === 'engine' ? 'engine' : stream === 'pi' ? 'model' : '');
    if (txt(frame.kind)) appendBadge(badges, kindLabel(frame.kind), kindTone(frame.kind));
    if (frame.board_changed === true) appendBadge(badges, 'Board updated', 'good');
    byId('step-label').textContent = txt(frame.label) || ('Frame ' + (index + 1));
    byId('step-subtitle').textContent = txt(frame.subtitle) || '';
    const meta = byId('step-meta'); clear(meta);
    meta.append(el('span', '', 'frame ' + (hasValue(frame.frame) ? frame.frame : index + 1)));
    if (hasValue(frame.replay_seq)) meta.append(el('span', '', 'replay #' + frame.replay_seq));
    if (hasValue(frame.anchor)) meta.append(el('span', '', String(frame.anchor)));
    else if (hasValue(frame.event_seq)) meta.append(el('span', '', 'event_seq ' + frame.event_seq));
    const timeText = formatTime(frame.ts_ms);
    if (timeText) meta.append(el('span', '', timeText));
    const content = byId('step-content'); clear(content);
    if (stream === 'engine') renderEngine(content, frame);
    else if (stream === 'pi') renderPi(content, frame);
    else renderGeneric(content, frame);
    const context = getContext(frame.agent_context_index);
    if (context && stream === 'engine') content.append(buildContextDetails(context, true));
    else if (context && frame.kind === 'tool_result') content.append(buildContextDetails(context, false));
    content.append(buildRawDetails(frame));
  }
  function renderTimelineActive() {
    const timeline = byId('timeline');
    const items = timeline.children;
    for (let i = 0; i < items.length; i++) {
      const active = i === index;
      items[i].classList.toggle('active', active);
      if (active) items[i].setAttribute('aria-current', 'true');
      else items[i].removeAttribute('aria-current');
    }
    const current = items[index];
    if (current) {
      const top = current.offsetTop;
      const bottom = top + current.offsetHeight;
      if (top < timeline.scrollTop) timeline.scrollTop = Math.max(0, top - 4);
      else if (bottom > timeline.scrollTop + timeline.clientHeight) timeline.scrollTop = bottom - timeline.clientHeight + 4;
    }
  }
  function updateTransport() {
    const total = frames.length;
    const slider = byId('frame-slider');
    slider.min = '1';
    slider.max = String(Math.max(1, total));
    slider.value = String(index + 1);
    slider.disabled = total < 2;
    byId('frame-counter').textContent = 'Frame ' + (index + 1) + ' / ' + total;
    byId('btn-restart').disabled = total < 2 || (index === 0 && !playing);
    byId('btn-prev').disabled = total < 2 || index === 0;
    byId('btn-next').disabled = total < 2 || index >= total - 1;
    const playButton = byId('btn-play');
    playButton.disabled = total < 2;
    playButton.innerHTML = playing ? ICONS.pause : ICONS.play;
    playButton.setAttribute('aria-label', playing ? 'Pause replay' : 'Play replay');
    playButton.title = playing ? 'Pause (Space)' : 'Play (Space)';
  }
  function updateHash() {
    const target = '#frame=' + (index + 1);
    if (window.location.hash === target) return;
    try { window.history.replaceState(null, '', target); } catch (error) {}
  }
  function render() {
    const frame = frames[index] || {};
    renderBoard(frame, activeBoard(frame));
    renderStep(frame);
    renderTimelineActive();
    updateTransport();
    updateHash();
  }
  function setFrame(target) {
    const total = frames.length;
    if (total < 1) return;
    let next = Number(target);
    if (!isFinite(next)) return;
    next = Math.round(next);
    if (next < 0) next = 0;
    if (next > total - 1) next = total - 1;
    index = next;
    render();
  }
  function pause() {
    playing = false;
    if (timer !== null) { clearTimeout(timer); timer = null; }
    updateTransport();
  }
  function scheduleNext() {
    if (timer !== null) { clearTimeout(timer); timer = null; }
    if (!playing) return;
    const rawSpeed = Number(byId('speed-select').value);
    const speed = isFinite(rawSpeed) && rawSpeed > 0 ? rawSpeed : 1;
    timer = setTimeout(function () {
      timer = null;
      if (!playing) return;
      if (index >= frames.length - 1) { pause(); return; }
      index += 1;
      render();
      scheduleNext();
    }, Math.round(BASE_DELAY_MS / speed));
  }
  function startPlayback() {
    if (frames.length < 2) return;
    if (index >= frames.length - 1) { index = 0; render(); }
    playing = true;
    updateTransport();
    scheduleNext();
  }
  function togglePlayback() {
    if (playing) pause();
    else startPlayback();
  }
  function onKeyDown(event) {
    if (event.altKey || event.ctrlKey || event.metaKey) return;
    const target = event.target;
    const tag = target && target.tagName ? String(target.tagName) : '';
    if (tag === 'INPUT' || tag === 'SELECT' || tag === 'TEXTAREA' || (target && target.isContentEditable)) return;
    if (event.key === 'ArrowLeft') { event.preventDefault(); pause(); if (index > 0) { index -= 1; render(); } }
    else if (event.key === 'ArrowRight') { event.preventDefault(); pause(); if (index < frames.length - 1) { index += 1; render(); } }
    else if (event.key === 'Home') { event.preventDefault(); pause(); setFrame(0); }
    else if (event.key === 'End') { event.preventDefault(); pause(); setFrame(frames.length - 1); }
    else if (event.key === ' ' || event.code === 'Space') {
      if (tag === 'BUTTON' || tag === 'A' || tag === 'SUMMARY' || tag === 'OPTION') return;
      event.preventDefault();
      togglePlayback();
    }
  }
  function readFrameLocation() {
    let raw = null;
    try {
      const hash = String(window.location.hash || '');
      const match = /frame=([0-9]+)/.exec(hash);
      if (match) raw = match[1];
      if (raw === null) {
        const params = new URLSearchParams(window.location.search || '');
        raw = params.get('frame') || params.get('step');
      }
    } catch (error) { raw = null; }
    if (raw === null || raw === '') return null;
    const parsed = parseInt(raw, 10);
    if (!isFinite(parsed) || parsed < 1 || parsed > frames.length) return null;
    return parsed - 1;
  }
  function onHashChange() {
    const target = readFrameLocation();
    if (target === null) return;
    pause();
    if (target !== index) setFrame(target);
  }
  function onSliderInput() {
    const value = Number(byId('frame-slider').value);
    pause();
    if (isFinite(value)) setFrame(value - 1);
  }
  function onSpeedChange() { if (playing) scheduleNext(); }
  function bindControls() {
    byId('btn-restart').addEventListener('click', function () { pause(); setFrame(0); });
    byId('btn-prev').addEventListener('click', function () { pause(); if (index > 0) { index -= 1; render(); } });
    byId('btn-next').addEventListener('click', function () { pause(); if (index < frames.length - 1) { index += 1; render(); } });
    byId('btn-play').addEventListener('click', togglePlayback);
    byId('frame-slider').addEventListener('input', onSliderInput);
    byId('speed-select').addEventListener('change', onSpeedChange);
    byId('btn-restart').innerHTML = ICONS.restart;
    byId('btn-prev').innerHTML = ICONS.prev;
    byId('btn-next').innerHTML = ICONS.next;
    document.addEventListener('keydown', onKeyDown);
    window.addEventListener('hashchange', onHashChange);
  }
  function exposeApi() {
    window.__ITB_REPLAY__ = {
      get totalFrames() { return frames.length; },
      get position() { return index + 1; },
      goTo: function (frameNumber) { pause(); const parsed = Number(frameNumber); if (!isFinite(parsed)) return index + 1; setFrame(Math.round(parsed) - 1); return index + 1; },
      next: function () { pause(); if (index < frames.length - 1) { index += 1; render(); } return index + 1; },
      prev: function () { pause(); if (index > 0) { index -= 1; render(); } return index + 1; },
      play: function () { startPlayback(); },
      pause: function () { pause(); },
      isPlaying: function () { return playing; }
    };
  }
  function init() {
    buildCoords();
    renderStaticChrome();
    buildTimeline();
    bindControls();
    const start = readFrameLocation();
    index = start === null ? 0 : start;
    render();
    exposeApi();
  }
  init();
})();
