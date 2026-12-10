// openOnyx Glass-Box Graph — 2D DAW Lanes Grid, Run Grouping, Semantic Zoom,
// View Switcher (Lanes / List / Classic), Shared Inspector, Neighbors,
// Hardened SSE Stream, Render Window Budget & Time-Travel Scrubber.
// 100% DOM-safe (createElement + textContent + setAttribute only).
// Strict-CSP + Trusted Types compatible; confirmations use native <dialog>.

(() => {
  'use strict';

  const L = globalThis.OnyxGraphLayout;
  const C = globalThis.OnyxGraphClassic;

  // ── Shared `onyx.ui.v1` RMW storage (graphView only; add-ui-state-storage) ─
  const UI_STATE_KEY = 'onyx.ui.v1';
  const GRAPH_PREFS_KEY = 'onyx.graph.v1';
  const VALID_GRAPH_VIEWS = new Set(['lanes', 'list', 'classic']);
  const ZOOM_LEVELS = ['overview', 'runs', 'detail'];
  const ZOOM_LABELS = { overview: 'Overview', runs: 'Runs', detail: 'Detail' };
  const ZOOM_COL_REM = { overview: 3.25, runs: 7.5, detail: 12 };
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
        return parsed.graphView;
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

  function defaultZoomForViewport() {
    if (typeof window !== 'undefined' && window.matchMedia) {
      return window.matchMedia('(min-width: 60rem)').matches ? 'runs' : 'overview';
    }
    return 'runs';
  }

  function readZoomPref() {
    try {
      const raw = localStorage.getItem(GRAPH_PREFS_KEY);
      if (!raw) return defaultZoomForViewport();
      const parsed = JSON.parse(raw);
      if (parsed && typeof parsed === 'object' && ZOOM_LEVELS.includes(parsed.zoom)) {
        return parsed.zoom;
      }
      return defaultZoomForViewport();
    } catch (_) {
      return defaultZoomForViewport();
    }
  }

  function writeZoomPref(zoom) {
    if (!ZOOM_LEVELS.includes(zoom)) return;
    try {
      let base = {};
      const raw = localStorage.getItem(GRAPH_PREFS_KEY);
      if (raw) {
        try {
          const parsed = JSON.parse(raw);
          if (parsed && typeof parsed === 'object') base = Object.assign({}, parsed);
        } catch (_) {}
      }
      base.zoom = zoom;
      localStorage.setItem(GRAPH_PREFS_KEY, JSON.stringify(base));
    } catch (_) {}
  }

  // Apply shared theme token (`onyx_theme`) matching the chat PWA.
  try {
    const savedTheme = localStorage.getItem('onyx_theme') || 'auto';
    if (savedTheme === 'dark' || savedTheme === 'light') {
      document.documentElement.setAttribute('data-theme', savedTheme);
    }
  } catch (_) {}

  // ── DOM references & dynamic view hosts ────────────────────────────────────
  const stageEl = document.getElementById('gb-stage');
  let gridScrollEl = document.getElementById('gb-grid-scroll');
  let gridEl = document.getElementById('gb-grid');
  if (!gridScrollEl) {
    gridScrollEl = document.createElement('div');
    gridScrollEl.id = 'gb-grid-scroll';
    gridScrollEl.className = 'gb-grid-scroll';
  }
  if (!gridEl) {
    gridEl = document.createElement('div');
    gridEl.id = 'gb-grid';
    gridEl.className = 'gb-grid';
    gridEl.setAttribute('role', 'grid');
    gridEl.setAttribute('aria-label', 'Agent timeline grid');
    gridScrollEl.appendChild(gridEl);
  }

  let listEl = document.getElementById('gb-list');
  if (!listEl) {
    listEl = document.createElement('div');
    listEl.id = 'gb-list';
    listEl.className = 'gb-list';
  } else {
    listEl.hidden = false;
  }

  const dom = {
    statusDot: document.getElementById('gb-status-dot'),
    statusLabel: document.getElementById('gb-status-label'),
    tickLabel: document.getElementById('gb-tick-label'),
    modePill: document.getElementById('gb-mode-pill'),
    srStatus: document.getElementById('gb-sr-status'),
    degradedWarn: document.getElementById('gb-degraded-warn'),
    schemaWarn: document.getElementById('gb-schema-warn'),
    streamBanner: document.getElementById('gb-stream-banner'),
    viewLanes: document.getElementById('gb-view-lanes'),
    viewList: document.getElementById('gb-view-list'),
    viewClassic: document.getElementById('gb-view-classic'),
    zoomOut: document.getElementById('gb-zoom-out'),
    zoomLevel: document.getElementById('gb-zoom-level'),
    zoomIn: document.getElementById('gb-zoom-in'),
    shelf: document.getElementById('gb-shelf'),
    filterPill: document.getElementById('gb-filter-pill'),
    main: document.getElementById('gb-main'),
    stage: stageEl,
    gridScroll: gridScrollEl,
    grid: gridEl,
    list: listEl,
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
    view: readGraphViewPref(), // 'lanes' | 'list' | 'classic'
    zoom: readZoomPref(), // 'overview' | 'runs' | 'detail'
    connected: false,
    authLocked: false,
    streamBanner: null, // { kind: 'auth' | 'cap', text: string }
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

  // ── Responsive Inspector Host (>= 48rem container aside, < 48rem modal sheet) ─
  const wideMq = window.matchMedia ? window.matchMedia('(min-width: 48rem)') : { matches: true };

  function isWideInspectorContainer() {
    if (dom.main) {
      const rootFont = parseFloat(getComputedStyle(document.documentElement).fontSize) || 16;
      const mainW = dom.main.getBoundingClientRect().width;
      if (mainW > 0) return mainW >= 48 * rootFont;
    }
    return wideMq.matches;
  }

  function syncInspectorHost() {
    const nextHost = isWideInspectorContainer() ? 'aside' : 'sheet';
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

  if (typeof ResizeObserver === 'function' && dom.main) {
    new ResizeObserver(() => syncInspectorHost()).observe(dom.main);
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

  // ── Mount/Unmount active view host (EXACTLY ONE of #gb-grid/#gb-list/#gb-svg)
  function mountViewHost(view) {
    if (view !== 'classic' && C && typeof C.isMounted === 'function' && C.isMounted()) {
      C.unmount();
    }
    if (view !== 'lanes' && dom.gridScroll.parentNode) {
      dom.gridScroll.parentNode.removeChild(dom.gridScroll);
    }
    if (view !== 'list' && dom.list.parentNode) {
      dom.list.parentNode.removeChild(dom.list);
    }

    if (view === 'lanes') {
      if (!dom.gridScroll.parentNode) {
        dom.stage.insertBefore(dom.gridScroll, dom.empty);
      }
      dom.gridScroll.hidden = false;
    } else if (view === 'list') {
      if (!dom.list.parentNode) {
        dom.stage.insertBefore(dom.list, dom.empty);
      }
      dom.list.hidden = false;
    } else if (view === 'classic') {
      if (C && typeof C.mount === 'function' && (!C.isMounted || !C.isMounted())) {
        C.mount(dom.stage, {
          onSelectNode: (node) => {
            if (node && typeof node.id === 'number') selectNode(node.id, true);
          },
        });
      }
    }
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
    mountViewHost(state.view);
    renderHeader();
    renderShelf();
    renderActiveView();
    renderInspectorZone();
    renderNeighborsZone();
    renderScrubber();
  }

  // ── Zone 1: Header, Toolbar & Stream Banner ────────────────────────────────
  function renderHeader() {
    const nextSig = [
      state.connected,
      state.mode,
      state.viewedTick,
      state.liveTick,
      state.view,
      state.zoom,
      Boolean(state.model && state.model.degraded),
      state.unsupportedSchema,
      state.streamBanner ? state.streamBanner.kind + ':' + state.streamBanner.text : '',
    ].join('|');
    if (nextSig === sig.header) return;
    sig.header = nextSig;

    dom.statusDot.className = 'gb-dot ' + (state.connected ? 'is-live' : 'is-off');
    dom.statusLabel.textContent = state.connected
      ? 'live'
      : state.authLocked
      ? 'locked'
      : 'reconnecting…';
    dom.tickLabel.textContent = 't ' + state.viewedTick;
    dom.modePill.hidden = state.mode !== 'historical';
    dom.modePill.textContent = '◆ historical';
    dom.degradedWarn.hidden = !(state.model && state.model.degraded);
    dom.schemaWarn.hidden = !state.unsupportedSchema;

    if (dom.streamBanner) {
      dom.streamBanner.replaceChildren();
      if (state.streamBanner) {
        dom.streamBanner.hidden = false;
        const msgSpan = document.createElement('span');
        msgSpan.textContent = state.streamBanner.text;
        dom.streamBanner.appendChild(msgSpan);
        if (state.streamBanner.kind === 'auth') {
          const link = document.createElement('a');
          link.href = '/';
          link.className = 'gb-stream-link';
          link.textContent = 'Open chat';
          dom.streamBanner.appendChild(link);
        }
      } else {
        dom.streamBanner.hidden = true;
      }
    }

    if (dom.viewLanes) dom.viewLanes.setAttribute('aria-pressed', state.view === 'lanes' ? 'true' : 'false');
    if (dom.viewList) dom.viewList.setAttribute('aria-pressed', state.view === 'list' ? 'true' : 'false');
    if (dom.viewClassic) dom.viewClassic.setAttribute('aria-pressed', state.view === 'classic' ? 'true' : 'false');

    const disableZoom = state.view !== 'lanes';
    if (dom.zoomOut) dom.zoomOut.disabled = disableZoom || state.zoom === 'overview';
    if (dom.zoomIn) dom.zoomIn.disabled = disableZoom || state.zoom === 'detail';
    if (dom.zoomLevel) {
      dom.zoomLevel.textContent = ZOOM_LABELS[state.zoom] || 'Runs';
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
    if (dom.shelf) {
      dom.shelf.hidden = state.view === 'classic';
    }
    if (state.view === 'classic') return;

    const model = state.model;
    const agents = model ? model.agents : [];
    const concepts = model ? model.concepts : [];
    const tools = concepts.filter((c) => c.kind === 'tool');
    const files = concepts.filter((c) => c.kind === 'file');
    const other = concepts.filter((c) => c.kind !== 'tool' && c.kind !== 'file');

    const nextSig = JSON.stringify({
      view: state.view,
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
  function buildVisibleRows(model, zoomOverride) {
    const lanes = model ? model.lanes : [];
    const agentsById = {};
    for (const a of model ? model.agents : []) agentsById[a.id] = a;

    const zoomMode = zoomOverride || (state.view === 'lanes' ? state.zoom : 'runs');
    const selectedEventId =
      state.selectedKey && state.selectedKey.startsWith('ev:') ? Number(state.selectedKey.slice(3)) : null;

    const rows = [];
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

      const effectiveExpanded = zoomMode === 'overview' ? new Set() : state.expandedRuns;
      const grouped = L.runs(lane.events, {
        laneId: lane.id,
        milestones: state.milestones,
        expandedRuns: effectiveExpanded,
        selectedEventId: zoomMode === 'overview' ? null : selectedEventId,
      });

      if (zoomMode === 'detail') {
        for (let gi = 0; gi < grouped.length; gi += 1) {
          if (grouped[gi].kind === 'run') {
            grouped[gi] = Object.assign({}, grouped[gi], { expanded: true });
          }
        }
      }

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

  // ── Live Render Budget (`add-graph-live-render-budget`) ────────────────────
  const WINDOW_COL_THRESHOLD = 200;
  const WINDOW_CELL_THRESHOLD = 1200;
  const MAX_GRID_DOM_NODES = 2500;

  let gridNavIndex = {
    useWindow: false,
    columnsCount: 0,
    rowCount: 0,
    colWidthPx: 120,
    rowHeadPx: 200,
    winStart: 0,
    winEnd: 0,
    keyToPos: new Map(), // focusKey -> { rowIdx, colIdx }
    rowKeys: [], // rowIdx -> [{ key, colIdx }]
    allKeys: [], // [{ key, rowIdx, colIdx }]
  };

  function getRootFontSizePx() {
    if (typeof window === 'undefined' || !window.getComputedStyle) return 16;
    const fs = parseFloat(window.getComputedStyle(document.documentElement).fontSize);
    return Number.isFinite(fs) && fs > 0 ? fs : 16;
  }

  function currentColWidthPx() {
    const rootFs = getRootFontSizePx();
    return (ZOOM_COL_REM[state.zoom] || 7.5) * rootFs;
  }

  function currentRowHeadPx() {
    const rootFs = getRootFontSizePx();
    const narrow = window.matchMedia && window.matchMedia('(max-width: 47.99rem)').matches;
    return (narrow ? 8.5 : 12.5) * rootFs;
  }

  function computeColumnWindow(totalCols, rowCount, scrollLeft, viewportW, colW, rowHeadW) {
    const safeColW = Math.max(24, colW);
    const safeVpW = Math.max(safeColW * 2, viewportW || 1024);
    const visibleSpan = Math.max(1, Math.ceil(safeVpW / safeColW));
    const effectiveScroll = Math.max(0, scrollLeft - rowHeadW * 0.5);
    const visStart = Math.max(0, Math.floor(effectiveScroll / safeColW));
    const visEnd = Math.min(totalCols - 1, visStart + visibleSpan);

    // Keep total DOM elements inside `#gb-grid` well under 2500 (1-viewport overscan capped by budget).
    const nodesPerColEstimate = Math.max(8, 2 + rowCount * 4);
    const maxColsForBudget = Math.max(visibleSpan + 4, Math.floor((MAX_GRID_DOM_NODES - 120) / nodesPerColEstimate));
    const maxOverscan = Math.max(2, Math.floor((maxColsForBudget - visibleSpan) / 2));
    const overscan = Math.min(visibleSpan, maxOverscan);

    const start = Math.max(0, visStart - overscan);
    const end = Math.min(totalCols - 1, visEnd + overscan);
    return { start, end };
  }

  // ── Zone 3A: Lanes 2D Grid (`role="grid"`, zero SVG descendants) ───────────
  function renderActiveView() {
    mountViewHost(state.view);
    const model = state.model;
    const hasData =
      state.view === 'classic'
        ? Boolean(state.activeFrame && Array.isArray(state.activeFrame.nodes) && state.activeFrame.nodes.length > 0)
        : Boolean(model && model.ok && (model.events.length > 0 || model.agents.length > 0));
    dom.empty.hidden = hasData;

    const expandedSig = Array.from(state.expandedRuns).sort().join(',');
    const nextSig = [
      state.view,
      state.zoom,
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

    if (state.view === 'classic') {
      if (C && typeof C.render === 'function') {
        C.render(state.activeFrame, state.selectedIds);
      }
      return;
    }

    if (state.view === 'list') {
      dom.list.hidden = !hasData;
      if (hasData) renderListView(model);
      else dom.list.replaceChildren();
      return;
    }

    dom.gridScroll.hidden = !hasData;
    if (hasData) renderLanesGrid(model);
    else dom.grid.replaceChildren();
  }

  function renderLanesGrid(model, opts) {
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

    // Pre-bucket every row's entries by column index and build full navigation index.
    const rowBuckets = [];
    const keyToPos = new Map();
    const rowKeys = [];
    const allKeys = [];
    let firstLaneLastKey = null;

    for (let ri = 0; ri < rows.length; ri += 1) {
      const row = rows[ri];
      const byCol = new Map();
      const thisRowKeys = [];

      for (const item of row.items) {
        if (item.kind === 'run') {
          if (!item.expanded) {
            const cIdx = axis.colByTick[String(item.firstTick)];
            const colIdx = cIdx !== undefined ? cIdx : 0;
            if (!byCol.has(colIdx)) byCol.set(colIdx, []);
            byCol.get(colIdx).push(item);
            const k = 'run:' + item.runId;
            keyToPos.set(k, { rowIdx: ri, colIdx });
            thisRowKeys.push({ key: k, colIdx });
            allKeys.push({ key: k, rowIdx: ri, colIdx });
            if (ri === 0) firstLaneLastKey = k;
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
              const k = 'ev:' + mem.id;
              keyToPos.set(k, { rowIdx: ri, colIdx });
              thisRowKeys.push({ key: k, colIdx });
              allKeys.push({ key: k, rowIdx: ri, colIdx });
              if (ri === 0) firstLaneLastKey = k;
            }
          }
        } else {
          const ev = item.event;
          const cIdx = axis.colByTick[String(ev.tick)];
          const colIdx = cIdx !== undefined ? cIdx : 0;
          if (!byCol.has(colIdx)) byCol.set(colIdx, []);
          byCol.get(colIdx).push(item);
          const k = 'ev:' + ev.id;
          keyToPos.set(k, { rowIdx: ri, colIdx });
          thisRowKeys.push({ key: k, colIdx });
          allKeys.push({ key: k, rowIdx: ri, colIdx });
          if (ri === 0) firstLaneLastKey = k;
        }
      }
      thisRowKeys.sort((a, b) => a.colIdx - b.colIdx);
      rowBuckets.push(byCol);
      rowKeys.push(thisRowKeys);
    }

    const compactEmpty = columns.length > 100;
    const estimatedFullNodes = compactEmpty
      ? 2 + columns.length * 2 + rows.length * 2 + model.events.length * 4
      : 2 + columns.length * (2 + rows.length) + model.events.length * 3;
    const useWindow =
      model.events.length > WINDOW_CELL_THRESHOLD ||
      (columns.length > WINDOW_COL_THRESHOLD && estimatedFullNodes > MAX_GRID_DOM_NODES);

    // Read phase (before DOM writes) for scroll window & focus preservation.
    const prevActive = document.activeElement;
    const preserveFocusKey =
      (opts && opts.forceFocusKey) ||
      (prevActive && dom.grid.contains(prevActive) ? prevActive.dataset.focusKey || null : null);
    const colW = currentColWidthPx();
    const rowHeadW = currentRowHeadPx();
    const vpW = dom.gridScroll.clientWidth || window.innerWidth || 1024;
    const totalGridWidthPx = rowHeadW + columns.length * colW;
    const effectiveScrollLeft = !state.initialScrollDone
      ? Math.max(0, totalGridWidthPx - vpW)
      : dom.gridScroll.scrollLeft;

    let winStart = 0;
    let winEnd = Math.max(0, columns.length - 1);
    const mountedCols = new Set();

    if (useWindow && columns.length > 0) {
      const win = computeColumnWindow(columns.length, rows.length, effectiveScrollLeft, vpW, colW, rowHeadW);
      winStart = win.start;
      winEnd = win.end;
      for (let ci = winStart; ci <= winEnd; ci += 1) mountedCols.add(ci);

      // Always pin focused cell, selected cell, and viewing column.
      const focusTarget = preserveFocusKey || state.focusedKey || firstLaneLastKey;
      if (focusTarget && keyToPos.has(focusTarget)) {
        mountedCols.add(keyToPos.get(focusTarget).colIdx);
      }
      if (state.selectedKey && keyToPos.has(state.selectedKey)) {
        mountedCols.add(keyToPos.get(state.selectedKey).colIdx);
      }
      if (state.mode === 'historical' && columns.length > 0) {
        mountedCols.add(columns.length - 1);
      }
    } else {
      for (let ci = 0; ci < columns.length; ci += 1) mountedCols.add(ci);
    }

    const sortedCols = Array.from(mountedCols).sort((a, b) => a - b);

    gridNavIndex = {
      useWindow,
      columnsCount: columns.length,
      rowCount: rows.length,
      colWidthPx: colW,
      rowHeadPx: rowHeadW,
      winStart,
      winEnd,
      keyToPos,
      rowKeys,
      allKeys,
    };

    // Write phase.
    dom.grid.replaceChildren();
    dom.grid.setAttribute('data-zoom', state.zoom);
    dom.grid.setAttribute('aria-rowcount', String(rows.length + 1));
    dom.grid.setAttribute('aria-colcount', String(columns.length + 1));
    dom.grid.style.setProperty('--cols', String(Math.max(1, columns.length)));

    const frag = document.createDocumentFragment();

    // Header row (`aria-rowindex="1"`).
    const headRow = document.createElement('div');
    headRow.className = 'gb-grid-row gb-grid-head-row';
    headRow.setAttribute('role', 'row');
    headRow.setAttribute('aria-rowindex', '1');

    const corner = document.createElement('div');
    corner.className = 'gb-grid-corner';
    corner.setAttribute('role', 'columnheader');
    corner.setAttribute('aria-colindex', '1');
    corner.style.gridColumnStart = '1';
    corner.style.gridRowStart = '1';
    corner.textContent = 'Lane';
    headRow.appendChild(corner);

    for (let si = 0; si < sortedCols.length; si += 1) {
      const ci = sortedCols[si];
      const col = columns[ci];
      const th = document.createElement('div');
      th.className = 'gb-colhead';
      if (col.isMilestone) th.classList.add('is-milestone');
      if (col.isNow) th.classList.add('is-now');
      if (col.isViewing) th.classList.add('is-viewing');
      th.setAttribute('role', 'columnheader');
      th.setAttribute('aria-colindex', String(ci + 2));
      th.dataset.colIdx = String(ci);
      th.style.gridColumnStart = String(ci + 2);
      th.style.gridRowStart = '1';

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
    frag.appendChild(headRow);

    // Data rows (`aria-rowindex = 2 .. rows.length + 1`).
    const allButtons = [];
    const showDetailLine = state.zoom === 'detail';

    for (let ri = 0; ri < rows.length; ri += 1) {
      const row = rows[ri];
      const byCol = rowBuckets[ri];
      const rowEl = document.createElement('div');
      rowEl.className = 'gb-grid-row';
      rowEl.dataset.rowIdx = String(ri);
      rowEl.setAttribute('role', 'row');
      rowEl.setAttribute('aria-rowindex', String(ri + 2));

      const rh = document.createElement('div');
      rh.className = 'gb-rowhead';
      rh.setAttribute('role', 'rowheader');
      rh.setAttribute('aria-colindex', '1');
      rh.style.gridColumnStart = '1';
      rh.style.gridRowStart = String(ri + 2);
      rh.textContent = row.headerText;
      rowEl.appendChild(rh);

      const ghost =
        row.agentId != null && axis.prunedGhosts ? axis.prunedGhosts[String(row.agentId)] : null;

      for (let si = 0; si < sortedCols.length; si += 1) {
        const ci = sortedCols[si];
        const entries = byCol.get(ci) || [];
        const hasGhost = Boolean(ghost && ghost.columnIndex === ci);
        if (compactEmpty && entries.length === 0 && !hasGhost && !columns[ci].isViewing && !columns[ci].isNow) {
          continue;
        }
        const cell = document.createElement('div');
        cell.className = 'gb-gridcell';
        if (columns[ci].isViewing) cell.classList.add('is-viewing');
        if (columns[ci].isNow) cell.classList.add('is-now');
        cell.setAttribute('role', 'gridcell');
        cell.setAttribute('aria-colindex', String(ci + 2));
        cell.style.gridColumnStart = String(ci + 2);
        cell.style.gridRowStart = String(ri + 2);

        if (hasGhost) {
          const gSpan = document.createElement('span');
          gSpan.className = 'gb-pruned-ghost';
          gSpan.textContent = ghost.text;
          cell.appendChild(gSpan);
        }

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

            if (showDetailLine) {
              const detSpan = document.createElement('span');
              detSpan.className = 'gb-node-detail';
              const seqVal = typeof ev.memSeq === 'number' ? ev.memSeq : 0;
              const tickVal = typeof ev.tick === 'number' ? ev.tick : 0;
              detSpan.textContent = '#' + seqVal + ' · t' + tickVal;
              btn.appendChild(detSpan);
            }

            btn.addEventListener('click', () => {
              selectEvent(ev, true);
            });
            cell.appendChild(btn);
            allButtons.push(btn);
          }
        }
        rowEl.appendChild(cell);
      }
      frag.appendChild(rowEl);
    }

    dom.grid.appendChild(frag);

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

  // Read-then-write scroll handler to update horizontal render window on large sessions.
  let scrollRafPending = false;
  dom.gridScroll.addEventListener(
    'scroll',
    () => {
      if (!gridNavIndex.useWindow || state.view !== 'lanes' || scrollRafPending) return;
      scrollRafPending = true;
      requestAnimationFrame(() => {
        scrollRafPending = false;
        if (!gridNavIndex.useWindow || state.view !== 'lanes' || !state.model || !state.model.ok) return;
        const sl = dom.gridScroll.scrollLeft;
        const vw = dom.gridScroll.clientWidth || window.innerWidth || 1024;
        const nextWin = computeColumnWindow(
          gridNavIndex.columnsCount,
          gridNavIndex.rowCount,
          sl,
          vw,
          gridNavIndex.colWidthPx,
          gridNavIndex.rowHeadPx
        );
        if (nextWin.start !== gridNavIndex.winStart || nextWin.end !== gridNavIndex.winEnd) {
          renderLanesGrid(state.model);
        }
      });
    },
    { passive: true }
  );

  function toggleRunExpansion(run, triggerBtn) {
    const runId = run.runId;
    const beforeRect = triggerBtn ? triggerBtn.getBoundingClientRect() : null;
    // In Z1 Overview all runs stay collapsed; clicking a run promotes to Z2 Runs so it can open.
    if (state.zoom === 'overview') {
      state.zoom = 'runs';
      writeZoomPref('runs');
      sig.header = '';
    }
    const expanding = !state.expandedRuns.has(runId);

    if (expanding) {
      state.expandedRuns.add(runId);
      const firstEv = run.members[0];
      state.selectedKey = 'run:' + runId;
      state.selectedIds = firstEv ? firstEv.ids.slice() : [];
      state.selectedTitle = run.label;
      state.selectedStale = false;
      sig.view = '';
      renderHeader();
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

  // ── Semantic Zoom (`add-graph-zoom-levels`) ────────────────────────────────
  function setZoomLevel(nextZoom, anchorOpts) {
    if (!ZOOM_LEVELS.includes(nextZoom) || nextZoom === state.zoom) return;
    const prevColW = currentColWidthPx();
    const rowHeadW = currentRowHeadPx();
    const scRect = dom.gridScroll.getBoundingClientRect();

    let anchorElKey = null;
    let anchorBeforeLeft = null;
    let pointerColFrac = null;
    let pointerClientX = null;

    if (state.view === 'lanes' && dom.gridScroll.isConnected) {
      if (anchorOpts && typeof anchorOpts.clientX === 'number') {
        pointerClientX = anchorOpts.clientX;
        const contentX = dom.gridScroll.scrollLeft + (pointerClientX - scRect.left) - rowHeadW;
        pointerColFrac = Math.max(0, contentX / Math.max(1, prevColW));
      } else {
        const focusEl =
          (document.activeElement && dom.grid.contains(document.activeElement) && document.activeElement.dataset.focusKey
            ? document.activeElement
            : null) ||
          (state.focusedKey
            ? dom.grid.querySelector('[data-focus-key="' + CSS.escape(state.focusedKey) + '"]')
            : null) ||
          (state.selectedKey
            ? dom.grid.querySelector('[data-focus-key="' + CSS.escape(state.selectedKey) + '"]')
            : null);
        if (focusEl) {
          anchorElKey = focusEl.dataset.focusKey;
          anchorBeforeLeft = focusEl.getBoundingClientRect().left;
        }
      }
    }

    state.zoom = nextZoom;
    writeZoomPref(nextZoom);
    sig.header = '';
    sig.view = '';
    renderHeader();
    renderActiveView();

    if (state.view === 'lanes' && dom.gridScroll.isConnected) {
      const newColW = currentColWidthPx();
      if (anchorElKey && anchorBeforeLeft != null) {
        const afterEl = dom.grid.querySelector('[data-focus-key="' + CSS.escape(anchorElKey) + '"]');
        if (afterEl) {
          const afterLeft = afterEl.getBoundingClientRect().left;
          const dx = afterLeft - anchorBeforeLeft;
          if (Math.abs(dx) > 0.5) {
            dom.gridScroll.scrollLeft = Math.max(0, dom.gridScroll.scrollLeft + dx);
          }
        }
      } else if (pointerColFrac != null && pointerClientX != null) {
        const targetScroll = pointerColFrac * newColW + rowHeadW - (pointerClientX - scRect.left);
        dom.gridScroll.scrollLeft = Math.max(0, targetScroll);
      }
    }

    announce('Zoom: ' + ZOOM_LABELS[nextZoom]);
  }

  function stepZoom(delta, anchorOpts) {
    if (state.view !== 'lanes') return;
    const idx = ZOOM_LEVELS.indexOf(state.zoom);
    const nextIdx = Math.max(0, Math.min(ZOOM_LEVELS.length - 1, idx + delta));
    if (nextIdx !== idx) {
      setZoomLevel(ZOOM_LEVELS[nextIdx], anchorOpts);
    }
  }

  if (dom.zoomIn) dom.zoomIn.addEventListener('click', () => stepZoom(1));
  if (dom.zoomOut) dom.zoomOut.addEventListener('click', () => stepZoom(-1));

  // Ctrl/Cmd+wheel zoom in Lanes (240 accumulated units per step); plain wheel scrolls natively.
  let wheelZoomAccum = 0;
  dom.gridScroll.addEventListener(
    'wheel',
    (e) => {
      if (state.view !== 'lanes') return;
      if (!(e.ctrlKey || e.metaKey)) return;
      e.preventDefault();
      const unitDelta = e.deltaMode === 1 ? e.deltaY * 16 : e.deltaY;
      wheelZoomAccum += unitDelta;
      while (Math.abs(wheelZoomAccum) >= 240) {
        if (wheelZoomAccum < 0) {
          wheelZoomAccum += 240;
          stepZoom(1, { clientX: e.clientX });
        } else {
          wheelZoomAccum -= 240;
          stepZoom(-1, { clientX: e.clientX });
        }
      }
    },
    { passive: false }
  );

  // Two-pointer pinch zoom in Lanes (240 accumulated units per step).
  const pinchPointers = new Map();
  let pinchPrevDist = null;
  let pinchAccum = 0;

  dom.gridScroll.addEventListener('pointerdown', (e) => {
    if (state.view !== 'lanes') return;
    pinchPointers.set(e.pointerId, { x: e.clientX, y: e.clientY });
    if (pinchPointers.size === 2) {
      const pts = Array.from(pinchPointers.values());
      pinchPrevDist = Math.hypot(pts[0].x - pts[1].x, pts[0].y - pts[1].y);
      pinchAccum = 0;
    }
  });

  dom.gridScroll.addEventListener('pointermove', (e) => {
    if (state.view !== 'lanes' || !pinchPointers.has(e.pointerId)) return;
    pinchPointers.set(e.pointerId, { x: e.clientX, y: e.clientY });
    if (pinchPointers.size === 2 && pinchPrevDist != null) {
      const pts = Array.from(pinchPointers.values());
      const dist = Math.hypot(pts[0].x - pts[1].x, pts[0].y - pts[1].y);
      const midX = (pts[0].x + pts[1].x) / 2;
      pinchAccum += dist - pinchPrevDist;
      pinchPrevDist = dist;
      while (Math.abs(pinchAccum) >= 240) {
        if (pinchAccum > 0) {
          pinchAccum -= 240;
          stepZoom(1, { clientX: midX });
        } else {
          pinchAccum += 240;
          stepZoom(-1, { clientX: midX });
        }
      }
    }
  });

  function clearPinchPointer(e) {
    pinchPointers.delete(e.pointerId);
    if (pinchPointers.size < 2) {
      pinchPrevDist = null;
      pinchAccum = 0;
    }
  }
  dom.gridScroll.addEventListener('pointerup', clearPinchPointer);
  dom.gridScroll.addEventListener('pointercancel', clearPinchPointer);

  // ── Zone 3B: Linear List View (`<section>`/`<h3>`/`<ol>`, render window) ──
  const LIST_WINDOW_THRESHOLD = 200;
  const LIST_WINDOW_RADIUS = 80;

  function renderListView(model) {
    const rows = buildVisibleRows(model, 'runs');
    const prevActive = document.activeElement;
    const preserveFocusKey =
      prevActive && dom.list.contains(prevActive) ? prevActive.dataset.focusKey || null : null;

    dom.list.replaceChildren();

    let totalItems = 0;
    for (const row of rows) totalItems += row.items.length;
    const useWindow = totalItems > LIST_WINDOW_THRESHOLD;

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
          }

          details.appendChild(summary);
          details.appendChild(innerOl);
          li.appendChild(details);
          if (ri === 0) firstLaneLastKey = runKeyStr;
        } else {
          const btn = buildListItemButton(item.event, null);
          li.appendChild(btn);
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

  // ── Keyboard models (`keyboard.md` for Grid and List, window-aware) ────────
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

  function focusGridKey(targetKey) {
    if (!targetKey) return false;
    let el = dom.grid.querySelector('[data-focus-key="' + CSS.escape(targetKey) + '"]');
    if (!el && gridNavIndex.keyToPos.has(targetKey) && state.model && state.model.ok) {
      const pos = gridNavIndex.keyToPos.get(targetKey);
      const targetScroll = Math.max(
        0,
        pos.colIdx * gridNavIndex.colWidthPx - Math.floor((dom.gridScroll.clientWidth || 800) * 0.35)
      );
      dom.gridScroll.scrollLeft = targetScroll;
      state.focusedKey = targetKey;
      renderLanesGrid(state.model, { forceFocusKey: targetKey });
      el = dom.grid.querySelector('[data-focus-key="' + CSS.escape(targetKey) + '"]');
    }
    if (!el) return false;
    setRovingFocus(dom.grid, el);
    el.focus();
    el.scrollIntoView({ block: 'nearest', inline: 'nearest' });
    return true;
  }

  function focusItemByKey(key) {
    if (state.view === 'classic') {
      const svg = document.getElementById('gb-svg');
      if (svg) svg.focus();
      return Boolean(svg);
    }
    if (state.view === 'lanes') return focusGridKey(key);
    const el = dom.list.querySelector('[data-focus-key="' + CSS.escape(key) + '"]');
    if (!el) return false;
    setRovingFocus(dom.list, el);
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

    const curKey = current.dataset.focusKey || '';
    const curRow = Number(current.dataset.rowIdx);
    const fullRow = gridNavIndex.rowKeys[curRow] || [];
    const fullRowPos = fullRow.findIndex((it) => it.key === curKey);

    // Handle full-model horizontal jumps even when the destination column is outside the render window.
    if (e.key === 'Home') {
      const destEntry = isCtrlHomeEnd ? gridNavIndex.allKeys[0] : fullRow[0];
      if (destEntry) {
        e.preventDefault();
        focusGridKey(destEntry.key);
      }
      return;
    }
    if (e.key === 'End') {
      const destEntry = isCtrlHomeEnd
        ? gridNavIndex.allKeys[gridNavIndex.allKeys.length - 1]
        : fullRow[fullRow.length - 1];
      if (destEntry) {
        e.preventDefault();
        focusGridKey(destEntry.key);
      }
      return;
    }
    if (e.key === 'ArrowRight' && fullRowPos >= 0 && fullRowPos + 1 < fullRow.length) {
      e.preventDefault();
      focusGridKey(fullRow[fullRowPos + 1].key);
      return;
    }
    if (e.key === 'ArrowLeft' && fullRowPos > 0) {
      e.preventDefault();
      focusGridKey(fullRow[fullRowPos - 1].key);
      return;
    }

    const candidates = Array.from(dom.grid.querySelectorAll('.gb-node')).filter(isElVisible);
    if (!candidates.length) return;
    const sameRow = candidates.filter((c) => Number(c.dataset.rowIdx) === curRow);
    let dest = null;

    if (e.key === 'ArrowDown' || e.key === 'ArrowUp') {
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
      const rows = buildVisibleRows(state.model, 'runs');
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

    if (state.selectedKey && state.view !== 'classic') {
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
      dom.slider.max = String(ticks.length);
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

  // ── View Switcher (`add-graph-view-switcher`: Lanes / List / Classic) ──────
  function switchView(nextView) {
    if (!VALID_GRAPH_VIEWS.has(nextView)) return;
    if (state.view === nextView) return;
    if (dom.inspSheet && dom.inspSheet.open) {
      dom.inspSheet.close();
      dom.stage.inert = false;
    }
    state.view = nextView;
    writeGraphViewPref(nextView);
    mountViewHost(nextView);
    sig.header = '';
    sig.shelf = '';
    sig.view = '';
    renderHeader();
    renderShelf();
    renderActiveView();

    if (nextView === 'classic') {
      const svg = document.getElementById('gb-svg');
      if (svg) svg.focus();
      announce('Classic view');
    } else if (nextView === 'list') {
      const key = state.selectedKey || state.focusedKey;
      if (!key || !focusItemByKey(key)) {
        const first = dom.list.querySelector('[tabindex="0"]');
        if (first) first.focus();
      }
      announce('List view');
    } else {
      const key = state.selectedKey || state.focusedKey;
      if (!key || !focusItemByKey(key)) {
        const first = dom.grid.querySelector('[tabindex="0"]');
        if (first) first.focus();
      }
      announce('Lanes view');
    }
  }

  if (dom.viewLanes) dom.viewLanes.addEventListener('click', () => switchView('lanes'));
  if (dom.viewList) dom.viewList.addEventListener('click', () => switchView('list'));
  if (dom.viewClassic) dom.viewClassic.addEventListener('click', () => switchView('classic'));

  // ── Incoming live topology & milestones handling + sliced long rebuilds ────
  function yieldToBrowser() {
    if (typeof scheduler !== 'undefined' && typeof scheduler.yield === 'function') {
      return scheduler.yield();
    }
    return new Promise((resolve) => setTimeout(resolve, 0));
  }

  let rebuildSeq = 0;

  async function applyLiveTopologyFrameSliced(frame) {
    const mySeq = ++rebuildSeq;
    if (dom.grid) dom.grid.setAttribute('aria-busy', 'true');
    try {
      await yieldToBrowser();
      if (mySeq !== rebuildSeq) return;
      applyLiveTopologyFrame(frame);
      await yieldToBrowser();
    } finally {
      if (mySeq === rebuildSeq && dom.grid) {
        dom.grid.setAttribute('aria-busy', 'false');
      }
    }
  }

  function applyLiveTopologyFrame(frame) {
    const t0 = typeof performance !== 'undefined' ? performance.now() : 0;
    if (typeof performance !== 'undefined' && performance.mark) {
      performance.mark('onyx:applyFrame:start');
    }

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

    if (typeof performance !== 'undefined' && performance.mark && performance.measure) {
      performance.mark('onyx:applyFrame:end');
      try {
        performance.measure('onyx:applyFrame', 'onyx:applyFrame:start', 'onyx:applyFrame:end');
      } catch (_) {}
    }

    const elapsed = typeof performance !== 'undefined' ? performance.now() - t0 : 0;
    if (elapsed > 50 && dom.grid) {
      dom.grid.setAttribute('aria-busy', 'true');
      yieldToBrowser().then(() => {
        renderAll();
        if (dom.grid) dom.grid.setAttribute('aria-busy', 'false');
      });
    } else {
      scheduleRender();
    }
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

  // ── Hardened SSE Stream (`update-graph-sse-reconnect`) ─────────────────────
  const LIVENESS_TIMEOUT_MS = 45000;
  const BACKOFF_STEPS_MS = [1000, 2000, 4000, 8000, 16000, 30000];
  const FAST_FAIL_WINDOW_MS = 2000;
  const FAST_FAIL_CAP_COUNT = 3;

  const streamState = {
    es: null,
    livenessTimer: null,
    reconnectTimer: null,
    backoffIndex: 0,
    openedAt: 0,
    fastFailCount: 0,
    probeInFlight: false,
    lastData: '',
    pendingRaw: null,
    pendingRaf: false,
    milestonesReceived: false,
    milestonesFallbackSent: false,
    appliedCount: 0,
    receivedCount: 0,
  };

  function computeBackoffDelayMs(index, randFn) {
    const base = BACKOFF_STEPS_MS[Math.min(index, BACKOFF_STEPS_MS.length - 1)];
    const r = typeof randFn === 'function' ? randFn() : Math.random();
    const factor = 0.8 + r * 0.4; // ±20% jitter
    return Math.round(base * factor);
  }

  function clearStreamTimers() {
    if (streamState.livenessTimer) {
      clearTimeout(streamState.livenessTimer);
      streamState.livenessTimer = null;
    }
    if (streamState.reconnectTimer) {
      clearTimeout(streamState.reconnectTimer);
      streamState.reconnectTimer = null;
    }
  }

  function armDeadline() {
    if (streamState.livenessTimer) {
      clearTimeout(streamState.livenessTimer);
    }
    streamState.livenessTimer = setTimeout(() => {
      streamState.livenessTimer = null;
      if (streamState.es) {
        closeStream();
        scheduleReconnect('liveness_timeout');
      }
    }, LIVENESS_TIMEOUT_MS);
  }

  function startOutageAnnouncementTimer() {
    if (!announceState.dropTimer && !announceState.announcedDrop) {
      announceState.dropTimer = setTimeout(() => {
        announceState.dropTimer = null;
        if (!state.connected && !state.authLocked) {
          announceState.announcedDrop = true;
          announce('Graph stream lost — retrying.');
        }
      }, 30000);
    }
  }

  function clearOutageAnnouncementTimer(announceRecovery) {
    if (announceState.dropTimer) {
      clearTimeout(announceState.dropTimer);
      announceState.dropTimer = null;
    }
    if (announceRecovery && announceState.announcedDrop) {
      announceState.announcedDrop = false;
      announce('Graph stream restored.');
    }
  }

  async function probeStreamFailure() {
    if (streamState.probeInFlight) return;
    streamState.probeInFlight = true;
    try {
      const res = await fetch('/api/v1/graph/milestones', { credentials: 'same-origin' });
      if (res.status === 401) {
        state.authLocked = true;
        state.connected = false;
        state.streamBanner = {
          kind: 'auth',
          text: 'Session locked — open the chat to sign in',
        };
        closeStream();
        clearOutageAnnouncementTimer(false);
        sig.header = '';
        scheduleRender();
        return;
      }
      if (res.ok && streamState.fastFailCount >= FAST_FAIL_CAP_COUNT) {
        state.streamBanner = {
          kind: 'cap',
          text: 'Too many graph tabs open (max 4)',
        };
        sig.header = '';
        scheduleRender();
      }
    } catch (_) {
      // Network offline; keep exponential backoff running.
    } finally {
      streamState.probeInFlight = false;
    }
  }

  function scheduleReconnect() {
    if (state.authLocked || document.hidden) return;
    if (streamState.reconnectTimer) return;
    const delay = computeBackoffDelayMs(streamState.backoffIndex);
    streamState.backoffIndex = Math.min(streamState.backoffIndex + 1, BACKOFF_STEPS_MS.length - 1);
    streamState.reconnectTimer = setTimeout(() => {
      streamState.reconnectTimer = null;
      if (!state.authLocked && !document.hidden) openStream();
    }, delay);
  }

  function ingestTopologyRaw(raw) {
    streamState.receivedCount += 1;
    if (!raw || raw === streamState.lastData) return;
    streamState.lastData = raw;
    streamState.pendingRaw = raw;
    if (streamState.pendingRaf) return;
    streamState.pendingRaf = true;
    requestAnimationFrame(() => {
      streamState.pendingRaf = false;
      const latest = streamState.pendingRaw;
      streamState.pendingRaw = null;
      if (!latest) return;
      try {
        const parsed = JSON.parse(latest);
        streamState.appliedCount += 1;
        applyLiveTopologyFrame(parsed);
        if (!streamState.milestonesReceived && !streamState.milestonesFallbackSent) {
          streamState.milestonesFallbackSent = true;
          if (!window.__ONYX_GRAPH_NO_AUTO_CONNECT) {
            fetchMilestonesFallback();
          }
        }
      } catch (_) {}
    });
  }

  function openStream() {
    if (state.authLocked || document.hidden) return;
    closeStream();
    streamState.openedAt = Date.now();
    const es = new EventSource('/api/v1/graph/events');
    streamState.es = es;
    armDeadline();

    es.onopen = () => {
      if (streamState.es !== es) return;
      state.connected = true;
      if (state.streamBanner && state.streamBanner.kind === 'cap') {
        state.streamBanner = null;
      }
      streamState.backoffIndex = 0;
      armDeadline();
      clearOutageAnnouncementTimer(true);
      sig.header = '';
      scheduleRender();
    };

    es.onerror = () => {
      if (streamState.es !== es) return;
      const livedMs = Date.now() - streamState.openedAt;
      if (livedMs < FAST_FAIL_WINDOW_MS) {
        streamState.fastFailCount += 1;
      } else {
        streamState.fastFailCount = 0;
      }
      state.connected = false;
      closeStream();
      startOutageAnnouncementTimer();
      sig.header = '';
      scheduleRender();
      probeStreamFailure().then(() => {
        if (!state.authLocked) scheduleReconnect();
      });
    };

    es.addEventListener('topology', (ev) => {
      if (streamState.es !== es) return;
      streamState.fastFailCount = 0;
      streamState.backoffIndex = 0;
      armDeadline();
      ingestTopologyRaw(ev.data);
    });

    es.addEventListener('milestones', (ev) => {
      if (streamState.es !== es || !ev.data) return;
      streamState.milestonesReceived = true;
      armDeadline();
      try {
        applyMilestonesPayload(JSON.parse(ev.data));
      } catch (_) {}
    });

    es.addEventListener('ping', () => {
      if (streamState.es !== es) return;
      streamState.fastFailCount = 0;
      armDeadline();
    });
  }

  function closeStream() {
    clearStreamTimers();
    if (streamState.es) {
      streamState.es.close();
      streamState.es = null;
    }
  }

  window.addEventListener('pagehide', closeStream);
  document.addEventListener('visibilitychange', () => {
    if (document.hidden) {
      closeStream();
    } else if (!state.authLocked && !window.__ONYX_GRAPH_NO_AUTO_CONNECT) {
      streamState.backoffIndex = 0;
      openStream();
    }
  });
  window.addEventListener('online', () => {
    if (!state.authLocked && !document.hidden && !window.__ONYX_GRAPH_NO_AUTO_CONNECT) {
      streamState.backoffIndex = 0;
      openStream();
    }
  });
  window.addEventListener('offline', () => {
    state.connected = false;
    closeStream();
    startOutageAnnouncementTimer();
    sig.header = '';
    scheduleRender();
  });

  // ── Test hook for Level H/C deterministic verification ─────────────────────
  globalThis.OnyxGraphApp = {
    applyFrame: applyLiveTopologyFrame,
    applyLiveTopologyFrame,
    applyLiveTopologyFrameSliced,
    applyMilestonesPayload,
    ingestTopologyRaw,
    computeBackoffDelayMs,
    switchView,
    setZoomLevel,
    flushRender: renderAll,
    getState: () => state,
    getStreamStats: () => ({
      appliedCount: streamState.appliedCount,
      receivedCount: streamState.receivedCount,
      backoffIndex: streamState.backoffIndex,
      fastFailCount: streamState.fastFailCount,
      milestonesReceived: streamState.milestonesReceived,
      milestonesFallbackSent: streamState.milestonesFallbackSent,
    }),
    getGridNavIndex: () => gridNavIndex,
  };

  syncInspectorHost();
  renderAll();
  if (!window.__ONYX_GRAPH_NO_AUTO_CONNECT) {
    openStream();
  }
})();
