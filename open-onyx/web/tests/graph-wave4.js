(function () {
  'use strict';

  var checks = globalThis.OnyxTestChecks;
  var csp = checks.installCspCounter(document);
  var app = globalThis.OnyxGraphApp;
  var C = globalThis.OnyxGraphClassic;
  var F = globalThis.OnyxTestFixtures;

  var failures = [];
  function assert(cond, msg) {
    if (!cond) failures.push(msg);
  }

  var f3DomCount = 0;
  var f3ColCount = 0;

  try {
    // 1. Classic module golden geometry against F-classic (`add-graph-classic-module`).
    assert(typeof C.layoutDesktop === 'function', 'OnyxGraphClassic.layoutDesktop exists');
    assert(typeof C.layoutMobile === 'function', 'OnyxGraphClassic.layoutMobile exists');
    assert(typeof C.drawCard === 'function', 'OnyxGraphClassic.drawCard exists');
    assert(typeof C.edgeGeometry === 'function', 'OnyxGraphClassic.edgeGeometry exists');

    var fClassic = F.makeFClassic();
    var desk = C.layoutDesktop(fClassic);
    assert(desk.width === 1260, 'layoutDesktop width golden = 1260, got ' + desk.width);
    assert(desk.cards.length === fClassic.nodes.length, 'layoutDesktop cards count matches nodes');
    // Lane 0 (workspace + 3 files) at x=40, y=64, 136, 208, 280
    var lane0Cards = desk.cards.filter(function (c) {
      return c.x === 40;
    });
    assert(lane0Cards.length === 4 && lane0Cards[0].y === 64 && lane0Cards[1].y === 136, 'desktop lane 0 golden coords');
    // Lane 1 (2 agents) at x=460, y=64, 136
    var lane1Cards = desk.cards.filter(function (c) {
      return c.x === 460;
    });
    assert(lane1Cards.length === 2 && lane1Cards[0].y === 64 && lane1Cards[1].y === 136, 'desktop lane 1 golden coords');
    // Lane 2 (memories grouped by turn + tools) at x=880
    var lane2Cards = desk.cards.filter(function (c) {
      return c.x === 880;
    });
    assert(lane2Cards.length === 8, 'desktop lane 2 has 6 memories + 2 tools = 8 cards');

    var mob = C.layoutMobile(fClassic, 360);
    assert(mob.width === 360, 'layoutMobile(360) width golden = 360, got ' + mob.width);
    assert(mob.cards.some(function (c) {
      return Boolean(c.collapsed);
    }), 'layoutMobile collapses memory turns');

    var geo = C.edgeGeometry(lane1Cards[0], lane2Cards[0]);
    assert(geo.d.indexOf('M ') === 0 && geo.arrow.indexOf('M ') === 0, 'edgeGeometry returns Bézier path and arrow');

    // 2. Load F2 (500 concepts) in Lanes; check small dataset renders completely (`useWindow === false`).
    var f2 = F.makeF2();
    app.applyMilestonesPayload({
      live_tick: f2.tick,
      milestones: [{ tick: 36, tag: 'ms36', stored_bytes: 100 }],
    });
    app.applyFrame(f2);
    app.flushRender();

    assert(app.getGridNavIndex().useWindow === false, 'F2 renders completely without column window');
    assert(
      document.getElementById('gb-grid') !== null &&
        document.getElementById('gb-list') === null &&
        document.getElementById('gb-svg') === null,
      'Only #gb-grid mounted in Lanes view'
    );

    // 3. Semantic zoom Z1 -> Z2 -> Z3 -> Z2 (`add-graph-zoom-levels`).
    var zoomLevelEl = document.getElementById('gb-zoom-level');
    assert(!zoomLevelEl.hasAttribute('aria-live'), '#gb-zoom-level must not be a live region');

    app.setZoomLevel('overview');
    app.flushRender();
    var grid = document.getElementById('gb-grid');
    assert(grid.getAttribute('data-zoom') === 'overview', 'Z1 data-zoom=overview');
    assert(zoomLevelEl.textContent === 'Overview', 'Z1 label Overview');
    assert(getComputedStyle(grid).getPropertyValue('--col-w').trim() === '3.25rem', 'Z1 --col-w 3.25rem');
    assert(document.getElementById('gb-zoom-out').disabled === true, 'Z1 disables zoom out');

    document.getElementById('gb-zoom-in').click();
    app.flushRender();
    assert(grid.getAttribute('data-zoom') === 'runs', 'Z2 data-zoom=runs');
    assert(zoomLevelEl.textContent === 'Runs', 'Z2 label Runs');
    assert(getComputedStyle(grid).getPropertyValue('--col-w').trim() === '7.5rem', 'Z2 --col-w 7.5rem');

    // Expand one run at Z2 so we can verify Z3 -> Z2 restores user's expandedRuns.
    var runCell = grid.querySelector('.gb-run-cell');
    assert(runCell !== null, 'Z2 has collapsed run cell');
    var rememberedRunId = runCell.dataset.runId;
    runCell.click();
    app.flushRender();
    assert(app.getState().expandedRuns.has(rememberedRunId), 'user expandedRun recorded in Z2');

    document.getElementById('gb-zoom-in').click();
    app.flushRender();
    assert(grid.getAttribute('data-zoom') === 'detail', 'Z3 data-zoom=detail');
    assert(zoomLevelEl.textContent === 'Detail', 'Z3 label Detail');
    assert(getComputedStyle(grid).getPropertyValue('--col-w').trim() === '12rem', 'Z3 --col-w 12rem');
    assert(grid.querySelector('.gb-run-cell') === null, 'Z3 expands every run');
    assert(grid.querySelector('.gb-node-detail') !== null, 'Z3 renders #{seq} · t{tick} second line');
    assert(document.getElementById('gb-zoom-in').disabled === true, 'Z3 disables zoom in');

    // Persisted in onyx.graph.v1.zoom (and NOT graphView).
    var graphPref = JSON.parse(localStorage.getItem('onyx.graph.v1') || '{}');
    assert(graphPref.zoom === 'detail', 'onyx.graph.v1.zoom persisted as detail');
    assert(graphPref.graphView === undefined, 'onyx.graph.v1 must not store graphView');

    // Returning to Z2 restores previous expandedRuns.
    document.getElementById('gb-zoom-out').click();
    app.flushRender();
    assert(app.getState().zoom === 'runs', 'back to Z2');
    assert(app.getState().expandedRuns.has(rememberedRunId), 'Z2 kept remembered expandedRun');
    assert(grid.querySelector('.gb-run-cell') !== null, 'Z2 collapsed other runs again');

    // Plain wheel MUST NOT call preventDefault; Ctrl+wheel -240 zooms in.
    var gridScroll = document.getElementById('gb-grid-scroll');
    var plainWheel = new WheelEvent('wheel', { deltaY: 120, bubbles: true, cancelable: true });
    gridScroll.dispatchEvent(plainWheel);
    assert(plainWheel.defaultPrevented === false, 'plain wheel must not be defaultPrevented in Lanes');
    assert(app.getState().zoom === 'runs', 'plain wheel does not change zoom level');

    var ctrlWheel = new WheelEvent('wheel', {
      deltaY: -240,
      ctrlKey: true,
      clientX: 300,
      bubbles: true,
      cancelable: true,
    });
    gridScroll.dispatchEvent(ctrlWheel);
    app.flushRender();
    assert(ctrlWheel.defaultPrevented === true, 'Ctrl+wheel is defaultPrevented');
    assert(app.getState().zoom === 'detail', 'Ctrl+wheel -240 stepped Z2 -> Z3');

    // Return to Z2 and test 2-pointer pinch (+240 units -> Z3).
    app.setZoomLevel('runs');
    app.flushRender();
    gridScroll.dispatchEvent(new PointerEvent('pointerdown', { pointerId: 1, clientX: 100, clientY: 100, bubbles: true }));
    gridScroll.dispatchEvent(new PointerEvent('pointerdown', { pointerId: 2, clientX: 150, clientY: 100, bubbles: true }));
    gridScroll.dispatchEvent(new PointerEvent('pointermove', { pointerId: 2, clientX: 400, clientY: 100, bubbles: true }));
    gridScroll.dispatchEvent(new PointerEvent('pointerup', { pointerId: 1, bubbles: true }));
    gridScroll.dispatchEvent(new PointerEvent('pointerup', { pointerId: 2, bubbles: true }));
    app.flushRender();
    assert(app.getState().zoom === 'detail', '2-pointer pinch +250 units stepped Z2 -> Z3');
    app.setZoomLevel('runs');
    app.flushRender();

    // 4. View Switcher (`Lanes` -> `List` -> `Classic` -> `Lanes`) + Inspector 0 mutations.
    var firstCell = document.getElementById('gb-grid').querySelector('.gb-node');
    firstCell.click();
    app.flushRender();
    var selectedBefore = app.getState().selectedKey;
    var inspBody = document.getElementById('gb-insp-body');
    var inspMutations = 0;
    var inspObs = new MutationObserver(function (list) {
      inspMutations += list.length;
    });
    inspObs.observe(inspBody, { childList: true, subtree: true, characterData: true });

    // Switch to List.
    document.getElementById('gb-view-list').click();
    app.flushRender();
    assert(document.getElementById('gb-list') !== null, 'List mounted');
    assert(document.getElementById('gb-grid') === null && document.getElementById('gb-svg') === null, 'Only #gb-list in DOM');
    assert(document.getElementById('gb-view-list').getAttribute('aria-pressed') === 'true', 'List pressed');
    assert(document.getElementById('gb-zoom-in').disabled && document.getElementById('gb-zoom-out').disabled, 'Zoom disabled in List');
    assert(document.getElementById('gb-shelf').hidden === false, 'Shelf visible in List');
    assert(
      getComputedStyle(document.getElementById('gb-shelf')).display !== 'none',
      'Shelf rendered in List (computed display)'
    );
    var uiSavedList = JSON.parse(localStorage.getItem('onyx.ui.v1') || '{}');
    assert(uiSavedList.graphView === 'list' && uiSavedList.extraKeep === 'ok', 'onyx.ui.v1 RMW preserved extraKeep');

    // Switch to Classic.
    document.getElementById('gb-view-classic').click();
    app.flushRender();
    assert(document.getElementById('gb-svg') !== null, 'Classic #gb-svg mounted');
    assert(document.getElementById('gb-zoom-hud') !== null, 'Classic #gb-zoom-hud mounted');
    assert(document.getElementById('gb-grid') === null && document.getElementById('gb-list') === null, 'Only #gb-svg in DOM');
    assert(document.getElementById('gb-shelf').hidden === true, 'Shelf hidden in Classic');
    assert(
      getComputedStyle(document.getElementById('gb-shelf')).display === 'none',
      'Shelf not rendered in Classic (computed display must honor [hidden])'
    );
    assert(document.getElementById('gb-zoom-in').disabled && document.getElementById('gb-zoom-out').disabled, 'Zoom disabled in Classic');
    assert(document.activeElement === document.getElementById('gb-svg'), 'Focus moved to #gb-svg on Classic switch');
    var uiSavedClassic = JSON.parse(localStorage.getItem('onyx.ui.v1') || '{}');
    assert(uiSavedClassic.graphView === 'classic', 'onyx.ui.v1.graphView persisted as classic');

    // 30 live frames in Classic must cause 0 Inspector mutations.
    for (var cf = 0; cf < 30; cf += 1) {
      app.applyFrame(fClassic);
      app.flushRender();
    }

    // Switch back to Lanes.
    document.getElementById('gb-view-lanes').click();
    app.flushRender();
    assert(document.getElementById('gb-grid') !== null, 'Lanes #gb-grid mounted');
    assert(document.getElementById('gb-svg') === null && document.getElementById('gb-zoom-hud') === null, 'Classic unmounted cleanly');
    assert(document.getElementById('gb-list') === null, 'List unmounted cleanly');
    assert(document.getElementById('gb-shelf').hidden === false, 'Shelf restored in Lanes');
    assert(app.getState().selectedKey === selectedBefore, 'Selection preserved across view switches');
    inspObs.disconnect();
    assert(inspMutations === 0, 'Expected 0 Inspector mutations across switches & 30 Classic frames, got ' + inspMutations);

    // 5. Hardened SSE backoff & 100 identical frames -> 0 grid mutations (`update-graph-sse-reconnect`).
    var expectedSteps = [1000, 2000, 4000, 8000, 16000, 30000];
    for (var bi = 0; bi < expectedSteps.length; bi += 1) {
      var lo = app.computeBackoffDelayMs(bi, function () { return 0; });
      var hi = app.computeBackoffDelayMs(bi, function () { return 1; });
      assert(
        lo === Math.round(expectedSteps[bi] * 0.8) && hi === Math.round(expectedSteps[bi] * 1.2),
        'backoff step ' + bi + ' jitter bounds: ' + lo + '..' + hi
      );
    }

    app.applyFrame(f2);
    app.flushRender();
    var rawF2 = JSON.stringify(f2);
    // Prime lastData with one call, then send 100 identical raw frames.
    app.ingestTopologyRaw(rawF2);
    app.flushRender();
    var gridMutations = 0;
    var gridObs = new MutationObserver(function (list) {
      gridMutations += list.length;
    });
    gridObs.observe(document.getElementById('gb-grid'), { childList: true, subtree: true, attributes: true });
    for (var ii = 0; ii < 100; ii += 1) {
      app.ingestTopologyRaw(rawF2);
    }
    app.flushRender();
    gridObs.disconnect();
    assert(gridMutations === 0, '100 identical frames caused ' + gridMutations + ' grid mutations (expected 0)');

    // 6. Live Render Budget on F3 (2000 concepts, >600 columns) (`add-graph-live-render-budget`).
    var f3 = F.makeF3();
    app.applyFrame(f3);
    app.flushRender();

    var f3Grid = document.getElementById('gb-grid');
    var nav = app.getGridNavIndex();
    f3DomCount = f3Grid.querySelectorAll('*').length;
    f3ColCount = nav.columnsCount;
    assert(nav.useWindow === true, 'F3 activates horizontal render window');
    assert(f3ColCount > 600, 'F3 has > 600 columns, got ' + f3ColCount);
    assert(f3DomCount <= 2500, 'F3 DOM elements in #gb-grid <= 2500, got ' + f3DomCount);
    assert(
      f3Grid.getAttribute('aria-colcount') === String(f3ColCount + 1),
      'aria-colcount matches full model (' + (f3ColCount + 1) + '), got ' + f3Grid.getAttribute('aria-colcount')
    );

    // Keyboard jumps outside the render window: End then Ctrl+Home must mount & keep focus off body.
    var activeCell = f3Grid.querySelector('.gb-node[tabindex="0"]');
    assert(activeCell !== null, 'F3 has roving focus cell');
    activeCell.focus();
    activeCell.dispatchEvent(new KeyboardEvent('keydown', { key: 'End', bubbles: true, cancelable: true }));
    assert(document.activeElement !== document.body && f3Grid.contains(document.activeElement), 'End kept focus in grid');

    document.activeElement.dispatchEvent(
      new KeyboardEvent('keydown', { key: 'Home', ctrlKey: true, bubbles: true, cancelable: true })
    );
    assert(
      document.activeElement !== document.body && f3Grid.contains(document.activeElement),
      'Ctrl+Home mounted & focused first cell without losing focus to body'
    );
    assert(
      f3Grid.querySelectorAll('*').length <= 2500,
      'F3 stays <= 2500 DOM elements after Ctrl+Home jump'
    );
  } catch (err) {
    failures.push('exception: ' + String(err && err.stack ? err.stack : err));
  }

  var cspViolations = csp.count();
  if (cspViolations !== 0) {
    failures.push('CSP violations: ' + cspViolations);
  }

  document.getElementById('result').textContent = JSON.stringify({
    ok: failures.length === 0,
    failures: failures,
    f3DomCount: f3DomCount,
    f3ColCount: f3ColCount,
    cspViolations: cspViolations,
  });
})();
