(function (root) {
  'use strict';

  var SCHEMA = 'onyx.graph.topology.v1';
  var UNSUPPORTED_WARNING = 'Unsupported server version';
  var RUN_THRESHOLD = 5;
  var BREAK_RUN_STATES = {
    error: true,
    denied: true,
    waiting: true,
    running: true,
    orphan: true,
  };
  var KNOWN_OUTGOING_RELS = [
    'agent.has_memory',
    'agent.has_tool',
    'agent.requires_approval',
    'agent.parent',
  ];
  var REPLY_KINDS = { observe: true, tool_error: true, denied: true };
  var ACTIVE_AGENT_STATES = { running: true, acting: true, thinking: true, ready: true };

  // Strip ASCII/C1 control characters and Unicode bidirectional formatting controls.
  function sanitizeText(raw) {
    if (raw == null) return '';
    var s = String(raw);
    return s
      .replace(/[\u0000-\u001F\u007F-\u009F\u061C\u200E\u200F\u202A-\u202E\u2066-\u2069]/g, '')
      .trim();
  }

  function sanitizeNode(n) {
    var badges = Array.isArray(n.badges) ? n.badges.slice() : [];
    var copy = {
      id: n.id,
      kind: n.kind,
      lane: n.lane,
      label: sanitizeText(n.label),
      badges: badges,
    };
    if (typeof n.state === 'string') copy.state = sanitizeText(n.state);
    if (typeof n.is_root === 'boolean') copy.is_root = n.is_root;
    if (typeof n.mem_kind === 'string') copy.mem_kind = n.mem_kind;
    if (typeof n.mem_tool === 'string') copy.mem_tool = sanitizeText(n.mem_tool);
    if (typeof n.mem_agent === 'number') copy.mem_agent = n.mem_agent;
    if (typeof n.mem_seq === 'number') copy.mem_seq = n.mem_seq;
    if (typeof n.mem_tick === 'number') copy.mem_tick = n.mem_tick;
    if (typeof n.dedup_since_tick === 'number') copy.dedup_since_tick = n.dedup_since_tick;
    return copy;
  }

  function hasBadge(node, name) {
    return Array.isArray(node.badges) && node.badges.indexOf(name) !== -1;
  }

  function mergeBadges(a, b) {
    var out = [];
    var seen = {};
    var lists = [a || [], b || []];
    for (var i = 0; i < lists.length; i++) {
      for (var j = 0; j < lists[i].length; j++) {
        var badge = lists[i][j];
        if (!seen[badge]) {
          seen[badge] = true;
          out.push(badge);
        }
      }
    }
    return out;
  }

  function compareMemOrder(a, b) {
    var sa = typeof a.mem_seq === 'number' ? a.mem_seq : Infinity;
    var sb = typeof b.mem_seq === 'number' ? b.mem_seq : Infinity;
    if (sa !== sb) return sa - sb;
    var ta = typeof a.mem_tick === 'number' ? a.mem_tick : Infinity;
    var tb = typeof b.mem_tick === 'number' ? b.mem_tick : Infinity;
    if (ta !== tb) return ta - tb;
    return a.id - b.id;
  }

  function compareEventOrder(a, b) {
    var ta = typeof a.tick === 'number' ? a.tick : Infinity;
    var tb = typeof b.tick === 'number' ? b.tick : Infinity;
    if (ta !== tb) return ta - tb;
    var sa = typeof a.memSeq === 'number' ? a.memSeq : Infinity;
    var sb = typeof b.memSeq === 'number' ? b.memSeq : Infinity;
    if (sa !== sb) return sa - sb;
    return a.id - b.id;
  }

  function agentKeyOf(mem) {
    return typeof mem.mem_agent === 'number' ? String(mem.mem_agent) : 'unplaced';
  }

  function pairAgentMemories(agentMemories, agentNode) {
    var sorted = agentMemories.slice().sort(compareMemOrder);
    var events = [];
    var pairs = {};

    for (var i = 0; i < sorted.length; i++) {
      var m = sorted[i];
      var owned = typeof m.mem_agent === 'number';
      var ownerId = owned ? m.mem_agent : null;

      if (m.mem_kind === 'call') {
        var next = i + 1 < sorted.length ? sorted[i + 1] : null;
        if (next && REPLY_KINDS[next.mem_kind]) {
          i += 1;
          var replyState = 'ok';
          if (next.mem_kind === 'tool_error') {
            replyState = 'error';
          } else if (next.mem_kind === 'denied') {
            replyState = 'denied';
          } else if (hasBadge(next, 'dedup_stub')) {
            replyState = 'dedup';
          }
          var toolName = sanitizeText(m.mem_tool || m.label || 'tool');
          events.push({
            id: m.id,
            callId: m.id,
            replyId: next.id,
            ids: [m.id, next.id],
            type: 'call',
            lane: owned ? 'calls' : 'unplaced',
            agentId: ownerId,
            tool: toolName,
            label: toolName,
            state: replyState,
            memSeq: typeof m.mem_seq === 'number' ? m.mem_seq : null,
            replySeq: typeof next.mem_seq === 'number' ? next.mem_seq : null,
            tick: typeof m.mem_tick === 'number' ? m.mem_tick : (typeof next.mem_tick === 'number' ? next.mem_tick : null),
            endTick: typeof next.mem_tick === 'number' ? next.mem_tick : (typeof m.mem_tick === 'number' ? m.mem_tick : null),
            dedupSinceTick: typeof next.dedup_since_tick === 'number' ? next.dedup_since_tick : null,
            badges: mergeBadges(m.badges, next.badges),
          });
          pairs[String(m.id)] = next.id;
          pairs[String(next.id)] = m.id;
        } else {
          var isLast = i === sorted.length - 1;
          var callState = 'orphan';
          if (agentNode && isLast) {
            if (hasBadge(agentNode, 'approval_pending') || agentNode.state === 'waiting_approval') {
              callState = 'waiting';
            } else if (ACTIVE_AGENT_STATES[agentNode.state]) {
              callState = 'running';
            }
          }
          var pendingTool = sanitizeText(m.mem_tool || m.label || 'tool');
          events.push({
            id: m.id,
            callId: m.id,
            replyId: null,
            ids: [m.id],
            type: 'call',
            lane: owned ? 'calls' : 'unplaced',
            agentId: ownerId,
            tool: pendingTool,
            label: pendingTool,
            state: callState,
            memSeq: typeof m.mem_seq === 'number' ? m.mem_seq : null,
            replySeq: null,
            tick: typeof m.mem_tick === 'number' ? m.mem_tick : null,
            endTick: typeof m.mem_tick === 'number' ? m.mem_tick : null,
            dedupSinceTick: null,
            badges: (m.badges || []).slice(),
          });
        }
      } else {
        var mk = m.mem_kind || 'other';
        var evState = 'ok';
        if (mk === 'tool_error') evState = 'error';
        else if (mk === 'denied') evState = 'denied';
        else if (hasBadge(m, 'dedup_stub')) evState = 'dedup';
        var lane = !owned ? 'unplaced' : (REPLY_KINDS[mk] ? 'calls' : 'llm');
        events.push({
          id: m.id,
          callId: null,
          replyId: null,
          ids: [m.id],
          type: mk,
          lane: lane,
          agentId: ownerId,
          tool: null,
          label: sanitizeText(m.label || mk),
          state: evState,
          memSeq: typeof m.mem_seq === 'number' ? m.mem_seq : null,
          replySeq: null,
          tick: typeof m.mem_tick === 'number' ? m.mem_tick : null,
          endTick: typeof m.mem_tick === 'number' ? m.mem_tick : null,
          dedupSinceTick: typeof m.dedup_since_tick === 'number' ? m.dedup_since_tick : null,
          badges: (m.badges || []).slice(),
        });
      }
    }

    return { events: events, pairs: pairs };
  }

  function pairCalls(memories, agentById) {
    var byAgent = {};
    var keys = [];
    for (var i = 0; i < memories.length; i++) {
      var m = memories[i];
      var key = agentKeyOf(m);
      if (!byAgent[key]) {
        byAgent[key] = [];
        keys.push(key);
      }
      byAgent[key].push(m);
    }
    keys.sort();

    var allEvents = [];
    var pairById = {};
    var eventsByAgent = {};
    var pairsByAgent = {};

    for (var k = 0; k < keys.length; k++) {
      var ak = keys[k];
      var agentNode = ak === 'unplaced' ? null : (agentById ? agentById[ak] || null : null);
      var res = pairAgentMemories(byAgent[ak], agentNode);
      eventsByAgent[ak] = res.events;
      pairsByAgent[ak] = res.pairs;
      for (var e = 0; e < res.events.length; e++) {
        allEvents.push(res.events[e]);
      }
      var pkeys = Object.keys(res.pairs);
      for (var p = 0; p < pkeys.length; p++) {
        pairById[pkeys[p]] = res.pairs[pkeys[p]];
      }
    }

    allEvents.sort(compareEventOrder);
    return {
      events: allEvents,
      pairById: pairById,
      eventsByAgent: eventsByAgent,
      pairsByAgent: pairsByAgent,
    };
  }

  function axis(events, options) {
    var opts = options || {};
    var milestoneSet = {};
    var ms = Array.isArray(opts.milestones) ? opts.milestones : [];
    for (var i = 0; i < ms.length; i++) {
      var mt = typeof ms[i] === 'number' ? ms[i] : (ms[i] && typeof ms[i].tick === 'number' ? ms[i].tick : null);
      if (mt != null) milestoneSet[String(mt)] = true;
    }

    var tickMap = {};
    var ticks = [];
    for (var e = 0; e < events.length; e++) {
      var t = events[e].tick;
      if (typeof t === 'number' && Number.isFinite(t) && !tickMap[String(t)]) {
        tickMap[String(t)] = true;
        ticks.push(t);
      }
    }
    ticks.sort(function (a, b) { return a - b; });

    var columns = [];
    var colByTick = {};
    for (var idx = 0; idx < ticks.length; idx++) {
      var cur = ticks[idx];
      var prev = idx > 0 ? ticks[idx - 1] : null;
      var gap = prev != null && cur - prev > 1 ? cur - prev : 0;
      var isMs = Boolean(milestoneSet[String(cur)]);
      columns.push({
        index: idx,
        tick: cur,
        isNow: false,
        isMilestone: isMs,
        header: (isMs ? '◆ ' : '') + 't' + cur,
        gap: gap,
        gapLabel: gap > 0 ? '⋯ +' + gap + ' ticks' : null,
      });
      colByTick[String(cur)] = idx;
    }

    var liveTick = typeof opts.liveTick === 'number' && Number.isFinite(opts.liveTick) ? opts.liveTick : null;
    if (liveTick != null && (ticks.length === 0 || liveTick > ticks[ticks.length - 1])) {
      var lastAnchor = ticks.length > 0 ? ticks[ticks.length - 1] : null;
      var nowGap = lastAnchor != null && liveTick - lastAnchor > 1 ? liveTick - lastAnchor : 0;
      var nowIdx = columns.length;
      columns.push({
        index: nowIdx,
        tick: liveTick,
        isNow: true,
        isMilestone: Boolean(milestoneSet[String(liveTick)]),
        header: 'now · t' + liveTick,
        gap: nowGap,
        gapLabel: nowGap > 0 ? '⋯ +' + nowGap + ' ticks' : null,
      });
      colByTick[String(liveTick)] = nowIdx;
    }

    // Pruned history ghost per agent whose first visible `mem_seq > 1`.
    var minSeqByAgent = {};
    var firstTickByAgent = {};
    for (var j = 0; j < events.length; j++) {
      var ev = events[j];
      if (ev.agentId == null || typeof ev.memSeq !== 'number') continue;
      var ak = String(ev.agentId);
      if (minSeqByAgent[ak] === undefined || ev.memSeq < minSeqByAgent[ak]) {
        minSeqByAgent[ak] = ev.memSeq;
        firstTickByAgent[ak] = ev.tick;
      }
    }
    var prunedGhosts = {};
    var akeys = Object.keys(minSeqByAgent).sort();
    for (var a = 0; a < akeys.length; a++) {
      var agentKey = akeys[a];
      var minSeq = minSeqByAgent[agentKey];
      if (minSeq > 1) {
        var count = minSeq - 1;
        var ft = firstTickByAgent[agentKey];
        prunedGhosts[agentKey] = {
          agentId: Number(agentKey),
          prunedCount: count,
          firstVisibleSeq: minSeq,
          columnIndex: ft != null && colByTick[String(ft)] !== undefined ? colByTick[String(ft)] : 0,
          text: '⋯ ' + count + ' earlier ' + (count === 1 ? 'memory' : 'memories') + ' pruned',
          interactive: false,
        };
      }
    }

    return {
      columns: columns,
      colByTick: colByTick,
      prunedGhosts: prunedGhosts,
    };
  }

  function agentSignature(agentNode) {
    if (!agentNode) return '';
    return (agentNode.state || '') + '|' + (agentNode.badges || []).join(',');
  }

  function canIncrementalUpdate(frame, prevModel, memIds) {
    if (!prevModel || !prevModel.ok || !prevModel._internal) return false;
    if (prevModel.mode !== 'live' || frame.mode !== 'live') return false;
    if (typeof frame.tick !== 'number' || frame.tick < prevModel.tick) return false;
    var prevIds = prevModel._internal.memoryIds;
    if (memIds.length < prevIds.length) return false;
    var curSet = {};
    for (var i = 0; i < memIds.length; i++) curSet[String(memIds[i])] = true;
    for (var j = 0; j < prevIds.length; j++) {
      if (!curSet[String(prevIds[j])]) return false;
    }
    return true;
  }

  function buildLanes(agents, events) {
    var lanes = [];
    var byLane = {};
    for (var i = 0; i < events.length; i++) {
      var ev = events[i];
      var key = ev.agentId == null ? 'unplaced' : ev.agentId + ':' + ev.lane;
      if (!byLane[key]) byLane[key] = [];
      byLane[key].push(ev);
    }
    for (var a = 0; a < agents.length; a++) {
      var ag = agents[a];
      lanes.push({
        id: ag.id + ':llm',
        kind: 'llm',
        agentId: ag.id,
        label: ag.label + ' · LLM',
        events: byLane[ag.id + ':llm'] || [],
      });
      lanes.push({
        id: ag.id + ':calls',
        kind: 'calls',
        agentId: ag.id,
        label: ag.label + ' · Calls',
        events: byLane[ag.id + ':calls'] || [],
      });
    }
    if (byLane.unplaced && byLane.unplaced.length > 0) {
      lanes.push({
        id: 'unplaced',
        kind: 'unplaced',
        agentId: null,
        label: 'Unplaced',
        events: byLane.unplaced,
      });
    }
    return lanes;
  }

  function buildModel(frame, prevModel, options) {
    var opts = options || {};
    if (!frame || typeof frame !== 'object' || frame.schema !== SCHEMA) {
      if (prevModel && prevModel.ok) {
        return Object.assign({}, prevModel, {
          unsupportedSchema: true,
          warning: UNSUPPORTED_WARNING,
          rebuilt: false,
          incremental: false,
        });
      }
      return {
        ok: false,
        unsupportedSchema: true,
        warning: UNSUPPORTED_WARNING,
        schema: frame && typeof frame === 'object' ? frame.schema || null : null,
        tick: 0,
        mode: 'live',
        totalConcepts: 0,
        degraded: false,
        rebuilt: false,
        incremental: false,
        agents: [],
        concepts: [],
        events: [],
        lanes: [],
        axis: { columns: [], colByTick: {}, prunedGhosts: {} },
        nodesById: {},
        edges: [],
        pairById: {},
      };
    }

    var rawNodes = Array.isArray(frame.nodes) ? frame.nodes : [];
    var rawEdges = Array.isArray(frame.edges) ? frame.edges : [];
    var nodesById = {};
    var agentById = {};
    var agents = [];
    var concepts = [];
    var memories = [];
    var memIds = [];

    var parentByAgent = {};
    var edges = [];
    for (var ei = 0; ei < rawEdges.length; ei++) {
      var edge = rawEdges[ei];
      var cleanEdge = { src: edge.src, rel: sanitizeText(edge.rel), dst: edge.dst };
      edges.push(cleanEdge);
      if (cleanEdge.rel === 'agent.parent') {
        parentByAgent[String(cleanEdge.src)] = cleanEdge.dst;
      }
    }

    for (var ni = 0; ni < rawNodes.length; ni++) {
      var node = sanitizeNode(rawNodes[ni]);
      nodesById[String(node.id)] = node;
      if (node.kind === 'agent') {
        agentById[String(node.id)] = node;
        agents.push({
          id: node.id,
          label: node.label,
          state: node.state || 'unknown',
          isRoot: node.is_root === true,
          parentId: parentByAgent[String(node.id)] !== undefined ? parentByAgent[String(node.id)] : null,
          badges: node.badges.slice(),
        });
      } else if (typeof node.mem_kind === 'string') {
        memories.push(node);
        memIds.push(node.id);
      } else {
        concepts.push(node);
      }
    }

    agents.sort(function (a, b) {
      if (a.isRoot !== b.isRoot) return a.isRoot ? -1 : 1;
      return a.id - b.id;
    });

    var useIncremental = canIncrementalUpdate(frame, prevModel, memIds);
    var paired;
    var agentSigs = {};
    var aKeys = Object.keys(agentById);
    for (var si = 0; si < aKeys.length; si++) {
      agentSigs[aKeys[si]] = agentSignature(agentById[aKeys[si]]);
    }

    if (useIncremental) {
      var prevInt = prevModel._internal;
      var dirtyAgents = {};
      var memByAgent = {};
      for (var mi = 0; mi < memories.length; mi++) {
        var mem = memories[mi];
        var ak = agentKeyOf(mem);
        if (!memByAgent[ak]) memByAgent[ak] = [];
        memByAgent[ak].push(mem);
        if (!prevInt.memoryIdSet[String(mem.id)]) {
          dirtyAgents[ak] = true;
        }
      }
      for (var sj = 0; sj < aKeys.length; sj++) {
        var k = aKeys[sj];
        if (prevInt.agentSigs[k] !== agentSigs[k]) {
          dirtyAgents[k] = true;
        }
      }

      var eventsByAgent = {};
      var pairsByAgent = {};
      var allEvents = [];
      var pairById = {};
      var groupKeys = Object.keys(memByAgent).sort();
      for (var gk = 0; gk < groupKeys.length; gk++) {
        var key = groupKeys[gk];
        if (!dirtyAgents[key] && prevInt.eventsByAgent[key]) {
          eventsByAgent[key] = prevInt.eventsByAgent[key];
          pairsByAgent[key] = prevInt.pairsByAgent[key] || {};
        } else {
          var agNode = key === 'unplaced' ? null : agentById[key] || null;
          var rep = pairAgentMemories(memByAgent[key], agNode);
          eventsByAgent[key] = rep.events;
          pairsByAgent[key] = rep.pairs;
        }
        var evList = eventsByAgent[key];
        for (var q = 0; q < evList.length; q++) allEvents.push(evList[q]);
        var pr = pairsByAgent[key];
        var prKeys = Object.keys(pr);
        for (var r = 0; r < prKeys.length; r++) pairById[prKeys[r]] = pr[prKeys[r]];
      }
      allEvents.sort(compareEventOrder);
      paired = {
        events: allEvents,
        pairById: pairById,
        eventsByAgent: eventsByAgent,
        pairsByAgent: pairsByAgent,
      };
    } else {
      paired = pairCalls(memories, agentById);
    }

    var liveTick =
      typeof opts.liveTick === 'number'
        ? opts.liveTick
        : frame.mode === 'live' && typeof frame.tick === 'number'
        ? frame.tick
        : null;
    var axisData = axis(paired.events, {
      liveTick: liveTick,
      milestones: opts.milestones || [],
    });
    var lanes = buildLanes(agents, paired.events);

    var memIdSet = {};
    for (var idx = 0; idx < memIds.length; idx++) memIdSet[String(memIds[idx])] = true;

    return {
      ok: true,
      unsupportedSchema: false,
      warning: null,
      schema: frame.schema,
      tick: typeof frame.tick === 'number' ? frame.tick : 0,
      mode: frame.mode || 'live',
      totalConcepts: typeof frame.total_concepts === 'number' ? frame.total_concepts : rawNodes.length,
      degraded: Boolean(frame.degraded),
      rebuilt: !useIncremental,
      incremental: useIncremental,
      agents: agents,
      concepts: concepts,
      events: paired.events,
      lanes: lanes,
      axis: axisData,
      nodesById: nodesById,
      edges: edges,
      pairById: paired.pairById,
      _internal: {
        memoryIds: memIds,
        memoryIdSet: memIdSet,
        agentSigs: agentSigs,
        eventsByAgent: paired.eventsByAgent,
        pairsByAgent: paired.pairsByAgent,
      },
    };
  }

  function listModel(model) {
    if (!model || !Array.isArray(model.events)) {
      return { groups: [], items: [], totalItems: 0 };
    }
    var cols = model.axis && Array.isArray(model.axis.columns) ? model.axis.columns : [];
    var colMetaByTick = {};
    for (var c = 0; c < cols.length; c++) {
      if (!cols[c].isNow) colMetaByTick[String(cols[c].tick)] = cols[c];
    }

    var items = model.events.slice().sort(compareEventOrder);
    var groupsByKey = {};
    var groupOrder = [];
    for (var i = 0; i < items.length; i++) {
      var ev = items[i];
      var key = ev.tick != null ? String(ev.tick) : 'unticked';
      if (!groupsByKey[key]) {
        var meta = colMetaByTick[key] || null;
        groupsByKey[key] = {
          tick: ev.tick,
          isMilestone: meta ? meta.isMilestone : false,
          header: meta ? meta.header : ev.tick != null ? 't' + ev.tick : 'unticked',
          gapLabel: meta ? meta.gapLabel : null,
          items: [],
        };
        groupOrder.push(key);
      }
      groupsByKey[key].items.push(ev);
    }

    var groups = [];
    for (var g = 0; g < groupOrder.length; g++) {
      groups.push(groupsByKey[groupOrder[g]]);
    }
    return {
      groups: groups,
      items: items,
      totalItems: items.length,
    };
  }

  function neighbors(centerIds, ctx) {
    var centers = Array.isArray(centerIds) ? centerIds : [centerIds];
    var centerSet = {};
    for (var c = 0; c < centers.length; c++) {
      if (centers[c] != null) centerSet[String(centers[c])] = true;
    }
    var nodesById = (ctx && ctx.nodesById) || {};
    var edges = (ctx && Array.isArray(ctx.edges) ? ctx.edges : []);
    var pairById = (ctx && ctx.pairById) || {};

    var groupMap = {};
    function ensureGroup(direction, rel) {
      var key = direction === 'paired' ? 'paired' : rel + ' · ' + direction;
      if (!groupMap[key]) {
        groupMap[key] = {
          key: key,
          direction: direction,
          rel: rel,
          seen: {},
          items: [],
        };
      }
      return groupMap[key];
    }

    function addTarget(group, targetId) {
      var tk = String(targetId);
      if (group.seen[tk]) return;
      group.seen[tk] = true;
      var node = nodesById[tk];
      if (node) {
        group.items.push({
          id: node.id,
          label: node.label,
          kind: node.kind,
          memKind: node.mem_kind || null,
          memTick: typeof node.mem_tick === 'number' ? node.mem_tick : null,
          missing: false,
        });
      } else {
        group.items.push({
          id: targetId,
          label: 'concept #' + targetId + ' (not in view)',
          kind: 'unknown',
          memKind: null,
          memTick: null,
          missing: true,
        });
      }
    }

    for (var i = 0; i < edges.length; i++) {
      var e = edges[i];
      var srcIn = Boolean(centerSet[String(e.src)]);
      var dstIn = Boolean(centerSet[String(e.dst)]);
      if (srcIn && !dstIn) {
        addTarget(ensureGroup('outgoing', e.rel), e.dst);
      } else if (dstIn && !srcIn) {
        addTarget(ensureGroup('incoming', e.rel), e.src);
      }
    }

    // Synthetic `paired` group for paired call <-> reply.
    for (var ci = 0; ci < centers.length; ci++) {
      var cid = centers[ci];
      if (cid == null) continue;
      var partner = pairById[String(cid)];
      if (partner != null && !centerSet[String(partner)]) {
        addTarget(ensureGroup('paired', 'paired'), partner);
      }
    }

    function groupRank(g) {
      if (g.direction === 'outgoing') {
        var idx = KNOWN_OUTGOING_RELS.indexOf(g.rel);
        if (idx !== -1) return [0, idx, g.rel];
        return [1, 0, g.rel];
      }
      if (g.direction === 'incoming') return [2, 0, g.rel];
      return [3, 0, g.rel];
    }

    var groups = Object.keys(groupMap).map(function (k) {
      var g = groupMap[k];
      g.items.sort(function (a, b) {
        var ta = typeof a.memTick === 'number' ? a.memTick : Infinity;
        var tb = typeof b.memTick === 'number' ? b.memTick : Infinity;
        if (ta !== tb) return ta - tb;
        return a.id - b.id;
      });
      return {
        key: g.key,
        direction: g.direction,
        rel: g.rel,
        items: g.items,
      };
    });

    groups.sort(function (a, b) {
      var ra = groupRank(a);
      var rb = groupRank(b);
      if (ra[0] !== rb[0]) return ra[0] - rb[0];
      if (ra[1] !== rb[1]) return ra[1] - rb[1];
      return ra[2] < rb[2] ? -1 : ra[2] > rb[2] ? 1 : 0;
    });

    return groups;
  }

  function runKey(ev) {
    if (!ev || BREAK_RUN_STATES[ev.state]) return null;
    if (ev.lane === 'calls' && ev.type === 'call') {
      return 'call:' + (ev.tool || '');
    }
    if (ev.lane === 'llm' && ev.type === 'say') {
      return 'llm:say';
    }
    return null;
  }

  function hasMilestoneCut(prevTick, curTick, milestoneTicks) {
    if (typeof prevTick !== 'number' || typeof curTick !== 'number' || !milestoneTicks.length) {
      return false;
    }
    for (var i = 0; i < milestoneTicks.length; i++) {
      var mt = milestoneTicks[i];
      if (mt > prevTick && mt <= curTick) return true;
    }
    return false;
  }

  function formatRunMeta(laneId, members, expanded) {
    var first = members[0];
    var last = members[members.length - 1];
    var count = members.length;
    var firstTick = typeof first.tick === 'number' ? first.tick : 0;
    var lastTick = typeof last.tick === 'number' ? last.tick : firstTick;
    var rangeLabel = 't' + firstTick + '–t' + lastTick;
    var label;
    var ariaBase;
    if (first.lane === 'llm') {
      label = count + ' messages';
      ariaBase = count + ' messages, ticks ' + firstTick + ' to ' + lastTick;
    } else if (first.tool) {
      label = count + ' × ' + first.tool;
      ariaBase = count + ' tool calls ' + first.tool + ', ticks ' + firstTick + ' to ' + lastTick;
    } else {
      label = count + ' tool calls';
      ariaBase = count + ' tool calls, ticks ' + firstTick + ' to ' + lastTick;
    }
    return {
      kind: 'run',
      runId: (laneId || 'lane') + ':run:' + first.id,
      key: runKey(first),
      lane: first.lane,
      agentId: first.agentId,
      tool: first.tool || null,
      count: count,
      suffix: '×' + count,
      label: label,
      firstTick: firstTick,
      lastTick: lastTick,
      tick: firstTick,
      rangeLabel: rangeLabel,
      expanded: Boolean(expanded),
      ariaLabel: ariaBase + ', ' + (expanded ? 'expanded' : 'collapsed'),
      members: members.slice(),
    };
  }

  // Group runs of >= K consecutive uniform events in a single lane/row.
  function runs(rowEvents, options) {
    var opts = options || {};
    var k = typeof opts.threshold === 'number' && opts.threshold >= 2 ? opts.threshold : RUN_THRESHOLD;
    var laneId = opts.laneId || 'lane';
    var expandedSet = opts.expandedRuns || null;
    var selectedEventId = opts.selectedEventId != null ? opts.selectedEventId : null;
    var milestoneTicks = [];
    var rawMs = Array.isArray(opts.milestones) ? opts.milestones : [];
    for (var mi = 0; mi < rawMs.length; mi++) {
      var mt =
        typeof rawMs[mi] === 'number'
          ? rawMs[mi]
          : rawMs[mi] && typeof rawMs[mi].tick === 'number'
          ? rawMs[mi].tick
          : null;
      if (mt != null) milestoneTicks.push(mt);
    }
    milestoneTicks.sort(function (a, b) { return a - b; });

    var items = [];
    var seg = [];
    var segKey = null;

    function flushSegment() {
      if (!seg.length) return;
      if (seg.length >= k) {
        var runId = laneId + ':run:' + seg[0].id;
        var isExpanded = Boolean(
          expandedSet &&
            (typeof expandedSet.has === 'function' ? expandedSet.has(runId) : expandedSet[runId])
        );
        if (!isExpanded && selectedEventId != null) {
          for (var si = 0; si < seg.length; si++) {
            if (seg[si].id === selectedEventId || (seg[si].ids && seg[si].ids.indexOf(selectedEventId) !== -1)) {
              isExpanded = true;
              break;
            }
          }
        }
        items.push(formatRunMeta(laneId, seg, isExpanded));
      } else {
        for (var i = 0; i < seg.length; i++) {
          items.push({ kind: 'event', event: seg[i] });
        }
      }
      seg = [];
      segKey = null;
    }

    var list = Array.isArray(rowEvents) ? rowEvents : [];
    for (var i = 0; i < list.length; i++) {
      var ev = list[i];
      var rk = runKey(ev);
      if (rk === null) {
        flushSegment();
        items.push({ kind: 'event', event: ev });
        continue;
      }
      if (
        seg.length > 0 &&
        (rk !== segKey || hasMilestoneCut(seg[seg.length - 1].tick, ev.tick, milestoneTicks))
      ) {
        flushSegment();
      }
      segKey = rk;
      seg.push(ev);
    }
    flushSegment();
    return items;
  }

  root.OnyxGraphLayout = {
    SCHEMA: SCHEMA,
    UNSUPPORTED_WARNING: UNSUPPORTED_WARNING,
    RUN_THRESHOLD: RUN_THRESHOLD,
    sanitizeText: sanitizeText,
    pairCalls: pairCalls,
    axis: axis,
    buildModel: buildModel,
    listModel: listModel,
    neighbors: neighbors,
    runKey: runKey,
    runs: runs,
  };
})(globalThis);
