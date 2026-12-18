(function () {
  'use strict';

  var csp = globalThis.OnyxTestChecks.installCspCounter(document);
  var UI_STATE_KEY = 'onyx.ui.v1';
  var PANEL_KEYS = ['plan', 'workspace', 'services', 'subagents', 'telemetry', 'tdb-bench', 'tdb-nongoal'];
  var VALID_GRAPH_VIEWS = new Set(['lanes', 'list', 'classic']);

  function makeStore(initial, throwOnSet) {
    var map = Object.assign({}, initial || {});
    var setCalls = 0;
    return {
      getItem: function (k) { return Object.prototype.hasOwnProperty.call(map, k) ? map[k] : null; },
      setItem: function (k, v) {
        setCalls += 1;
        if (throwOnSet) throw new Error('QuotaExceededError');
        map[k] = String(v);
      },
      dump: function () { return Object.assign({}, map); },
      setCalls: function () { return setCalls; },
    };
  }

  function defaultUiState() {
    var panels = {};
    for (var i = 0; i < PANEL_KEYS.length; i++) panels[PANEL_KEYS[i]] = false;
    return { v: 1, sidebar: false, panels: panels };
  }

  function readUiState(store) {
    var def = defaultUiState();
    try {
      var raw = store.getItem(UI_STATE_KEY);
      if (!raw) return def;
      var parsed = JSON.parse(raw);
      if (!parsed || typeof parsed !== 'object' || parsed.v !== 1) return def;
      var out = defaultUiState();
      if (typeof parsed.sidebar === 'boolean') out.sidebar = parsed.sidebar;
      if (parsed.panels && typeof parsed.panels === 'object') {
        for (var i = 0; i < PANEL_KEYS.length; i++) {
          var k = PANEL_KEYS[i];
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

  function writeUiState(store, currentState, patch) {
    try {
      var base = {};
      var raw = store.getItem(UI_STATE_KEY);
      if (raw) {
        try {
          var parsed = JSON.parse(raw);
          if (parsed && typeof parsed === 'object' && parsed.v === 1) {
            base = Object.assign({}, parsed);
          }
        } catch (_) {}
      }
      var nextPanels = {};
      var existingPanels = base.panels && typeof base.panels === 'object' ? base.panels : {};
      for (var i = 0; i < PANEL_KEYS.length; i++) {
        var k = PANEL_KEYS[i];
        nextPanels[k] = typeof existingPanels[k] === 'boolean' ? existingPanels[k] : currentState.panels[k];
      }
      if (patch && patch.panels) {
        var pkeys = Object.keys(patch.panels);
        for (var j = 0; j < pkeys.length; j++) {
          var pk = pkeys[j];
          if (PANEL_KEYS.indexOf(pk) !== -1) nextPanels[pk] = Boolean(patch.panels[pk]);
        }
      }
      var next = Object.assign({}, base, {
        v: 1,
        sidebar: patch && typeof patch.sidebar === 'boolean' ? patch.sidebar : currentState.sidebar,
        panels: nextPanels,
      });
      if (next.graphView !== undefined && !VALID_GRAPH_VIEWS.has(next.graphView)) {
        delete next.graphView;
      }
      store.setItem(UI_STATE_KEY, JSON.stringify(next));
    } catch (_) {}
  }

  function readGraphViewPref(store) {
    try {
      var raw = store.getItem(UI_STATE_KEY);
      if (!raw) return 'lanes';
      var parsed = JSON.parse(raw);
      if (!parsed || typeof parsed !== 'object' || parsed.v !== 1) return 'lanes';
      if (typeof parsed.graphView === 'string' && VALID_GRAPH_VIEWS.has(parsed.graphView)) {
        return parsed.graphView;
      }
      return 'lanes';
    } catch (_) {
      return 'lanes';
    }
  }

  function writeGraphViewPref(store, view) {
    if (typeof view !== 'string' || !VALID_GRAPH_VIEWS.has(view)) return;
    try {
      var base = null;
      var raw = store.getItem(UI_STATE_KEY);
      if (raw) {
        try {
          var parsed = JSON.parse(raw);
          if (parsed && typeof parsed === 'object' && parsed.v === 1) {
            base = Object.assign({}, parsed);
          }
        } catch (_) {}
      }
      if (!base) base = defaultUiState();
      base.v = 1;
      base.graphView = view;
      store.setItem(UI_STATE_KEY, JSON.stringify(base));
    } catch (_) {}
  }

  var failures = [];
  function assert(cond, msg) {
    if (!cond) failures.push(msg);
  }

  // Case 1: empty store -> defaults, zero writes.
  var s1 = makeStore({});
  var st1 = readUiState(s1);
  assert(st1.v === 1 && st1.sidebar === false, 'empty defaults sidebar');
  assert(st1.panels.plan === false && st1.panels.services === false, 'empty defaults panels');
  assert(s1.setCalls() === 0, 'read must not write');

  // Case 2: corrupt JSON "{" -> defaults, first toggle rewrites valid v1.
  var s2 = makeStore({ 'onyx.ui.v1': '{' });
  var st2 = readUiState(s2);
  assert(st2.sidebar === false && st2.panels.plan === false, 'corrupt json fallback');
  writeUiState(s2, st2, { sidebar: true, panels: { plan: true } });
  var p2 = JSON.parse(s2.getItem(UI_STATE_KEY));
  assert(p2.v === 1 && p2.sidebar === true && p2.panels.plan === true, 'corrupt rewritten');

  // Case 3: foreign version {"v":2} -> defaults, rewritten on write.
  var s3 = makeStore({ 'onyx.ui.v1': JSON.stringify({ v: 2, sidebar: true }) });
  var st3 = readUiState(s3);
  assert(st3.sidebar === false, 'v2 ignored');
  writeUiState(s3, st3, { panels: { services: true } });
  var p3 = JSON.parse(s3.getItem(UI_STATE_KEY));
  assert(p3.v === 1 && p3.sidebar === false && p3.panels.services === true, 'v2 rewritten');

  // Case 4: wrong field types reset only those fields.
  var s4 = makeStore({
    'onyx.ui.v1': JSON.stringify({ v: 1, sidebar: 'yes', panels: { plan: true, services: 1 } }),
  });
  var st4 = readUiState(s4);
  assert(st4.sidebar === false, 'bad sidebar reset');
  assert(st4.panels.plan === true, 'valid plan kept');
  assert(st4.panels.services === false, 'bad services reset');

  // Case 5: RMW preserves valid graphView and unknown keys, and never touches legacy keys.
  var s5 = makeStore({
    'onyx.ui.v1': JSON.stringify({ v: 1, sidebar: false, panels: { plan: false }, graphView: 'classic', 'x-test': 1 }),
    onyx_theme: 'dark',
    onyx_trace_mode: '1',
    onyx_motion_paused: '0',
  });
  var st5 = readUiState(s5);
  assert(st5.graphView === 'classic', 'graphView read');
  writeUiState(s5, st5, { panels: { plan: true } });
  var p5 = JSON.parse(s5.getItem(UI_STATE_KEY));
  assert(p5.panels.plan === true, 'plan saved');
  assert(p5.graphView === 'classic', 'graphView preserved on panel write');
  assert(p5['x-test'] === 1, 'unknown key preserved on panel write');
  assert(s5.getItem('onyx_theme') === 'dark', 'onyx_theme untouched');
  assert(s5.getItem('onyx_trace_mode') === '1', 'onyx_trace_mode untouched');
  assert(s5.getItem('onyx_motion_paused') === '0', 'onyx_motion_paused untouched');

  // Case 6: graph writer preserves panels and unknown keys.
  writeGraphViewPref(s5, 'list');
  var p5b = JSON.parse(s5.getItem(UI_STATE_KEY));
  assert(p5b.graphView === 'list', 'graphView updated');
  assert(p5b.panels.plan === true, 'panels preserved on graphView write');
  assert(p5b['x-test'] === 1, 'unknown key preserved on graphView write');

  // Case 7: invalid graphView ignored on load without rewriting.
  var s7 = makeStore({
    'onyx.ui.v1': JSON.stringify({ v: 1, sidebar: true, panels: { plan: true }, graphView: 'grid' }),
  });
  assert(readGraphViewPref(s7) === 'lanes', 'invalid graphView falls back to lanes');
  assert(s7.setCalls() === 0, 'invalid graphView read does not write');

  // Case 8: throwing setItem is silent.
  var s8 = makeStore({}, true);
  writeUiState(s8, defaultUiState(), { sidebar: true });
  writeGraphViewPref(s8, 'classic');

  // Verify shared checks contrast helper too (21:1 for #000 on #fff).
  var ratio21 = globalThis.OnyxTestChecks.contrastRatio('#000000', '#ffffff');
  assert(Math.abs(ratio21 - 21) < 0.01, 'contrast #000 on #fff must be 21, got ' + ratio21);
  var contrastFail = globalThis.OnyxTestChecks.checkTokenContrast([
    { name: 'low', fg: '#777777', bg: '#888888', min: 4.5 },
  ]);
  assert(contrastFail.ok === false && contrastFail.failures.length === 1, 'low contrast fails');

  var out = {
    ok: failures.length === 0 && csp.count() === 0,
    cases: 8,
    failures: failures,
    cspViolations: csp.count(),
    ratio21: ratio21,
  };
  document.getElementById('result').textContent = JSON.stringify(out);
})();
