// openOnyx Glass-Box Graph — 2D DAW Lanes Grid, Run Grouping, Shared Inspector,
// Neighbors, Linear List View & Time-Travel Scrubber.
// 100% DOM-safe (createElement + textContent + setAttribute only).
// Strict-CSP + Trusted Types compatible; confirmations use native <dialog>.

(() => {
  'use strict';

  const L = globalThis.OnyxGraphLayout;

  // ── Shared `onyx.ui.v1` RMW storage (graphView only; add-ui-state-storage) ─
  const UI_STATE_KEY = 'onyx.ui.v1';
  const VALID_GRAPH_VIEWS = new Set(['lanes', 'list', 'classic']);
  const DEFAULT_PANELS = {
    plan: false,
    workspace: false,
    services: false,
    subagents: false,
    telemetry: false,
    'tdb-bench': false,
    'tdb-nongoal': false,
  };

  function readGraphViewPref() {
    try {
      const raw = localStorage.getItem(UI_STATE_KEY);
      if (!raw) return 'lanes';
      const parsed = JSON.parse(raw);
      if (!parsed || typeof parsed !== 'object' || parsed.v !== 1) return 'lanes';
      if (typeof parsed.graphView === 'string' && VALID_GRAPH_VIEWS.has(parsed.graphView)) {
        return parsed.graphView === 'classic' ? 'lanes' : parsed.graphView;
      }
      return 'lanes';
    } catch (_) {
      return 'lanes';
    }
  }

  function writeGraphViewPref(view) {
    if (typeof view !== 'string' || !VALID_GRAPH_VIEWS.has(view)) return;
    try {
      let base = null;
      const raw = localStorage.getItem(UI_STATE_KEY);
      if (raw) {
        try {
          const parsed = JSON.parse(raw);
          if (parsed && typeof parsed === 'object' && parsed.v === 1) {
            base = Object.assign({}, parsed);
          }
        } catch (_) {}
      }
      if (!base) {
        base = {
          v: 1,
          sidebar: false,
          panels: Object.assign({}, DEFAULT_PANELS),
        };
      }
      base.v = 1;
      base.graphView = view;
      localStorage.setItem(UI_STATE_KEY, JSON.stringify(base));
    } catch (_) {}
  }

  // ── DOM references ─────────────────────────────────────────────────────────
  const dom = {
    statusDot: document.getElementById('gb-status-dot'),
    statusLabel: document.getElementById('gb-status-label'),
    tickLabel: document.getElementById('gb-tick-label'),
    modePill: document.getElementById('gb-mode-pill'),
    srStatus: document.getElementById('gb-sr-status'),
    degradedWarn: document.getElementById('gb-degraded-warn'),
    schemaWarn: document.getElementById('gb-schema-warn'),
    viewLanes: document.getElementById('gb-view-lanes'),
    viewList: document.getElementById('gb-view-list'),
    zoomOut: document.getElementById('gb-zoom-out'),
    zoomLevel: document.getElementById('gb-zoom-level'),
    zoomIn: document.getElementById('gb-zoom-in'),
    shelf: document.getElementById('gb-shelf'),
    filterPill: document.getElementById('gb-filter-pill'),
    main: document.getElementById('gb-main'),
    stage: document.getElementById('gb-stage'),
    gridScroll: document.getElementById('gb-grid-scroll'),
    grid: document.getElementById('gb-grid'),
    list: document.getElementById('gb-list'),
    empty: document.getElementById('gb-empty'),
    inspector: document.getElementById('gb-inspector'),
    inspTitle: document.getElementById('gb-insp-title'),
    inspClose: document.getElementById('gb-insp-close'),
    inspContent: document.getElementById('gb-insp-content'),
    inspBody: document.getElementById('gb-insp-body'),
    neighbors: document.getElementById('gb-neighbors'),
    inspSheet: document.getElementById('gb-insp-sheet'),
    sheetTitle: document.getElementById('gb-sheet-title'),
    sheetClose: document.getElementById('gb-sheet-close'),
    sheetHost: document.getElementById('gb-sheet-host'),
    confirmDlg: document.getElementById('gb-confirm'),
    confirmTitle: document.getElementById('gb-confirm-title'),
    confirmMsg: document.getElementById('gb-confirm-msg'),
    confirmCancel: document.getElementById('gb-confirm-cancel'),
    confirmOk: document.getElementById('gb-confirm-ok'),
    liveBtn: document.getElementById('gb-live-btn'),
    liveTick: document.getElementById('gb-live-tick'),
    milestones: document.getElementById('gb-milestones'),
    slider: document.getElementById('gb-slider'),
    rewindBtn: document.getElementById('gb-rewind-btn'),
    forkBtn: document.getElementById('gb-fork-btn'),
    scrubMsg: document.getElementById('gb-scrub-msg'),
  };

  // ── State cues (shape + glyph + word; never colour alone) ──────────────────
  const STATE_META = {
    ok: { glyph: '✓', word: 'ok', cls: 'gb-state-ok' },
    dedup: { glyph: '≡', word: 'dedup', cls: 'gb-state-dedup' },
    error: { glyph: '✖', word: 'error', cls: 'gb-state-error' },
    denied: { glyph: '⊘', word: 'denied', cls: 'gb-state-denied' },
    running: { glyph: '…', word: 'running', cls: 'gb-state-running' },
    waiting: { glyph: '‖', word: 'approval', cls: 'gb-state-waiting' },
    orphan: { glyph: '·', word: 'no reply', cls: 'gb-state-orphan' },
  };

  function stateDisplay(ev) {
    const info = STATE_META[ev.state] || STATE_META.ok;
    const text =
      ev.state === 'dedup' && typeof ev.dedupSinceTick === 'number'
        ? info.glyph + ' dedup t' + ev.dedupSinceTick
        : info.glyph + ' ' + info.word;
    return { glyph: info.glyph, word: info.word, text, cls: info.cls };
  }

  function eventAccessibleName(ev) {
    const t = typeof ev.tick === 'number' ? ev.tick : 0;
    const seq = typeof ev.memSeq === 'number' ? ev.memSeq : 0;
    const ag = ev.agentId != null ? ', agent ' + ev.agentId : '';
    if (ev.type === 'call') {
      const tool = ev.tool || ev.label || 'tool';
      return tool + ', ' + ev.state + ', call ' + seq + ', tick ' + t + ag;
    }
    return (ev.type || 'event') + ', ' + ev.state + ', seq ' + seq + ', tick ' + t + ag;
  }

  function nodeAccessibleName(node) {
    if (!node) return '';
    return (node.label || 'concept #' + node.id) + ', ' + node.kind;
  }

  // ── Unidirectional state & per-zone render signatures ──────────────────────
  const state = {
    mode: 'live', // 'live' | 'historical'
    view: readGraphViewPref(), // 'lanes' | 'list'
    connected: false,
    liveTick: 0,
    viewedTick: 0,
    liveFrame: null,
    activeFrame: null,
    liveModel: null,
    model: null,
    milestones: [],
    filter: null, // { kind: 'agent'|'tool', value: number|string, label: string }
    selectedKey: null, // 'ev:<id>' | 'node:<id>' | 'run:<runId>'
    selectedIds: [], // primary + optional reply id
    selectedTitle: '',
    selectedStale: false,
    selectedStaleTick: null,
    detailState: null, // { loading, notFound, stale, items: [{ title, open, detail, error }] }
    expandedRuns: new Set(), // in-memory only; never persisted
    expandedNeighborGroups: new Set(), // in-memory only
    focusedKey: null,
    scrubMsg: null,
    cmdBusy: null,
    initialScrollDone: false,
    unsupportedSchema: false,
    hostMode: 'aside', // 'aside' | 'sheet'
    sheetReturnKey: null,
  };

  // Per-zone render signatures prevent touching Inspector / Neighbors on SSE frames or scroll.
  const sig = {
    header: '',
    shelf: '',
    view: '',
    inspector: '',
    neighbors: '',
    scrubber: '',
  };

  // Announcement deduplication & rate limiting (`announcements.md`).
  const announceState = {
    pendingAgents: new Set(),
    announcedErrors: new Set(),
    lastErrorAnnounceAt: 0,
    pendingErrorCount: 0,
    errorTimer: null,
    lastRebuildTick: null,
    announcedDrop: false,
    dropTimer: null,
    hadRewindCommand: false,
  };

  function announce(text) {
    if (!text) return;
    let target = dom.srStatus;
    if (dom.confirmDlg && dom.confirmDlg.open) {
      target = dom.confirmDlg.querySelector('[data-sr]') || target;
    } else if (dom.inspSheet && dom.inspSheet.open) {
      target = dom.inspSheet.querySelector('[data-sr]') || target;
    }
    if (!target) return;
    target.textContent = '';
    requestAnimationFrame(() => {
      target.textContent = text;
    });
  }

  function flushErrorAnnouncements() {
    announceState.errorTimer = null;
    if (announceState.pendingErrorCount > 1) {
      announce(announceState.pendingErrorCount + ' new tool errors.');
    }
    announceState.pendingErrorCount = 0;
  }

  function detectModelAnnouncements(prevModel, nextModel) {
    if (!nextModel || !nextModel.ok) return;

    // 1. Rebuilt timeline after rewind.
    if (
      prevModel &&
      prevModel.ok &&
      nextModel.rebuilt &&
      nextModel.mode === 'live' &&
      (announceState.hadRewindCommand || nextModel.tick < prevModel.tick)
    ) {
      if (announceState.lastRebuildTick !== nextModel.tick) {
        announceState.lastRebuildTick = nextModel.tick;
        announceState.hadRewindCommand = false;
        announce('Timeline changed: rewound to t' + nextModel.tick + '.');
      }
    }

    // 2. New pending approvals (`agent:pending` dedup).
    const currentPending = new Set();
    for (const ag of nextModel.agents) {
      if (ag.badges && ag.badges.includes('approval_pending')) {
        currentPending.add(ag.id);
        if (!announceState.pendingAgents.has(ag.id)) {
          let tool = 'tool';
          for (let i = nextModel.events.length - 1; i >= 0; i -= 1) {
            const ev = nextModel.events[i];
            if (ev.agentId === ag.id && ev.state === 'waiting' && ev.tool) {
              tool = ev.tool;
              break;
            }
          }
          announce('Agent #' + ag.id + ' waiting for approval: ' + tool + '.');
        }
      }
    }
    announceState.pendingAgents = currentPending;

    // 3. New error cells (never announce on first cold-start frame).
    if (!prevModel || !prevModel.ok) {
      for (const ev of nextModel.events) {
        if (ev.state === 'error') announceState.announcedErrors.add(ev.id);
      }
      return;
    }
    const newErrors = [];
    for (const ev of nextModel.events) {
      if (ev.state === 'error' && !announceState.announcedErrors.has(ev.id)) {
        announceState.announcedErrors.add(ev.id);
        newErrors.push(ev);
      }
    }
    if (newErrors.length === 0) return;
    const now = Date.now();
    if (now - announceState.lastErrorAnnounceAt >= 2000 && newErrors.length === 1) {
      announceState.lastErrorAnnounceAt = now;
      const e0 = newErrors[0];
      announce(
        'Tool error: ' + (e0.tool || e0.label || 'tool') + ' at tick ' + (e0.tick != null ? e0.tick : 0) + '.'
      );
    } else {
      announceState.pendingErrorCount += newErrors.length;
      if (!announceState.errorTimer) {
        announceState.lastErrorAnnounceAt = now;
        announceState.errorTimer = setTimeout(flushErrorAnnouncements, 2000);
      }
    }
  }

  // ── Responsive Inspector Host (>= 48rem aside, < 48rem modal sheet) ────────
  const wideMq = window.matchMedia ? window.matchMedia('(min-width: 48rem)') : { matches: true };

  function syncInspectorHost() {
    const nextHost = wideMq.matches ? 'aside' : 'sheet';
    if (nextHost === state.hostMode && dom.inspContent.parentElement) return;
    state.hostMode = nextHost;
    if (nextHost === 'aside') {
      if (dom.inspSheet.open) dom.inspSheet.close();
      dom.stage.inert = false;
      if (dom.inspContent.parentElement !== dom.inspector) {
        dom.inspector.appendChild(dom.inspContent);
      }
      dom.inspector.hidden = false;
    } else {
      if (dom.inspContent.parentElement !== dom.sheetHost) {
        dom.sheetHost.appendChild(dom.inspContent);
      }
      dom.inspector.hidden = true;
    }
    sig.inspector = '';
    sig.neighbors = '';
    scheduleRender();
  }

  function openInspectorSheetIfNarrow(returnKey) {
    if (state.hostMode !== 'sheet') return;
    state.sheetReturnKey = returnKey || state.selectedKey || state.focusedKey;
    if (dom.sheetTitle) dom.sheetTitle.textContent = state.selectedTitle || 'Inspector';
    if (!dom.inspSheet.open) {
      dom.stage.inert = true;
      if (typeof dom.inspSheet.showModal === 'function') {
        dom.inspSheet.showModal();
      } else {
        dom.inspSheet.setAttribute('open', '');
      }
      if (dom.sheetClose) dom.sheetClose.focus();
    }
  }

  function closeInspectorSheet() {
    if (dom.inspSheet && dom.inspSheet.open) {
      dom.inspSheet.close();
    }
    dom.stage.inert = false;
    const key = state.sheetReturnKey || state.selectedKey;
    if (key) focusItemByKey(key);
  }

  if (wideMq && typeof wideMq.addEventListener === 'function') {
    wideMq.addEventListener('change', syncInspectorHost);
  }
  if (dom.sheetClose) {
    dom.sheetClose.addEventListener('click', closeInspectorSheet);
  }
  if (dom.inspSheet) {
    dom.inspSheet.addEventListener('close', () => {
      dom.stage.inert = false;
      const key = state.sheetReturnKey || state.selectedKey;
      if (key) focusItemByKey(key);
    });
  }

  // ── Render scheduler ───────────────────────────────────────────────────────
  let rafPending = false;
  function scheduleRender() {
    if (rafPending) return;
    rafPending = true;
    requestAnimationFrame(() => {
      rafPending = false;
      renderAll();
    });
  }

  function renderAll() {
    renderHeader();
    renderShelf();
    renderActiveView();
    renderInspectorZone();
    renderNeighborsZone();
    renderScrubber();
  }

  // ── Zone 1: Header & Toolbar ───────────────────────────────────────────────
  function renderHeader() {
    const nextSig = [
      state.connected,
      state.mode,
      state.viewedTick,
      state.liveTick,
      state.view,
      Boolean(state.model && state.model.degraded),
      state.unsupportedSchema,
    ].join('|');
    if (nextSig === sig.header) return;
    sig.header = nextSig;

    dom.statusDot.className = 'gb-dot ' + (state.connected ? 'is-live' : 'is-off');
    dom.statusLabel.textContent = state.connected ? 'live' : 'reconnecting…';
    dom.tickLabel.textContent = 't ' + state.viewedTick;
    dom.modePill.hidden = state.mode !== 'historical';
    dom.modePill.textContent = '◆ historical';
    dom.degradedWarn.hidden = !(state.model && state.model.degraded);
    dom.schemaWarn.hidden = !state.unsupportedSchema;

    if (dom.viewLanes) dom.viewLanes.setAttribute('aria-pressed', state.view === 'lanes' ? 'true' : 'false');
    if (dom.viewList) dom.viewList.setAttribute('aria-pressed', state.view === 'list' ? 'true' : 'false');

    const disableZoom = state.view === 'list';
    if (dom.zoomOut) dom.zoomOut.disabled = disableZoom;
    if (dom.zoomIn) dom.zoomIn.disabled = disableZoom;
    if (dom.zoomLevel) {
      dom.zoomLevel.setAttribute('aria-disabled', disableZoom ? 'true' : 'false');
      if (disableZoom) dom.zoomLevel.setAttribute('disabled', '');
      else dom.zoomLevel.removeAttribute('disabled');
    }
  }

  // ── Zone 2: Concept Shelf with single-active filter ────────────────────────
  function shelfFilterMatches(ev) {
    if (!state.filter) return true;
    if (state.filter.kind === 'agent') return ev.agentId === state.filter.value;
    if (state.filter.kind === 'tool') return ev.tool === state.filter.value;
    return true;
  }

  function toggleFilter(kind, value, label, chipBtn) {
    if (state.filter && state.filter.kind === kind && state.filter.value === value) {
      state.filter = null;
    } else {
      state.filter = { kind, value, label };
    }
    sig.shelf = '';
    sig.view = '';
    renderShelf();
    renderActiveView();
    if (chipBtn && chipBtn.isConnected) {
      chipBtn.focus();
    } else {
      const sel =
        '[data-filter-kind="' + CSS.escape(kind) + '"][data-filter-val="' + CSS.escape(String(value)) + '"]';
      const fresh = dom.shelf.querySelector(sel);
      if (fresh) fresh.focus();
    }
  }

  function renderShelf() {
    const model = state.model;
    const agents = model ? model.agents : [];
    const concepts = model ? model.concepts : [];
    const tools = concepts.filter((c) => c.kind === 'tool');
    const files = concepts.filter((c) => c.kind === 'file');
    const other = concepts.filter((c) => c.kind !== 'tool' && c.kind !== 'file');

    const nextSig = JSON.stringify({
      a: agents.map((a) => [a.id, a.label, a.state, a.badges]),
      t: tools.map((c) => [c.id, c.label, c.badges]),
      f: files.map((c) => [c.id, c.label, c.badges]),
      o: other.map((c) => [c.id, c.label]),
      flt: state.filter,
    });
    if (nextSig === sig.shelf) return;
    sig.shelf = nextSig;

    const buckets = [
      { key: 'agents', items: agents, filterKind: 'agent' },
      { key: 'tools', items: tools, filterKind: 'tool' },
      { key: 'files', items: files, filterKind: null },
      { key: 'other', items: other, filterKind: null },
    ];

    for (const bucket of buckets) {
      const countEl = dom.shelf.querySelector('[data-count="' + bucket.key + '"]');
      if (countEl) countEl.textContent = String(bucket.items.length);
      const host = dom.shelf.querySelector('[data-chips="' + bucket.key + '"]');
      if (!host) continue;
      host.replaceChildren();
      if (bucket.items.length === 0) {
        const empty = document.createElement('span');
        empty.className = 'gb-shelf-empty';
        empty.textContent = 'None';
        host.appendChild(empty);
        continue;
      }
      for (const item of bucket.items) {
        const btn = document.createElement('button');
        btn.type = 'button';
        btn.className = 'gb-chip';
        const val = bucket.filterKind === 'agent' ? item.id : item.label;
        const pressed = Boolean(
          bucket.filterKind &&
            state.filter &&
            state.filter.kind === bucket.filterKind &&
            state.filter.value === val
        );
        btn.setAttribute('aria-pressed', pressed ? 'true' : 'false');
        if (bucket.filterKind) {
          btn.dataset.filterKind = bucket.filterKind;
          btn.dataset.filterVal = String(val);
        }
        const suffix =
          bucket.key === 'agents'
            ? (item.isRoot ? ' · root' : '') + ' #' + item.id
            : item.badges && item.badges.includes('dirty')
            ? ' · dirty'
            : '';
        btn.textContent = item.label + suffix;
        btn.addEventListener('click', () => {
          if (bucket.filterKind) {
            toggleFilter(bucket.filterKind, val, item.label, btn);
            selectNode(item.id, false);
          } else {
            selectNode(item.id, true);
          }
        });
        host.appendChild(btn);
      }
    }

    if (state.filter) {
      dom.filterPill.hidden = false;
      dom.filterPill.textContent = 'Filter: ' + state.filter.label + ' ✕';
      dom.stage.setAttribute('aria-label', 'Timeline (filtered)');
    } else {
      dom.filterPill.hidden = true;
      dom.filterPill.textContent = '';
      dom.stage.setAttribute('aria-label', 'Timeline');
    }
  }

  if (dom.filterPill) {
    dom.filterPill.addEventListener('click', () => {
      if (!state.filter) return;
      const prev = state.filter;
      state.filter = null;
      sig.shelf = '';
      sig.view = '';
      renderShelf();
      renderActiveView();
      const sel =
        '[data-filter-kind="' +
        CSS.escape(prev.kind) +
        '"][data-filter-val="' +
        CSS.escape(String(prev.value)) +
        '"]';
      const chip = dom.shelf.querySelector(sel);
      if (chip) chip.focus();
    });
  }

  // ── Build grouped rows shared by Lanes & List ──────────────────────────────
  function buildVisibleRows(model) {
    const lanes = model ? model.lanes : [];
    const agentsById = {};
    for (const a of model ? model.agents : []) agentsById[a.id] = a;

    // Count how many agents actually have events per lane kind so single-agent stays concise
    // while multi-agent splits cleanly (root first, then by id).
    const rows = [];
    const selectedEventId =
      state.selectedKey && state.selectedKey.startsWith('ev:') ? Number(state.selectedKey.slice(3)) : null;

    for (const lane of lanes) {
      if (lane.kind === 'unplaced' && lane.events.length === 0) continue;
      const ag = lane.agentId != null ? agentsById[lane.agentId] : null;
      let headerText;
      if (lane.kind === 'unplaced') {
        headerText = 'Unplaced';
      } else {
        const prefix = lane.kind === 'calls' ? 'Tool calls' : 'LLM';
        const agLabel = ag ? '#' + ag.id + (ag.isRoot ? ' root' : ' ' + ag.label) : '';
        headerText = prefix + (agLabel ? ' · ' + agLabel : '');
      }
      const grouped = L.runs(lane.events, {
        laneId: lane.id,
        milestones: state.milestones,
        expandedRuns: state.expandedRuns,
        selectedEventId,
      });
      rows.push({
        id: lane.id,
        kind: lane.kind,
        agentId: lane.agentId,
        headerText,
        items: grouped,
      });
    }
    return rows;
  }

  // ── Zone 3A: Lanes 2D Grid (`role="grid"`, zero SVG descendants) ───────────
  function renderActiveView() {
    const model = state.model;
    const hasData = Boolean(model && model.ok && (model.events.length > 0 || model.agents.length > 0));
    dom.empty.hidden = hasData;

    const expandedSig = Array.from(state.expandedRuns).sort().join(',');
    const nextSig = [
      state.view,
      state.mode,
      state.liveTick,
      state.viewedTick,
      model ? model.tick + ':' + model.events.length + ':' + model.agents.length : 'none',
      state.selectedKey || '',
      state.focusedKey || '',
      state.filter ? state.filter.kind + ':' + state.filter.value : '',
      expandedSig,
      state.milestones.map((m) => m.tick).join(','),
    ].join('|');
    if (nextSig === sig.view) return;
    sig.view = nextSig;

    if (state.view === 'list') {
      dom.gridScroll.hidden = true;
      dom.grid.replaceChildren();
      dom.list.hidden = !hasData;
      if (hasData) renderListView(model);
      else dom.list.replaceChildren();
    } else {
      dom.list.hidden = true;
      dom.list.replaceChildren();
      dom.gridScroll.hidden = !hasData;
      if (hasData) renderLanesGrid(model);
      else dom.grid.replaceChildren();
    }
  }

  function renderLanesGrid(model) {
    const rows = buildVisibleRows(model);
    const axis = model.axis;
    const columns = axis.columns.slice();
    if (state.mode === 'historical') {
      columns.push({
        index: columns.length,
        tick: state.viewedTick,
        isViewing: true,
        isMilestone: true,
        header: '◆ viewing t' + state.viewedTick + ' · live t' + state.liveTick,
        gap: 0,
        gapLabel: null,
      });
    }

    const msByTick = {};
    for (const m of state.milestones) msByTick[m.tick] = m;

    const prevActive = document.activeElement;
    const preserveFocusKey =
      prevActive && dom.grid.contains(prevActive) ? prevActive.dataset.focusKey || null : null;

    dom.grid.replaceChildren();
    dom.grid.setAttribute('aria-rowcount', String(rows.length + 1));
    dom.grid.setAttribute('aria-colcount', String(columns.length + 1));
    dom.grid.style.setProperty('--gb-cols', String(Math.max(1, columns.length)));

    // Header row (`aria-rowindex="1"`).
    const headRow = document.createElement('div');
    headRow.className = 'gb-grid-row gb-grid-head-row';
    headRow.setAttribute('role', 'row');
    headRow.setAttribute('aria-rowindex', '1');

    const corner = document.createElement('div');
    corner.className = 'gb-grid-corner';
    corner.setAttribute('role', 'columnheader');
    corner.setAttribute('aria-colindex', '1');
    corner.textContent = 'Lane';
    headRow.appendChild(corner);

    for (let ci = 0; ci < columns.length; ci += 1) {
      const col = columns[ci];
      const th = document.createElement('div');
      th.className = 'gb-colhead';
      if (col.isMilestone) th.classList.add('is-milestone');
      if (col.isNow) th.classList.add('is-now');
      if (col.isViewing) th.classList.add('is-viewing');
      th.setAttribute('role', 'columnheader');
      th.setAttribute('aria-colindex', String(ci + 2));

      if (col.gapLabel) {
        const gapSpan = document.createElement('span');
        gapSpan.className = 'gb-gap-label';
        gapSpan.textContent = col.gapLabel;
        th.appendChild(gapSpan);
      }

      if (col.isMilestone && !col.isNow && !col.isViewing) {
        const msBtn = document.createElement('button');
        msBtn.type = 'button';
        msBtn.className = 'gb-ms-col-btn';
        const tag = msByTick[col.tick] ? msByTick[col.tick].tag : 'milestone';
        msBtn.setAttribute('aria-label', 'milestone t' + col.tick + ', tag ' + tag);
        msBtn.textContent = col.header;
        msBtn.addEventListener('click', () => loadHistoricalTick(col.tick));
        th.appendChild(msBtn);
      } else {
        const lbl = document.createElement('span');
        lbl.className = 'gb-colhead-label';
        lbl.textContent = col.header;
        th.appendChild(lbl);
      }
      headRow.appendChild(th);
    }
    dom.grid.appendChild(headRow);

    // Data rows (`aria-rowindex = 2 .. rows.length + 1`).
    let firstLaneLastKey = null;
    const allButtons = [];

    for (let ri = 0; ri < rows.length; ri += 1) {
      const row = rows[ri];
      const rowEl = document.createElement('div');
      rowEl.className = 'gb-grid-row';
      rowEl.dataset.rowIdx = String(ri);
      rowEl.setAttribute('role', 'row');
      rowEl.setAttribute('aria-rowindex', String(ri + 2));

      const rh = document.createElement('div');
      rh.className = 'gb-rowhead';
      rh.setAttribute('role', 'rowheader');
      rh.setAttribute('aria-colindex', '1');
      rh.textContent = row.headerText;
      rowEl.appendChild(rh);

      // Bucket cells by column index so every column has a deterministic gridcell.
      const byCol = new Map();
      for (const item of row.items) {
        if (item.kind === 'run') {
          if (!item.expanded) {
            const cIdx = axis.colByTick[String(item.firstTick)];
            const colIdx = cIdx !== undefined ? cIdx : 0;
            if (!byCol.has(colIdx)) byCol.set(colIdx, []);
            byCol.get(colIdx).push(item);
          } else {
            for (let mi = 0; mi < item.members.length; mi += 1) {
              const mem = item.members[mi];
              const cIdx = axis.colByTick[String(mem.tick)];
              const colIdx = cIdx !== undefined ? cIdx : 0;
              if (!byCol.has(colIdx)) byCol.set(colIdx, []);
              byCol.get(colIdx).push({
                kind: 'event',
                event: mem,
                parentRunId: item.runId,
                isFirstOfRun: mi === 0,
              });
            }
          }
        } else {
          const ev = item.event;
          const cIdx = axis.colByTick[String(ev.tick)];
          const colIdx = cIdx !== undefined ? cIdx : 0;
          if (!byCol.has(colIdx)) byCol.set(colIdx, []);
          byCol.get(colIdx).push(item);
        }
      }

      const ghost =
        row.agentId != null && axis.prunedGhosts ? axis.prunedGhosts[String(row.agentId)] : null;

      for (let ci = 0; ci < columns.length; ci += 1) {
        const cell = document.createElement('div');
        cell.className = 'gb-gridcell';
        if (columns[ci].isViewing) cell.classList.add('is-viewing');
        if (columns[ci].isNow) cell.classList.add('is-now');
        cell.setAttribute('role', 'gridcell');
        cell.setAttribute('aria-colindex', String(ci + 2));

        if (ghost && ghost.columnIndex === ci) {
          const gSpan = document.createElement('span');
          gSpan.className = 'gb-pruned-ghost';
          gSpan.textContent = ghost.text;
          cell.appendChild(gSpan);
        }

        const entries = byCol.get(ci) || [];
        for (const entry of entries) {
          if (entry.kind === 'run') {
            const runKeyStr = 'run:' + entry.runId;
            const btn = document.createElement('button');
            btn.type = 'button';
            btn.className = 'gb-node gb-run-cell';
            btn.dataset.focusKey = runKeyStr;
            btn.dataset.runId = entry.runId;
            btn.dataset.rowIdx = String(ri);
            btn.dataset.colIdx = String(ci);
            btn.setAttribute('aria-expanded', 'false');
            btn.setAttribute('aria-label', entry.ariaLabel);
            btn.setAttribute('aria-selected', state.selectedKey === runKeyStr ? 'true' : 'false');
            btn.tabIndex = -1;

            const matchFilter = !state.filter || entry.members.some(shelfFilterMatches);
            if (!matchFilter) btn.dataset.dim = 'true';

            const top = document.createElement('span');
            top.className = 'gb-node-title';
            top.textContent = entry.label;
            const bot = document.createElement('span');
            bot.className = 'gb-node-meta';
            bot.textContent = entry.rangeLabel + ' · ' + entry.suffix;
            btn.appendChild(top);
            btn.appendChild(bot);

            btn.addEventListener('click', () => {
              toggleRunExpansion(entry, btn);
            });
            cell.appendChild(btn);
            allButtons.push(btn);
            if (ri === 0) firstLaneLastKey = runKeyStr;
          } else {
            const ev = entry.event;
            const evKeyStr = 'ev:' + ev.id;
            const sd = stateDisplay(ev);
            const btn = document.createElement('button');
            btn.type = 'button';
            btn.className = 'gb-node ' + sd.cls;
            if (ev.lane === 'llm') btn.classList.add('gb-node-llm');
            btn.dataset.focusKey = evKeyStr;
            btn.dataset.eventId = String(ev.id);
            btn.dataset.rowIdx = String(ri);
            btn.dataset.colIdx = String(ci);
            if (entry.parentRunId) btn.dataset.parentRun = entry.parentRunId;
            btn.setAttribute('aria-label', eventAccessibleName(ev));
            btn.setAttribute('aria-selected', state.selectedKey === evKeyStr ? 'true' : 'false');
            btn.tabIndex = -1;

            if (!shelfFilterMatches(ev)) btn.dataset.dim = 'true';

            const top = document.createElement('span');
            top.className = 'gb-node-title';
            top.textContent = ev.type === 'call' ? ev.tool || ev.label : ev.type;
            const bot = document.createElement('span');
            bot.className = 'gb-node-state';
            bot.textContent = sd.text;
            btn.appendChild(top);
            btn.appendChild(bot);

            btn.addEventListener('click', () => {
              selectEvent(ev, true);
            });
            cell.appendChild(btn);
            allButtons.push(btn);
            if (ri === 0) firstLaneLastKey = evKeyStr;
          }
        }
        rowEl.appendChild(cell);
      }
      dom.grid.appendChild(rowEl);
    }

    // Roving tabindex: exactly one `.gb-node` button has tabindex="0".
    const targetKey =
      preserveFocusKey || state.focusedKey || state.selectedKey || firstLaneLastKey || null;
    let activeBtn = null;
    for (const btn of allButtons) {
      if (btn.dataset.focusKey === targetKey) {
        activeBtn = btn;
        break;
      }
    }
    if (!activeBtn && allButtons.length > 0) {
      activeBtn = allButtons[allButtons.length - 1];
    }
    if (activeBtn) {
      activeBtn.tabIndex = 0;
      state.focusedKey = activeBtn.dataset.focusKey;
      if (preserveFocusKey) activeBtn.focus();
    }

    // Scroll to the most recent column ONLY on the first topology frame.
    if (!state.initialScrollDone && columns.length > 0) {
      state.initialScrollDone = true;
      dom.gridScroll.scrollLeft = dom.gridScroll.scrollWidth;
    }
  }

  function toggleRunExpansion(run, triggerBtn) {
    const runId = run.runId;
    const beforeRect = triggerBtn ? triggerBtn.getBoundingClientRect() : null;
    const expanding = !state.expandedRuns.has(runId);

    if (expanding) {
      state.expandedRuns.add(runId);
      const firstEv = run.members[0];
      state.selectedKey = 'run:' + runId;
      state.selectedIds = firstEv ? firstEv.ids.slice() : [];
      state.selectedTitle = run.label;
      state.selectedStale = false;
      sig.view = '';
      renderActiveView();

      const firstBtn = firstEv
        ? dom.grid.querySelector('[data-focus-key="ev:' + CSS.escape(String(firstEv.id)) + '"]')
        : null;
      if (beforeRect && firstBtn) {
        const afterRect = firstBtn.getBoundingClientRect();
        const dx = afterRect.left - beforeRect.left;
        if (Math.abs(dx) > 1) {
          dom.gridScroll.scrollLeft += dx;
        }
      }
      if (firstBtn) {
        setRovingFocus(dom.grid, firstBtn);
        firstBtn.focus();
      }
      const unitWord = run.lane === 'llm' ? 'messages' : 'tool calls';
      announce('Expanded: ' + run.count + ' ' + unitWord + '.');
    } else {
      collapseRun(runId, triggerBtn);
    }
  }

  function collapseRun(runId, fromBtn) {
    if (!state.expandedRuns.has(runId)) return;
    const beforeRect = fromBtn ? fromBtn.getBoundingClientRect() : null;
    state.expandedRuns.delete(runId);
    sig.view = '';
    renderActiveView();
    const runBtn = dom.grid.querySelector('[data-run-id="' + CSS.escape(runId) + '"]');
    if (beforeRect && runBtn) {
      const afterRect = runBtn.getBoundingClientRect();
      const dx = afterRect.left - beforeRect.left;
      if (Math.abs(dx) > 1) {
        dom.gridScroll.scrollLeft += dx;
      }
    }
    if (runBtn) {
      setRovingFocus(dom.grid, runBtn);
      runBtn.focus();
    }
    announce('Collapsed.');
  }

  // ── Zone 3B: Linear List View (`<section>`/`<h3>`/`<ol>`, render window) ──
  const LIST_WINDOW_THRESHOLD = 200;
  const LIST_WINDOW_RADIUS = 80;

  function renderListView(model) {
    const rows = buildVisibleRows(model);
    const prevActive = document.activeElement;
    const preserveFocusKey =
      prevActive && dom.list.contains(prevActive) ? prevActive.dataset.focusKey || null : null;

    dom.list.replaceChildren();

    // Count total visible items to decide whether to apply the ±80 render window.
    let totalItems = 0;
    for (const row of rows) totalItems += row.items.length;
    const useWindow = totalItems > LIST_WINDOW_THRESHOLD;

    // Locate anchor index around focused or selected item.
    const anchorKey = preserveFocusKey || state.focusedKey || state.selectedKey || null;
    let flatIdx = 0;
    let anchorFlat = Math.max(0, totalItems - 1);
    let selectedFlat = -1;
    let focusedFlat = -1;
    for (const row of rows) {
      for (const item of row.items) {
        const k = item.kind === 'run' ? 'run:' + item.runId : 'ev:' + item.event.id;
        if (k === state.selectedKey) selectedFlat = flatIdx;
        if (k === anchorKey) {
          anchorFlat = flatIdx;
          focusedFlat = flatIdx;
        }
        flatIdx += 1;
      }
    }
    const winStart = useWindow ? Math.max(0, anchorFlat - LIST_WINDOW_RADIUS) : 0;
    const winEnd = useWindow ? Math.min(totalItems - 1, anchorFlat + LIST_WINDOW_RADIUS) : totalItems - 1;

    let cursor = 0;
    let firstLaneLastKey = null;
    const focusables = [];

    for (let ri = 0; ri < rows.length; ri += 1) {
      const row = rows[ri];
      const sec = document.createElement('section');
      sec.className = 'gb-list-section';
      sec.setAttribute('aria-label', row.headerText);

      const h3 = document.createElement('h3');
      h3.className = 'gb-list-heading';
      h3.textContent = row.headerText;
      sec.appendChild(h3);

      const ol = document.createElement('ol');
      ol.className = 'gb-list-ol';
      let olStart = null;

      for (let ii = 0; ii < row.items.length; ii += 1) {
        const item = row.items[ii];
        const globalPos = cursor;
        cursor += 1;
        const inWindow =
          !useWindow ||
          (globalPos >= winStart && globalPos <= winEnd) ||
          globalPos === selectedFlat ||
          globalPos === focusedFlat;
        if (!inWindow) continue;
        if (olStart === null) {
          olStart = ii + 1;
          ol.setAttribute('start', String(olStart));
        }

        const li = document.createElement('li');
        li.className = 'gb-list-li';

        if (item.kind === 'run') {
          const runKeyStr = 'run:' + item.runId;
          const details = document.createElement('details');
          details.className = 'gb-list-run';
          details.open = item.expanded;

          const summary = document.createElement('summary');
          summary.className = 'gb-list-summary';
          summary.dataset.focusKey = runKeyStr;
          summary.dataset.runId = item.runId;
          summary.tabIndex = -1;
          summary.textContent = item.label + ' (' + item.rangeLabel + ') ' + item.suffix;

          details.addEventListener('toggle', () => {
            if (details.open) state.expandedRuns.add(item.runId);
            else state.expandedRuns.delete(item.runId);
          });

          const innerOl = document.createElement('ol');
          innerOl.className = 'gb-list-sub';
          for (const mem of item.members) {
            const mli = document.createElement('li');
            const mBtn = buildListItemButton(mem, item.runId);
            mli.appendChild(mBtn);
            innerOl.appendChild(mli);
            focusables.push(mBtn);
          }

          details.appendChild(summary);
          details.appendChild(innerOl);
          li.appendChild(details);
          focusables.push(summary);
          if (ri === 0) firstLaneLastKey = runKeyStr;
        } else {
          const btn = buildListItemButton(item.event, null);
          li.appendChild(btn);
          focusables.push(btn);
          if (ri === 0) firstLaneLastKey = btn.dataset.focusKey;
        }
        ol.appendChild(li);
      }

      sec.appendChild(ol);
      dom.list.appendChild(sec);
    }

    const wanted = preserveFocusKey || state.selectedKey || state.focusedKey || firstLaneLastKey;
    const visibleFocusables = Array.from(
      dom.list.querySelectorAll('button.gb-list-btn, summary.gb-list-summary')
    ).filter((el) => isElVisible(el));
    let active = visibleFocusables.find((el) => el.dataset.focusKey === wanted) || null;
    if (!active && visibleFocusables.length > 0) {
      active = visibleFocusables[visibleFocusables.length - 1];
    }
    if (active) {
      active.tabIndex = 0;
      state.focusedKey = active.dataset.focusKey;
      if (preserveFocusKey) active.focus();
    }
  }

  function buildListItemButton(ev, parentRunId) {
    const evKeyStr = 'ev:' + ev.id;
    const sd = stateDisplay(ev);
    const btn = document.createElement('button');
    btn.type = 'button';
    btn.className = 'gb-list-btn ' + sd.cls;
    btn.dataset.focusKey = evKeyStr;
    btn.dataset.eventId = String(ev.id);
    if (parentRunId) btn.dataset.parentRun = parentRunId;
    btn.setAttribute('aria-label', eventAccessibleName(ev));
    if (state.selectedKey === evKeyStr) btn.setAttribute('aria-current', 'true');
    if (!shelfFilterMatches(ev)) btn.dataset.dim = 'true';
    btn.tabIndex = -1;

    const tickSpan = document.createElement('span');
    tickSpan.className = 'gb-list-tick';
    tickSpan.textContent = 't' + (typeof ev.tick === 'number' ? ev.tick : 0);

    const nameSpan = document.createElement('span');
    nameSpan.className = 'gb-list-name';
    nameSpan.textContent = ev.type === 'call' ? ev.tool || ev.label : ev.type + ' · ' + ev.label;

    const stSpan = document.createElement('span');
    stSpan.className = 'gb-list-state';
    stSpan.textContent = sd.text;

    btn.appendChild(tickSpan);
    btn.appendChild(nameSpan);
    btn.appendChild(stSpan);
    btn.addEventListener('click', () => selectEvent(ev, true));
    return btn;
  }

  // ── Keyboard models (`keyboard.md` for Grid and List) ──────────────────────
  function isElVisible(el) {
    if (!el || !el.isConnected) return false;
    if (typeof el.checkVisibility === 'function') return el.checkVisibility();
    const r = el.getBoundingClientRect();
    return r.width > 0 || r.height > 0;
  }

  function setRovingFocus(container, target) {
    const prev = container.querySelector('[tabindex="0"]');
    if (prev && prev !== target) prev.tabIndex = -1;
    target.tabIndex = 0;
    state.focusedKey = target.dataset.focusKey || null;
  }

  function focusItemByKey(key) {
    const rootEl = state.view === 'list' ? dom.list : dom.grid;
    const el = rootEl.querySelector('[data-focus-key="' + CSS.escape(key) + '"]');
    if (!el) return false;
    setRovingFocus(rootEl, el);
    el.focus();
    el.scrollIntoView({ block: 'nearest', inline: 'nearest' });
    return true;
  }

  function isFormControl(el) {
    if (!el) return false;
    const tag = el.tagName;
    return tag === 'INPUT' || tag === 'SELECT' || tag === 'TEXTAREA';
  }

  function moveGridFocus(e) {
    if (isFormControl(e.target)) return;
    const isCtrlHomeEnd = (e.ctrlKey || e.metaKey) && (e.key === 'Home' || e.key === 'End');
    if ((e.ctrlKey || e.metaKey || e.altKey) && !isCtrlHomeEnd) return;

    const current = document.activeElement;
    if (!current || !dom.grid.contains(current) || !current.classList.contains('gb-node')) return;

    const candidates = Array.from(dom.grid.querySelectorAll('.gb-node')).filter(isElVisible);
    if (!candidates.length) return;

    const curRow = Number(current.dataset.rowIdx);
    const sameRow = candidates.filter((c) => Number(c.dataset.rowIdx) === curRow);
    const rowPos = sameRow.indexOf(current);
    let dest = null;

    if (e.key === 'ArrowRight') {
      if (rowPos >= 0 && rowPos + 1 < sameRow.length) dest = sameRow[rowPos + 1];
    } else if (e.key === 'ArrowLeft') {
      if (rowPos > 0) dest = sameRow[rowPos - 1];
    } else if (e.key === 'ArrowDown' || e.key === 'ArrowUp') {
      const dir = e.key === 'ArrowDown' ? 1 : -1;
      const curRect = current.getBoundingClientRect();
      const rowIndices = Array.from(new Set(candidates.map((c) => Number(c.dataset.rowIdx)))).sort(
        (a, b) => a - b
      );
      const idxInRows = rowIndices.indexOf(curRow);
      const nextRowIdx = idxInRows + dir;
      if (nextRowIdx >= 0 && nextRowIdx < rowIndices.length) {
        const targetRow = rowIndices[nextRowIdx];
        const rowCands = candidates.filter((c) => Number(c.dataset.rowIdx) === targetRow);
        // Spatial navigation: horizontal overlap first, else gap + 2 * offset.
        let bestOverlap = null;
        let bestOverlapDist = Infinity;
        let bestAny = null;
        let bestScore = Infinity;
        for (const c of rowCands) {
          const r = c.getBoundingClientRect();
          const overlap = Math.min(curRect.right, r.right) - Math.max(curRect.left, r.left);
          const cxDist = Math.abs((curRect.left + curRect.right) / 2 - (r.left + r.right) / 2);
          if (overlap > 0 && cxDist < bestOverlapDist) {
            bestOverlapDist = cxDist;
            bestOverlap = c;
          }
          const hGap = Math.max(0, Math.max(curRect.left - r.right, r.left - curRect.right));
          const vGap = Math.max(0, Math.max(curRect.top - r.bottom, r.top - curRect.bottom));
          const score = vGap + 2 * hGap + cxDist * 0.01;
          if (score < bestScore) {
            bestScore = score;
            bestAny = c;
          }
        }
        dest = bestOverlap || bestAny;
      }
    } else if (e.key === 'Home') {
      dest = isCtrlHomeEnd ? candidates[0] : sameRow[0] || null;
    } else if (e.key === 'End') {
      dest = isCtrlHomeEnd ? candidates[candidates.length - 1] : sameRow[sameRow.length - 1] || null;
    } else if (e.key === 'PageDown' || e.key === 'PageUp') {
      const curRect = current.getBoundingClientRect();
      const vpW = dom.gridScroll.clientWidth || 400;
      const targetX = curRect.left + (e.key === 'PageDown' ? vpW : -vpW);
      let best = null;
      let bestDist = Infinity;
      for (const c of sameRow) {
        if (c === current) continue;
        const r = c.getBoundingClientRect();
        if ((e.key === 'PageDown' && r.left > curRect.left) || (e.key === 'PageUp' && r.left < curRect.left)) {
          const d = Math.abs(r.left - targetX);
          if (d < bestDist) {
            bestDist = d;
            best = c;
          }
        }
      }
      dest = best;
    } else if (e.key === 'Escape') {
      if (current.dataset.parentRun) {
        e.preventDefault();
        collapseRun(current.dataset.parentRun, current);
        return;
      }
      if (state.selectedKey) {
        e.preventDefault();
        clearSelection();
        return;
      }
      return;
    } else {
      return;
    }

    // No destination -> DO NOT call preventDefault (native scroll).
    if (!dest) return;
    e.preventDefault();
    setRovingFocus(dom.grid, dest);
    dest.focus();
    dest.scrollIntoView({ block: 'nearest', inline: 'nearest' });
  }

  function moveListFocus(e) {
    if (isFormControl(e.target)) return;
    if (e.ctrlKey || e.metaKey || e.altKey) return;

    const current = document.activeElement;
    if (!current || !dom.list.contains(current)) return;

    const items = Array.from(
      dom.list.querySelectorAll('button.gb-list-btn, summary.gb-list-summary')
    ).filter(isElVisible);
    const pos = items.indexOf(current);
    if (pos === -1) return;

    let dest = null;
    if (e.key === 'ArrowDown') {
      if (pos + 1 < items.length) dest = items[pos + 1];
    } else if (e.key === 'ArrowUp') {
      if (pos > 0) dest = items[pos - 1];
    } else if (e.key === 'Home') {
      dest = items[0] || null;
    } else if (e.key === 'End') {
      // If windowed, ensure last item is mounted before focusing.
      const rows = buildVisibleRows(state.model);
      const lastRow = rows[rows.length - 1];
      const lastItem = lastRow && lastRow.items[lastRow.items.length - 1];
      if (lastItem) {
        const lastKey = lastItem.kind === 'run' ? 'run:' + lastItem.runId : 'ev:' + lastItem.event.id;
        state.focusedKey = lastKey;
        sig.view = '';
        renderActiveView();
        e.preventDefault();
        focusItemByKey(lastKey);
        return;
      }
      dest = items[items.length - 1] || null;
    } else if (e.key === 'PageDown' || e.key === 'PageUp') {
      const curRect = current.getBoundingClientRect();
      const vpH = dom.stage.clientHeight || 400;
      const targetY = curRect.top + (e.key === 'PageDown' ? vpH : -vpH);
      let best = null;
      let bestDist = Infinity;
      for (const it of items) {
        if (it === current) continue;
        const r = it.getBoundingClientRect();
        if ((e.key === 'PageDown' && r.top > curRect.top) || (e.key === 'PageUp' && r.top < curRect.top)) {
          const d = Math.abs(r.top - targetY);
          if (d < bestDist) {
            bestDist = d;
            best = it;
          }
        }
      }
      dest = best;
    } else if (e.key === 'ArrowRight') {
      if (current.tagName === 'SUMMARY') {
        const det = current.parentElement;
        if (det && !det.open) {
          e.preventDefault();
          det.open = true;
          if (current.dataset.runId) state.expandedRuns.add(current.dataset.runId);
          const firstMember = det.querySelector('button.gb-list-btn');
          if (firstMember) {
            setRovingFocus(dom.list, firstMember);
            firstMember.focus();
            firstMember.scrollIntoView({ block: 'nearest', inline: 'nearest' });
          }
        }
      }
      return;
    } else if (e.key === 'ArrowLeft') {
      if (current.dataset.parentRun) {
        const det = current.closest('details.gb-list-run');
        const sum = det ? det.querySelector('summary.gb-list-summary') : null;
        if (sum) {
          e.preventDefault();
          setRovingFocus(dom.list, sum);
          sum.focus();
          sum.scrollIntoView({ block: 'nearest', inline: 'nearest' });
        }
      }
      return;
    } else if (e.key === 'Escape') {
      const det = current.closest('details.gb-list-run');
      if (det && det.open) {
        e.preventDefault();
        det.open = false;
        const sum = det.querySelector('summary.gb-list-summary');
        if (sum && sum.dataset.runId) state.expandedRuns.delete(sum.dataset.runId);
        if (sum) {
          setRovingFocus(dom.list, sum);
          sum.focus();
        }
        return;
      }
      if (state.selectedKey) {
        e.preventDefault();
        clearSelection();
      }
      return;
    } else {
      return;
    }

    if (!dest) return;
    e.preventDefault();
    setRovingFocus(dom.list, dest);
    dest.focus();
    dest.scrollIntoView({ block: 'nearest', inline: 'nearest' });
  }

  dom.grid.addEventListener('keydown', moveGridFocus);
  dom.list.addEventListener('keydown', moveListFocus);

  // ── Zone 4: Shared Inspector (cancellable detail fetches, stale selection) ─
  let detailAbort = null;
  let detailGen = 0;

  function clearSelection() {
    if (detailAbort) {
      detailAbort.abort();
      detailAbort = null;
    }
    state.selectedKey = null;
    state.selectedIds = [];
    state.selectedTitle = '';
    state.selectedStale = false;
    state.selectedStaleTick = null;
    state.detailState = null;
    state.expandedNeighborGroups.clear();
    if (dom.inspSheet && dom.inspSheet.open) closeInspectorSheet();
    sig.view = '';
    sig.inspector = '';
    sig.neighbors = '';
    scheduleRender();
  }

  function selectEvent(ev, openSheet) {
    state.selectedKey = 'ev:' + ev.id;
    state.selectedIds = ev.ids && ev.ids.length ? ev.ids.slice() : [ev.id];
    state.selectedTitle = ev.type === 'call' ? (ev.tool || ev.label) + ' · ' + ev.state : ev.type;
    state.selectedStale = false;
    state.selectedStaleTick = null;
    state.focusedKey = state.selectedKey;
    state.expandedNeighborGroups.clear();
    sig.view = '';
    fetchSelectedDetails(ev);
    if (openSheet) openInspectorSheetIfNarrow(state.selectedKey);
    scheduleRender();
  }

  function selectNode(nodeId, openSheet) {
    const model = state.model;
    const node = model && model.nodesById ? model.nodesById[String(nodeId)] : null;
    // If this node belongs to a paired event, select that event instead so both views stay aligned.
    if (model) {
      const ev = model.events.find((e) => e.id === nodeId || (e.ids && e.ids.includes(nodeId)));
      if (ev) {
        selectEvent(ev, openSheet);
        return;
      }
    }
    state.selectedKey = 'node:' + nodeId;
    state.selectedIds = [nodeId];
    state.selectedTitle = node ? node.label + ' · ' + node.kind : 'concept #' + nodeId;
    state.selectedStale = false;
    state.selectedStaleTick = null;
    state.expandedNeighborGroups.clear();
    sig.view = '';
    fetchSelectedDetails(null);
    if (openSheet) openInspectorSheetIfNarrow(state.selectedKey);
    scheduleRender();
  }

  async function fetchOneConcept(id, signal) {
    const q = state.mode === 'historical' ? '?tick=' + state.viewedTick : '';
    const res = await fetch('/api/v1/graph/concept/' + id + q, {
      credentials: 'same-origin',
      signal,
    });
    if (res.status === 404) return { notFound: true, id };
    if (!res.ok) return { error: 'HTTP ' + res.status, id };
    const data = await res.json();
    return { detail: data, id };
  }

  function fetchSelectedDetails(pairedEv) {
    if (detailAbort) detailAbort.abort();
    detailGen += 1;
    const myGen = detailGen;
    const ctrl = new AbortController();
    detailAbort = ctrl;
    const timeoutId = setTimeout(() => ctrl.abort(), 5000);

    const ids = state.selectedIds.slice();
    state.detailState = { loading: true, items: [] };
    sig.inspector = '';
    scheduleRender();

    Promise.all(ids.map((id) => fetchOneConcept(id, ctrl.signal)))
      .then((results) => {
        clearTimeout(timeoutId);
        if (myGen !== detailGen) return;
        const isPair = pairedEv && ids.length === 2;
        const items = results.map((r, idx) => ({
          title: isPair ? (idx === 0 ? 'Call' : 'Result') : 'Concept #' + r.id,
          open: isPair ? idx === 0 || (idx === 1 && pairedEv.state === 'error') : true,
          notFound: Boolean(r.notFound),
          error: r.error || null,
          detail: r.detail || null,
        }));
        state.detailState = { loading: false, items };
        sig.inspector = '';
        scheduleRender();
      })
      .catch(() => {
        clearTimeout(timeoutId);
        if (myGen !== detailGen) return;
        if (ctrl.signal.aborted) return;
        state.detailState = {
          loading: false,
          items: [{ title: 'Error', open: true, error: 'Failed to load concept detail.' }],
        };
        sig.inspector = '';
        scheduleRender();
      });
  }

  function checkSelectionStale(nextModel) {
    if (!state.selectedKey || !state.selectedIds.length || !nextModel || !nextModel.ok) return;
    const exists = state.selectedIds.some((id) => Boolean(nextModel.nodesById[String(id)]));
    if (!exists && !state.selectedStale) {
      state.selectedStale = true;
      state.selectedStaleTick = nextModel.tick;
      sig.inspector = '';
    } else if (exists && state.selectedStale) {
      state.selectedStale = false;
      state.selectedStaleTick = null;
      sig.inspector = '';
    }
  }

  function renderInspectorZone() {
    const nextSig = JSON.stringify({
      host: state.hostMode,
      key: state.selectedKey,
      title: state.selectedTitle,
      stale: state.selectedStale,
      staleTick: state.selectedStaleTick,
      detail: state.detailState,
    });
    if (nextSig === sig.inspector) return;
    sig.inspector = nextSig;

    const title = state.selectedTitle || 'Inspector';
    dom.inspTitle.textContent = title;
    if (dom.sheetTitle) dom.sheetTitle.textContent = title;

    dom.inspBody.replaceChildren();
    if (!state.selectedKey) {
      const p = document.createElement('p');
      p.className = 'gb-insp-help';
      p.textContent = 'Select a cell, agent, or concept to inspect its properties and neighbors.';
      dom.inspBody.appendChild(p);
      return;
    }

    if (state.selectedStale) {
      const notice = document.createElement('p');
      notice.className = 'gb-stale-notice';
      notice.textContent =
        'This item is not in the current timeline (t' +
        (state.selectedStaleTick != null ? state.selectedStaleTick : state.viewedTick) +
        ').';
      dom.inspBody.appendChild(notice);
    }

    if (!state.detailState || state.detailState.loading) {
      const loading = document.createElement('p');
      loading.className = 'gb-insp-loading';
      loading.textContent = 'Loading detail…';
      dom.inspBody.appendChild(loading);
      return;
    }

    for (const item of state.detailState.items) {
      const det = document.createElement('details');
      det.className = 'gb-insp-section';
      det.open = Boolean(item.open);

      const sum = document.createElement('summary');
      sum.textContent = item.title;
      det.appendChild(sum);

      if (item.notFound) {
        const nf = document.createElement('p');
        nf.className = 'gb-insp-msg';
        nf.textContent = 'Not found at this tick';
        det.appendChild(nf);
      } else if (item.error) {
        const er = document.createElement('p');
        er.className = 'gb-insp-msg';
        er.textContent = item.error;
        det.appendChild(er);
      } else if (item.detail) {
        if (item.detail.truncated) {
          const tr = document.createElement('p');
          tr.className = 'gb-insp-trunc';
          tr.textContent = 'Some text fields were truncated at 16 KiB after secret scrubbing.';
          det.appendChild(tr);
        }
        const dl = document.createElement('dl');
        dl.className = 'gb-insp-props';
        const props = item.detail.props || {};
        for (const k of Object.keys(props)) {
          const dt = document.createElement('dt');
          dt.textContent = k;
          const dd = document.createElement('dd');
          const v = props[k];
          dd.textContent = typeof v === 'string' ? v : JSON.stringify(v);
          dl.appendChild(dt);
          dl.appendChild(dd);
        }
        det.appendChild(dl);
      }
      dom.inspBody.appendChild(det);
    }
  }

  if (dom.inspClose) {
    dom.inspClose.addEventListener('click', clearSelection);
  }

  // ── Zone 5: Inspector Neighbors (`#gb-neighbors`, signature-gated, cap 8) ──
  const NEIGHBOR_CAP = 8;

  function renderNeighborsZone() {
    const model = state.model;
    const groups =
      state.selectedKey && state.selectedIds.length && model && model.ok
        ? L.neighbors(state.selectedIds, model)
        : [];
    const nextSig = JSON.stringify({
      host: state.hostMode,
      key: state.selectedKey,
      expanded: Array.from(state.expandedNeighborGroups).sort(),
      groups,
    });
    if (nextSig === sig.neighbors) return;
    sig.neighbors = nextSig;

    dom.neighbors.replaceChildren();
    if (!state.selectedKey) return;

    const centerH = document.createElement('h3');
    centerH.id = 'gb-neighbors-center';
    centerH.className = 'gb-neighbors-center';
    centerH.tabIndex = -1;
    centerH.textContent = 'Neighbors of ' + (state.selectedTitle || state.selectedKey);
    dom.neighbors.appendChild(centerH);

    if (groups.length === 0) {
      const empty = document.createElement('p');
      empty.className = 'gb-insp-help';
      empty.textContent = 'No neighbors';
      dom.neighbors.appendChild(empty);
      return;
    }

    for (const grp of groups) {
      const wrap = document.createElement('div');
      wrap.className = 'gb-nbr-group';

      const h4 = document.createElement('h4');
      h4.className = 'gb-nbr-heading';
      const arrow = document.createElement('span');
      arrow.setAttribute('aria-hidden', 'true');
      arrow.textContent =
        grp.direction === 'outgoing' ? '→ ' : grp.direction === 'incoming' ? '← ' : '⇄ ';
      h4.appendChild(arrow);
      h4.appendChild(document.createTextNode(grp.key));
      wrap.appendChild(h4);

      const ul = document.createElement('ul');
      ul.className = 'gb-nbr-list';
      const isExpanded = state.expandedNeighborGroups.has(grp.key);
      const shown = isExpanded ? grp.items : grp.items.slice(0, NEIGHBOR_CAP);

      for (const item of shown) {
        const li = document.createElement('li');
        if (item.missing) {
          const span = document.createElement('span');
          span.className = 'gb-nbr-missing';
          span.textContent = item.label;
          li.appendChild(span);
        } else {
          const btn = document.createElement('button');
          btn.type = 'button';
          btn.className = 'gb-nbr-btn';
          btn.textContent =
            item.label + (typeof item.memTick === 'number' ? ' · t' + item.memTick : '');
          btn.addEventListener('click', () => jumpToNeighbor(item.id));
          li.appendChild(btn);
        }
        ul.appendChild(li);
      }
      wrap.appendChild(ul);

      if (!isExpanded && grp.items.length > NEIGHBOR_CAP) {
        const rem = grp.items.length - NEIGHBOR_CAP;
        const more = document.createElement('button');
        more.type = 'button';
        more.className = 'gb-nbr-more';
        more.textContent = 'Show ' + rem + ' more';
        more.addEventListener('click', () => {
          state.expandedNeighborGroups.add(grp.key);
          sig.neighbors = '';
          renderNeighborsZone();
        });
        wrap.appendChild(more);
      }

      dom.neighbors.appendChild(wrap);
    }
  }

  function jumpToNeighbor(targetId) {
    const model = state.model;
    if (!model || !model.ok) return;
    const ev = model.events.find((e) => e.id === targetId || (e.ids && e.ids.includes(targetId)));
    let accName;
    if (ev) {
      selectEvent(ev, state.hostMode === 'sheet');
      accName = eventAccessibleName(ev);
    } else {
      selectNode(targetId, state.hostMode === 'sheet');
      accName = nodeAccessibleName(model.nodesById[String(targetId)]);
    }
    sig.view = '';
    renderActiveView();
    renderInspectorZone();
    renderNeighborsZone();

    if (state.selectedKey) {
      const rootEl = state.view === 'list' ? dom.list : dom.grid;
      const itemEl = rootEl.querySelector('[data-focus-key="' + CSS.escape(state.selectedKey) + '"]');
      if (itemEl) {
        setRovingFocus(rootEl, itemEl);
        itemEl.scrollIntoView({ block: 'nearest', inline: 'nearest' });
      }
    }
    const center = document.getElementById('gb-neighbors-center');
    if (center) center.focus();
    announce('Selected: ' + accName);
  }

  // ── Zone 6: Scrubber, Historical Mode & Confirmation Dialog ────────────────
  function renderScrubber() {
    const ticks = state.milestones.map((m) => m.tick);
    const nextSig = JSON.stringify({
      mode: state.mode,
      liveTick: state.liveTick,
      viewedTick: state.viewedTick,
      ticks,
      cmdBusy: state.cmdBusy,
      scrubMsg: state.scrubMsg,
    });
    if (nextSig === sig.scrubber) return;
    sig.scrubber = nextSig;

    dom.liveTick.textContent = 'Live: tick ' + state.liveTick;
    dom.liveBtn.classList.toggle('is-active', state.mode === 'live');

    dom.milestones.replaceChildren();
    for (const m of state.milestones) {
      const btn = document.createElement('button');
      btn.type = 'button';
      btn.className = 'gb-ms-chip';
      if (state.mode === 'historical' && state.viewedTick === m.tick) btn.classList.add('is-active');
      btn.textContent = '◆ t' + m.tick;
      btn.title = m.tag;
      btn.addEventListener('click', () => loadHistoricalTick(m.tick));
      dom.milestones.appendChild(btn);
    }

    if (ticks.length > 0) {
      dom.slider.disabled = false;
      dom.slider.min = '0';
      dom.slider.max = String(ticks.length); // far end = LIVE
      if (state.mode === 'live') {
        dom.slider.value = String(ticks.length);
      } else {
        const idx = ticks.indexOf(state.viewedTick);
        dom.slider.value = String(idx >= 0 ? idx : 0);
      }
    } else {
      dom.slider.disabled = true;
      dom.slider.min = '0';
      dom.slider.max = '0';
      dom.slider.value = '0';
    }

    const canAct = state.mode === 'historical' && !state.cmdBusy;
    dom.rewindBtn.disabled = !canAct;
    dom.forkBtn.disabled = !canAct;
    dom.rewindBtn.textContent = 'Rewind to tick ' + state.viewedTick;
    dom.forkBtn.textContent = 'Fork from tick ' + state.viewedTick;

    if (state.scrubMsg) {
      dom.scrubMsg.hidden = false;
      dom.scrubMsg.textContent = state.scrubMsg.text;
    } else {
      dom.scrubMsg.hidden = true;
      dom.scrubMsg.textContent = '';
    }
  }

  async function loadHistoricalTick(tick) {
    try {
      const res = await fetch('/api/v1/graph/tick/' + tick, { credentials: 'same-origin' });
      if (!res.ok) {
        state.scrubMsg = { level: 'err', text: 'Could not load tick ' + tick + ' (HTTP ' + res.status + ').' };
        sig.scrubber = '';
        scheduleRender();
        return;
      }
      const frame = await res.json();
      const nextModel = L.buildModel(frame, null, {
        liveTick: state.liveTick,
        milestones: state.milestones,
      });
      if (nextModel.unsupportedSchema) {
        state.unsupportedSchema = true;
        sig.header = '';
        scheduleRender();
        return;
      }
      state.mode = 'historical';
      state.viewedTick = tick;
      state.activeFrame = frame;
      state.model = nextModel;
      state.scrubMsg = null;
      checkSelectionStale(nextModel);
      if (state.selectedKey) fetchSelectedDetails(null);
      sig.header = '';
      sig.shelf = '';
      sig.view = '';
      sig.neighbors = '';
      sig.scrubber = '';
      scheduleRender();
      announce('Viewing milestone t' + tick + '.');
    } catch (_) {
      state.scrubMsg = { level: 'err', text: 'Failed to load milestone t' + tick + '.' };
      sig.scrubber = '';
      scheduleRender();
    }
  }

  function returnToLive() {
    if (state.mode === 'live') return;
    state.mode = 'live';
    state.viewedTick = state.liveTick;
    if (state.liveModel) {
      state.model = state.liveModel;
      state.activeFrame = state.liveFrame;
      checkSelectionStale(state.liveModel);
    }
    state.scrubMsg = null;
    sig.header = '';
    sig.shelf = '';
    sig.view = '';
    sig.neighbors = '';
    sig.scrubber = '';
    scheduleRender();
    announce('Back to live, tick ' + state.liveTick + '.');
  }

  function askConfirm(title, message) {
    return new Promise((resolve) => {
      dom.confirmTitle.textContent = title;
      dom.confirmMsg.textContent = message;
      function onClose() {
        dom.confirmDlg.removeEventListener('close', onClose);
        resolve(dom.confirmDlg.returnValue === 'ok');
      }
      dom.confirmDlg.addEventListener('close', onClose);
      if (typeof dom.confirmDlg.showModal === 'function') {
        dom.confirmDlg.showModal();
      } else {
        dom.confirmDlg.setAttribute('open', '');
      }
      dom.confirmCancel.focus();
    });
  }

  async function runConfirmedCommand(kind) {
    const n = state.viewedTick;
    const cmd = kind === 'rewind' ? '/rewind ' + n : '/fork onyx-graph-t' + n;
    const title = kind === 'rewind' ? 'Confirm Rewind' : 'Confirm Fork';
    const msg =
      kind === 'rewind'
        ? 'Rewind session timeline and workspace files back to tick ' + n + '?'
        : 'Create a non-destructive branch from tick ' + n + ' (' + cmd + ')?';
    const ok = await askConfirm(title, msg);
    if (!ok) return;

    state.cmdBusy = kind;
    sig.scrubber = '';
    scheduleRender();
    try {
      const res = await fetch('/api/v1/command', {
        method: 'POST',
        credentials: 'same-origin',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ command: cmd }),
      });
      if (res.status === 409) {
        state.scrubMsg = { level: 'err', text: 'Session is TimeFrozen (409 Conflict). Unfreeze first.' };
      } else if (!res.ok) {
        state.scrubMsg = { level: 'err', text: 'Command rejected (HTTP ' + res.status + ').' };
      } else {
        if (kind === 'rewind') announceState.hadRewindCommand = true;
        state.scrubMsg = { level: 'ok', text: 'Command queued: ' + cmd + '.' };
        announce('Command queued: ' + cmd + '.');
      }
    } catch (_) {
      state.scrubMsg = { level: 'err', text: 'Network error sending ' + cmd + '.' };
    } finally {
      state.cmdBusy = null;
      sig.scrubber = '';
      scheduleRender();
    }
  }

  dom.liveBtn.addEventListener('click', returnToLive);
  dom.slider.addEventListener('change', () => {
    const idx = Number(dom.slider.value);
    if (idx >= state.milestones.length) {
      returnToLive();
    } else if (state.milestones[idx]) {
      loadHistoricalTick(state.milestones[idx].tick);
    }
  });
  dom.rewindBtn.addEventListener('click', () => runConfirmedCommand('rewind'));
  dom.forkBtn.addEventListener('click', () => runConfirmedCommand('fork'));

  // View toggle buttons (`Lanes` / `List`).
  function switchView(nextView) {
    if (nextView !== 'lanes' && nextView !== 'list') return;
    if (state.view === nextView) return;
    state.view = nextView;
    writeGraphViewPref(nextView);
    sig.header = '';
    sig.view = '';
    renderHeader();
    renderActiveView();
    announce(nextView === 'lanes' ? 'Lanes view' : 'List view');
  }

  if (dom.viewLanes) dom.viewLanes.addEventListener('click', () => switchView('lanes'));
  if (dom.viewList) dom.viewList.addEventListener('click', () => switchView('list'));

  // ── Incoming live topology & milestones handling ───────────────────────────
  function applyLiveTopologyFrame(frame) {
    const prevLive = state.liveModel;
    const nextModel = L.buildModel(frame, prevLive, {
      liveTick: typeof frame.tick === 'number' ? frame.tick : state.liveTick,
      milestones: state.milestones,
    });
    if (nextModel.unsupportedSchema) {
      state.unsupportedSchema = true;
      sig.header = '';
      scheduleRender();
      return;
    }
    state.unsupportedSchema = false;
    state.liveFrame = frame;
    state.liveModel = nextModel;
    state.liveTick = nextModel.tick;

    // If a rewind rebuilt the live timeline while viewing historical mode, return to live.
    if (state.mode === 'historical' && nextModel.rebuilt && announceState.hadRewindCommand) {
      state.mode = 'live';
    }

    if (state.mode === 'live') {
      state.viewedTick = nextModel.tick;
      state.activeFrame = frame;
      state.model = nextModel;
      checkSelectionStale(nextModel);
    }
    detectModelAnnouncements(prevLive, nextModel);
    scheduleRender();
  }

  function applyMilestonesPayload(data) {
    if (!data || typeof data !== 'object') return;
    if (typeof data.live_tick === 'number') state.liveTick = data.live_tick;
    if (Array.isArray(data.milestones)) state.milestones = data.milestones;
    if (state.liveFrame && state.liveModel && state.liveModel.ok) {
      state.liveModel = L.buildModel(state.liveFrame, null, {
        liveTick: state.liveTick,
        milestones: state.milestones,
      });
      if (state.mode === 'live') state.model = state.liveModel;
    }
    sig.view = '';
    sig.scrubber = '';
    scheduleRender();
  }

  async function fetchMilestonesFallback() {
    try {
      const res = await fetch('/api/v1/graph/milestones', { credentials: 'same-origin' });
      if (res.ok) applyMilestonesPayload(await res.json());
    } catch (_) {}
  }

  // ── SSE stream (`/api/v1/graph/events`, ignores `workspace` events) ────────
  let es = null;
  let lastTopologyRaw = '';

  function connectStream() {
    if (es) return;
    es = new EventSource('/api/v1/graph/events');
    es.onopen = () => {
      state.connected = true;
      if (announceState.dropTimer) {
        clearTimeout(announceState.dropTimer);
        announceState.dropTimer = null;
      }
      if (announceState.announcedDrop) {
        announceState.announcedDrop = false;
        announce('Graph stream restored.');
      }
      sig.header = '';
      scheduleRender();
    };
    es.onerror = () => {
      state.connected = false;
      if (!announceState.dropTimer && !announceState.announcedDrop) {
        announceState.dropTimer = setTimeout(() => {
          announceState.dropTimer = null;
          if (!state.connected) {
            announceState.announcedDrop = true;
            announce('Graph stream lost — retrying.');
          }
        }, 30000);
      }
      sig.header = '';
      scheduleRender();
    };
    es.addEventListener('topology', (ev) => {
      if (!ev.data || ev.data === lastTopologyRaw) return;
      lastTopologyRaw = ev.data;
      try {
        applyLiveTopologyFrame(JSON.parse(ev.data));
      } catch (_) {}
    });
    es.addEventListener('milestones', (ev) => {
      if (!ev.data) return;
      try {
        applyMilestonesPayload(JSON.parse(ev.data));
      } catch (_) {}
    });
    es.addEventListener('ping', () => {});
  }

  function closeStream() {
    if (es) {
      es.close();
      es = null;
    }
  }

  window.addEventListener('pagehide', closeStream);
  document.addEventListener('visibilitychange', () => {
    if (document.hidden) closeStream();
    else connectStream();
  });

  // ── Test hook for Level H/C deterministic injection without network ────────
  globalThis.OnyxGraphApp = {
    applyLiveTopologyFrame,
    applyMilestonesPayload,
    switchView,
    flushRender: renderAll,
    getState: () => state,
  };

  syncInspectorHost();
  renderAll();
  if (!window.__ONYX_GRAPH_NO_AUTO_CONNECT) {
    connectStream();
    fetchMilestonesFallback();
  }
})();
