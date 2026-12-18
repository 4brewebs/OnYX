// openOnyx Web UI Client — 100% DOM-safe (createElement + textContent only)
// Compatible with strict CSP `script-src 'self'; require-trusted-types-for 'script'`.

(() => {
  'use strict';

  const SLASH_HINTS = [
    { key: '/cancel', desc: 'Stop active subagent or interrupt current turn' },
    { key: '/cancel all', desc: 'Interrupt both subagents and root turn' },
    { key: '/subagents', desc: 'List background worktree subagent jobs' },
    { key: '/spawn', desc: 'Launch background subagent without a root turn (`[--driver <id>] <task>`)' },
    { key: '/merge', desc: '3-way merge finished async subagent (`<job_id>`)' },
    { key: '/discard', desc: 'Cancel & discard async subagent worktree (`<job_id>`)' },
    { key: '/mode plan', desc: 'Switch to read-only PLAN mode' },
    { key: '/mode build', desc: 'Switch to BUILD mode (edits enabled)' },
    { key: '/profile', desc: 'List LLM profiles or switch to a registered one (`<id>`)' },
    { key: '/provider openai', desc: 'Hot-swap LLM provider (`gemini|openai|anthropic`)' },
    { key: '/model <name>', desc: 'Change the LLM model of the active target' },
    { key: '/effort high', desc: 'Set LLM reasoning effort (`auto|low|medium|high`)' },
    { key: '/harness', desc: 'Show current harness mode and guided phase' },
    { key: '/harness guided', desc: 'Switch harness mode (`guided|classic|free`) at next turn boundary' },
    { key: '/undo', desc: 'Revert latest reversible Git checkpoint' },
    { key: '/compact', desc: 'Compact older turns into verified summary' },
    { key: '/fork', desc: 'Branch snapshots into sibling folder' },
    { key: '/rewind', desc: 'List milestones or jump to <tick>' },
    { key: '/time', desc: 'TimeFreeze: pause here (freeze) or resume at present' },
    { key: '/go', desc: 'Return to present tick and resume (unfreeze)' },
    { key: '/step', desc: 'Advance one deterministic tick without LLM (`/step 1`)' },
    { key: '/step-llm', desc: 'Advance one LLM turn while frozen' },
    { key: '/read', desc: 'Read a workspace file into context (safe under freeze)' },
    { key: '/inject', desc: 'Stage a memory entry without spending a turn (safe under freeze)' },
    { key: '/graph inspect mem', desc: 'Inspect root memory entries with their seq ids' },
    { key: '/graph drop-mem', desc: 'Drop a root memory entry by seq (`/graph drop-mem <seq>`)' },
    { key: '/graph edit-mem', desc: 'Edit a root memory entry (`/graph edit-mem <seq> <texto>`)' },
    { key: '/graph set-goal', desc: 'Replace the root agent goal (`/graph set-goal <texto>`)' },
    { key: '/services', desc: 'Show sprout.toml services status' },
    { key: '/service start all', desc: 'Start all enabled Sprout services' },
    { key: '/service stop all', desc: 'Stop all running Sprout services' },
    { key: '/trust', desc: 'Approve workspace config and sprout.toml' },
    { key: '/trust status', desc: 'Inspect Workspace Trust blake3 hashes' },
    { key: '/trust revoke', desc: 'Revoke Workspace Trust for this repo' },
    { key: '/new', desc: 'Start a fresh root agent conversation' },
  ];

  const dom = {
    topbar: document.getElementById('topbar'),
    brandOrbitBtn: document.getElementById('brand-orbit-btn'),
    brandLogo: document.getElementById('brand-logo'),
    connPill: document.getElementById('conn-pill'),
    trustPill: document.getElementById('trust-pill'),
    freezeChip: document.getElementById('freeze-chip'),
    ctxChip: document.getElementById('ctx-chip'),
    panelsBtn: document.getElementById('panels-btn'),
    panelsAlerts: document.getElementById('panels-alerts'),
    sessionBtn: document.getElementById('session-btn'),
    sessionMenu: document.getElementById('session-menu'),
    llmConfigBtn: document.getElementById('llm-config-btn'),
    llmConfigValue: document.getElementById('llm-config-value'),
    llmUnconfiguredBanner: document.getElementById('llm-unconfigured-banner'),
    llmSetupOpenBtn: document.getElementById('llm-setup-open-btn'),
    llmModal: document.getElementById('llm-modal'),
    llmModalClose: document.getElementById('llm-modal-close'),
    llmModalCancel: document.getElementById('llm-modal-cancel'),
    llmModalApply: document.getElementById('llm-modal-apply'),
    llmModalSaveProfile: document.getElementById('llm-modal-save-profile'),
    llmProfileList: document.getElementById('llm-profile-list'),
    llmProviderSelect: document.getElementById('llm-provider-select'),
    llmEffortSelect: document.getElementById('llm-effort-select'),
    llmModelInput: document.getElementById('llm-model-input'),
    llmApiBaseInput: document.getElementById('llm-api-base-input'),
    llmApiKeyInput: document.getElementById('llm-api-key-input'),
    llmAllowCustomHost: document.getElementById('llm-allow-custom-host'),
    llmProfileIdInput: document.getElementById('llm-profile-id-input'),
    llmApiKeyEnvInput: document.getElementById('llm-api-key-env-input'),
    llmFetchModels: document.getElementById('llm-fetch-models'),
    llmModelOptions: document.getElementById('llm-model-options'),
    llmEnvReady: document.getElementById('llm-env-ready'),
    llmPresetNotes: document.getElementById('llm-preset-notes'),
    llmModalStatus: document.getElementById('llm-modal-status'),
    modeBtn: document.getElementById('mode-btn'),
    sandboxPill: document.getElementById('sandbox-pill'),
    agentsBtn: document.getElementById('agents-btn'),
    agentsLabel: document.getElementById('agents-label'),
    agentsMeta: document.getElementById('agents-meta'),
    tickPill: document.getElementById('tick-pill'),
    tickValue: document.getElementById('tick-value'),
    // `SDD-07` Fase 4A: Time Debugger bar (TimeFreeze) + diálogo de edición de memoria.
    timeDebugBar: document.getElementById('time-debug-bar'),
    tdbStatus: document.getElementById('tdb-status'),
    tdbPrev: document.getElementById('tdb-prev'),
    tdbSlider: document.getElementById('tdb-slider'),
    tdbNext: document.getElementById('tdb-next'),
    tdbFreeze: document.getElementById('tdb-freeze'),
    tdbStep: document.getElementById('tdb-step'),
    tdbStepLlm: document.getElementById('tdb-step-llm'),
    tdbResume: document.getElementById('tdb-resume'),
    tdbRevertWarn: document.getElementById('tdb-revert-warn'),
    tdbError: document.getElementById('tdb-error'),
    tdbBench: document.getElementById('tdb-bench'),
    tdbBenchHint: document.getElementById('tdb-bench-hint'),
    tdbBenchCopy: document.getElementById('tdb-bench-copy'),
    tdbNongoalPanel: document.getElementById('tdb-nongoal-panel'),
    editMemDialog: document.getElementById('edit-mem-dialog'),
    editMemSeq: document.getElementById('edit-mem-seq'),
    editMemInput: document.getElementById('edit-mem-input'),
    editMemError: document.getElementById('edit-mem-error'),
    editMemCancel: document.getElementById('edit-mem-cancel'),
    editMemSave: document.getElementById('edit-mem-save'),
    editMemClose: document.getElementById('edit-mem-close'),
    vaultRow: document.getElementById('vault-row'),
    vaultPill: document.getElementById('vault-pill'),
    ctxBarFill: document.getElementById('ctx-bar-fill'),
    ctxLabel: document.getElementById('ctx-label'),
    themeBtn: document.getElementById('theme-btn'),
    openGraphBtn: document.getElementById('open-graph-btn'),
    logoutBtn: document.getElementById('logout-btn'),
    workspaceShell: document.getElementById('workspace-shell'),
    agentEmblemWrap: document.getElementById('agent-emblem-wrap'),
    agentEmblem: document.getElementById('agent-emblem'),
    agentBusyProgress: document.getElementById('agent-busy-progress'),
    agentBannerName: document.getElementById('agent-banner-name'),
    agentBannerGoal: document.getElementById('agent-banner-goal'),
    stopBtn: document.getElementById('stop-btn'),
    chatActionsBtn: document.getElementById('chat-actions-btn'),
    chatActions: document.getElementById('chat-actions'),
    traceModeBtn: document.getElementById('trace-mode-btn'),
    quickUndoBtn: document.getElementById('quick-undo-btn'),
    quickCompactBtn: document.getElementById('quick-compact-btn'),
    quickForkBtn: document.getElementById('quick-fork-btn'),
    messages: document.getElementById('messages'),
    srStatus: document.getElementById('sr-status'),
    srAlert: document.getElementById('sr-alert'),
    approvalDock: document.getElementById('approval-dock'),
    approvalCard: document.querySelector('.approval-card'),
    approvalTool: document.getElementById('approval-tool'),
    approvalAgent: document.getElementById('approval-agent'),
    approvalImpact: document.getElementById('approval-impact'),
    approvalArgs: document.getElementById('approval-args'),
    approvalDiff: document.getElementById('approval-diff'),
    approveBtn: document.getElementById('approve-btn'),
    denyBtn: document.getElementById('deny-btn'),
    queueBar: document.getElementById('queue-bar'),
    queueLabel: document.getElementById('queue-label'),
    queueClearBtn: document.getElementById('queue-clear-btn'),
    autocomplete: document.getElementById('autocomplete'),
    composerStatus: document.getElementById('composer-status'),
    composerForm: document.getElementById('composer-form'),
    driverSelectLabel: document.getElementById('driver-select-label'),
    driverSelect: document.getElementById('driver-select'),
    promptInput: document.getElementById('prompt-input'),
    sendBtn: document.getElementById('send-btn'),
    sideHost: document.getElementById('side-host'),
    sideColumn: document.getElementById('side-column'),
    sideColumnTitle: document.getElementById('side-column-title'),
    panelPlan: document.getElementById('panel-plan'),
    planBadge: document.getElementById('plan-badge'),
    planBody: document.getElementById('plan-body'),
    panelWorkspace: document.getElementById('panel-workspace'),
    workspaceBadge: document.getElementById('workspace-badge'),
    workspaceSideBody: document.getElementById('workspace-side-body'),
    panelServices: document.getElementById('panel-services'),
    servicesStatus: document.getElementById('services-status'),
    servicesBody: document.getElementById('services-body'),
    svcStartAll: document.getElementById('svc-start-all'),
    svcStopAll: document.getElementById('svc-stop-all'),
    subagentsCard: document.getElementById('subagents-card'),
    subagentsBadge: document.getElementById('subagents-badge'),
    subagentsBody: document.getElementById('subagents-body'),
    panelTelemetry: document.getElementById('panel-telemetry'),
    costBadge: document.getElementById('cost-badge'),
    telIn: document.getElementById('tel-in'),
    telCache: document.getElementById('tel-cache'),
    telOut: document.getElementById('tel-out'),
    telThink: document.getElementById('tel-think'),
    panelsDrawer: document.getElementById('panels-drawer'),
    panelsDrawerClose: document.getElementById('panels-drawer-close'),
    drawerApprovalNote: document.getElementById('drawer-approval-note'),
    drawerApprovalBtn: document.getElementById('drawer-approval-btn'),
    drawerHost: document.getElementById('drawer-host'),
    loginDialog: document.getElementById('login-dialog'),
    loginForm: document.getElementById('login-form'),
    apiKeyInput: document.getElementById('api-key-input'),
    loginError: document.getElementById('login-error'),
    loginSubmit: document.getElementById('login-submit'),
    agentDialog: document.getElementById('agent-dialog'),
    agentDialogClose: document.getElementById('agent-dialog-close'),
    agentList: document.getElementById('agent-list'),
    trustDialog: document.getElementById('trust-dialog'),
    trustDialogClose: document.getElementById('trust-dialog-close'),
    trustCancelBtn: document.getElementById('trust-cancel-btn'),
    trustApproveBtn: document.getElementById('trust-approve-btn'),
    goalDialog: document.getElementById('goal-dialog'),
    goalDialogClose: document.getElementById('goal-dialog-close'),
    goalDialogText: document.getElementById('goal-dialog-text'),
    wsDiffDialog: document.getElementById('ws-diff-dialog'),
    wsDiffDialogStatus: document.getElementById('ws-diff-dialog-status'),
    wsDiffDialogTitle: document.getElementById('ws-diff-dialog-title'),
    wsDiffDialogCounts: document.getElementById('ws-diff-dialog-counts'),
    wsDiffDialogSub: document.getElementById('ws-diff-dialog-sub'),
    wsDiffDialogBody: document.getElementById('ws-diff-dialog-body'),
    wsDiffDialogPrev: document.getElementById('ws-diff-dialog-prev'),
    wsDiffDialogNext: document.getElementById('ws-diff-dialog-next'),
    wsDiffDialogClose: document.getElementById('ws-diff-dialog-close'),
  };

  let state = null;
  let liveStream = null;
  let focusedGoalFull = '';
  let eventSource = null;
  let acItems = [];
  let acSelected = 0;
  let acTriggerKind = null;
  let acQueryTimer = null;
  let traceMode = 'compact'; // 'compact' (default: crisp tags, no thought wall) | 'full' (all expanded + live thoughts)
  let lastHistoryKey = '';
  const traceOpenOverrides = new Map(); // key `${agentId}:${seq}` -> boolean
  // `FIX-52`: transcript ya renderizado (render incremental): nodo por entry
  // + su firma; solo se toca el prefijo divergente, la selección de texto
  // sobrevive a los ticks de estado.
  let renderedEntries = { agentId: null, goal: null, mode: null, frozen: false, cursor: null, items: [] };

  const historyContainer = document.createElement('div');
  historyContainer.className = 'messages-history';
  const wsCurrentSlot = document.createElement('div');
  wsCurrentSlot.id = 'ws-current-slot';
  wsCurrentSlot.className = 'ws-current-slot';
  const liveSlot = document.createElement('div');
  liveSlot.className = 'live-activity-slot';
  dom.messages.append(historyContainer, wsCurrentSlot, liveSlot);

  const wsPanel =
    window.OnyxWorkspacePanel && typeof window.OnyxWorkspacePanel.mount === 'function'
      ? window.OnyxWorkspacePanel.mount({
          historyContainer,
          currentSlot: wsCurrentSlot,
          getEntries: () => renderedEntries.items,
          announce: (...args) => announce(...args),
          onAuthExpired: () => openLoginModal(),
          sidePanel: {
            detailsEl: dom.panelWorkspace,
            badgeEl: dom.workspaceBadge,
            bodyHostEl: dom.workspaceSideBody,
            isHostVisible: () =>
              dom.workspaceShell.dataset.sidebar === 'open' ||
              Boolean(dom.panelsDrawer && dom.panelsDrawer.open),
          },
          diffDialog: {
            dialogEl: dom.wsDiffDialog,
            statusEl: dom.wsDiffDialogStatus,
            titleEl: dom.wsDiffDialogTitle,
            countsEl: dom.wsDiffDialogCounts,
            subEl: dom.wsDiffDialogSub,
            bodyEl: dom.wsDiffDialogBody,
            prevBtn: dom.wsDiffDialogPrev,
            nextBtn: dom.wsDiffDialogNext,
            closeBtn: dom.wsDiffDialogClose,
          },
        })
      : null;

  // Reusable live activity nodes so the orbital logo never resets animation during stream ticks
  const liveCard = {
    root: null,
    phaseLabel: null,
    meta: null,
    thoughtPre: null,
    body: null,
    lastStreamText: '',
  };

  // Fallback for light-dismiss on browsers lacking native <dialog closedby="any">
  if (!('closedBy' in HTMLDialogElement.prototype)) {
    const outside = (e, dlg) => {
      const r = dlg.getBoundingClientRect();
      return e.clientX < r.left || e.clientX > r.right || e.clientY < r.top || e.clientY > r.bottom;
    };
    for (const dlg of document.querySelectorAll('dialog[closedby="any"]')) {
      let downOutside = false;
      dlg.addEventListener('pointerdown', (e) => { downOutside = outside(e, dlg); });
      dlg.addEventListener('pointerup', (e) => {
        if (downOutside && outside(e, dlg)) dlg.close();
      });
    }
  }

  for (const dlg of [dom.panelsDrawer, dom.loginDialog, dom.agentDialog, dom.trustDialog, dom.goalDialog, dom.llmModal, dom.editMemDialog]) {
    dlg.addEventListener('close', () => { dlg.returnValue = ''; });
  }

  // ── Versioned UI state storage (`onyx.ui.v1`, add-ui-state-storage) ────────
  const UI_STATE_KEY = 'onyx.ui.v1';
  const PANEL_KEYS = ['plan', 'workspace', 'services', 'subagents', 'telemetry', 'tdb-bench', 'tdb-nongoal'];
  const VALID_GRAPH_VIEWS = new Set(['lanes', 'list', 'classic']);

  function defaultUiState() {
    const panels = {};
    for (const k of PANEL_KEYS) panels[k] = false;
    return { v: 1, sidebar: false, panels };
  }

  function readUiState() {
    const def = defaultUiState();
    try {
      const raw = localStorage.getItem(UI_STATE_KEY);
      if (!raw) return def;
      const parsed = JSON.parse(raw);
      if (!parsed || typeof parsed !== 'object' || parsed.v !== 1) return def;
      const out = defaultUiState();
      if (typeof parsed.sidebar === 'boolean') out.sidebar = parsed.sidebar;
      if (parsed.panels && typeof parsed.panels === 'object') {
        for (const k of PANEL_KEYS) {
          if (typeof parsed.panels[k] === 'boolean') out.panels[k] = parsed.panels[k];
        }
      }
      if (typeof parsed.graphView === 'string' && VALID_GRAPH_VIEWS.has(parsed.graphView)) {
        out.graphView = parsed.graphView;
      }
      return out;
    } catch (_) {
      return def;
    }
  }

  function writeUiState(patch) {
    try {
      let base = {};
      const raw = localStorage.getItem(UI_STATE_KEY);
      if (raw) {
        try {
          const parsed = JSON.parse(raw);
          if (parsed && typeof parsed === 'object' && parsed.v === 1) {
            base = Object.assign({}, parsed);
          }
        } catch (_) {}
      }
      const nextPanels = {};
      const existingPanels = base.panels && typeof base.panels === 'object' ? base.panels : {};
      for (const k of PANEL_KEYS) {
        nextPanels[k] = typeof existingPanels[k] === 'boolean' ? existingPanels[k] : uiState.panels[k];
      }
      if (patch && patch.panels) {
        for (const k of Object.keys(patch.panels)) {
          if (PANEL_KEYS.includes(k)) nextPanels[k] = Boolean(patch.panels[k]);
        }
      }
      const next = Object.assign({}, base, {
        v: 1,
        sidebar: patch && typeof patch.sidebar === 'boolean' ? patch.sidebar : uiState.sidebar,
        panels: nextPanels,
      });
      if (next.graphView !== undefined && !VALID_GRAPH_VIEWS.has(next.graphView)) {
        delete next.graphView;
      }
      localStorage.setItem(UI_STATE_KEY, JSON.stringify(next));
    } catch (_) {}
  }

  const uiState = readUiState();

  // ── Popovers with native Popover API + manual fallback (add-session-popover / add-chat-actions-menu) ──
  const HAS_POPOVER = 'popover' in HTMLElement.prototype;
  const popoverTriggers = new Map([
    [dom.sessionMenu, dom.sessionBtn],
    [dom.chatActions, dom.chatActionsBtn],
  ]);
  const modalFocusReturn = new Map();

  function syncTopbarHeightVar() {
    if (dom.topbar) {
      document.documentElement.style.setProperty('--topbar-h', `${dom.topbar.offsetHeight || 56}px`);
    }
  }
  syncTopbarHeightVar();
  window.addEventListener('resize', syncTopbarHeightVar);

  function isPopoverOpen(pop) {
    if (!pop) return false;
    return HAS_POPOVER ? pop.matches(':popover-open') : pop.classList.contains('is-open');
  }

  function openPopover(pop, trigger) {
    if (!pop) return;
    syncTopbarHeightVar();
    if (trigger) popoverTriggers.set(pop, trigger);
    if (HAS_POPOVER) {
      try { pop.showPopover(); } catch (_) {}
    } else {
      for (const other of popoverTriggers.keys()) {
        if (other !== pop) closePopover(other, false);
      }
      pop.classList.add('is-open');
      pop.removeAttribute('hidden');
    }
  }

  function closePopover(pop, returnFocus = true) {
    if (!pop) return;
    const wasOpen = isPopoverOpen(pop);
    if (HAS_POPOVER) {
      if (wasOpen) {
        try { pop.hidePopover(); } catch (_) {}
      }
    } else {
      pop.classList.remove('is-open');
      pop.setAttribute('hidden', '');
    }
    if (wasOpen && returnFocus) {
      const trig = popoverTriggers.get(pop);
      if (trig && typeof trig.focus === 'function') trig.focus();
    }
  }

  function setupPopover(pop, trigger) {
    if (!pop || !trigger) return;
    if (!HAS_POPOVER) {
      pop.setAttribute('hidden', '');
      trigger.addEventListener('click', (e) => {
        e.preventDefault();
        if (isPopoverOpen(pop)) closePopover(pop, true);
        else openPopover(pop, trigger);
      });
    } else {
      pop.addEventListener('toggle', (e) => {
        if (e.newState === 'open') {
          syncTopbarHeightVar();
          trigger.setAttribute('aria-expanded', 'true');
        } else {
          trigger.setAttribute('aria-expanded', 'false');
        }
      });
    }
  }

  setupPopover(dom.sessionMenu, dom.sessionBtn);
  setupPopover(dom.chatActions, dom.chatActionsBtn);
  if (!HAS_POPOVER) {
    dom.ctxChip.addEventListener('click', (e) => {
      e.preventDefault();
      if (isPopoverOpen(dom.sessionMenu)) closePopover(dom.sessionMenu, true);
      else openPopover(dom.sessionMenu, dom.ctxChip);
    });
    document.addEventListener('keydown', (e) => {
      if (e.key !== 'Escape') return;
      for (const pop of popoverTriggers.keys()) {
        if (isPopoverOpen(pop)) {
          e.preventDefault();
          closePopover(pop, true);
        }
      }
    });
    document.addEventListener('pointerdown', (e) => {
      for (const [pop, trig] of popoverTriggers.entries()) {
        if (!isPopoverOpen(pop)) continue;
        if (pop.contains(e.target) || trig.contains(e.target) || (pop === dom.sessionMenu && dom.ctxChip.contains(e.target))) {
          continue;
        }
        closePopover(pop, false);
      }
    });
  } else {
    dom.ctxChip.addEventListener('click', () => {
      popoverTriggers.set(dom.sessionMenu, dom.ctxChip);
    });
    dom.sessionBtn.addEventListener('click', () => {
      popoverTriggers.set(dom.sessionMenu, dom.sessionBtn);
    });
  }

  function openModalFrom(dlg, returnEl) {
    if (returnEl) modalFocusReturn.set(dlg, returnEl);
    dlg.showModal();
  }

  for (const dlg of [dom.agentDialog, dom.llmModal, dom.trustDialog, dom.goalDialog, dom.editMemDialog]) {
    dlg.addEventListener('close', () => {
      const target = modalFocusReturn.get(dlg);
      modalFocusReturn.delete(dlg);
      if (target && typeof target.focus === 'function') target.focus();
    });
  }

  // ── Collapsible side panels + Mobile drawer (add-collapsible-side-panels / add-mobile-panels-drawer) ──
  const wideMq = window.matchMedia('(min-width: 60rem)');
  const panelElements = Array.from(document.querySelectorAll('details[data-panel]'));
  const programmaticToggles = new WeakSet();
  let pendingPanelAlerts = 0;
  let drawerSkipFocusReturn = false;

  function setPanelOpenProgrammatic(el, open) {
    if (!el || el.open === Boolean(open)) return;
    programmaticToggles.add(el);
    el.open = Boolean(open);
    const sum = el.querySelector('summary');
    if (sum) sum.setAttribute('aria-expanded', el.open ? 'true' : 'false');
    queueMicrotask(() => programmaticToggles.delete(el));
  }

  function updatePanelAlertsUI() {
    if (pendingPanelAlerts > 0) {
      const text = pendingPanelAlerts === 1 ? '· 1 alert' : `· ${pendingPanelAlerts} alerts`;
      dom.panelsAlerts.textContent = text;
      dom.panelsAlerts.classList.remove('hidden');
      dom.panelsBtn.setAttribute('aria-label', `Panels ${text}`);
    } else {
      dom.panelsAlerts.textContent = '';
      dom.panelsAlerts.classList.add('hidden');
      dom.panelsBtn.setAttribute('aria-label', 'Panels');
    }
  }

  for (const el of panelElements) {
    const key = el.dataset.panel;
    setPanelOpenProgrammatic(el, Boolean(uiState.panels[key]));
    const sum = el.querySelector('summary');
    if (sum) sum.setAttribute('aria-expanded', el.open ? 'true' : 'false');
    el.addEventListener('toggle', () => {
      const s = el.querySelector('summary');
      if (s) s.setAttribute('aria-expanded', el.open ? 'true' : 'false');
      if (programmaticToggles.has(el)) return;
      uiState.panels[key] = el.open;
      writeUiState({ panels: { [key]: el.open } });
      if (key === 'subagents' && el.open && pendingPanelAlerts > 0) {
        pendingPanelAlerts = 0;
        updatePanelAlertsUI();
      }
    });
  }

  function applyWideSidebar(open, persist) {
    dom.workspaceShell.dataset.sidebar = open ? 'open' : 'closed';
    dom.panelsBtn.setAttribute('aria-expanded', open ? 'true' : 'false');
    dom.panelsBtn.classList.toggle('is-open', open);
    if (open) {
      dom.sideHost.removeAttribute('hidden');
    } else {
      dom.sideHost.setAttribute('hidden', 'until-found');
    }
    if (persist) {
      uiState.sidebar = open;
      writeUiState({ sidebar: open });
    }
    if (wsPanel) wsPanel.syncSideVisibility();
  }

  function syncPanelHost(fromMediaChange) {
    if (wideMq.matches) {
      const wasDrawerOpen = dom.panelsDrawer.open;
      if (wasDrawerOpen) {
        drawerSkipFocusReturn = true;
        dom.panelsDrawer.close();
      }
      if (dom.sideColumn.parentElement !== dom.sideHost) {
        dom.sideHost.append(dom.sideColumn);
      }
      dom.sideColumnTitle.classList.remove('sr-only');
      dom.panelsBtn.removeAttribute('aria-haspopup');
      const shouldOpen = wasDrawerOpen ? true : uiState.sidebar;
      applyWideSidebar(shouldOpen, false);
      if (fromMediaChange && wasDrawerOpen) {
        dom.panelsBtn.focus();
      }
    } else {
      if (dom.sideColumn.parentElement !== dom.drawerHost) {
        dom.drawerHost.append(dom.sideColumn);
      }
      dom.sideColumnTitle.classList.add('sr-only');
      dom.workspaceShell.dataset.sidebar = 'closed';
      dom.sideHost.hidden = true;
      dom.panelsBtn.removeAttribute('aria-expanded');
      dom.panelsBtn.classList.remove('is-open');
      dom.panelsBtn.setAttribute('aria-haspopup', 'dialog');
    }
  }

  syncPanelHost(false);
  wideMq.addEventListener('change', () => syncPanelHost(true));

  dom.panelsBtn.addEventListener('click', () => {
    if (wideMq.matches) {
      const next = dom.workspaceShell.dataset.sidebar !== 'open';
      applyWideSidebar(next, true);
      if (next && pendingPanelAlerts > 0 && dom.subagentsCard.open) {
        pendingPanelAlerts = 0;
        updatePanelAlertsUI();
      }
    } else if (!dom.panelsDrawer.open) {
      dom.panelsDrawer.showModal();
      dom.panelsDrawerClose.focus();
      if (pendingPanelAlerts > 0 && dom.subagentsCard.open) {
        pendingPanelAlerts = 0;
        updatePanelAlertsUI();
      }
      if (wsPanel) wsPanel.syncSideVisibility();
    }
  });

  dom.panelsDrawerClose.addEventListener('click', () => dom.panelsDrawer.close());
  dom.panelsDrawer.addEventListener('close', () => {
    if (wsPanel) wsPanel.syncSideVisibility();
    if (drawerSkipFocusReturn) {
      drawerSkipFocusReturn = false;
      return;
    }
    dom.panelsBtn.focus();
  });

  dom.drawerApprovalBtn.addEventListener('click', () => {
    drawerSkipFocusReturn = true;
    dom.panelsDrawer.close();
    if (dom.approveBtn) dom.approveBtn.focus();
  });

  // `beforematch` opens a closed desktop sidebar & matching panel transiently without persisting
  dom.sideHost.addEventListener('beforematch', (e) => {
    if (!wideMq.matches) return;
    applyWideSidebar(true, false);
    const matchingPanel = e.target && e.target.closest ? e.target.closest('details[data-panel]') : null;
    if (matchingPanel) setPanelOpenProgrammatic(matchingPanel, true);
  });

  // Accessible pause/resume control for orbital logo rotation (WCAG 2.2.2)
  function applyMotionPaused(paused) {
    if (paused) {
      document.documentElement.setAttribute('data-motion', 'paused');
      dom.brandOrbitBtn.setAttribute('aria-label', 'Resume logo rotation');
    } else {
      document.documentElement.removeAttribute('data-motion');
      dom.brandOrbitBtn.setAttribute('aria-label', 'Pause logo rotation');
    }
    try { localStorage.setItem('onyx_motion_paused', paused ? '1' : '0'); } catch (_) {}
  }

  let savedMotionPaused = false;
  try { savedMotionPaused = localStorage.getItem('onyx_motion_paused') === '1'; } catch (_) {}
  applyMotionPaused(savedMotionPaused);

  dom.brandOrbitBtn.addEventListener('click', () => {
    const isPaused = document.documentElement.getAttribute('data-motion') === 'paused';
    applyMotionPaused(!isPaused);
  });

  // Trace visibility mode (Compact by default -> Full on click)
  function applyTraceMode(mode, clearOverrides) {
    traceMode = mode === 'full' ? 'full' : 'compact';
    dom.traceModeBtn.textContent = traceMode === 'full' ? 'Trace: Full' : 'Trace: Compact';
    dom.traceModeBtn.classList.toggle('is-active', traceMode === 'full');
    if (clearOverrides) traceOpenOverrides.clear();
    try { localStorage.setItem('onyx_trace_mode', traceMode); } catch (_) {}
    if (state) {
      lastHistoryKey = '';
      renderState(state);
    }
  }

  let savedTraceMode = 'compact';
  try { savedTraceMode = localStorage.getItem('onyx_trace_mode') || 'compact'; } catch (_) {}
  applyTraceMode(savedTraceMode, false);

  dom.traceModeBtn.addEventListener('click', () => {
    applyTraceMode(traceMode === 'compact' ? 'full' : 'compact', true);
    closePopover(dom.chatActions, true);
  });

  // Theme management (Auto -> Dark -> Light)
  const THEMES = ['auto', 'dark', 'light'];
  function applyTheme(choice) {
    const root = document.documentElement;
    if (choice === 'dark' || choice === 'light') {
      root.setAttribute('data-theme', choice);
    } else {
      root.removeAttribute('data-theme');
    }
    const labels = { auto: 'Theme: Auto', dark: 'Theme: Dark', light: 'Theme: Light' };
    dom.themeBtn.textContent = labels[choice] || 'Theme: Auto';
    dom.themeBtn.title = `${labels[choice] || 'Theme: Auto'} (click to switch)`;
    try { localStorage.setItem('onyx_theme', choice); } catch (_) {}
  }

  let savedTheme = 'auto';
  try { savedTheme = localStorage.getItem('onyx_theme') || 'auto'; } catch (_) {}
  applyTheme(THEMES.includes(savedTheme) ? savedTheme : 'auto');

  dom.themeBtn.addEventListener('click', () => {
    const current = document.documentElement.getAttribute('data-theme') || 'auto';
    const next = THEMES[(THEMES.indexOf(current) + 1) % THEMES.length];
    applyTheme(next);
  });

  // SDD-12 Fase 3: navegación adaptativa al visor /graph
  dom.openGraphBtn.addEventListener('click', (e) => {
    closePopover(dom.sessionMenu, false);
    const standalone =
      window.matchMedia('(display-mode: standalone)').matches ||
      window.navigator.standalone === true;
    if (!standalone && window.innerWidth >= 768) {
      dom.openGraphBtn.target = '_blank';
      dom.openGraphBtn.rel = 'noopener';
    } else {
      e.preventDefault();
      window.location.assign('/graph');
    }
  });

  async function apiJson(path, opts = {}) {
    const headers = Object.assign({ 'Content-Type': 'application/json' }, opts.headers || {});
    const res = await fetch(path, Object.assign({}, opts, { headers, credentials: 'same-origin' }));
    if (res.status === 401) {
      openLoginModal();
      throw new Error('Unauthorized');
    }
    const text = await res.text();
    let parsed = null;
    try { parsed = text ? JSON.parse(text) : null; } catch (_) {}
    if (!res.ok) {
      throw new Error((parsed && parsed.error) || text || `HTTP ${res.status}`);
    }
    return parsed;
  }

  function openLoginModal() {
    // `FIX-50`: al bloquear la sesión se cancela también la reconexión
    // programada (no re-poll detrás del diálogo de login).
    stopSse();
    setConnPill('Locked', false);
    if (!dom.loginDialog.open) {
      dom.loginError.textContent = '';
      dom.loginDialog.showModal();
      dom.apiKeyInput.focus();
    }
  }

  function setConnPill(label, isLive) {
    dom.connPill.textContent = label;
    dom.connPill.classList.toggle('pill-live', isLive);
    dom.connPill.classList.toggle('pill-muted', !isLive);
  }

  // Event-driven SSE watchdog (update-chat-watchdog-timeout): single 20 s timer
  // re-armed on every ping/event, zero recurring polling, plus 30 s outage alert.
  let sseReconnectTimer = null;
  let sseReconnectDelay = 1000;
  let sseWatchdogTimer = null;
  let sseOutageTimer = null;
  let sseOutageAnnounced = false;

  function sseIsDead() {
    return !eventSource || eventSource.readyState !== EventSource.OPEN;
  }

  function clearSseWatchdog() {
    if (sseWatchdogTimer) {
      clearTimeout(sseWatchdogTimer);
      sseWatchdogTimer = null;
    }
  }

  function armSseWatchdog() {
    clearSseWatchdog();
    sseWatchdogTimer = setTimeout(() => {
      sseWatchdogTimer = null;
      if (eventSource && eventSource.readyState === EventSource.OPEN) {
        setConnPill('Reconnecting', false);
        armSseOutageTimer();
        stopSse();
        scheduleSseReconnect(true);
      }
    }, 20000);
  }

  function clearSseOutageTimer() {
    if (sseOutageTimer) {
      clearTimeout(sseOutageTimer);
      sseOutageTimer = null;
    }
  }

  function armSseOutageTimer() {
    if (sseOutageAnnounced || sseOutageTimer || dom.loginDialog.open) return;
    sseOutageTimer = setTimeout(() => {
      sseOutageTimer = null;
      if (!sseIsDead() || dom.loginDialog.open) return;
      sseOutageAnnounced = true;
      announceAlert('Connection lost — retrying.', { pinned: true });
    }, 30000);
  }

  function stopSse() {
    clearSseWatchdog();
    if (eventSource) {
      eventSource.close();
      eventSource = null;
    }
    if (sseReconnectTimer) {
      clearTimeout(sseReconnectTimer);
      sseReconnectTimer = null;
    }
  }

  function scheduleSseReconnect(immediate = false) {
    if (sseReconnectTimer || !sseIsDead()) return;
    if (dom.loginDialog.open) return; // bloqueado: no re-poll detrás del diálogo
    const delay = immediate ? 0 : sseReconnectDelay;
    sseReconnectDelay = Math.min(sseReconnectDelay * 2, 30000);
    sseReconnectTimer = setTimeout(() => {
      sseReconnectTimer = null;
      connectSse();
    }, delay);
  }

  function connectSse() {
    stopSse();
    if (dom.loginDialog.open) {
      clearSseOutageTimer();
      setConnPill('Locked', false);
      return;
    }
    setConnPill('Connecting', false);
    const es = new EventSource('/api/v1/events');
    eventSource = es;

    es.addEventListener('open', () => {
      sseReconnectDelay = 1000;
      clearSseOutageTimer();
      armSseWatchdog();
      setConnPill('Live', true);
      if (sseOutageAnnounced) {
        sseOutageAnnounced = false;
        announce('Connection restored.', { priority: 'normal', pinned: true });
      }
    });

    es.addEventListener('ping', () => {
      armSseWatchdog();
    });

    es.addEventListener('state', (evt) => {
      armSseWatchdog();
      try {
        const next = JSON.parse(evt.data);
        state = next;
        liveStream = next.stream_preview || null;
        renderState(next);
      } catch (_) {}
    });

    es.addEventListener('stream', (evt) => {
      armSseWatchdog();
      try {
        liveStream = JSON.parse(evt.data);
        if (!state) return;
        const agents = state.agents || [];
        const focused = agents.find((a) => a.id === state.focused_agent_id) || agents[0] || null;
        const wasNearBottom = (dom.messages.scrollHeight - dom.messages.scrollTop - dom.messages.clientHeight) < 88;
        renderLiveActivity(focused, liveStream, state.tick || 0);
        if (wasNearBottom) {
          dom.messages.scrollTop = dom.messages.scrollHeight;
        }
      } catch (_) {}
    });

    es.addEventListener('workspace', (evt) => {
      armSseWatchdog();
      if (!wsPanel) return;
      try {
        const payload = JSON.parse(evt.data);
        const agents = (state && state.agents) || [];
        const focused = state
          ? agents.find((a) => a.id === state.focused_agent_id) || agents[0] || null
          : null;
        wsPanel.onWorkspaceEvent(payload, focused);
      } catch (_) {}
    });

    es.addEventListener('error', async () => {
      const offline = navigator.onLine === false;
      setConnPill(offline ? 'Offline' : 'Reconnecting', false);
      armSseOutageTimer();
      try {
        const probe = await fetch('/api/v1/state', { credentials: 'same-origin' });
        if (probe.status === 401) {
          clearSseOutageTimer();
          openLoginModal();
          return;
        }
      } catch (_) {}
      if (eventSource === es) {
        stopSse();
        scheduleSseReconnect();
      }
    });
  }

  // Reanudación inmediata al volver a primer plano o al volver la red.
  document.addEventListener('visibilitychange', () => {
    if (!document.hidden) scheduleSseReconnect(true);
  });
  window.addEventListener('online', () => {
    setConnPill('Reconnecting', false);
    scheduleSseReconnect(true);
  });
  window.addEventListener('offline', () => {
    if (sseIsDead()) {
      setConnPill('Offline', false);
      armSseOutageTimer();
    }
  });

  // `SDD-07` Fase 4A: Time Debugger (TimeFreeze) — paridad con el TUI.
  // Scrubs efímeros vía `POST /api/v1/time/scrub` (0 ticks, 0 `ONYXTR2`);
  // el push SSE inmediato de `pump_idle` trae el snapshot `time_debug`
  // fresco (preview proyección + `pending_revert_files` de `live_effects`).
  let tdbAvailable = []; // ticks scrubeables (ascendente), último snapshot
  let tdbUserClosed = false; // el usuario cerró la barra manualmente

  function timeDebugOf() {
    return (state && state.time_debug) || null;
  }

  function scrub(action, extra) {
    return apiJson('/api/v1/time/scrub', {
      method: 'POST',
      body: JSON.stringify(Object.assign({ action }, extra || {})),
    });
  }

  // El slider cruza `available_ticks` (no contiguos): el valor se "snapea"
  // al tick scrubeable más alto ≤ al valor (si no existe, al primero).
  function scrubToNearest(raw) {
    if (!tdbAvailable.length) return null;
    for (let i = tdbAvailable.length - 1; i >= 0; i--) {
      if (tdbAvailable[i] <= raw) return tdbAvailable[i];
    }
    return tdbAvailable[0];
  }

  let tdbErrorTimer = null;
  let lastAnnouncedFrozenKey = null;
  let lastTdbFrozen = false;

  function showTdbError(msg) {
    if (!dom.tdbError) return;
    const text = String(msg || 'Time debugger error');
    if (dom.timeDebugBar.classList.contains('hidden')) openTdb();
    dom.tdbError.textContent = text;
    dom.tdbError.classList.remove('hidden');
    announce(text, { priority: 'normal' });
    if (tdbErrorTimer) clearTimeout(tdbErrorTimer);
    tdbErrorTimer = setTimeout(() => {
      dom.tdbError.classList.add('hidden');
      dom.tdbError.textContent = '';
    }, 8000);
  }

  async function onScrub(fn) {
    try {
      await fn();
    } catch (err) {
      // Errores accionables (tick purgado/futuro → 400, prompt plano → 409…).
      showTdbError(err.message || String(err));
    }
  }

  function syncTdbExpanded(open) {
    const val = open ? 'true' : 'false';
    dom.tickPill.setAttribute('aria-expanded', val);
    dom.freezeChip.setAttribute('aria-expanded', val);
  }

  function openTdb() {
    dom.timeDebugBar.classList.remove('hidden');
    syncTdbExpanded(true);
  }

  function closeTdb() {
    dom.timeDebugBar.classList.add('hidden');
    syncTdbExpanded(false);
    tdbUserClosed = true;
  }

  function renderTimeDebugBar(s) {
    const td = (s && s.time_debug) || null;
    const presentTick = s.tick || 0;
    if (!td) {
      dom.tickValue.textContent = `tick ${presentTick}`;
      dom.tickPill.classList.remove('is-frozen');
      dom.freezeChip.classList.add('hidden');
      dom.timeDebugBar.classList.add('hidden');
      syncTdbExpanded(false);
      lastTdbFrozen = false;
      return;
    }

    const frozen = Boolean(td.frozen);
    const cursor = Number(td.cursor_tick || 0);
    const present = Number(td.present_tick || presentTick);
    tdbAvailable = Array.isArray(td.available_ticks) ? td.available_ticks.map(Number) : [];

    dom.tickValue.textContent = frozen ? `⏸ ${cursor}/${present}` : `tick ${present}`;
    dom.tickPill.classList.toggle('is-frozen', frozen);

    const anchored = frozen || cursor < present;
    if (anchored) {
      dom.freezeChip.textContent = frozen ? `⏸ t${cursor}/${present}` : `◀ t${cursor}/${present}`;
      dom.freezeChip.classList.remove('hidden');
    } else {
      dom.freezeChip.classList.add('hidden');
    }

    if (frozen && !lastTdbFrozen) {
      const fKey = `frozen:${cursor}`;
      if (fKey !== lastAnnouncedFrozenKey) {
        lastAnnouncedFrozenKey = fKey;
        announce(`Time frozen at tick ${cursor}.`, { priority: 'normal' });
      }
    }
    lastTdbFrozen = frozen;

    dom.tdbStatus.textContent = frozen
      ? `⏸ TIME FROZEN · tick ${cursor} / present ${present}`
      : `LIVE · tick ${present}`;
    dom.tdbStatus.classList.toggle('is-frozen', frozen);

    const min = tdbAvailable.length ? tdbAvailable[0] : 0;
    const max = Math.max(present, min);
    dom.tdbSlider.min = String(min);
    dom.tdbSlider.max = String(max);
    dom.tdbSlider.value = String(Math.min(cursor, max));
    dom.tdbSlider.disabled = tdbAvailable.length <= 1;

    dom.tdbFreeze.textContent = anchored ? 'Present' : 'Freeze';

    const files = Array.isArray(td.pending_revert_files) ? td.pending_revert_files : [];
    if (files.length) {
      dom.tdbRevertWarn.textContent =
        `⚠ branch from cursor reverts ${files.length} file(s): ` +
        files.slice(0, 6).join(', ') +
        (files.length > 6 ? ` (+${files.length - 6} more)` : '');
      dom.tdbRevertWarn.classList.remove('hidden');
    } else {
      dom.tdbRevertWarn.classList.add('hidden');
    }

    if (td.bench_hint) {
      dom.tdbBenchHint.textContent = td.bench_hint;
      dom.tdbBench.classList.remove('hidden');
    } else {
      dom.tdbBench.classList.add('hidden');
    }

    if (anchored && !tdbUserClosed) openTdb();
    if (!anchored) tdbUserClosed = false;
  }

  function setupTimeDebugBar() {
    const toggleTdb = () => {
      if (dom.timeDebugBar.classList.contains('hidden')) openTdb();
      else closeTdb();
    };
    dom.tickPill.addEventListener('click', () => {
      closePopover(dom.sessionMenu, false);
      toggleTdb();
    });
    dom.freezeChip.addEventListener('click', toggleTdb);
    dom.tdbPrev.addEventListener('click', () =>
      onScrub(() => scrub('scrub_delta', { delta: -1 }))
    );
    dom.tdbNext.addEventListener('click', () =>
      onScrub(() => scrub('scrub_delta', { delta: 1 }))
    );
    dom.tdbSlider.addEventListener('change', () => {
      const target = scrubToNearest(Number(dom.tdbSlider.value));
      if (target == null) return;
      onScrub(() => scrub('scrub_to', { tick: target }));
    });
    dom.tdbFreeze.addEventListener('click', () => {
      const td = timeDebugOf();
      const anchored = Boolean(
        td && (td.frozen || Number(td.cursor_tick || 0) < Number(td.present_tick || 0))
      );
      onScrub(() => scrub(anchored ? 'return_to_present' : 'freeze'));
    });
    // Step / Step LLM / Resume van por el túnel de comandos sellado (mismo
    // `SessionAction` que el TUI: gate de mutación + bifurcación al confirmar).
    dom.tdbStep.addEventListener('click', () => onScrub(() => sendCommand('/step 1')));
    dom.tdbStepLlm.addEventListener('click', () => onScrub(() => sendCommand('/step-llm')));
    dom.tdbResume.addEventListener('click', () => onScrub(() => sendCommand('/go')));
    dom.tdbBenchCopy.addEventListener('click', async () => {
      const cmd = dom.tdbBenchHint.textContent || '';
      let ok = false;
      try {
        await navigator.clipboard.writeText(cmd);
        ok = true;
      } catch (_) {
        ok = false;
      }
      dom.tdbBenchCopy.textContent = ok ? 'Copied' : 'Copy failed';
      setTimeout(() => {
        dom.tdbBenchCopy.textContent = 'Copy';
      }, 1500);
    });
  }
  setupTimeDebugBar();

  // `SDD-07` Fase 4A: memarias del root bajo TIME FROZEN — ✎ edita (vía
  // diálogo) y × suelta; ambos encuelan el slash sellado correspondiente
  // (`/graph edit-mem` / `/graph drop-mem`) por el túnel autenticado de
  // comandos (0 efectos hasta el tick confirmado, 0 `ONYXTR2`).
  let editMemSeq = 0;
  function openEditMemDialog(seq, currentText) {
    editMemSeq = Number(seq);
    dom.editMemSeq.textContent = `#${editMemSeq}`;
    dom.editMemInput.value = String(currentText || '').replace(/\s*\n\s*/g, ' ').slice(0, 1000);
    dom.editMemError.textContent = '';
    dom.editMemDialog.showModal();
    dom.editMemInput.focus();
  }

  function attachMemActions(card, seq, text) {
    const wrap = document.createElement('div');
    wrap.className = 'mem-wrap';
    wrap.append(card);

    const actions = document.createElement('div');
    actions.className = 'mem-actions';

    const editBtn = document.createElement('button');
    editBtn.type = 'button';
    editBtn.className = 'mem-btn';
    editBtn.textContent = '✎';
    editBtn.title = `Edit memory #${seq} (/graph edit-mem ${seq} <texto>)`;
    editBtn.setAttribute('aria-label', `Edit memory ${seq}`);
    editBtn.addEventListener('click', (e) => {
      e.preventDefault();
      e.stopPropagation();
      openEditMemDialog(seq, text);
    });

    const dropBtn = document.createElement('button');
    dropBtn.type = 'button';
    dropBtn.className = 'mem-btn mem-btn-drop';
    dropBtn.textContent = '×';
    dropBtn.title = `Drop memory #${seq} (/graph drop-mem ${seq})`;
    dropBtn.setAttribute('aria-label', `Drop memory ${seq}`);
    dropBtn.addEventListener('click', (e) => {
      e.preventDefault();
      e.stopPropagation();
      const ok = window.confirm(
        `Drop root memory #${seq}? Stages /graph drop-mem ${seq} (takes effect on the next confirmed tick).`
      );
      if (!ok) return;
      onScrub(() => sendCommand(`/graph drop-mem ${seq}`));
    });

    actions.append(editBtn, dropBtn);
    wrap.append(actions);
    return wrap;
  }

  dom.editMemSave.addEventListener('click', async () => {
    const raw = dom.editMemInput.value.replace(/\s*\n\s*/g, ' ').trim();
    if (!raw) {
      dom.editMemError.textContent = 'Memory text cannot be empty';
      return;
    }
    try {
      await sendCommand(`/graph edit-mem ${editMemSeq} ${raw}`);
      dom.editMemDialog.close();
    } catch (err) {
      dom.editMemError.textContent = err.message || String(err);
    }
  });
  dom.editMemCancel.addEventListener('click', () => dom.editMemDialog.close());
  dom.editMemClose.addEventListener('click', () => dom.editMemDialog.close());

  async function bootstrap() {
    try {
      const initial = await apiJson('/api/v1/state', { method: 'GET' });
      state = initial;
      liveStream = initial.stream_preview || null;
      renderState(initial);
      connectSse();
    } catch (_) {
      openLoginModal();
    }
  }

  // `FIX-48`: el servidor ya limita intentos (FIX-14: 429 + `Retry-After`);
  // el cliente lo espeja: el 429 deshabilita el envío con cuenta atrás del
  // servidor, y tras 3 fallos entra un backoff local 2 s → 60 s (×2).
  let loginFailures = 0;
  let loginBackoffMs = 2000;
  let loginLockTimer = null;

  function clearLoginLock() {
    if (loginLockTimer) {
      clearTimeout(loginLockTimer);
      loginLockTimer = null;
    }
    dom.loginSubmit.disabled = false;
  }

  function lockLogin(ms, label) {
    let remaining = Math.max(1, Math.ceil(ms / 1000));
    dom.loginSubmit.disabled = true;
    const paint = () => {
      dom.loginError.textContent = `${label} — retry in ${remaining}s`;
    };
    paint();
    if (loginLockTimer) clearTimeout(loginLockTimer);
    const step = () => {
      remaining -= 1;
      if (remaining <= 0) {
        clearLoginLock();
      } else {
        paint();
        loginLockTimer = setTimeout(step, 1000);
      }
    };
    loginLockTimer = setTimeout(step, 1000);
  }

  dom.loginForm.addEventListener('submit', async (e) => {
    e.preventDefault();
    if (dom.loginSubmit.disabled) return; // en cuenta atrás / backoff
    dom.loginError.textContent = '';
    const key = dom.apiKeyInput.value.trim();
    if (!key) return;
    const fail = (message) => {
      dom.loginError.textContent = message;
      loginFailures += 1;
      if (loginFailures >= 3) {
        lockLogin(loginBackoffMs, 'Too many failed attempts');
        loginBackoffMs = Math.min(loginBackoffMs * 2, 60000);
      }
    };
    try {
      const res = await fetch('/api/v1/auth/login', {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        credentials: 'same-origin',
        body: JSON.stringify({ api_key: key }),
      });
      if (res.status === 429) {
        // Rate-limit del servidor: respeta su cuenta atrás, sin contarlo
        // como fallo de clave.
        const retryAfter = Number(res.headers.get('Retry-After') || 0);
        dom.apiKeyInput.select();
        lockLogin(retryAfter > 0 ? retryAfter * 1000 : loginBackoffMs, 'Too many attempts');
        return;
      }
      if (!res.ok) {
        const err = await res.json().catch(() => ({}));
        dom.apiKeyInput.select();
        fail(err.error || 'Invalid API key');
        return;
      }
      loginFailures = 0;
      loginBackoffMs = 2000;
      clearLoginLock();
      dom.apiKeyInput.value = '';
      dom.loginDialog.close();
      await bootstrap();
    } catch (err) {
      // Fallo de red: mismo backoff local que un intento inválido.
      fail(`Connection failed: ${err.message}`);
    }
  });

  dom.logoutBtn.addEventListener('click', async () => {
    closePopover(dom.sessionMenu, false);
    try {
      await fetch('/api/v1/auth/logout', { method: 'POST', credentials: 'same-origin' });
    } catch (_) {}
    openLoginModal();
  });

  async function sendCommand(command) {
    const trimmed = command.trim();
    if (!trimmed) return;
    await apiJson('/api/v1/command', {
      method: 'POST',
      body: JSON.stringify({ command: trimmed }),
    });
  }

  let composerStatusTimer = null;
  function reportError(message) {
    const el = dom.composerStatus;
    if (!el) return;
    const text = String(message || 'Something went wrong');
    el.textContent = text;
    el.classList.remove('hidden');
    announce(text, { priority: 'normal' });
    if (composerStatusTimer) clearTimeout(composerStatusTimer);
    composerStatusTimer = setTimeout(() => {
      el.textContent = '';
      el.classList.add('hidden');
      composerStatusTimer = null;
    }, 8000);
  }

  function clearComposerStatus() {
    if (composerStatusTimer) {
      clearTimeout(composerStatusTimer);
      composerStatusTimer = null;
    }
    if (dom.composerStatus) {
      dom.composerStatus.textContent = '';
      dom.composerStatus.classList.add('hidden');
    }
  }

  // `SDD-10` Fase 4: el composer refleja el driver seleccionado: `native` → "Send" (turno
  // de root); driver externo → "Spawn" + placeholder indicando que la tarea corre como
  // subagente en background sin gastar turno de root.
  const NATIVE_PLACEHOLDER = 'Ask openOnyx, type / for commands, or @ for workspace files…';
  function updateComposerDriverUI() {
    const driver = dom.driverSelect.value || 'native';
    const spawning = driver !== 'native';
    dom.sendBtn.textContent = spawning ? 'Spawn' : 'Send';
    dom.sendBtn.setAttribute('aria-label', spawning ? 'Spawn background task' : 'Send message');
    dom.promptInput.placeholder = spawning
      ? `Background task for ${driver} (no root turn)…`
      : NATIVE_PLACEHOLDER;
  }

  // `SDD-07` Fase 4A: bajo TIME FROZEN el composer avisa de que los prompts
  // planos serán rechazados (409) y sugiere las vías de escape selladas.
  const FROZEN_PLACEHOLDER =
    'TIME FROZEN: /go to resume · /inject to stage memory · /step-llm · /graph…';
  function updateComposerFreezeUI() {
    const td = timeDebugOf();
    const frozen = Boolean(td && td.frozen);
    if (frozen) {
      dom.promptInput.placeholder = FROZEN_PLACEHOLDER;
    } else {
      updateComposerDriverUI();
    }
  }
  dom.driverSelect.addEventListener('change', updateComposerDriverUI);
  updateComposerDriverUI();

  dom.composerForm.addEventListener('submit', async (e) => {
    e.preventDefault();
    const text = dom.promptInput.value.trim();
    if (!text) return;
    // `SDD-10` Fase 4: driver no nativo + texto libre (no slash) → `/spawn --driver <id> <task>`,
    // sin gastar un turno de root. Un slash command explítico siempre se envía tal cual.
    const driver = dom.driverSelect.value || 'native';
    const command =
      driver !== 'native' && !text.startsWith('/') ? `/spawn --driver ${driver} ${text}` : text;
    closeAutocomplete();
    try {
      await sendCommand(command);
      // `FIX-53`: el texto solo se limpia con envío exitoso; tras un fallo se
      // conserva en el textarea (reenvío sin reescribir) y el error se ve en
      // #composer-status.
      dom.promptInput.value = '';
      autoResizeTextarea();
      clearComposerStatus();
      // La selección de driver es de un solo uso: tras el envío exitoso vuelve a `native`.
      dom.driverSelect.value = 'native';
      updateComposerDriverUI();
    } catch (err) {
      reportError(`Send failed: ${err.message || err}`);
      dom.promptInput.focus();
    }
  });

  let renderedDriversKey = null;
  function renderDriverSelect(s) {
    const drivers = Array.isArray(s.drivers) && s.drivers.length > 0 ? s.drivers : ['native'];
    const hideDriver = drivers.length <= 1 && drivers[0] === 'native';
    dom.driverSelect.classList.toggle('hidden', hideDriver);
    dom.driverSelectLabel.classList.toggle('hidden', hideDriver);
    const key = drivers.join('\u0000');
    if (key === renderedDriversKey) return;
    renderedDriversKey = key;
    const prev = dom.driverSelect.value;
    dom.driverSelect.replaceChildren();
    for (const d of drivers) {
      const opt = document.createElement('option');
      opt.value = d;
      opt.textContent = d;
      dom.driverSelect.append(opt);
    }
    if (drivers.includes(prev)) dom.driverSelect.value = prev;
    updateComposerDriverUI();
  }

  dom.modeBtn.addEventListener('click', () => {
    if (!state) return;
    const next = state.mode === 'BUILD' ? '/mode plan' : '/mode build';
    sendCommand(next).catch((err) => reportError(err.message));
  });

  dom.stopBtn.addEventListener('click', () => sendCommand('/cancel').catch((err) => reportError(err.message)));
  dom.quickUndoBtn.addEventListener('click', () => {
    closePopover(dom.chatActions, true);
    sendCommand('/undo').catch((err) => reportError(err.message));
  });
  dom.quickCompactBtn.addEventListener('click', () => {
    closePopover(dom.chatActions, true);
    sendCommand('/compact').catch((err) => reportError(err.message));
  });
  dom.quickForkBtn.addEventListener('click', () => {
    closePopover(dom.chatActions, true);
    sendCommand('/fork').catch((err) => reportError(err.message));
  });
  dom.svcStartAll.addEventListener('click', () => sendCommand('/service start all').catch((err) => reportError(err.message)));
  dom.svcStopAll.addEventListener('click', () => sendCommand('/service stop all').catch((err) => reportError(err.message)));

  dom.queueClearBtn.addEventListener('click', () => {
    apiJson('/api/v1/queue/clear', { method: 'POST', body: '{}' }).catch((err) => reportError(err.message));
  });

  dom.approveBtn.addEventListener('click', () => submitApproval(true));
  dom.denyBtn.addEventListener('click', () => submitApproval(false));

  async function submitApproval(approve) {
    if (!state || !state.pending_approval) return;
    const p = state.pending_approval;
    await apiJson('/api/v1/approval', {
      method: 'POST',
      body: JSON.stringify({
        agent_id: p.agent_id,
        request: p.request,
        approve,
        reason: approve ? '' : 'denied by user in Web UI',
      }),
    }).catch((err) => reportError(err.message));
  }

  // Agent Selector Dialog
  dom.agentsBtn.addEventListener('click', () => {
    if (!state) return;
    closePopover(dom.sessionMenu, false);
    renderAgentPicker(state);
    openModalFrom(dom.agentDialog, dom.sessionBtn);
  });
  dom.agentDialogClose.addEventListener('click', () => dom.agentDialog.close());

  // Centralized LLM Setup & Profile Manager (`add-llm-setup-manager`):
  // Session API keys go strictly to POST /api/v1/llm/config (RAM only, never
  // through /api/v1/command, never persisted to disk, never returned in state).
  let llmProfilesKey = '';
  let llmPresetsKey = '';
  let llmAutoOpenedOnce = false;
  let llmFetchedModels = [];

  const DEFAULT_LLM_PRESETS = [
    { id: 'gemini', label: 'Gemini (Google AI Studio)', provider: 'gemini', api_base: null, default_model: 'gemini-2.5-pro', env_hint: 'GEMINI_API_KEY', requires_key: true, list_models: true, notes: 'API key from Google AI Studio (not a Google One subscription).' },
    { id: 'openai', label: 'OpenAI API', provider: 'openai', api_base: null, default_model: 'gpt-4o', env_hint: 'OPENAI_API_KEY', requires_key: true, list_models: true, notes: 'Official OpenAI API endpoint.' },
    { id: 'anthropic', label: 'Anthropic API', provider: 'anthropic', api_base: null, default_model: 'claude-sonnet-4-5', env_hint: 'ANTHROPIC_API_KEY', requires_key: true, list_models: true, notes: 'Native Anthropic Messages API key.' },
    { id: 'openrouter', label: 'OpenRouter', provider: 'openai', api_base: 'https://openrouter.ai/api/v1', default_model: 'openai/gpt-4o-mini', env_hint: 'OPENROUTER_API_KEY', requires_key: true, list_models: true, notes: 'OpenAI-compatible gateway; fetch the catalog after entering your OpenRouter key.' },
    { id: 'opencode-go', label: 'OpenCode Go (subscription)', provider: 'openai', api_base: 'https://opencode.ai/inference/go/openai/v1', default_model: 'kimi-k3', env_hint: 'OPENCODE_API_KEY', requires_key: true, list_models: true, notes: 'Console personal key (oc_sk_...) from a workspace with an active Go plan; lists the Go model catalog.' },
    { id: 'opencode-console', label: 'OpenCode Console (pay-as-you-go)', provider: 'openai', api_base: 'https://opencode.ai/inference/openai/v1', default_model: 'gpt-5.3-codex', env_hint: 'OPENCODE_API_KEY', requires_key: true, list_models: true, notes: 'OpenCode Console gateway with workspace credits.' },
    { id: 'ollama', label: 'Ollama (local)', provider: 'openai', api_base: 'http://127.0.0.1:11434/v1', default_model: 'qwen2.5-coder:14b', env_hint: null, requires_key: false, list_models: true, notes: 'Local Ollama server; no API key required.' },
    { id: 'custom-openai', label: 'OpenAI-compatible (custom endpoint)', provider: 'openai', api_base: null, default_model: 'gpt-4o', env_hint: null, requires_key: false, list_models: true, notes: 'Any OpenAI-compatible endpoint (vLLM, LM Studio, proxy). Remote non-official hosts require custom-host opt-in.' },
  ];

  function llmPresetsOf(s) {
    return s && Array.isArray(s.llm_presets) && s.llm_presets.length
      ? s.llm_presets
      : DEFAULT_LLM_PRESETS;
  }

  function llmPresetById(s, id) {
    return llmPresetsOf(s).find((p) => p.id === id) || null;
  }

  function llmSelectedPreset(s) {
    const selected = dom.llmProviderSelect ? dom.llmProviderSelect.value : '';
    return llmPresetById(s, selected);
  }

  function llmPresetFor(s, provider, apiBase) {
    const target = (apiBase || '').trim().replace(/\/+$/, '');
    const normalized = (b) => {
      const v = (b || '').trim().replace(/\/+$/, '');
      if (v === 'https://opencode.ai/inference/go' || v === 'https://opencode.ai/inference/go/v1') {
        return 'https://opencode.ai/inference/go/openai/v1';
      }
      if (v === 'https://opencode.ai/inference' || v === 'https://opencode.ai/inference/v1') {
        return 'https://opencode.ai/inference/openai/v1';
      }
      if (v === 'https://openrouter.ai') return 'https://openrouter.ai/api/v1';
      return v;
    };
    const defaultBases = {
      gemini: 'https://generativelanguage.googleapis.com/v1beta',
      openai: 'https://api.openai.com/v1',
      anthropic: 'https://api.anthropic.com/v1',
    };
    let wantBase = normalized(target);
    if (wantBase && defaultBases[provider] && wantBase === defaultBases[provider]) {
      wantBase = '';
    }
    const byBase = llmPresetsOf(s).find(
      (p) => p.provider === provider && normalized(p.api_base) === wantBase &&
        (wantBase || p.id === provider || p.id === 'custom-openai')
    );
    if (byBase) return byBase;
    if (provider === 'openai' && wantBase) {
      return llmPresetsOf(s).find((p) => p.id === 'custom-openai') || null;
    }
    return (
      llmPresetsOf(s).find((p) => p.provider === provider && !p.api_base) ||
      llmPresetsOf(s).find((p) => p.provider === provider) ||
      null
    );
  }

  function llmPresetsKeyOf(s) {
    return llmPresetsOf(s)
      .map((p) => `${p.id}|${p.label}|${p.provider}|${p.api_base || ''}|${p.default_model || ''}|${p.env_hint || ''}|${p.available ? 1 : 0}`)
      .join(';');
  }

  function syncLlmPresetSelect(s, preferredId) {
    if (!dom.llmProviderSelect) return;
    const presets = llmPresetsOf(s);
    const current = preferredId || dom.llmProviderSelect.value;
    dom.llmProviderSelect.replaceChildren();
    const placeholder = document.createElement('option');
    placeholder.value = '';
    placeholder.textContent = 'Select provider or preset…';
    dom.llmProviderSelect.append(placeholder);
    for (const p of presets) {
      const opt = document.createElement('option');
      opt.value = p.id;
      opt.textContent =
        `${p.label}${p.provider !== p.id ? ` · ${p.provider}` : ''}${p.available ? ' · env ready' : ''}`;
      dom.llmProviderSelect.append(opt);
    }
    const pick = presets.some((p) => p.id === current) ? current : '';
    dom.llmProviderSelect.value = pick;
    llmPresetsKey = llmPresetsKeyOf(s);
  }

  function clearLlmFetchedModels() {
    llmFetchedModels = [];
    if (dom.llmModelOptions) dom.llmModelOptions.replaceChildren();
  }

  function syncLlmPresetNotes(s) {
    const p = llmSelectedPreset(s);
    if (dom.llmPresetNotes) {
      dom.llmPresetNotes.textContent = p
        ? `${p.notes || ''}${p.env_hint ? ` Env var: ${p.env_hint}.` : ''}`
        : '';
    }
    if (dom.llmApiKeyInput && p) {
      dom.llmApiKeyInput.placeholder = p.requires_key
        ? (p.env_hint ? `Leave empty to use ${p.env_hint}, or enter a session key (RAM only)` : 'Enter a session key (RAM only)')
        : 'Leave empty (no key needed for local endpoints)';
    }
    if (dom.llmApiKeyEnvInput && p) {
      dom.llmApiKeyEnvInput.placeholder =
        p.env_hint
          ? `${p.env_hint} (leave empty to auto-detect)`
          : 'e.g. OPENAI_API_KEY (name only, optional)';
    }
  }

  function applyLlmPresetToForm(s, preset, presetChanged) {
    if (!preset) {
      syncLlmPresetNotes(s);
      return;
    }
    dom.llmProviderSelect.value = preset.id;
    if (presetChanged) {
      if (dom.llmApiBaseInput) dom.llmApiBaseInput.value = preset.api_base || '';
      if (dom.llmModelInput) dom.llmModelInput.value = preset.default_model || '';
      if (dom.llmApiKeyEnvInput) dom.llmApiKeyEnvInput.value = '';
      if (dom.llmAllowCustomHost) dom.llmAllowCustomHost.checked = false;
      if (dom.llmApiKeyInput) dom.llmApiKeyInput.value = '';
      clearLlmFetchedModels();
    }
    syncLlmPresetNotes(s);
  }

  async function refreshStateFromServer() {
    try {
      const res = await fetch('/api/v1/state', { credentials: 'same-origin' });
      if (!res.ok) return;
      const next = await res.json();
      state = next;
      renderState(next);
    } catch (_) {}
  }

  function llmProfilesKeyOf(s) {
    const p = Array.isArray(s.profiles) ? s.profiles : [];
    return (
      `${s.llm_configured === false ? 0 : 1}|${s.profile_id || ''}|` +
      p
        .map(
          (x) =>
            `${x.id}|${x.provider}|${x.model}|${x.effort}|${x.api_base || ''}|${x.available ? 1 : 0}|${x.unavailable_reason || ''}`
        )
        .join(';')
    );
  }

  async function postLlmConfig(payload) {
    const res = await fetch('/api/v1/llm/config', {
      method: 'POST',
      credentials: 'same-origin',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify(payload),
    });
    const data = await res.json().catch(() => ({}));
    if (!res.ok) {
      throw new Error(data.error || `HTTP ${res.status}`);
    }
    return data;
  }

  function renderLlmEnvReady(s) {
    if (!dom.llmEnvReady) return;
    const presets = llmPresetsOf(s);
    const ready = presets.filter((p) => p.available && p.env_hint);
    if (ready.length) {
      dom.llmEnvReady.textContent =
        `Environment ready: ${ready.map((p) => `${p.id} (${p.env_hint})`).join(', ')}. ` +
        'Select a preset or a registered profile, then Apply.';
    } else if (Array.isArray(s.available_providers) && s.available_providers.length) {
      dom.llmEnvReady.textContent =
        `Providers available in this environment: ${s.available_providers.join(', ')}. ` +
        'Leave the session key empty to use their environment variables.';
    } else {
      dom.llmEnvReady.textContent =
        'No provider API keys detected in the environment. Enter a RAM-only session key, or choose Ollama (local).';
    }
  }

  function renderLlmProfiles(s) {
    renderLlmEnvReady(s);
    const key = llmProfilesKeyOf(s);
    if (key === llmProfilesKey) return;
    llmProfilesKey = key;
    dom.llmProfileList.replaceChildren();
    const profiles = Array.isArray(s.profiles) ? s.profiles : [];
    if (profiles.length === 0) {
      const empty = document.createElement('p');
      empty.className = 'dialog-sub';
      empty.textContent =
        s.llm_configured === false
          ? 'No profiles registered yet. Pick a provider preset below or save a reusable profile.'
          : 'No registered profiles — using the active session target.';
      dom.llmProfileList.append(empty);
      return;
    }
    for (const p of profiles) {
      const row = document.createElement('div');
      row.className = 'llm-profile-row';

      const btn = document.createElement('button');
      btn.type = 'button';
      btn.className = 'agent-row-btn llm-profile-btn';
      if (p.id === s.profile_id && s.llm_configured !== false) btn.classList.add('is-focused');
      const title = document.createElement('span');
      title.className = 'agent-row-title';
      title.textContent = p.id + (p.available ? ' · ready' : ' · needs key');
      const meta = document.createElement('span');
      meta.className = 'agent-row-goal';
      meta.textContent =
        `${p.provider}/${p.model} · effort:${p.effort}` + (p.api_base ? ` · ${p.api_base}` : '');
      btn.append(title, meta);
      if (!p.available) {
        btn.title = (p.unavailable_reason || 'Needs API key') + ' — click to load into form';
        btn.addEventListener('click', () => {
          const preset = llmPresetFor(s, p.provider, p.api_base);
          syncLlmPresetSelect(s, preset ? preset.id : p.provider);
          if (preset) applyLlmPresetToForm(s, preset, false);
          if (dom.llmModelInput) dom.llmModelInput.value = p.model || '';
          if (dom.llmEffortSelect) dom.llmEffortSelect.value = p.effort || 'auto';
          if (dom.llmApiBaseInput) dom.llmApiBaseInput.value = p.api_base || '';
          if (dom.llmProfileIdInput) dom.llmProfileIdInput.value = p.id || '';
          if (dom.llmApiKeyEnvInput) dom.llmApiKeyEnvInput.value = '';
          if (dom.llmApiKeyInput) dom.llmApiKeyInput.value = '';
          clearLlmFetchedModels();
          syncLlmPresetNotes(s);
          dom.llmModalStatus.textContent =
            'Loaded profile into form. Enter a session API key (RAM only) or set its env var, then click Apply.';
          if (dom.llmApiKeyInput) dom.llmApiKeyInput.focus();
        });
      } else {
        btn.addEventListener('click', () => {
          dom.llmModalStatus.textContent = '';
          postLlmConfig({ action: 'select_profile', profile_id: p.id })
            .then(async () => {
              await refreshStateFromServer();
              if (dom.llmModal.open) dom.llmModal.close();
            })
            .catch((err) => {
              dom.llmModalStatus.textContent = err.message;
            });
        });
      }
      row.append(btn);

      if (p.id !== 'default') {
        const delBtn = document.createElement('button');
        delBtn.type = 'button';
        delBtn.className = 'icon-btn llm-profile-del';
        delBtn.setAttribute('aria-label', `Delete profile ${p.id}`);
        delBtn.title = `Remove profile ${p.id} from ~/.onyx/config.toml`;
        delBtn.textContent = '✕';
        delBtn.addEventListener('click', () => {
          postLlmConfig({ action: 'delete_profile', profile_id: p.id })
            .then(async () => {
              llmProfilesKey = '';
              dom.llmModalStatus.textContent = `Removed profile ${p.id}.`;
              await refreshStateFromServer();
            })
            .catch((err) => {
              dom.llmModalStatus.textContent = err.message;
            });
        });
        row.append(delBtn);
      }
      dom.llmProfileList.append(row);
    }
  }

  function syncLlmProviderAvailability() {
    // All providers remain selectable so users can supply a RAM-only session key or local endpoint.
    if (!dom.llmProviderSelect) return;
    for (const opt of dom.llmProviderSelect.options) {
      opt.disabled = false;
    }
  }

  function populateLlmModalInputs(s) {
    const isConfigured = s.llm_configured !== false;
    const remembered = !isConfigured && s.llm_remembered ? s.llm_remembered : null;
    const provider = isConfigured ? (s.provider || '') : (remembered ? remembered.provider || '' : '');
    const model = isConfigured ? (s.model || '') : (remembered ? remembered.model || '' : '');
    const base = isConfigured ? (s.llm_api_base || '') : (remembered ? remembered.api_base || '' : '');
    const effort = isConfigured ? (s.effort || 'auto') : (remembered ? remembered.effort || 'auto' : 'auto');
    const preset = provider ? llmPresetFor(s, provider, base) : null;
    syncLlmPresetSelect(s, preset ? preset.id : '');
    dom.llmEffortSelect.value = effort;
    dom.llmModelInput.value = model;
    if (dom.llmApiBaseInput) dom.llmApiBaseInput.value = base;
    if (dom.llmApiKeyInput) dom.llmApiKeyInput.value = '';
    if (dom.llmAllowCustomHost) dom.llmAllowCustomHost.checked = false;
    if (dom.llmProfileIdInput) {
      dom.llmProfileIdInput.value =
        remembered && remembered.profile_id && !['custom', 'default', 'unconfigured'].includes(remembered.profile_id)
          ? remembered.profile_id
          : isConfigured && s.profile_id && !['custom', 'default'].includes(s.profile_id)
            ? s.profile_id
            : '';
    }
    if (dom.llmApiKeyEnvInput) dom.llmApiKeyEnvInput.value = '';
    clearLlmFetchedModels();
    if (preset) {
      if (!dom.llmModelInput.value && preset.default_model) dom.llmModelInput.value = preset.default_model;
      if (!dom.llmApiBaseInput.value && preset.api_base) dom.llmApiBaseInput.value = preset.api_base;
      syncLlmPresetNotes(s);
    } else {
      syncLlmPresetNotes(s);
    }
  }

  function openLlmSetupModal(returnEl) {
    const s = state || { llm_configured: false, profiles: [] };
    closePopover(dom.sessionMenu, false);
    llmProfilesKey = '';
    llmPresetsKey = '';
    dom.llmModalStatus.textContent = '';
    dom.llmModalApply.disabled = false;
    openModalFrom(dom.llmModal, returnEl || dom.sessionBtn);
    populateLlmModalInputs(s);
    syncLlmProviderAvailability();
    renderLlmProfiles(s);
  }

  function renderLlmModal(s) {
    const isConfigured = s.llm_configured !== false;
    if (!isConfigured) {
      dom.llmConfigValue.textContent = 'Not configured';
      if (dom.llmUnconfiguredBanner) dom.llmUnconfiguredBanner.classList.remove('hidden');
      if (
        !llmAutoOpenedOnce &&
        !dom.llmModal.open &&
        !dom.loginDialog.open &&
        !window.__ONYX_CHAT_NO_AUTO_CONNECT
      ) {
        llmAutoOpenedOnce = true;
        openLlmSetupModal(dom.llmSetupOpenBtn || dom.sessionBtn);
      }
    } else {
      dom.llmConfigValue.textContent =
        `${s.provider ? `${s.provider}/${s.model || 'model'}` : (s.model || 'model')} · effort:${s.effort || 'auto'}`;
      if (dom.llmUnconfiguredBanner) dom.llmUnconfiguredBanner.classList.add('hidden');
    }
    if (!dom.llmModal.open) return;
    if (dom.llmProviderSelect && llmPresetsKey !== llmPresetsKeyOf(s)) {
      syncLlmPresetSelect(s, dom.llmProviderSelect.value);
      syncLlmPresetNotes(s);
    }
    renderLlmProfiles(s);
    syncLlmProviderAvailability();
  }

  dom.llmConfigBtn.addEventListener('click', () => openLlmSetupModal(dom.sessionBtn));
  if (dom.llmSetupOpenBtn) {
    dom.llmSetupOpenBtn.addEventListener('click', () => openLlmSetupModal(dom.llmSetupOpenBtn));
  }
  dom.llmModalClose.addEventListener('click', () => dom.llmModal.close());
  dom.llmModalCancel.addEventListener('click', () => dom.llmModal.close());
  dom.llmModal.addEventListener('close', () => {
    llmProfilesKey = '';
    llmPresetsKey = '';
    if (dom.llmApiKeyInput) dom.llmApiKeyInput.value = '';
    clearLlmFetchedModels();
    dom.llmModalStatus.textContent = '';
  });

  if (dom.llmProviderSelect) {
    dom.llmProviderSelect.addEventListener('change', () => {
      const s = state || { llm_configured: false, profiles: [] };
      const preset = llmSelectedPreset(s);
      applyLlmPresetToForm(s, preset, true);
      if (dom.llmProfileIdInput) dom.llmProfileIdInput.value = '';
      dom.llmModalStatus.textContent = '';
    });
  }

  if (dom.llmFetchModels) {
    dom.llmFetchModels.addEventListener('click', async () => {
      const s = state || { llm_configured: false, profiles: [] };
      const preset = llmSelectedPreset(s);
      const provider = preset ? preset.provider : dom.llmProviderSelect.value.trim();
      if (!provider) {
        dom.llmModalStatus.textContent = 'Select a provider or preset first.';
        if (dom.llmProviderSelect) dom.llmProviderSelect.focus();
        return;
      }
      dom.llmFetchModels.disabled = true;
      dom.llmModalStatus.textContent = 'Fetching models…';
      try {
        const data = await postLlmConfig({
          action: 'list_models',
          provider,
          api_base: dom.llmApiBaseInput ? dom.llmApiBaseInput.value.trim() : '',
          api_key: dom.llmApiKeyInput ? dom.llmApiKeyInput.value : '',
          api_key_env: dom.llmApiKeyEnvInput ? dom.llmApiKeyEnvInput.value.trim() : '',
          allow_custom_auth_host: Boolean(dom.llmAllowCustomHost && dom.llmAllowCustomHost.checked),
        });
        clearLlmFetchedModels();
        llmFetchedModels = Array.isArray(data.models) ? data.models : [];
        if (dom.llmModelOptions) {
          for (const m of llmFetchedModels) {
            const opt = document.createElement('option');
            opt.value = m.id;
            opt.label = m.name && m.name !== m.id ? `${m.name} (${m.id})` : m.id;
            dom.llmModelOptions.append(opt);
          }
        }
        if (!dom.llmModelInput.value.trim() && llmFetchedModels.length) {
          dom.llmModelInput.value = llmFetchedModels[0].id;
        }
        dom.llmModalStatus.textContent = `Loaded ${llmFetchedModels.length} model(s). Pick one in Model or type to filter.`;
      } catch (err) {
        dom.llmModalStatus.textContent = err.message;
      } finally {
        dom.llmFetchModels.disabled = false;
      }
    });
  }

  dom.llmModalApply.addEventListener('click', () => {
    const s = state || { llm_configured: false, profiles: [] };
    const preset = llmSelectedPreset(s);
    const provider = preset ? preset.provider : dom.llmProviderSelect.value.trim();
    if (!provider) {
      dom.llmModalStatus.textContent = 'Please select a provider or preset first.';
      dom.llmProviderSelect.focus();
      return;
    }
    const payload = {
      action: 'configure',
      provider,
      model: dom.llmModelInput.value.trim(),
      effort: dom.llmEffortSelect.value,
      api_base: dom.llmApiBaseInput ? dom.llmApiBaseInput.value.trim() : '',
      api_key: dom.llmApiKeyInput ? dom.llmApiKeyInput.value : '',
      api_key_env: dom.llmApiKeyEnvInput ? dom.llmApiKeyEnvInput.value.trim() : '',
      allow_custom_auth_host: Boolean(dom.llmAllowCustomHost && dom.llmAllowCustomHost.checked),
    };
    if (dom.llmProfileIdInput && dom.llmProfileIdInput.value.trim()) {
      payload.profile_id = dom.llmProfileIdInput.value.trim().toLowerCase();
    }
    dom.llmModalApply.disabled = true;
    dom.llmModalStatus.textContent = '';
    postLlmConfig(payload)
      .then(async () => {
        if (dom.llmApiKeyInput) dom.llmApiKeyInput.value = '';
        await refreshStateFromServer();
        if (dom.llmModal.open) dom.llmModal.close();
      })
      .catch((err) => {
        dom.llmModalStatus.textContent = err.message;
      })
      .finally(() => {
        dom.llmModalApply.disabled = false;
      });
  });

  if (dom.llmModalSaveProfile) {
    dom.llmModalSaveProfile.addEventListener('click', () => {
      const s = state || { llm_configured: false, profiles: [] };
      const preset = llmSelectedPreset(s);
      const provider = preset ? preset.provider : dom.llmProviderSelect.value.trim();
      const profileId = dom.llmProfileIdInput ? dom.llmProfileIdInput.value.trim() : '';
      if (!provider) {
        dom.llmModalStatus.textContent = 'Select a provider or preset before saving a profile.';
        dom.llmProviderSelect.focus();
        return;
      }
      if (!profileId) {
        dom.llmModalStatus.textContent = 'Enter a lowercase profile ID (e.g. local-ollama).';
        if (dom.llmProfileIdInput) dom.llmProfileIdInput.focus();
        return;
      }
      const payload = {
        action: 'save_profile',
        profile_id: profileId,
        provider,
        model: dom.llmModelInput.value.trim(),
        effort: dom.llmEffortSelect.value,
        api_base: dom.llmApiBaseInput ? dom.llmApiBaseInput.value.trim() : '',
        api_key: dom.llmApiKeyInput ? dom.llmApiKeyInput.value : '',
        api_key_env: dom.llmApiKeyEnvInput ? dom.llmApiKeyEnvInput.value.trim() : '',
        allow_custom_auth_host: Boolean(dom.llmAllowCustomHost && dom.llmAllowCustomHost.checked),
      };
      dom.llmModalSaveProfile.disabled = true;
      dom.llmModalStatus.textContent = '';
      postLlmConfig(payload)
        .then(async () => {
          if (dom.llmApiKeyInput) dom.llmApiKeyInput.value = '';
          llmProfilesKey = '';
          dom.llmModalStatus.textContent = `Saved profile "${profileId}" metadata to ~/.onyx/config.toml (API key was NOT saved).`;
          await refreshStateFromServer();
        })
        .catch((err) => {
          dom.llmModalStatus.textContent = err.message;
        })
        .finally(() => {
          dom.llmModalSaveProfile.disabled = false;
        });
    });
  }

  // Workspace Trust Dialog
  dom.trustPill.addEventListener('click', () => openModalFrom(dom.trustDialog, dom.trustPill));
  dom.trustDialogClose.addEventListener('click', () => dom.trustDialog.close());
  dom.trustCancelBtn.addEventListener('click', () => dom.trustDialog.close());
  dom.trustApproveBtn.addEventListener('click', () => {
    dom.trustDialog.close();
    sendCommand('/trust').catch((err) => reportError(err.message));
  });

  // Full Goal Inspection Dialog (strict 1-line banner, expands only on intentional click)
  dom.agentBannerGoal.addEventListener('click', () => {
    if (!focusedGoalFull) return;
    dom.goalDialogText.textContent = focusedGoalFull;
    dom.goalDialog.showModal();
  });
  dom.goalDialogClose.addEventListener('click', () => dom.goalDialog.close());

  // Textarea ergonomics + `/` & `@` autocomplete
  function autoResizeTextarea() {
    dom.promptInput.style.height = 'auto';
    dom.promptInput.style.height = `${Math.min(dom.promptInput.scrollHeight, 160)}px`;
  }

  dom.promptInput.addEventListener('input', () => {
    autoResizeTextarea();
    updateAutocomplete();
  });

  dom.promptInput.addEventListener('keydown', (e) => {
    if (!dom.autocomplete.classList.contains('hidden')) {
      if (e.key === 'ArrowDown') {
        e.preventDefault();
        acSelected = (acSelected + 1) % acItems.length;
        renderAutocomplete();
        return;
      }
      if (e.key === 'ArrowUp') {
        e.preventDefault();
        acSelected = (acSelected - 1 + acItems.length) % acItems.length;
        renderAutocomplete();
        return;
      }
      if (e.key === 'Tab' || (e.key === 'Enter' && !e.shiftKey)) {
        e.preventDefault();
        acceptAutocomplete(acSelected);
        return;
      }
      if (e.key === 'Escape') {
        e.preventDefault();
        closeAutocomplete();
        return;
      }
    }
    if (e.key === 'Enter' && !e.shiftKey) {
      e.preventDefault();
      dom.composerForm.requestSubmit();
    }
  });

  function closeAutocomplete() {
    acItems = [];
    acTriggerKind = null;
    dom.autocomplete.classList.add('hidden');
    dom.autocomplete.replaceChildren();
  }

  function updateAutocomplete() {
    const val = dom.promptInput.value;
    const pos = dom.promptInput.selectionStart ?? val.length;
    const before = val.slice(0, pos);

    if (before.startsWith('/') && !before.includes(' ')) {
      const q = before.toLowerCase();
      acTriggerKind = '/';
      acItems = SLASH_HINTS.filter((h) => h.key.toLowerCase().startsWith(q));
      acSelected = 0;
      if (acItems.length > 0) renderAutocomplete();
      else closeAutocomplete();
      return;
    }

    const atMatch = /(^|\s)@([^\s@]*)$/.exec(before);
    if (atMatch) {
      const query = atMatch[2];
      acTriggerKind = '@';
      clearTimeout(acQueryTimer);
      acQueryTimer = setTimeout(async () => {
        try {
          const data = await apiJson(`/api/v1/files?q=${encodeURIComponent(query)}`, { method: 'GET' });
          acItems = (data.files || []).map((f) => ({ key: f, desc: 'workspace file' }));
          acSelected = 0;
          if (acItems.length > 0) renderAutocomplete();
          else closeAutocomplete();
        } catch (_) {
          closeAutocomplete();
        }
      }, 90);
      return;
    }

    closeAutocomplete();
  }

  function renderAutocomplete() {
    dom.autocomplete.replaceChildren();
    acItems.forEach((item, idx) => {
      const btn = document.createElement('button');
      btn.type = 'button';
      btn.className = idx === acSelected ? 'ac-item is-selected' : 'ac-item';
      btn.setAttribute('role', 'option');
      btn.setAttribute('aria-selected', idx === acSelected ? 'true' : 'false');

      const k = document.createElement('span');
      k.className = 'ac-key';
      k.textContent = acTriggerKind === '@' ? `@${item.key}` : item.key;

      const d = document.createElement('span');
      d.className = 'ac-desc';
      d.textContent = item.desc;

      btn.append(k, d);
      btn.addEventListener('click', () => acceptAutocomplete(idx));
      dom.autocomplete.append(btn);
    });
    dom.autocomplete.classList.remove('hidden');
  }

  function acceptAutocomplete(idx) {
    const item = acItems[idx];
    if (!item) return;
    const val = dom.promptInput.value;
    const pos = dom.promptInput.selectionStart ?? val.length;
    const before = val.slice(0, pos);
    const after = val.slice(pos);

    if (acTriggerKind === '/') {
      dom.promptInput.value = `${item.key} ${after}`.trimStart();
    } else if (acTriggerKind === '@') {
      const replaced = before.replace(/(^|\s)@[^\s@]*$/, `$1@${item.key} `);
      dom.promptInput.value = replaced + after;
    }
    closeAutocomplete();
    dom.promptInput.focus();
    autoResizeTextarea();
  }

  function formatTokens(n) {
    if (n >= 1_000_000) return `${(n / 1_000_000).toFixed(1)}M`;
    if (n >= 1_000) return `${(n / 1_000).toFixed(1)}k`;
    return String(n || 0);
  }

  function appendFormattedProse(parent, text) {
    const parts = String(text || '').split(/```/);
    for (let i = 0; i < parts.length; i++) {
      const chunk = parts[i];
      if (i % 2 === 1) {
        const nl = chunk.indexOf('\n');
        const codeText = nl >= 0 ? chunk.slice(nl + 1) : chunk;
        const pre = document.createElement('pre');
        pre.className = 'code-block';
        const code = document.createElement('code');
        code.textContent = codeText.replace(/\n$/, '');
        pre.append(code);
        parent.append(pre);
      } else if (chunk.trim()) {
        const p = document.createElement('p');
        const inlineParts = chunk.split(/(`[^`\n]+`)/g);
        for (const seg of inlineParts) {
          if (seg.startsWith('`') && seg.endsWith('`') && seg.length > 2) {
            const c = document.createElement('code');
            c.className = 'inline-code';
            c.textContent = seg.slice(1, -1);
            p.append(c);
          } else {
            p.append(document.createTextNode(seg));
          }
        }
        parent.append(p);
      }
    }
  }

  function buildSubagentCard(job, showTitlePrefix) {
    const card = document.createElement('article');
    card.className = 'bg-subagent-card';

    const header = document.createElement('header');
    const title = document.createElement('span');
    title.className = 'bg-subagent-id';
    // `SDD-10` Fase 4: badge del driver en tarjetas externas (`[bg #job_id] → opencode`);
    // el driver nativo es el default y no se muestra.
    const driverSuffix = job.driver && job.driver !== 'native' ? ` → ${job.driver}` : '';
    title.textContent = `${showTitlePrefix ? '[bg #' : '#'}${job.job_id}${showTitlePrefix ? ']' : ''}${driverSuffix}`;
    const badge = document.createElement('span');
    badge.className = 'pill pill-mono';
    if (job.status === 'done' || job.status === 'merged') badge.classList.add('pill-live');
    else if (job.status === 'failed') badge.classList.add('pill-danger');
    badge.textContent = job.status;
    header.append(title, badge);

    const filesCount = Array.isArray(job.touched_files) ? job.touched_files.length : 0;
    const meta = document.createElement('p');
    meta.className = 'bg-subagent-meta';
    meta.textContent = `${job.branch || ''} · ${filesCount} file(s)${job.goal ? ` · ${job.goal}` : ''}`;

    card.append(header, meta);

    const canMerge = job.status === 'done' || (job.status === 'failed' && filesCount > 0);
    const canDiscard = ['running', 'done', 'failed'].includes(job.status);
    if (canMerge || canDiscard) {
      const footer = document.createElement('footer');
      const lockActions = () => {
        footer.querySelectorAll('button').forEach((btn) => {
          btn.disabled = true;
        });
      };
      if (canMerge) {
        const mergeBtn = document.createElement('button');
        mergeBtn.type = 'button';
        mergeBtn.className = 'chip-btn is-active';
        mergeBtn.textContent = 'Merge';
        mergeBtn.title = `3-way merge ${job.job_id} into root`;
        mergeBtn.addEventListener('click', () => {
          lockActions();
          dom.agentDialog.close();
          sendCommand(`/merge ${job.job_id}`).catch(() => {});
        });
        footer.append(mergeBtn);
      }
      if (canDiscard) {
        const discardBtn = document.createElement('button');
        discardBtn.type = 'button';
        discardBtn.className = 'chip-btn chip-btn-stop';
        discardBtn.textContent = job.status === 'running' ? 'Stop' : 'Discard';
        discardBtn.title = `Discard worktree ${job.job_id}`;
        discardBtn.addEventListener('click', () => {
          lockActions();
          dom.agentDialog.close();
          sendCommand(`/discard ${job.job_id}`).catch(() => {});
        });
        footer.append(discardBtn);
      }
      card.append(footer);
    }
    return card;
  }

  function renderAgentPicker(s) {
    dom.agentList.replaceChildren();
    const hasGraphAgents = Array.isArray(s.agents) && s.agents.length > 0;
    const hasBg = Array.isArray(s.subagents) && s.subagents.length > 0;
    if (!hasGraphAgents && !hasBg) {
      const p = document.createElement('p');
      p.className = 'empty-note';
      p.textContent = 'No active agents yet.';
      dom.agentList.append(p);
      return;
    }
    for (const ag of (s.agents || [])) {
      const btn = document.createElement('button');
      btn.type = 'button';
      btn.className = ag.id === s.focused_agent_id ? 'agent-row-btn is-focused' : 'agent-row-btn';

      const left = document.createElement('div');
      const title = document.createElement('div');
      title.className = 'agent-row-title';
      title.textContent = `#${ag.id} ${ag.name} (${ag.is_root ? 'root' : 'sub'})`;
      const goal = document.createElement('div');
      goal.className = 'agent-row-goal';
      goal.textContent = ag.goal;
      left.append(title, goal);

      const badge = document.createElement('span');
      badge.className = 'pill pill-mono';
      badge.textContent = ag.state;

      btn.append(left, badge);
      btn.addEventListener('click', async () => {
        dom.agentDialog.close();
        await apiJson('/api/v1/focus', {
          method: 'POST',
          body: JSON.stringify({ agent_id: ag.id }),
        }).catch(() => {});
      });
      dom.agentList.append(btn);
    }
    if (hasBg) {
      for (const job of s.subagents) {
        dom.agentList.append(buildSubagentCard(job, true));
      }
    }
  }

  // ── Two-level announcement queue (add-announce-queue) ──────────────────────
  const announceState = {
    high: [],
    normal: [],
    flushTimer: null,
    lastHighAt: 0,
  };

  function resolveLiveTarget(priority) {
    const openDialogs = Array.from(document.querySelectorAll('dialog[open]'));
    for (let i = openDialogs.length - 1; i >= 0; i--) {
      const sr = openDialogs[i].querySelector('[data-sr]');
      if (sr) return sr;
    }
    return priority === 'high' ? dom.srAlert : dom.srStatus;
  }

  function formatBucket(items) {
    const dedup = [];
    const seen = new Set();
    for (const item of items) {
      if (seen.has(item.msg)) continue;
      seen.add(item.msg);
      dedup.push(item);
    }
    if (dedup.length <= 3) return dedup.map((x) => x.msg).join(' ');
    const pinned = dedup.filter((x) => x.pinned);
    const regular = dedup.filter((x) => !x.pinned);
    const keepSlots = Math.max(0, 3 - pinned.length);
    const keptRegular = keepSlots > 0 ? regular.slice(-keepSlots) : [];
    const collapsedCount = regular.length - keptRegular.length;
    const out = pinned.concat(keptRegular).map((x) => x.msg);
    if (collapsedCount > 0) out.push(`${collapsedCount} more updates`);
    return out.join(' ');
  }

  function writeAnnouncement(text, priority) {
    if (!text) return;
    if (typeof document.ariaNotify === 'function') {
      try {
        document.ariaNotify(text, { priority: priority === 'high' ? 'high' : 'normal' });
        return;
      } catch (_) {}
    }
    const target = resolveLiveTarget(priority);
    if (!target) return;
    target.textContent = '';
    target.textContent = text;
  }

  function flushAnnouncements() {
    announceState.flushTimer = null;
    if (announceState.high.length > 0) {
      const text = formatBucket(announceState.high);
      announceState.high = [];
      announceState.lastHighAt = Date.now();
      writeAnnouncement(text, 'high');
      if (announceState.normal.length > 0) {
        announceState.flushTimer = setTimeout(flushAnnouncements, 1000);
      }
      return;
    }
    if (announceState.normal.length > 0) {
      const sinceHigh = Date.now() - announceState.lastHighAt;
      if (announceState.lastHighAt > 0 && sinceHigh < 1000) {
        announceState.flushTimer = setTimeout(flushAnnouncements, 1000 - sinceHigh);
        return;
      }
      const text = formatBucket(announceState.normal);
      announceState.normal = [];
      writeAnnouncement(text, 'normal');
    }
  }

  function announce(msg, opts = {}) {
    const text = String(msg || '').trim();
    if (!text) return;
    const priority = opts && opts.priority === 'high' ? 'high' : 'normal';
    const delayMs = Math.max(0, Number((opts && opts.delayMs) || 0));
    const pinned = Boolean(opts && opts.pinned);
    const enqueue = () => {
      announceState[priority].push({ msg: text, pinned });
      if (!announceState.flushTimer) {
        announceState.flushTimer = setTimeout(flushAnnouncements, 200);
      }
    };
    if (delayMs > 0) setTimeout(enqueue, delayMs);
    else enqueue();
  }

  function announceAlert(msg, opts = {}) {
    announce(msg, Object.assign({}, opts, { priority: 'high' }));
  }

  let lastAnnouncedApprovalKey = null;
  let untrustedAnnounced = false;
  let ctxChipVisible = false;
  let ctx80Announced = false;
  const announcedFailedJobs = new Set();
  let lastPlanSig = null;
  let lastServicesSig = null;
  let lastSubagentsSig = null;

  function renderState(s) {
    state = s;
    renderLlmModal(s);
    const mode = s.mode || 'BUILD';
    dom.modeBtn.textContent = `Mode: ${mode}`;
    dom.modeBtn.dataset.mode = mode;
    dom.modeBtn.classList.toggle('is-plan', mode !== 'BUILD');
    dom.sandboxPill.textContent = s.sandbox_badge || 'workspace';

    const isUntrusted = Boolean(s.untrusted);
    dom.trustPill.classList.toggle('hidden', !isUntrusted);
    if (isUntrusted && !untrustedAnnounced) {
      untrustedAnnounced = true;
      announce('Workspace untrusted: project rules and services are blocked.', { priority: 'normal' });
    } else if (!isUntrusted) {
      untrustedAnnounced = false;
    }

    renderTimeDebugBar(s);
    updateComposerFreezeUI();
    renderDriverSelect(s);

    if (s.vault_label) {
      dom.vaultPill.textContent = s.vault_label;
      dom.vaultRow.classList.remove('hidden');
    } else {
      dom.vaultRow.classList.add('hidden');
    }

    const agents = s.agents || [];
    const bgJobs = Array.isArray(s.subagents) ? s.subagents : [];
    const activeBgCount = bgJobs.filter((j) => j.status === 'running').length;
    const subCount = agents.filter((a) => !a.is_root).length;
    const focused = agents.find((a) => a.id === s.focused_agent_id) || agents[0] || null;
    dom.agentsLabel.textContent = `Agent #${focused ? focused.id : 1}`;
    const agentMetaParts = [];
    if (subCount > 0) agentMetaParts.push(`sub:${subCount}`);
    if (activeBgCount > 0) agentMetaParts.push(`bg:${activeBgCount}`);
    dom.agentsMeta.textContent = agentMetaParts.join(' · ');

    // Any agent busy rotates the real orbital openOnyx emblem
    const anyActive = agents.some((a) =>
      ['thinking', 'acting', 'waiting_children', 'waiting_approval'].includes(a.state)
    );
    const anyBusy = !s.pending_approval && agents.some((a) =>
      ['thinking', 'acting', 'waiting_children'].includes(a.state)
    );
    dom.brandLogo.classList.toggle('onyx-spinning', anyBusy);
    dom.brandOrbitBtn.classList.toggle('is-busy', anyBusy);
    dom.stopBtn.classList.toggle('hidden', !anyActive);
    const hasSubActive = agents.some((a) =>
      !a.is_root && ['thinking', 'acting', 'waiting_children', 'waiting_approval'].includes(a.state)
    );
    dom.stopBtn.textContent = hasSubActive ? '■ Stop sub' : '■ Stop';

    // Context telemetry + 80/75 hysteresis chip (add-topbar-conditional-chips)
    const tel = s.telemetry || {};
    const pct = Math.min(100, Math.max(0, Number(tel.context_fill_pct || 0)));
    dom.ctxBarFill.style.inlineSize = `${pct}%`;
    dom.ctxBarFill.classList.toggle('is-warn', pct >= 60 && pct < 80);
    dom.ctxBarFill.classList.toggle('is-high', pct >= 80);
    dom.ctxLabel.textContent = `ctx ${pct}%`;
    if (pct >= 80) {
      ctxChipVisible = true;
      if (!ctx80Announced) {
        ctx80Announced = true;
        announce(`Context window at ${pct}%.`, { priority: 'normal' });
      }
    } else if (pct < 75) {
      ctxChipVisible = false;
      ctx80Announced = false;
    }
    dom.ctxChip.classList.toggle('hidden', !ctxChipVisible);
    if (ctxChipVisible) {
      dom.ctxChip.textContent = pct >= 90 ? `▲ ctx ${pct}%` : `◔ ctx ${pct}%`;
    }

    const costText = tel.estimated_cost_usd == null
      ? 'unknown'
      : `$${Number(tel.estimated_cost_usd).toFixed(4)}`;
    if (dom.costBadge.textContent !== costText) dom.costBadge.textContent = costText;
    dom.telIn.textContent = formatTokens(tel.input_tokens);
    dom.telCache.textContent = formatTokens(tel.cached_tokens);
    dom.telOut.textContent = formatTokens(tel.output_tokens);
    dom.telThink.textContent = formatTokens(tel.thinking_tokens);

    // Agent banner emblem
    if (focused) {
      const busy = ['thinking', 'acting', 'waiting_children'].includes(focused.state);
      const waitingApproval = focused.state === 'waiting_approval';
      dom.agentEmblemWrap.classList.toggle('is-busy', busy);
      dom.agentEmblemWrap.classList.toggle('is-approval', waitingApproval);
      dom.agentEmblem.classList.toggle('onyx-spinning', busy);
      dom.agentBusyProgress.classList.toggle('hidden', !busy);
      dom.agentBannerName.textContent = `#${focused.id} ${focused.name} [${focused.state}]`;
      focusedGoalFull = (focused.goal || '').trim();
      const singleLineGoal = focusedGoalFull.replace(/\s+/g, ' ');
      dom.agentBannerGoal.textContent = singleLineGoal || 'Active session';
      dom.agentBannerGoal.disabled = !focusedGoalFull;
      dom.agentBannerGoal.title = focusedGoalFull ? 'Click to view full goal' : '';
    } else {
      dom.agentEmblemWrap.classList.remove('is-busy', 'is-approval');
      dom.agentEmblem.classList.remove('onyx-spinning');
      dom.agentBusyProgress.classList.add('hidden');
      dom.agentBannerName.textContent = 'Ready';
      focusedGoalFull = '';
      dom.agentBannerGoal.textContent = 'Type a goal or slash command below.';
      dom.agentBannerGoal.disabled = true;
      dom.agentBannerGoal.title = '';
    }

    // Queue bar
    const queued = s.queued_prompts || [];
    if (queued.length > 0) {
      dom.queueLabel.textContent = `queued:${queued.length} — next: "${queued[0]}"`;
      dom.queueBar.classList.remove('hidden');
    } else {
      dom.queueBar.classList.add('hidden');
    }

    // Approval dock (never folded) + drawer approval shortcut
    if (s.pending_approval) {
      const p = s.pending_approval;
      const approvalKey = `${p.request}:${p.agent_id}:${p.tool}`;
      if (approvalKey !== lastAnnouncedApprovalKey) {
        lastAnnouncedApprovalKey = approvalKey;
        announce(
          `Approval required: ${p.tool} requested by agent #${p.agent_id}` +
            (p.impact && p.impact.summary_line ? ` — ${p.impact.summary_line}` : '') +
            '.',
          { priority: 'normal', pinned: true }
        );
      }
      dom.approvalTool.textContent = p.tool;
      dom.approvalAgent.textContent = `agent #${p.agent_id} ${p.agent_name || ''}`.trim();
      dom.approvalArgs.textContent = p.args || '';

      const isHard = Boolean(p.impact && p.impact.hard_threshold_hit);
      dom.approvalCard.classList.toggle('is-hard-impact', isHard);
      if (p.impact && p.impact.summary_line) {
        dom.approvalImpact.textContent = p.impact.summary_line;
        dom.approvalImpact.classList.toggle('is-hard', isHard);
        dom.approvalImpact.classList.remove('hidden');
      } else {
        dom.approvalImpact.classList.add('hidden');
      }

      if (p.diff) {
        dom.approvalDiff.replaceChildren();
        for (const rawLine of p.diff.split('\n')) {
          const lineEl = document.createElement('div');
          lineEl.className = 'diff-line';
          if (rawLine.startsWith('+') && !rawLine.startsWith('+++')) lineEl.classList.add('is-add');
          else if (rawLine.startsWith('-') && !rawLine.startsWith('---')) lineEl.classList.add('is-del');
          else if (rawLine.startsWith('@@')) lineEl.classList.add('is-hunk');
          lineEl.textContent = rawLine;
          dom.approvalDiff.append(lineEl);
        }
        dom.approvalDiff.classList.remove('hidden');
      } else {
        dom.approvalDiff.classList.add('hidden');
      }
      dom.approvalDock.classList.remove('hidden');
      dom.drawerApprovalNote.classList.remove('hidden');
    } else {
      dom.approvalDock.classList.add('hidden');
      dom.drawerApprovalNote.classList.add('hidden');
      lastAnnouncedApprovalKey = null;
    }

    // Sidebar: Plan, Services, Subagents with render signatures (0 mutations when unchanged)
    const planText = typeof s.plan === 'string' ? s.plan : '';
    if (planText !== lastPlanSig) {
      lastPlanSig = planText;
      const planStatusText = planText.trim() ? 'Active' : 'Idle';
      if (dom.planBadge.textContent !== planStatusText) dom.planBadge.textContent = planStatusText;
      if (planText.trim()) {
        const list = document.createElement('div');
        list.className = 'plan-lines';
        for (const rawLine of planText.split(/\r?\n/)) {
          if (!rawLine.trim()) continue;
          const match = rawLine.match(/^\s*(\[(x|>| )\])\s*(.*)$/);
          if (match) {
            const marker = match[1];
            const stepText = match[3];
            const stateClass =
              marker === '[x]'
                ? 'plan-step--pass'
                : marker === '[>]'
                  ? 'plan-step--active'
                  : 'plan-step--pending';
            const row = document.createElement('div');
            row.className = `plan-step ${stateClass}`;
            const badge = document.createElement('span');
            badge.className = 'plan-marker';
            badge.textContent = marker;
            const textSpan = document.createElement('span');
            textSpan.className = 'plan-text';
            textSpan.textContent = stepText;
            row.append(badge, textSpan);
            list.appendChild(row);
          } else {
            const expl = document.createElement('div');
            expl.className = 'plan-expl';
            expl.textContent = rawLine;
            list.appendChild(expl);
          }
        }
        dom.planBody.replaceChildren(list);
      } else {
        const p = document.createElement('p');
        p.className = 'empty-note';
        p.textContent = 'No active plan steps yet.';
        dom.planBody.replaceChildren(p);
      }
    }

    const servicesText = typeof s.services === 'string' ? s.services : '';
    if (servicesText !== lastServicesSig) {
      lastServicesSig = servicesText;
      const trimmedSvc = servicesText.trim();
      const svcCount = trimmedSvc ? trimmedSvc.split('\n').filter((l) => l.trim().length > 0).length : 0;
      const svcStatusText = svcCount > 0 ? `${svcCount} ${svcCount === 1 ? 'line' : 'lines'}` : 'none';
      if (dom.servicesStatus.textContent !== svcStatusText) dom.servicesStatus.textContent = svcStatusText;
      if (trimmedSvc) {
        const pre = document.createElement('pre');
        pre.className = 'services-lines';
        pre.textContent = servicesText;
        dom.servicesBody.replaceChildren(pre);
      } else {
        const p = document.createElement('p');
        p.className = 'empty-note';
        p.textContent = 'No sprout.toml services loaded.';
        dom.servicesBody.replaceChildren(p);
      }
    }

    const subSig = JSON.stringify(
      bgJobs.map((j) => [j.job_id, j.status, j.branch, (j.touched_files || []).length, j.goal, j.driver])
    );
    if (subSig !== lastSubagentsSig) {
      lastSubagentsSig = subSig;
      if (bgJobs.length > 0) {
        dom.subagentsCard.classList.remove('hidden');
        const subStatusText = `${activeBgCount} active`;
        if (dom.subagentsBadge.textContent !== subStatusText) dom.subagentsBadge.textContent = subStatusText;
        const list = document.createElement('div');
        list.className = 'bg-subagents-list';
        for (const job of bgJobs) {
          list.append(buildSubagentCard(job, false));
          if (job.status === 'failed') {
            const failKey = `${job.job_id}:failed`;
            if (!announcedFailedJobs.has(failKey)) {
              announcedFailedJobs.add(failKey);
              // Forced-open transiently without stealing focus or opening sidebar/drawer
              setPanelOpenProgrammatic(dom.subagentsCard, true);
              pendingPanelAlerts += 1;
              updatePanelAlertsUI();
              announce(`Background subagent #${job.job_id} failed.`, { priority: 'normal', pinned: true });
            }
          }
        }
        dom.subagentsBody.replaceChildren(list);
      } else {
        dom.subagentsCard.classList.add('hidden');
        dom.subagentsBody.replaceChildren();
      }
    }

    // Conversation & transparent trace stream
    if (wsPanel) wsPanel.onState(s, focused);
    const wasNearBottom = (dom.messages.scrollHeight - dom.messages.scrollTop - dom.messages.clientHeight) < 88;
    renderMessages(focused, liveStream || s.stream_preview, s.tick || 0);
    if (wasNearBottom) {
      dom.messages.scrollTop = dom.messages.scrollHeight;
    }
  }

  function summarizeToolCall(rawText) {
    const trimmed = String(rawText || '').trim();
    let toolName = '';
    let argsRaw = '';
    let parsedObj = null;

    if (trimmed.startsWith('{')) {
      try {
        const obj = JSON.parse(trimmed);
        if (obj && typeof obj === 'object') {
          toolName = obj.tool || obj.name || '';
          parsedObj = obj.args && typeof obj.args === 'object' ? obj.args : obj;
        }
      } catch (_) {}
    }

    if (!toolName) {
      const m = /^([a-zA-Z0-9_.:-]+)(?:\s+([\s\S]*))?$/.exec(trimmed);
      if (m) {
        toolName = m[1];
        argsRaw = (m[2] || '').trim();
        if (argsRaw.startsWith('{')) {
          try { parsedObj = JSON.parse(argsRaw); } catch (_) {}
        }
      }
    }

    let summary = '';
    if (parsedObj && typeof parsedObj === 'object') {
      const p = parsedObj.path || parsedObj.file || parsedObj.rel_path || '';
      if (p) {
        if (parsedObj.start_line || parsedObj.end_line) {
          summary = `${p} (L${parsedObj.start_line || 1}–L${parsedObj.end_line || '…'})`;
        } else if (Array.isArray(parsedObj.edits)) {
          summary = `${p} (${parsedObj.edits.length} edits)`;
        } else {
          summary = String(p);
        }
      } else if (parsedObj.command) {
        summary = String(parsedObj.command);
      } else if (parsedObj.symbol) {
        summary = String(parsedObj.symbol);
      } else if (parsedObj.pattern || parsedObj.query) {
        summary = String(parsedObj.pattern || parsedObj.query);
      } else if (parsedObj.name) {
        summary = String(parsedObj.name);
      } else if (parsedObj.goal) {
        summary = String(parsedObj.goal);
      } else if (parsedObj.service || parsedObj.id) {
        summary = String(parsedObj.service || parsedObj.id);
      } else if (Array.isArray(parsedObj.steps)) {
        summary = `${parsedObj.steps.length} plan steps`;
      } else {
        const keys = Object.keys(parsedObj).filter((k) => k !== 'tool' && k !== 'name');
        summary = keys.map((k) => `${k}=${JSON.stringify(parsedObj[k])}`).join(' ');
      }
    } else {
      summary = argsRaw.split('\n')[0] || trimmed.split('\n')[0];
    }

    const formattedPayload = parsedObj
      ? JSON.stringify(parsedObj, null, 2)
      : trimmed;

    return {
      toolName,
      summary: summary.slice(0, 140),
      payload: formattedPayload,
    };
  }

  function summarizeObservation(rawText) {
    const text = String(rawText || '');
    const lines = text.split('\n').filter((l) => l.trim().length > 0);
    const first = (lines[0] || '(empty output)').trim();
    const suffix = lines.length > 1 ? ` · ${lines.length} lines` : '';
    return {
      summary: `${first.slice(0, 115)}${suffix}`,
      payload: text,
    };
  }

  // `FIX-52`: firma de una entry del transcript (kind/seq/tick + contenido
  // completo: detecta edición in-place aunque conserve la longitud).
  function entrySig(entry, i) {
    const kind = entry.kind || 'trace';
    const text = entry.text || '';
    const seq = entry.seq != null ? entry.seq : i;
    const tick = entry.tick != null ? entry.tick : 0;
    return `${kind}|${seq}|${tick}|${text}`;
  }

  function buildEntryNode(focused, entry, i, canEditMem) {
    const kind = entry.kind || 'trace';
    const text = entry.text || '';
    const seq = entry.seq != null ? entry.seq : i;
    const tick = entry.tick != null ? entry.tick : 0;

    let card;
    if (kind === 'user') {
      card = buildMessageCard('user', 'You', text, false);
    } else if (kind === 'say' || kind === 'result') {
      card = buildMessageCard('assistant', 'openOnyx', text, false);
    } else if (kind === 'system') {
      card = buildSystemCard(text, tick);
    } else {
      card = buildToolCard(focused.id, seq, kind, text, tick);
    }

    // `SDD-07` Fase 4A: memorias del root con `seq >= 0` exponen
    // ✎/× solo bajo TIME FROZEN (sellado vía `/graph edit-mem|drop-mem`).
    if (canEditMem && Number(seq) >= 0) {
      card = attachMemActions(card, Number(seq), text);
    }
    return card;
  }

  function buildWelcomeCard() {
    const card = document.createElement('div');
    card.className = 'welcome-card';
    const logo = document.createElement('img');
    logo.className = 'welcome-logo';
    logo.src = '/logo.jpg';
    logo.alt = 'openOnyx';
    logo.width = 68;
    logo.height = 68;
    const h2 = document.createElement('h2');
    h2.textContent = 'openOnyx Ready';
    const p = document.createElement('p');
    p.textContent = 'Deterministic coding agent with transparent execution trace, Scent impact analysis, Sprout orchestration, and Session Vault snapshots.';
    const prompts = document.createElement('div');
    prompts.className = 'welcome-prompts';
    for (const sample of ['Summarize this repository architecture', '/services', '/mode plan']) {
      const b = document.createElement('button');
      b.type = 'button';
      b.className = 'chip-btn';
      b.textContent = sample;
      b.addEventListener('click', () => sendCommand(sample).catch((err) => reportError(err.message)));
      prompts.append(b);
    }
    card.append(logo, h2, p, prompts);
    return card;
  }

  function renderMessages(focused, streamPreview, currentTick) {
    const memory = (focused && Array.isArray(focused.memory)) ? focused.memory : [];
    const lastEntry = memory.length > 0 ? memory[memory.length - 1] : null;
    // `SDD-07` Fase 4A: el estado de freeze entra en la key para que los
    // botones ✎/× de memoria aparezcan/desaparezcan al congelar/descongelar.
    const td = (state && state.time_debug) || null;
    const memFrozen = Boolean(td && td.frozen);
    const canEditMem = Boolean(focused && focused.is_root && memFrozen);
    // `SDD-07` Fase 4B (pulido): `cursor_tick` + longitud total del texto de
    // la memoria en la key — re-render garantizado al cambiar de tick en
    // preview o al editar una memoria antigua in-place con ✎ (misma
    // longitud, distinto contenido).
    const memTextTotal = memory.reduce((acc, m) => acc + (m.text || '').length, 0);
    const historyKey = focused
      ? `${focused.id}|${focused.goal}|${memory.length}|${lastEntry ? lastEntry.seq : 0}|${lastEntry ? (lastEntry.text || '').length : 0}|${memTextTotal}|${td ? td.cursor_tick : 0}|${traceMode}|${memFrozen ? 'F' : 'L'}`
      : 'empty';

    if (historyKey !== lastHistoryKey) {
      lastHistoryKey = historyKey;

      const empty = !focused || (memory.length === 0 && !focused.goal);
      const sameContext =
        !empty &&
        renderedEntries.agentId === focused.id &&
        renderedEntries.goal === (focused.goal || '') &&
        renderedEntries.mode === traceMode &&
        renderedEntries.frozen === canEditMem &&
        renderedEntries.cursor === (td ? td.cursor_tick : 0);

      if (!sameContext) {
        // Cambio de contexto (agente, goal, modo de trace, freeze, scrub de
        // tick, estado vacío): rebuild completo.
        historyContainer.replaceChildren();
        renderedEntries = {
          agentId: empty ? null : focused.id,
          goal: empty ? null : focused.goal || '',
          mode: traceMode,
          frozen: canEditMem,
          cursor: td ? td.cursor_tick : 0,
          items: [],
        };
        if (empty) {
          historyContainer.append(buildWelcomeCard());
        } else {
          if (focused.goal) {
            historyContainer.append(buildMessageCard('user', 'You', focused.goal, false));
          }
          for (let i = 0; i < memory.length; i++) {
            const node = buildEntryNode(focused, memory[i], i, canEditMem);
            historyContainer.append(node);
            renderedEntries.items.push({
              sig: entrySig(memory[i], i),
              node,
              tick: Number(memory[i].tick || 0),
            });
          }
        }
      } else {
        // `FIX-52`: mismo contexto → diff incremental: solo se reconstruye
        // desde la primera entrada divergente; el prefijo intacto conserva la
        // selección de texto del usuario.
        const items = renderedEntries.items;
        const n = memory.length;
        let prefix = 0;
        const minLen = Math.min(n, items.length);
        while (prefix < minLen && items[prefix].sig === entrySig(memory[prefix], prefix)) {
          prefix += 1;
        }
        if (prefix === n && prefix === items.length) {
          // Sin cambios en las entries (la key cambió por otro motivo): 0 DOM.
        } else {
          for (let i = items.length - 1; i >= prefix; i--) {
            items[i].node.remove();
          }
          items.length = prefix;
          for (let i = prefix; i < n; i++) {
            const node = buildEntryNode(focused, memory[i], i, canEditMem);
            historyContainer.append(node);
            items.push({
              sig: entrySig(memory[i], i),
              node,
              tick: Number(memory[i].tick || 0),
            });
          }
        }
      }
    }

    if (wsPanel) wsPanel.placeWorkspaceBlocks(focused);
    renderLiveActivity(focused, streamPreview, currentTick);
  }

  function ensureLiveCard() {
    if (liveCard.root) return liveCard;

    const card = document.createElement('article');
    card.className = 'trace-live-card';

    const head = document.createElement('div');
    head.className = 'trace-live-head';

    const orb = document.createElement('img');
    orb.className = 'msg-stream-orb onyx-spinning';
    orb.src = '/logo.jpg';
    orb.alt = '';
    orb.setAttribute('aria-hidden', 'true');
    orb.width = 16;
    orb.height = 16;

    const phaseLabel = document.createElement('span');
    const meta = document.createElement('span');
    meta.className = 'trace-live-meta';

    head.append(orb, phaseLabel, meta);

    const thoughtPre = document.createElement('pre');
    thoughtPre.className = 'live-thought hidden';

    const body = document.createElement('div');
    body.className = 'msg-body hidden';

    card.append(head, thoughtPre, body);

    liveCard.root = card;
    liveCard.phaseLabel = phaseLabel;
    liveCard.meta = meta;
    liveCard.thoughtPre = thoughtPre;
    liveCard.body = body;
    liveCard.lastStreamText = '';
    return liveCard;
  }

  function renderLiveActivity(focused, streamPreview, currentTick) {
    if (!focused) {
      if (liveSlot.childNodes.length) liveSlot.replaceChildren();
      liveCard.lastStreamText = '';
      return;
    }

    const isBusy = ['thinking', 'acting', 'waiting_children'].includes(focused.state);
    const hasStream = Boolean(
      streamPreview &&
      streamPreview.agent_id === focused.id &&
      (streamPreview.text || streamPreview.thought || streamPreview.thought_chars > 0)
    );

    if (!isBusy && !hasStream) {
      if (liveSlot.childNodes.length) liveSlot.replaceChildren();
      liveCard.lastStreamText = '';
      return;
    }

    const lc = ensureLiveCard();
    if (lc.root.parentNode !== liveSlot) {
      liveSlot.replaceChildren(lc.root);
    }

    const thoughtChars = hasStream
      ? Number(streamPreview.thought_chars || (streamPreview.thought ? streamPreview.thought.length : 0))
      : 0;
    const streamText = hasStream && streamPreview.text ? String(streamPreview.text) : '';
    const streamThought = hasStream && streamPreview.thought ? String(streamPreview.thought) : '';

    if (focused.state === 'acting') {
      lc.phaseLabel.textContent = 'Executing tool…';
    } else if (focused.state === 'waiting_children') {
      lc.phaseLabel.textContent = 'Waiting for subagent(s)…';
    } else if (streamText) {
      lc.phaseLabel.textContent = 'openOnyx · streaming…';
    } else if (thoughtChars > 0) {
      lc.phaseLabel.textContent = traceMode === 'full'
        ? `openOnyx · thinking (${formatTokens(thoughtChars)} chars)…`
        : `Thinking (${formatTokens(thoughtChars)} chars) · switch to Full to inspect`;
    } else {
      lc.phaseLabel.textContent = 'Thinking…';
    }

    const stepText = focused.max_steps > 0
      ? `step ${focused.steps || 0}/${focused.max_steps} · `
      : '';
    lc.meta.textContent = `${stepText}t${currentTick}`;

    // Option A: raw thought text is rendered ONLY on-demand in `Trace: Full` mode
    if (traceMode === 'full' && streamThought) {
      if (lc.thoughtPre.textContent !== streamThought) {
        lc.thoughtPre.textContent = streamThought;
        lc.thoughtPre.scrollTop = lc.thoughtPre.scrollHeight;
      }
      lc.thoughtPre.classList.remove('hidden');
    } else {
      lc.thoughtPre.classList.add('hidden');
    }

    // Live streamed answer text (or `[calling tool...]` hint) is always lightweight and helpful
    if (streamText) {
      if (lc.lastStreamText !== streamText) {
        lc.lastStreamText = streamText;
        lc.body.replaceChildren();
        appendFormattedProse(lc.body, streamText);
      }
      lc.body.classList.remove('hidden');
    } else {
      lc.lastStreamText = '';
      lc.body.classList.add('hidden');
    }
  }

  function buildSystemCard(text, tick) {
    const div = document.createElement('div');
    div.className = 'msg msg-system';

    const tag = document.createElement('span');
    tag.className = 'tool-tag tool-tag-system';
    tag.textContent = 'system';

    const body = document.createElement('span');
    body.className = 'msg-system-text';
    body.textContent = text;

    div.append(tag, body);
    if (tick > 0) {
      const tickSpan = document.createElement('span');
      tickSpan.className = 'tool-tick';
      tickSpan.textContent = `t${tick}`;
      div.append(tickSpan);
    }
    return div;
  }

  function buildMessageCard(role, label, text, spinningOrb) {
    const el = document.createElement('article');
    el.className = role === 'user' ? 'msg msg-user' : 'msg msg-assistant';
    const meta = document.createElement('div');
    meta.className = 'msg-meta';
    if (spinningOrb) {
      const orb = document.createElement('img');
      orb.className = 'msg-stream-orb onyx-spinning';
      orb.src = '/logo.jpg';
      orb.alt = '';
      orb.setAttribute('aria-hidden', 'true');
      orb.width = 16;
      orb.height = 16;
      meta.append(orb);
    }
    const labelSpan = document.createElement('span');
    labelSpan.textContent = label;
    meta.append(labelSpan);
    const body = document.createElement('div');
    body.className = 'msg-body';
    appendFormattedProse(body, text);
    el.append(meta, body);
    return el;
  }

  function buildToolCard(agentId, seq, kind, text, tick) {
    const isError = kind === 'tool_error' || kind === 'error' || kind === 'denied';
    const isObserve = kind === 'observe';
    const isCall = kind === 'call';

    const details = document.createElement('details');
    details.className = 'tool-card';
    if (isObserve) details.classList.add('is-observe');
    if (isError) details.classList.add('is-error');

    const cardKey = `${agentId}:${seq}`;
    const defaultOpen = traceMode === 'full' || isError;
    const isOpen = traceOpenOverrides.has(cardKey)
      ? traceOpenOverrides.get(cardKey)
      : defaultOpen;
    details.open = Boolean(isOpen);

    details.addEventListener('toggle', () => {
      traceOpenOverrides.set(cardKey, details.open);
    });

    const summary = document.createElement('summary');

    const chevron = document.createElement('span');
    chevron.className = 'tool-chevron';
    chevron.setAttribute('aria-hidden', 'true');
    chevron.textContent = '▸';

    const tag = document.createElement('span');
    tag.className = 'tool-tag';
    tag.textContent = kind === 'tool_error' ? 'error' : kind;

    summary.append(chevron, tag);

    let payloadText = text;
    if (isCall) {
      const parsed = summarizeToolCall(text);
      if (parsed.toolName) {
        const nameSpan = document.createElement('span');
        nameSpan.className = 'tool-name';
        nameSpan.textContent = parsed.toolName;
        summary.append(nameSpan);
      }
      const preview = document.createElement('span');
      preview.className = 'tool-preview';
      preview.textContent = parsed.summary;
      summary.append(preview);
      payloadText = parsed.payload;
    } else if (isObserve) {
      const obs = summarizeObservation(text);
      const preview = document.createElement('span');
      preview.className = 'tool-preview';
      preview.textContent = obs.summary;
      summary.append(preview);
      payloadText = obs.payload;
    } else {
      const preview = document.createElement('span');
      preview.className = 'tool-preview';
      preview.textContent = String(text || '').split('\n')[0].slice(0, 140);
      summary.append(preview);
    }

    if (tick > 0) {
      const tickSpan = document.createElement('span');
      tickSpan.className = 'tool-tick';
      tickSpan.textContent = `t${tick}`;
      summary.append(tickSpan);
    }

    const payload = document.createElement('pre');
    payload.className = 'tool-payload';
    payload.textContent = payloadText;

    details.append(summary, payload);
    return details;
  }

  // Test hook for deterministic Level H verification (no side effects in production).
  globalThis.OnyxChatApp = {
    announce,
    announceAlert,
    flushAnnouncements,
    renderState,
    reportError,
    showTdbError,
    openPopover,
    closePopover,
    isPopoverOpen,
    syncPanelHost,
    applyWideSidebar,
    getUiState: () => uiState,
    getPendingPanelAlerts: () => pendingPanelAlerts,
  };

  if (!window.__ONYX_CHAT_NO_AUTO_CONNECT) {
    bootstrap();
  }
})();
