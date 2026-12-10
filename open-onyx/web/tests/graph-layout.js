(function () {
  'use strict';

  var csp = globalThis.OnyxTestChecks.installCspCounter(document);
  var G = globalThis.OnyxGraphLayout;
  var F = globalThis.OnyxTestFixtures;

  var failures = [];
  function assert(cond, msg) {
    if (!cond) failures.push(msg);
  }

  function stripInternal(model) {
    return {
      ok: model.ok,
      schema: model.schema,
      tick: model.tick,
      mode: model.mode,
      totalConcepts: model.totalConcepts,
      degraded: model.degraded,
      agents: model.agents,
      concepts: model.concepts,
      events: model.events,
      lanes: model.lanes,
      axis: model.axis,
      edges: model.edges,
      pairById: model.pairById,
    };
  }

  // 1. Fixture F1 (small): pairing + dedup + error + say + user.
  var f1 = F.makeF1();
  var m1 = G.buildModel(f1, null, { milestones: [{ tick: 8 }] });
  assert(m1.ok === true && m1.rebuilt === true && m1.incremental === false, 'F1 builds cleanly');
  assert(m1.agents.length === 1 && m1.agents[0].isRoot === true, 'F1 root agent');
  var f1States = m1.events.map(function (e) { return e.type + ':' + e.state; });
  assert(
    f1States.join(',') === 'user:ok,call:ok,call:dedup,call:error,say:ok',
    'F1 pairing table mismatch: ' + f1States.join(',')
  );

  // 2. Fixture F2 (500 concepts, 2 agents): full pairing table including running, waiting, orphan.
  var f2 = F.makeF2();
  assert(f2.nodes.length === 500 && f2.total_concepts === 500, 'F2 has 500 concepts');
  var m2 = G.buildModel(f2, null, { milestones: [{ tick: 36 }] });
  assert(m2.agents.length === 2, 'F2 has 2 agents');
  assert(m2.agents[0].isRoot === true && m2.agents[1].isRoot === false, 'F2 root first then child');
  var stateCounts = {};
  for (var i = 0; i < m2.events.length; i++) {
    var st = m2.events[i].state;
    stateCounts[st] = (stateCounts[st] || 0) + 1;
  }
  assert(stateCounts.running === 1, 'F2 has 1 running call, got ' + stateCounts.running);
  assert(stateCounts.waiting === 1, 'F2 has 1 waiting call, got ' + stateCounts.waiting);
  assert(stateCounts.orphan === 1, 'F2 has 1 orphan call, got ' + stateCounts.orphan);
  assert(stateCounts.error > 0, 'F2 has error calls');
  assert(stateCounts.denied > 0, 'F2 has denied calls');
  assert(stateCounts.dedup > 0, 'F2 has dedup calls');
  assert(stateCounts.ok > 200, 'F2 has paired ok events');

  // 3. Axis: gaps, milestone diamond, now column, pruned history ghost.
  var axRes = G.axis(
    [
      { id: 1, agentId: 10, memSeq: 12, tick: 3 },
      { id: 2, agentId: 10, memSeq: 13, tick: 4 },
      { id: 3, agentId: 10, memSeq: 14, tick: 30 },
    ],
    { liveTick: 35, milestones: [30] }
  );
  assert(axRes.columns.length === 4, 'axis has 3 anchor cols + 1 now col');
  assert(axRes.columns[2].header === '◆ t30', 'milestone col header: ' + axRes.columns[2].header);
  assert(axRes.columns[2].gapLabel === '⋯ +26 ticks', 'gap label: ' + axRes.columns[2].gapLabel);
  assert(axRes.columns[3].isNow === true && axRes.columns[3].header === 'now · t35', 'now col header');
  var ghost = axRes.prunedGhosts['10'];
  assert(
    ghost && ghost.text === '⋯ 11 earlier memories pruned' && ghost.interactive === false,
    'pruned ghost: ' + JSON.stringify(ghost)
  );

  // 4. Fixture F3 (2000 concepts, > 600 columns).
  var f3 = F.makeF3();
  assert(f3.nodes.length === 2000, 'F3 has 2000 concepts');
  var m3 = G.buildModel(f3, null, {});
  assert(m3.axis.columns.length > 600, 'F3 has > 600 columns, got ' + m3.axis.columns.length);

  // 5. Incremental append vs full rebuild equality over 30 frames, plus rewind rebuild.
  var incModel = null;
  var baseNodes = [
    { id: 1, kind: 'workspace', lane: 0, label: 'workspace', badges: [] },
    { id: 2, kind: 'agent', lane: 1, label: 'openonyx', state: 'running', is_root: true, badges: [] },
  ];
  var baseEdges = [];
  var seq = 1;
  var nextId = 10;
  var frames30 = [];
  for (var step = 1; step <= 30; step++) {
    var nodes = baseNodes.map(function (n) { return Object.assign({}, n); });
    var edges = baseEdges.slice();
    // Append a call on odd steps and observe on even steps.
    var isCall = step % 2 === 1;
    var memId = nextId++;
    baseNodes.push(
      isCall
        ? { id: memId, kind: 'mem_call', lane: 2, label: 'call #' + seq, mem_kind: 'call', mem_tool: 'fs_read', mem_agent: 2, mem_seq: seq, mem_tick: step, badges: [] }
        : { id: memId, kind: 'mem_observe', lane: 2, label: 'observe #' + seq, mem_kind: 'observe', mem_agent: 2, mem_seq: seq, mem_tick: step, badges: [] }
    );
    seq += 1;
    baseEdges.push({ src: 2, rel: 'agent.has_memory', dst: memId });
    nodes = baseNodes.map(function (n) { return Object.assign({}, n); });
    edges = baseEdges.slice();
    frames30.push({
      schema: G.SCHEMA,
      tick: step,
      mode: 'live',
      total_concepts: nodes.length,
      degraded: false,
      nodes: nodes,
      edges: edges,
    });
  }
  for (var fr = 0; fr < frames30.length; fr++) {
    incModel = G.buildModel(frames30[fr], incModel, {});
    var fullModel = G.buildModel(frames30[fr], null, {});
    if (fr > 0) {
      assert(incModel.incremental === true && incModel.rebuilt === false, 'frame ' + fr + ' must be incremental');
    }
    var sInc = JSON.stringify(stripInternal(incModel));
    var sFull = JSON.stringify(stripInternal(fullModel));
    if (sInc !== sFull) {
      failures.push('incremental != full rebuild at frame ' + fr);
      break;
    }
  }
  // Rewind (fewer memories + lower tick) must trigger full rebuild.
  var rewound = G.buildModel(frames30[4], incModel, {});
  assert(rewound.rebuilt === true && rewound.incremental === false, 'rewind must trigger full rebuild');
  assert(
    JSON.stringify(stripInternal(rewound)) === JSON.stringify(stripInternal(G.buildModel(frames30[4], null, {}))),
    'rewound model equals fresh rebuild'
  );

  // 6. Neighbors: root agent in F2 + paired call/reply + missing concept fallback.
  var rootNeighbors = G.neighbors(m2.agents[0].id, m2);
  var groupKeys = rootNeighbors.map(function (g) { return g.key; });
  assert(groupKeys[0] === 'agent.has_memory · outgoing', 'known outgoing first: ' + groupKeys.join(', '));
  assert(groupKeys.indexOf('agent.has_tool · outgoing') !== -1, 'has_tool group present');
  assert(groupKeys.indexOf('agent.parent · incoming') !== -1, 'incoming parent group present');

  var pairedCallNeighbors = G.neighbors(8, m1);
  assert(
    pairedCallNeighbors.some(function (g) { return g.key === 'paired' && g.items.length === 1 && g.items[0].id === 9; }),
    'paired group links call #8 to observe #9'
  );

  var missingNeighbors = G.neighbors(1, {
    nodesById: { '1': { id: 1, kind: 'agent', label: 'a' } },
    edges: [{ src: 1, rel: 'agent.has_memory', dst: 999 }],
    pairById: {},
  });
  assert(
    missingNeighbors.length === 1 && missingNeighbors[0].items[0].label === 'concept #999 (not in view)',
    'missing concept fallback label'
  );

  // 7. listModel ordering.
  var lm = G.listModel(m1);
  assert(lm.totalItems === m1.events.length && lm.groups.length === 5, 'listModel groups & count');

  // 8. Hostile labels neutralised and rendered safely as text.
  var hostile = F.makeHostile();
  var mh = G.buildModel(hostile, null, {});
  var hostileFile = mh.concepts.find(function (n) { return n.kind === 'file'; });
  assert(
    hostileFile.label === '<img src=x onerror=alert(1)>bell',
    'hostile file label sanitized: ' + JSON.stringify(hostileFile.label)
  );
  assert(
    mh.events[0].tool === '<img src=x onerror=alert(1)>bell',
    'hostile tool sanitized: ' + JSON.stringify(mh.events[0].tool)
  );
  var mount = document.getElementById('mount');
  var span = document.createElement('span');
  span.textContent = hostileFile.label;
  mount.appendChild(span);
  assert(mount.querySelector('img') === null, 'no img element injected');

  // 9. Unsupported schema v2 refused while keeping previous model.
  var bad = G.buildModel({ schema: 'onyx.graph.topology.v2', tick: 99, nodes: [], edges: [] }, m1, {});
  assert(bad.unsupportedSchema === true, 'v2 flagged unsupported');
  assert(bad.warning === 'Unsupported server version', 'v2 warning text');
  assert(bad.tick === m1.tick && bad.events.length === m1.events.length, 'previous model preserved on v2');

  // 10. Run grouping table (G-AC-03: 4 loose, 5 groups, 12 groups, 7+error+4, milestone cut, selected exclusion).
  function mkCall(id, tick, tool, state) {
    return {
      id: id,
      ids: [id],
      type: 'call',
      lane: 'calls',
      agentId: 1,
      tool: tool,
      state: state || 'ok',
      tick: tick,
    };
  }
  var r4 = G.runs([mkCall(1, 1, 'fs_read'), mkCall(2, 2, 'fs_read'), mkCall(3, 3, 'fs_read'), mkCall(4, 4, 'fs_read')]);
  assert(r4.length === 4 && r4.every(function (x) { return x.kind === 'event'; }), '4 stays loose');

  var r5 = G.runs([1, 2, 3, 4, 5].map(function (n) { return mkCall(n, n, 'fs_read'); }));
  assert(r5.length === 1 && r5[0].kind === 'run' && r5[0].label === '5 × fs_read', '5 groups into 5 × fs_read');

  var r12 = G.runs(
    [1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12].map(function (n) { return mkCall(n, 300 + n, 'fs_read'); })
  );
  assert(
    r12.length === 1 &&
      r12[0].kind === 'run' &&
      r12[0].label === '12 × fs_read' &&
      r12[0].suffix === '×12' &&
      r12[0].ariaLabel === '12 tool calls fs_read, ticks 301 to 312, collapsed',
    '12 run meta: ' + JSON.stringify(r12[0])
  );

  var mixed = [];
  for (var x = 1; x <= 7; x++) mixed.push(mkCall(x, x, 'fs_read', 'ok'));
  mixed.push(mkCall(8, 8, 'fs_read', 'error'));
  for (var y = 9; y <= 12; y++) mixed.push(mkCall(y, y, 'fs_read', 'ok'));
  var rMixed = G.runs(mixed);
  assert(
    rMixed.length === 6 &&
      rMixed[0].kind === 'run' && rMixed[0].count === 7 &&
      rMixed[1].kind === 'event' && rMixed[1].event.state === 'error' &&
      rMixed[2].kind === 'event' && rMixed[5].kind === 'event',
    '7 + error + 4 grouping failed'
  );

  var rMs = G.runs(
    [1, 2, 3, 4, 5, 6, 7, 8, 9, 10].map(function (n) { return mkCall(n, n, 'fs_read'); }),
    { milestones: [6] }
  );
  assert(
    rMs.length === 2 && rMs[0].kind === 'run' && rMs[0].count === 5 && rMs[1].kind === 'run' && rMs[1].count === 5,
    'milestone cut must split 10 into 5 + 5'
  );

  var rSel = G.runs(
    [1, 2, 3, 4, 5, 6].map(function (n) { return mkCall(n, n, 'fs_read'); }),
    { selectedEventId: 3 }
  );
  assert(rSel.length === 1 && rSel[0].kind === 'run' && rSel[0].expanded === true, 'selected member expands run');

  var out = {
    ok: failures.length === 0 && csp.count() === 0,
    f2Concepts: f2.nodes.length,
    f3Columns: m3.axis.columns.length,
    failures: failures,
    cspViolations: csp.count(),
  };
  document.getElementById('result').textContent = JSON.stringify(out);
})();
