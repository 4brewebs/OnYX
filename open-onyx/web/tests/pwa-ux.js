(function () {
  'use strict';

  var checks = globalThis.OnyxTestChecks;
  var csp = checks.installCspCounter(document);
  var app = globalThis.OnyxChatApp;

  var failures = [];
  function assert(cond, msg) {
    if (!cond) failures.push(msg);
  }

  function makeBaseState(overrides) {
    var base = {
      tick: 10,
      mode: 'BUILD',
      untrusted: false,
      sandbox_badge: 'workspace',
      focused_agent_id: 1,
      drivers: ['native'],
      agents: [{ id: 1, name: 'openonyx', is_root: true, state: 'idle', goal: 'Test goal', transcript: [] }],
      subagents: [],
      queued_prompts: [],
      plan: '[ ] step 1',
      services: 'web: running',
      telemetry: { context_fill_pct: 40, estimated_cost_usd: 0.0012, input_tokens: 100, cached_tokens: 20, output_tokens: 50, thinking_tokens: 10 },
      time_debug: { enabled: true, frozen: false, cursor_tick: 10, present_tick: 10, available_ticks: [0, 5, 10] },
      pending_approval: null,
      llm: { provider: 'gemini', model: 'gemini-2.5-pro', effort: 'auto', profiles: [] },
    };
    return Object.assign(base, overrides || {});
  }

  try {
    // 1. Live region closed allowlist (`add-announce-queue`).
    var liveEls = Array.from(
      document.querySelectorAll('[aria-live], [role="status"], [role="alert"], [role="log"]')
    );
    var allowedIds = { 'sr-status': 1, 'sr-alert': 1, 'login-error': 1, 'edit-mem-error': 1, 'llm-modal-status': 1 };
    for (var i = 0; i < liveEls.length; i++) {
      var el = liveEls[i];
      var okLive = Boolean(allowedIds[el.id] || (el.hasAttribute('data-sr') && el.closest('dialog')));
      assert(okLive, 'unexpected live region: ' + (el.id || el.tagName));
    }
    var noLiveIds = ['composer-status', 'tdb-error', 'tdb-revert-warn'];
    for (var j = 0; j < noLiveIds.length; j++) {
      var nEl = document.getElementById(noLiveIds[j]);
      assert(nEl && !nEl.hasAttribute('aria-live') && !nEl.hasAttribute('role'), noLiveIds[j] + ' must not be live');
    }

    // 2. Two-level announce queue, ariaNotify path, reportError, modal routing, pinned collapse.
    assert(typeof app.announce === 'function' && typeof app.announceAlert === 'function', 'announce & announceAlert exported');

    // 2a. Native ariaNotify path: when present, sends to ariaNotify and does NOT also write to regions.
    var savedAriaNotify = document.ariaNotify;
    var ariaLog = [];
    document.ariaNotify = function (text, opts) {
      ariaLog.push({ text: text, opts: opts });
    };
    document.getElementById('sr-status').textContent = '';
    app.announce('native notify test');
    app.flushAnnouncements();
    assert(ariaLog.length === 1 && ariaLog[0].text === 'native notify test', 'ariaNotify received message');
    assert(document.getElementById('sr-status').textContent === '', 'ariaNotify did not duplicate into #sr-status');

    // 2b. Live-region fallback path (when ariaNotify is absent).
    document.ariaNotify = undefined;
    app.reportError('composer oops');
    assert(document.getElementById('composer-status').textContent === 'composer oops', 'composer status text set');
    app.flushAnnouncements();
    assert(document.getElementById('sr-status').textContent === 'composer oops', 'reportError announced via #sr-status');

    // High priority writes to #sr-alert before normal.
    app.announce('normal msg');
    app.announceAlert('urgent msg', { pinned: true });
    app.flushAnnouncements();
    assert(document.getElementById('sr-alert').textContent === 'urgent msg', 'high message written to #sr-alert first');

    // Modal routing: open #llm-modal -> announcement routes into #llm-modal [data-sr], #sr-status untouched.
    var llmDlg = document.getElementById('llm-modal');
    if (typeof llmDlg.showModal === 'function') llmDlg.showModal();
    else llmDlg.setAttribute('open', '');
    app.announceAlert('modal alert text');
    app.flushAnnouncements();
    assert(
      llmDlg.querySelector('[data-sr]').textContent === 'modal alert text',
      'announcement routed to open modal [data-sr]'
    );
    if (llmDlg.open) llmDlg.close();
    document.ariaNotify = savedAriaNotify;

    // 3. Collapsible side panels, single #plan-body, zero tablist (`add-collapsible-side-panels`, `add-mobile-panels-drawer`).
    assert(document.querySelectorAll('#plan-body').length === 1, 'exactly one #plan-body');
    assert(document.querySelector('[role="tablist"]') === null, 'zero mobile tablist');
    var panels = Array.from(document.querySelectorAll('details.panel'));
    assert(panels.length >= 4, 'side panels present');
    for (var pi = 0; pi < panels.length; pi++) {
      assert(!panels[pi].open, 'panel closed on initial load: ' + panels[pi].id);
    }

    // 4. Topbar conditional chips & hysteresis (`add-topbar-conditional-chips`).
    var topbarChips = document.querySelector('.topbar-chips');
    assert(topbarChips.querySelector('#stop-btn') !== null, '#stop-btn lives in .topbar-chips');
    assert(topbarChips.querySelector('#trust-pill') !== null, '#trust-pill lives in .topbar-chips');
    assert(topbarChips.querySelector('#freeze-chip') !== null, '#freeze-chip lives in .topbar-chips');
    assert(topbarChips.querySelector('#ctx-chip') !== null, '#ctx-chip lives in .topbar-chips');

    // Context hysteresis: 79 -> hidden, 81 -> visible, 77 -> visible, 74 -> hidden, 92 -> ▲ ctx 92%
    var ctxChip = document.getElementById('ctx-chip');
    app.renderState(makeBaseState({ telemetry: { context_fill_pct: 79 } }));
    assert(ctxChip.classList.contains('hidden'), 'ctx 79 hidden');
    app.renderState(makeBaseState({ telemetry: { context_fill_pct: 81 } }));
    assert(!ctxChip.classList.contains('hidden') && ctxChip.textContent === '◔ ctx 81%', 'ctx 81 visible: ' + ctxChip.textContent);
    app.renderState(makeBaseState({ telemetry: { context_fill_pct: 77 } }));
    assert(!ctxChip.classList.contains('hidden'), 'ctx 77 stays visible (hysteresis)');
    app.renderState(makeBaseState({ telemetry: { context_fill_pct: 74 } }));
    assert(ctxChip.classList.contains('hidden'), 'ctx 74 hides');
    app.renderState(makeBaseState({ telemetry: { context_fill_pct: 92 } }));
    assert(!ctxChip.classList.contains('hidden') && ctxChip.textContent === '▲ ctx 92%', 'ctx 92 has ▲ marker: ' + ctxChip.textContent);

    // Freeze chip text: frozen ("⏸ t12/40") and pinned not frozen ("◀ t12/40").
    var freezeChip = document.getElementById('freeze-chip');
    app.renderState(makeBaseState({
      time_debug: { enabled: true, frozen: true, cursor_tick: 12, present_tick: 40, available_ticks: [0, 12, 40] },
    }));
    assert(!freezeChip.classList.contains('hidden') && freezeChip.textContent === '⏸ t12/40', 'freeze chip frozen text: ' + freezeChip.textContent);
    app.renderState(makeBaseState({
      time_debug: { enabled: true, frozen: false, cursor_tick: 12, present_tick: 40, available_ticks: [0, 12, 40] },
    }));
    assert(!freezeChip.classList.contains('hidden') && freezeChip.textContent === '◀ t12/40', 'freeze chip pinned text: ' + freezeChip.textContent);

    // Untrusted + Stop button active state with glyph + word.
    var trustPill = document.getElementById('trust-pill');
    var stopBtn = document.getElementById('stop-btn');
    app.renderState(makeBaseState({
      untrusted: true,
      agents: [{ id: 1, name: 'openonyx', is_root: true, state: 'acting', goal: 'Run', transcript: [] }],
    }));
    assert(!trustPill.classList.contains('hidden'), '#trust-pill visible when untrusted');
    assert(!stopBtn.classList.contains('hidden') && stopBtn.textContent === '■ Stop', '#stop-btn glyph+word: ' + stopBtn.textContent);

    // 5. Chat actions, Mode text, Driver selector visibility (`add-chat-actions-menu`, `add-session-popover`).
    assert(document.getElementById('mode-btn').textContent === 'Mode: BUILD', '#mode-btn reads Mode: BUILD');
    app.renderState(makeBaseState({ mode: 'PLAN', drivers: ['native'] }));
    assert(document.getElementById('mode-btn').textContent === 'Mode: PLAN', '#mode-btn reads Mode: PLAN');
    assert(document.getElementById('driver-select').classList.contains('hidden'), '#driver-select hidden with only native');
    app.renderState(makeBaseState({ drivers: ['native', 'claude'] }));
    assert(!document.getElementById('driver-select').classList.contains('hidden'), '#driver-select visible with 2 drivers');

    // Theme button text cycles Auto -> Dark -> Light.
    var themeBtn = document.getElementById('theme-btn');
    assert(themeBtn.textContent === 'Theme: Auto', 'initial theme text: ' + themeBtn.textContent);
    themeBtn.click();
    assert(themeBtn.textContent === 'Theme: Dark', 'theme after 1 click: ' + themeBtn.textContent);
    themeBtn.click();
    assert(themeBtn.textContent === 'Theme: Light', 'theme after 2 clicks: ' + themeBtn.textContent);

    // 6. Unchanged state -> 0 mutations on #plan-body, #services-body, #subagents-body.
    var steady = makeBaseState({
      plan: '[>] step 1\n[ ] step 2',
      services: 'api: up',
      subagents: [{ job_id: 7, status: 'running', goal: 'audit', branch: 'b1', driver: 'native', touched_files: [] }],
    });
    app.renderState(steady);
    var pMut = checks.createMutationCounter(document.getElementById('plan-body'));
    var sMut = checks.createMutationCounter(document.getElementById('services-body'));
    var bMut = checks.createMutationCounter(document.getElementById('subagents-body'));
    for (var rf = 0; rf < 30; rf++) app.renderState(steady);
    assert(pMut.count() === 0 && sMut.count() === 0 && bMut.count() === 0, '0 mutations on unchanged 30 states');
    pMut.disconnect();
    sMut.disconnect();
    bMut.disconnect();

    // Plan and Services NEVER force-open.
    assert(!document.getElementById('panel-plan').open, 'Plan did not force-open');
    assert(!document.getElementById('panel-services').open, 'Services did not force-open');

    // 7. Forced-open failed subagent without stealing focus or persisting (`add-forced-open-alerts`).
    var promptInput = document.getElementById('prompt-input');
    promptInput.focus();
    app.renderState(makeBaseState({
      subagents: [{ job_id: 9, status: 'failed', goal: 'boom', branch: 'b9', driver: 'native', touched_files: [] }],
    }));
    assert(document.getElementById('subagents-card').open === true, 'failed subagent forced-opened #subagents-card');
    assert(document.getElementById('panels-alerts').textContent === '· 1 alert', '#panels-alerts text: ' + document.getElementById('panels-alerts').textContent);
    assert(document.getElementById('panels-btn').getAttribute('aria-label') === 'Panels · 1 alert', '#panels-btn aria-label updated');
    assert(document.activeElement === promptInput, 'failed subagent did not steal focus from composer');
    assert(app.getUiState().panels.subagents === false, 'forced open was NOT persisted to onyx.ui.v1');

    // Approval dock expanded + keyboard-scrollable diff + flattened impact banner (`polish-pwa-visual-design`).
    app.renderState(makeBaseState({
      pending_approval: {
        request: 'r1',
        agent_id: 1,
        agent_name: 'openonyx',
        tool: 'fs_edit',
        args: '{"path":"lib.rs"}',
        diff: '+fn ok() {}',
        impact: { summary_line: '1 symbol affected', hard_threshold_hit: false },
      },
    }));
    assert(!document.getElementById('approval-dock').classList.contains('hidden'), '#approval-dock visible');
    assert(document.getElementById('approval-diff').getAttribute('tabindex') === '0', '#approval-diff keyboard scrollable');

    // 8. Visual polish computed CSS checks (`polish-pwa-visual-design`).
    var msgAssist = document.createElement('article');
    msgAssist.className = 'msg msg-assistant';
    document.getElementById('messages').appendChild(msgAssist);
    var maStyle = getComputedStyle(msgAssist);
    assert(maStyle.borderTopWidth === '0px', '.msg-assistant border-top-width 0px, got ' + maStyle.borderTopWidth);
    assert(maStyle.backgroundColor === 'rgba(0, 0, 0, 0)', '.msg-assistant transparent bg, got ' + maStyle.backgroundColor);

    var impStyle = getComputedStyle(document.getElementById('approval-impact'));
    assert(impStyle.borderTopWidth === '0px', '.impact-banner border-top-width 0px, got ' + impStyle.borderTopWidth);
    assert(parseFloat(impStyle.borderLeftWidth) >= 3, '.impact-banner left accent >= 3px, got ' + impStyle.borderLeftWidth);

    assert(getComputedStyle(ctxChip).fontVariantNumeric.indexOf('tabular-nums') !== -1, '#ctx-chip uses tabular-nums');
    assert(getComputedStyle(document.getElementById('plan-badge')).fontVariantNumeric.indexOf('tabular-nums') !== -1, '.panel-status uses tabular-nums');
    assert(getComputedStyle(document.getElementById('tel-in')).fontVariantNumeric.indexOf('tabular-nums') !== -1, '.telemetry-grid dd uses tabular-nums');

    // 9. Centralized LLM Setup Manager (`add-llm-setup-manager`): unconfigured state & form controls.
    app.renderState(makeBaseState({ llm_configured: false, provider: '', model: '', profiles: [] }));
    assert(
      document.getElementById('llm-config-value').textContent === 'Not configured',
      'unconfigured LLM value reads Not configured, got ' + document.getElementById('llm-config-value').textContent
    );
    assert(
      !document.getElementById('llm-unconfigured-banner').classList.contains('hidden'),
      '#llm-unconfigured-banner visible when llm_configured=false'
    );
    document.getElementById('llm-setup-open-btn').click();
    assert(document.getElementById('llm-modal').open === true, '#llm-modal opened from setup banner');
    assert(document.getElementById('llm-api-key-input').type === 'password', '#llm-api-key-input is password field');
    assert(document.getElementById('llm-api-base-input') !== null, '#llm-api-base-input present');
    assert(document.getElementById('llm-modal-save-profile') !== null, '#llm-modal-save-profile present');
    document.getElementById('llm-modal').close();
  } catch (err) {
    failures.push('exception: ' + String(err && err.stack ? err.stack : err));
  }

  var cspViolations = csp.count();
  if (cspViolations !== 0) failures.push('CSP violations: ' + cspViolations);

  document.getElementById('result').textContent = JSON.stringify({
    ok: failures.length === 0,
    failures: failures,
    cspViolations: cspViolations,
  });
})();
