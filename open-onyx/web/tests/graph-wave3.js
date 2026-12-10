(function () {
  'use strict';

  var checks = globalThis.OnyxTestChecks;
  var csp = checks.installCspCounter(document);
  var app = globalThis.OnyxGraphApp;
  var F = globalThis.OnyxTestFixtures;

  var failures = [];
  function assert(cond, msg) {
    if (!cond) failures.push(msg);
  }

  var mountedLis = 0;
  try {
    // 1. Contrast checks in both light and dark themes (`contrast.md`).
    var contrastPairs = [
      { name: 'card-ink on card', fg: '--gb-card-ink', bg: '--gb-card', min: 4.5 },
      { name: 'ink-2 on surface', fg: '--gb-ink-2', bg: '--gb-surface', min: 4.5 },
      { name: 'ink-3 border on surface', fg: '--gb-ink-3', bg: '--gb-surface', min: 3.0 },
      { name: 'accent on surface', fg: '--gb-accent', bg: '--gb-surface', min: 3.0 },
    ];
    for (var ti = 0; ti < 2; ti++) {
      var theme = ti === 0 ? 'light' : 'dark';
      document.documentElement.setAttribute('data-theme', theme);
      var cRes = checks.checkTokenContrast(contrastPairs, document);
      assert(cRes.ok, 'contrast failed in ' + theme + ': ' + JSON.stringify(cRes.failures));
    }

    // 2. Load F2 (500 concepts, 2 agents) in Lanes view.
    var f2 = F.makeF2();
    app.applyMilestonesPayload({
      live_tick: f2.tick,
      milestones: [{ tick: 36, tag: 'ms36', stored_bytes: 100 }],
    });
    app.applyLiveTopologyFrame(f2);
    app.flushRender();

    var grid = document.getElementById('gb-grid');
    assert(grid.querySelector('svg') === null, 'Lanes #gb-grid must contain zero SVG elements');
    assert(grid.querySelectorAll('[role="rowheader"]').length >= 4, 'F2 has rowheaders for both agents');
    assert(grid.querySelectorAll('[role="columnheader"]').length > 10, 'F2 has columnheaders');

    // All 7 state cues rendered.
    var stateClasses = [
      'gb-state-ok',
      'gb-state-dedup',
      'gb-state-error',
      'gb-state-denied',
      'gb-state-running',
      'gb-state-waiting',
      'gb-state-orphan',
    ];
    for (var si = 0; si < stateClasses.length; si++) {
      assert(grid.querySelector('.' + stateClasses[si]) !== null, 'missing state cell class ' + stateClasses[si]);
    }

    // Roving tabindex: exactly one button has tabindex=0.
    var tab0 = grid.querySelectorAll('.gb-node[tabindex="0"]');
    assert(tab0.length === 1, 'expected 1 roving tabindex=0 cell, got ' + tab0.length);

    // Header must NOT have aria-live; #gb-sr-status exists as live region.
    var header = document.querySelector('.gb-header');
    assert(!header.hasAttribute('aria-live') && !header.querySelector('[aria-live]'), 'header must not be aria-live');
    assert(document.getElementById('gb-sr-status').getAttribute('aria-live') === 'polite', '#gb-sr-status live');

    // Shelf: 4 closed categories initially; tool chip filter dims unrelated cells.
    var cats = document.querySelectorAll('.gb-shelf-cat');
    assert(cats.length === 4, 'shelf has 4 categories');
    for (var c = 0; c < cats.length; c++) {
      assert(!cats[c].open, 'shelf cat closed by default');
    }
    var fsReadChip = document.querySelector('[data-filter-kind="tool"][data-filter-val="fs_read"]');
    assert(fsReadChip !== null, 'fs_read tool chip exists');
    fsReadChip.click();
    app.flushRender();
    assert(
      document.getElementById('gb-filter-pill').textContent === 'Filter: fs_read ✕',
      'filter summary pill text: ' + document.getElementById('gb-filter-pill').textContent
    );
    assert(
      document.getElementById('gb-stage').getAttribute('aria-label').indexOf('(filtered)') !== -1,
      'stage aria-label marks (filtered)'
    );
    assert(grid.querySelector('.gb-node[data-dim="true"]') !== null, 'unrelated cells carry data-dim');
    document.querySelector('[data-filter-kind="tool"][data-filter-val="fs_read"]').click();
    app.flushRender();
    assert(document.getElementById('gb-filter-pill').hidden === true, 'filter cleared');

    // 3. Run grouping expand & Escape collapse.
    var runCell = grid.querySelector('.gb-run-cell');
    assert(runCell !== null && runCell.getAttribute('aria-expanded') === 'false', 'collapsed run cell present');
    var runId = runCell.dataset.runId;
    runCell.click();
    app.flushRender();
    var memberBtn = grid.querySelector('[data-parent-run="' + runId + '"]');
    assert(memberBtn !== null, 'expanding run mounts member cells');
    memberBtn.focus();
    memberBtn.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true, cancelable: true }));
    app.flushRender();
    assert(grid.querySelector('[data-run-id="' + runId + '"]') !== null, 'Escape collapses run back');

    // 4. Shared Inspector + Neighbors: select root agent -> 20+ neighbors capped at 8 + Show more.
    var rootChip = document.querySelector('[data-filter-kind="agent"]');
    rootChip.click();
    app.flushRender();
    if (!document.getElementById('gb-filter-pill').hidden) {
      document.getElementById('gb-filter-pill').click();
      app.flushRender();
    }

    var nbrBox = document.getElementById('gb-neighbors');
    var moreBtn = nbrBox.querySelector('.gb-nbr-more');
    assert(moreBtn !== null && moreBtn.textContent.indexOf('Show ') === 0, 'Show N more button present');
    var firstList = nbrBox.querySelector('.gb-nbr-list');
    assert(firstList.querySelectorAll('li').length === 8, 'group capped at 8 items initially');
    moreBtn.click();
    app.flushRender();
    var expandedList = nbrBox.querySelector('.gb-nbr-list');
    assert(expandedList.querySelectorAll('li').length > 8, 'Show more reveals remaining items');

    // 0 mutations on #gb-insp-body and #gb-neighbors over 30 identical frames!
    var inspCounter = checks.createMutationCounter(document.getElementById('gb-insp-body'));
    var nbrCounter = checks.createMutationCounter(nbrBox);
    for (var k = 0; k < 30; k++) {
      app.applyLiveTopologyFrame(f2);
      app.flushRender();
    }
    assert(inspCounter.count() === 0, 'Inspector mutated on unchanged frames: ' + inspCounter.count());
    assert(nbrCounter.count() === 0, 'Neighbors mutated on unchanged frames: ' + nbrCounter.count());
    inspCounter.disconnect();
    nbrCounter.disconnect();

    // Jump to a neighbor -> focus moves to #gb-neighbors-center.
    var jumpBtn = nbrBox.querySelector('.gb-nbr-btn');
    assert(jumpBtn !== null, 'neighbor jump button exists');
    jumpBtn.click();
    app.flushRender();
    var selectedBeforeSwitch = app.getState().selectedKey;
    assert(
      document.activeElement && document.activeElement.id === 'gb-neighbors-center',
      'focus moved to #gb-neighbors-center'
    );

    // 5. Switch to List view: native <section>/<ol>, aria-current preserved, zoom disabled, render window on F3.
    document.getElementById('gb-view-list').click();
    app.flushRender();
    var listEl = document.getElementById('gb-list');
    assert(listEl.hidden === false, 'List view visible');
    assert(
      listEl.querySelector('table') === null && listEl.querySelector('[role="grid"]') === null,
      'List has no table or grid'
    );
    assert(document.getElementById('gb-zoom-out').disabled === true, 'zoom out disabled in List');
    assert(document.getElementById('gb-zoom-in').disabled === true, 'zoom in disabled in List');
    assert(app.getState().selectedKey === selectedBeforeSwitch, 'selection preserved across view switch');
    if (selectedBeforeSwitch && selectedBeforeSwitch.indexOf('ev:') === 0) {
      assert(listEl.querySelector('[aria-current="true"]') !== null, 'aria-current="true" on selected list item');
    }

    // F3 (2000 concepts) render window keeps mounted <li> count < 400.
    app.applyLiveTopologyFrame(F.makeF3());
    app.flushRender();
    mountedLis = listEl.querySelectorAll('li').length;
    assert(mountedLis > 0 && mountedLis < 400, 'F3 list render window mounted li count: ' + mountedLis);

    // 6. Stale selection notice on rewind without moving focus.
    app.applyLiveTopologyFrame(F.makeF1());
    app.flushRender();
    document.getElementById('gb-live-btn').focus();
    var focusedBeforeStale = document.activeElement;
    app.applyLiveTopologyFrame({
      schema: 'onyx.graph.topology.v1',
      tick: 1,
      mode: 'live',
      total_concepts: 1,
      degraded: false,
      nodes: [{ id: 1, kind: 'workspace', lane: 0, label: 'workspace', badges: [] }],
      edges: [],
    });
    app.flushRender();
    var staleText = document.getElementById('gb-insp-body').textContent;
    assert(
      staleText.indexOf('This item is not in the current timeline') !== -1,
      'stale selection notice shown: ' + staleText
    );
    assert(document.activeElement === focusedBeforeStale, 'stale selection must not steal focus');

    // 7. Hostile labels render safely with 0 CSP violations and 0 <img> injected.
    app.switchView('lanes');
    app.applyLiveTopologyFrame(F.makeHostile());
    app.flushRender();
    assert(document.querySelector('#gb-stage img') === null, 'hostile label injected no <img>');
  } catch (err) {
    failures.push('uncaught: ' + (err && err.stack ? err.stack : String(err)));
  }

  var out = {
    ok: failures.length === 0 && csp.count() === 0,
    mountedF3Lis: mountedLis,
    failures: failures,
    cspViolations: csp.count(),
  };
  document.getElementById('result').textContent = JSON.stringify(out);
})();
