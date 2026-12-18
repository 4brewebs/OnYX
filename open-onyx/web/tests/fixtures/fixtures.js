(function (root) {
  'use strict';

  var SCHEMA = 'onyx.graph.topology.v1';

  function makeF1() {
    return {
      schema: SCHEMA,
      tick: 12,
      mode: 'live',
      total_concepts: 14,
      degraded: false,
      nodes: [
        { id: 1, kind: 'workspace', lane: 0, label: 'workspace', badges: [] },
        { id: 2, kind: 'file', lane: 0, label: 'main.rs', badges: ['dirty'] },
        { id: 3, kind: 'file', lane: 0, label: 'Cargo.toml', badges: [] },
        { id: 4, kind: 'agent', lane: 1, label: 'openonyx', state: 'done', is_root: true, badges: [] },
        { id: 5, kind: 'tool', lane: 2, label: 'fs_read', badges: [] },
        { id: 6, kind: 'tool', lane: 2, label: 'fs_write', badges: ['requires_approval'] },
        { id: 7, kind: 'other', lane: 2, label: 'concept #7', mem_kind: 'user', mem_agent: 4, mem_seq: 1, mem_tick: 1, badges: [] },
        { id: 8, kind: 'mem_call', lane: 2, label: 'call #2', mem_kind: 'call', mem_tool: 'fs_read', mem_agent: 4, mem_seq: 2, mem_tick: 2, badges: [] },
        { id: 9, kind: 'mem_observe', lane: 2, label: 'observe #3', mem_kind: 'observe', mem_agent: 4, mem_seq: 3, mem_tick: 3, badges: [] },
        { id: 10, kind: 'mem_call', lane: 2, label: 'call #4', mem_kind: 'call', mem_tool: 'fs_read', mem_agent: 4, mem_seq: 4, mem_tick: 4, badges: [] },
        { id: 11, kind: 'mem_observe', lane: 2, label: 'observe #5', mem_kind: 'observe', mem_agent: 4, mem_seq: 5, mem_tick: 5, dedup_since_tick: 3, badges: ['dedup_stub'] },
        { id: 12, kind: 'mem_call', lane: 2, label: 'call #6', mem_kind: 'call', mem_tool: 'fs_write', mem_agent: 4, mem_seq: 6, mem_tick: 8, badges: [] },
        { id: 13, kind: 'other', lane: 2, label: 'concept #13', mem_kind: 'tool_error', mem_agent: 4, mem_seq: 7, mem_tick: 9, badges: [] },
        { id: 14, kind: 'other', lane: 2, label: 'concept #14', mem_kind: 'say', mem_agent: 4, mem_seq: 8, mem_tick: 10, badges: [] },
      ],
      edges: [
        { src: 4, rel: 'agent.has_memory', dst: 7 },
        { src: 4, rel: 'agent.has_memory', dst: 8 },
        { src: 4, rel: 'agent.has_memory', dst: 9 },
        { src: 4, rel: 'agent.has_memory', dst: 10 },
        { src: 4, rel: 'agent.has_memory', dst: 11 },
        { src: 4, rel: 'agent.has_memory', dst: 12 },
        { src: 4, rel: 'agent.has_memory', dst: 13 },
        { src: 4, rel: 'agent.has_memory', dst: 14 },
        { src: 4, rel: 'agent.has_tool', dst: 5 },
        { src: 4, rel: 'agent.has_tool', dst: 6 },
        { src: 4, rel: 'agent.requires_approval', dst: 6 },
      ],
    };
  }

  function makeF2() {
    var nodes = [];
    var edges = [];
    var nextId = 1;
    function pushNode(n) {
      nodes.push(n);
      return n.id;
    }

    pushNode({ id: nextId++, kind: 'workspace', lane: 0, label: 'workspace', badges: [] });
    for (var fi = 0; fi < 10; fi++) {
      pushNode({
        id: nextId++,
        kind: 'file',
        lane: 0,
        label: 'mod_' + fi + '.rs',
        badges: fi % 3 === 0 ? ['dirty'] : [],
      });
    }
    var toolNames = ['fs_read', 'fs_edit', 'fs_write', 'shell_exec'];
    var toolIds = [];
    for (var ti = 0; ti < toolNames.length; ti++) {
      toolIds.push(
        pushNode({
          id: nextId++,
          kind: 'tool',
          lane: 2,
          label: toolNames[ti],
          badges: ti > 0 ? ['requires_approval'] : [],
        })
      );
    }

    // 2 agents: root (waiting_approval) and child (running).
    var rootId = pushNode({
      id: nextId++,
      kind: 'agent',
      lane: 1,
      label: 'openonyx',
      state: 'waiting_approval',
      is_root: true,
      badges: ['approval_pending'],
    });
    var subId = pushNode({
      id: nextId++,
      kind: 'agent',
      lane: 1,
      label: 'worker-1',
      state: 'running',
      is_root: false,
      badges: [],
    });

    edges.push({ src: subId, rel: 'agent.parent', dst: rootId });
    for (var tj = 0; tj < toolIds.length; tj++) {
      edges.push({ src: rootId, rel: 'agent.has_tool', dst: toolIds[tj] });
      if (tj > 0) {
        edges.push({ src: rootId, rel: 'agent.requires_approval', dst: toolIds[tj] });
      }
    }
    edges.push({ src: subId, rel: 'agent.has_tool', dst: toolIds[0] });

    // We have 17 non-memory concepts; add exactly 483 memory concepts -> 500 total.
    var rootSeq = 1;
    var subSeq = 1;
    var tick = 1;

    function addMem(agentId, mk, tool, extraBadges, dedupTick) {
      var id = nextId++;
      var seq = agentId === rootId ? rootSeq++ : agentId === subId ? subSeq++ : 1;
      var kind = mk === 'call' ? 'mem_call' : mk === 'observe' ? 'mem_observe' : 'other';
      var label =
        mk === 'call'
          ? 'call #' + seq
          : mk === 'observe'
          ? 'observe #' + seq
          : 'concept #' + id;
      var node = {
        id: id,
        kind: kind,
        lane: 2,
        label: label,
        mem_kind: mk,
        mem_seq: seq,
        mem_tick: tick,
        badges: extraBadges ? extraBadges.slice() : [],
      };
      if (mk === 'call' && tool) node.mem_tool = tool;
      if (agentId != null) {
        node.mem_agent = agentId;
        edges.push({ src: agentId, rel: 'agent.has_memory', dst: id });
      }
      if (dedupTick != null) node.dedup_since_tick = dedupTick;
      nodes.push(node);
      return id;
    }

    // 1. User + system intro (2 memories)
    addMem(rootId, 'user');
    tick += 1;
    addMem(rootId, 'system');
    tick += 1;

    // 2. 200 paired calls on root (400 memories: mix of ok, dedup, tool_error, denied)
    for (var p = 0; p < 200; p++) {
      if (p === 10) tick += 25; // explicit gap > 1 tick
      var tname = toolNames[p % toolNames.length];
      addMem(rootId, 'call', tname);
      if (p % 19 === 0) {
        addMem(rootId, 'tool_error');
      } else if (p % 23 === 0) {
        addMem(rootId, 'denied');
      } else if (p % 7 === 0) {
        addMem(rootId, 'observe', null, ['dedup_stub'], Math.max(1, tick - 2));
      } else {
        addMem(rootId, 'observe');
      }
      tick += 1;
    }

    // 3. 18 say memories on root (18 memories -> 420 so far)
    for (var s = 0; s < 18; s++) {
      addMem(rootId, 'say');
      tick += 1;
    }

    // 4. 30 paired calls on child subagent (60 memories -> 480 so far)
    for (var c = 0; c < 30; c++) {
      addMem(subId, 'call', 'fs_read');
      addMem(subId, 'observe');
      tick += 1;
    }

    // 5. Final 3 special unpaired calls -> 483 memories total (500 concepts total):
    //    - 1 orphan (no owner agent -> inactive/unowned)
    //    - 1 waiting (last call of rootId whose state is waiting_approval + approval_pending)
    //    - 1 running (last call of subId whose state is running)
    addMem(null, 'call', 'fs_read');
    tick += 1;
    addMem(rootId, 'call', 'fs_edit');
    tick += 1;
    addMem(subId, 'call', 'shell_exec');
    tick += 1;

    edges.sort(function (a, b) {
      if (a.src !== b.src) return a.src - b.src;
      if (a.rel !== b.rel) return a.rel < b.rel ? -1 : 1;
      return a.dst - b.dst;
    });

    return {
      schema: SCHEMA,
      tick: tick + 2,
      mode: 'live',
      total_concepts: nodes.length,
      degraded: false,
      nodes: nodes,
      edges: edges,
    };
  }

  function makeF3() {
    var nodes = [];
    var edges = [];
    var nextId = 1;
    nodes.push({ id: nextId++, kind: 'workspace', lane: 0, label: 'workspace', badges: [] });
    for (var fi = 0; fi < 12; fi++) {
      nodes.push({ id: nextId++, kind: 'file', lane: 0, label: 'file_' + fi + '.rs', badges: [] });
    }
    var toolNames = ['fs_read', 'fs_edit', 'fs_write', 'shell_exec'];
    var toolIds = [];
    for (var ti = 0; ti < toolNames.length; ti++) {
      var tid = nextId++;
      toolIds.push(tid);
      nodes.push({ id: tid, kind: 'tool', lane: 2, label: toolNames[ti], badges: [] });
    }
    var rootId = nextId++;
    nodes.push({ id: rootId, kind: 'agent', lane: 1, label: 'openonyx', state: 'running', is_root: true, badges: [] });
    var sub1 = nextId++;
    nodes.push({ id: sub1, kind: 'agent', lane: 1, label: 'sub-a', state: 'done', is_root: false, badges: [] });
    var sub2 = nextId++;
    nodes.push({ id: sub2, kind: 'agent', lane: 1, label: 'sub-b', state: 'done', is_root: false, badges: [] });
    edges.push({ src: sub1, rel: 'agent.parent', dst: rootId });
    edges.push({ src: sub2, rel: 'agent.parent', dst: rootId });

    // 20 non-memory nodes so far; add 1980 memories across 660 distinct ticks (3 per tick) -> 2000 total, 660 columns.
    var seqs = {};
    seqs[rootId] = 1;
    seqs[sub1] = 1;
    seqs[sub2] = 1;
    var agents = [rootId, sub1, sub2];
    for (var col = 1; col <= 660; col++) {
      var owner = agents[col % 3];
      var cId = nextId++;
      var s1 = seqs[owner]++;
      nodes.push({
        id: cId,
        kind: 'mem_call',
        lane: 2,
        label: 'call #' + s1,
        mem_kind: 'call',
        mem_tool: toolNames[col % toolNames.length],
        mem_agent: owner,
        mem_seq: s1,
        mem_tick: col,
        badges: [],
      });
      edges.push({ src: owner, rel: 'agent.has_memory', dst: cId });

      var oId = nextId++;
      var s2 = seqs[owner]++;
      nodes.push({
        id: oId,
        kind: 'mem_observe',
        lane: 2,
        label: 'observe #' + s2,
        mem_kind: 'observe',
        mem_agent: owner,
        mem_seq: s2,
        mem_tick: col,
        badges: [],
      });
      edges.push({ src: owner, rel: 'agent.has_memory', dst: oId });

      var sayId = nextId++;
      var s3 = seqs[owner]++;
      nodes.push({
        id: sayId,
        kind: 'other',
        lane: 2,
        label: 'concept #' + sayId,
        mem_kind: 'say',
        mem_agent: owner,
        mem_seq: s3,
        mem_tick: col,
        badges: [],
      });
      edges.push({ src: owner, rel: 'agent.has_memory', dst: sayId });
    }

    edges.sort(function (a, b) {
      if (a.src !== b.src) return a.src - b.src;
      if (a.rel !== b.rel) return a.rel < b.rel ? -1 : 1;
      return a.dst - b.dst;
    });

    return {
      schema: SCHEMA,
      tick: 660,
      mode: 'live',
      total_concepts: nodes.length,
      degraded: false,
      nodes: nodes,
      edges: edges,
    };
  }

  function makeFClassic() {
    return {
      schema: SCHEMA,
      tick: 24,
      mode: 'live',
      total_concepts: 14,
      degraded: false,
      nodes: [
        { id: 1, kind: 'workspace', lane: 0, label: 'workspace', badges: [] },
        { id: 2, kind: 'file', lane: 0, label: 'lib.rs', badges: ['dirty'] },
        { id: 3, kind: 'file', lane: 0, label: 'graph.js', badges: [] },
        { id: 4, kind: 'file', lane: 0, label: 'graph.css', badges: [] },
        { id: 5, kind: 'agent', lane: 1, label: 'openonyx', state: 'running', is_root: true, badges: [] },
        { id: 6, kind: 'agent', lane: 1, label: 'auditor', state: 'done', is_root: false, badges: [] },
        { id: 7, kind: 'tool', lane: 2, label: 'fs_read', badges: [] },
        { id: 8, kind: 'tool', lane: 2, label: 'fs_edit', badges: ['requires_approval'] },
        { id: 9, kind: 'mem_call', lane: 2, label: 'call #1', mem_kind: 'call', mem_tool: 'fs_read', mem_agent: 5, mem_seq: 1, mem_tick: 10, badges: [] },
        { id: 10, kind: 'mem_observe', lane: 2, label: 'observe #2', mem_kind: 'observe', mem_agent: 5, mem_seq: 2, mem_tick: 11, badges: [] },
        { id: 11, kind: 'mem_call', lane: 2, label: 'call #3', mem_kind: 'call', mem_tool: 'fs_read', mem_agent: 5, mem_seq: 3, mem_tick: 15, badges: [] },
        { id: 12, kind: 'mem_observe', lane: 2, label: 'observe #4', mem_kind: 'observe', mem_agent: 5, mem_seq: 4, mem_tick: 16, dedup_since_tick: 11, badges: ['dedup_stub'] },
        { id: 13, kind: 'mem_call', lane: 2, label: 'call #1', mem_kind: 'call', mem_tool: 'fs_read', mem_agent: 6, mem_seq: 1, mem_tick: 18, badges: [] },
        { id: 14, kind: 'mem_observe', lane: 2, label: 'observe #2', mem_kind: 'observe', mem_agent: 6, mem_seq: 2, mem_tick: 19, badges: [] },
      ],
      edges: [
        { src: 5, rel: 'agent.has_memory', dst: 9 },
        { src: 5, rel: 'agent.has_memory', dst: 10 },
        { src: 5, rel: 'agent.has_memory', dst: 11 },
        { src: 5, rel: 'agent.has_memory', dst: 12 },
        { src: 5, rel: 'agent.has_tool', dst: 7 },
        { src: 5, rel: 'agent.has_tool', dst: 8 },
        { src: 5, rel: 'agent.requires_approval', dst: 8 },
        { src: 6, rel: 'agent.has_memory', dst: 13 },
        { src: 6, rel: 'agent.has_memory', dst: 14 },
        { src: 6, rel: 'agent.parent', dst: 5 },
      ],
    };
  }

  function makeHostile() {
    var payload = '<img src=x onerror=alert(1)>\u202Ebell\u0007';
    return {
      schema: SCHEMA,
      tick: 5,
      mode: 'live',
      total_concepts: 5,
      degraded: false,
      nodes: [
        { id: 1, kind: 'workspace', lane: 0, label: 'workspace', badges: [] },
        { id: 2, kind: 'file', lane: 0, label: payload, badges: ['dirty'] },
        { id: 3, kind: 'agent', lane: 1, label: 'agent\u2066' + payload + '\u2069', state: 'done', is_root: true, badges: [] },
        { id: 4, kind: 'mem_call', lane: 2, label: 'call #1', mem_kind: 'call', mem_tool: payload, mem_agent: 3, mem_seq: 1, mem_tick: 2, badges: [] },
        { id: 5, kind: 'mem_observe', lane: 2, label: 'observe #2', mem_kind: 'observe', mem_agent: 3, mem_seq: 2, mem_tick: 3, badges: [] },
      ],
      edges: [
        { src: 3, rel: 'agent.has_memory', dst: 4 },
        { src: 3, rel: 'agent.has_memory', dst: 5 },
      ],
    };
  }

  root.OnyxTestFixtures = {
    makeF1: makeF1,
    makeF2: makeF2,
    makeF3: makeF3,
    makeFClassic: makeFClassic,
    makeHostile: makeHostile,
  };
})(globalThis);
