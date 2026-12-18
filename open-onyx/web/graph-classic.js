// openOnyx Glass-Box Graph — Classic SVG Canvas Module (`add-graph-classic-module`).
// Extracted faithfully from v0.2.0 graph.js behind OnyxGraphClassic.mount/unmount.
// 100% DOM-safe (createElementNS + textContent + setAttribute only).
// Strict-CSP + Trusted Types compatible.

(function (root) {
  'use strict';

  const SVG_NS = 'http://www.w3.org/2000/svg';
  const CARD_W = 340;
  const CARD_H = 58;
  const GAP = 14;
  const LANE_PAD_TOP = 64;
  const DESKTOP_LANES = [
    { x: 40, title: 'Workspace · Files' },
    { x: 460, title: 'Agents' },
    { x: 880, title: 'Memory · Tools' },
  ];
  const CANVAS_W = 880 + CARD_W + 40;

  function svgEl(tag, attrs) {
    const n = document.createElementNS(SVG_NS, tag);
    const entries = Object.entries(attrs || {});
    for (let i = 0; i < entries.length; i += 1) {
      n.setAttribute(entries[i][0], String(entries[i][1]));
    }
    return n;
  }

  function clamp(v, lo, hi) {
    return Math.min(hi, Math.max(lo, v));
  }

  function isMobileViewport() {
    if (typeof window === 'undefined' || !window.matchMedia) return false;
    return window.matchMedia('(max-width: 767px)').matches;
  }

  function memorySort(a, b) {
    const rank = (n) => (n.kind === 'mem_call' ? 0 : n.kind === 'mem_observe' ? 1 : 2);
    return rank(a) - rank(b) || a.id - b.id;
  }

  function groupTurns(mems) {
    const turns = new Map();
    for (let i = 0; i < mems.length; i += 1) {
      const m = mems[i];
      const seq = m.mem_seq == null ? m.id : m.mem_seq;
      if (!turns.has(seq)) turns.set(seq, []);
      turns.get(seq).push(m);
    }
    for (const arr of turns.values()) arr.sort(memorySort);
    return Array.from(turns.entries()).sort((a, b) => a[0] - b[0]);
  }

  function layoutDesktop(topo) {
    const nodes = (topo && Array.isArray(topo.nodes)) ? topo.nodes : [];
    const lane0 = nodes.filter((n) => n.lane === 0).sort((a, b) => a.id - b.id);
    const lane1 = nodes.filter((n) => n.lane === 1).sort((a, b) => a.id - b.id);
    const mems = nodes.filter((n) => n.lane === 2 && n.kind !== 'tool').sort((a, b) => a.id - b.id);
    const tools = nodes.filter((n) => n.kind === 'tool').sort((a, b) => a.id - b.id);

    const cards = [];
    const labels = [];
    let h0 = LANE_PAD_TOP;
    for (const n of lane0) {
      cards.push({ node: n, x: DESKTOP_LANES[0].x, y: h0 });
      h0 += CARD_H + GAP;
    }
    let h1 = LANE_PAD_TOP;
    for (const n of lane1) {
      cards.push({ node: n, x: DESKTOP_LANES[1].x, y: h1 });
      h1 += CARD_H + GAP;
    }
    let h2 = LANE_PAD_TOP;
    for (const [seq, arr] of groupTurns(mems)) {
      labels.push({ text: 'turn ' + seq, x: DESKTOP_LANES[2].x, y: h2, cls: 'gb-turn-label' });
      h2 += 18;
      for (const n of arr) {
        cards.push({ node: n, x: DESKTOP_LANES[2].x, y: h2 });
        h2 += CARD_H + GAP;
      }
    }
    if (tools.length) {
      labels.push({ text: 'tools', x: DESKTOP_LANES[2].x, y: h2, cls: 'gb-turn-label' });
      h2 += 18;
      for (const n of tools) {
        cards.push({ node: n, x: DESKTOP_LANES[2].x, y: h2 });
        h2 += CARD_H + GAP;
      }
    }
    for (const lane of DESKTOP_LANES) {
      labels.unshift({ text: lane.title, x: lane.x, y: 28, cls: 'gb-lane-label' });
    }
    const height = Math.max(h0, h1, h2, LANE_PAD_TOP + CARD_H) + 24;
    return { cards, labels, width: CANVAS_W, height };
  }

  function layoutMobile(topo, viewportWidth) {
    const nodes = (topo && Array.isArray(topo.nodes)) ? topo.nodes : [];
    const agents = nodes.filter((n) => n.lane === 1).sort((a, b) => a.id - b.id);
    const mems = nodes.filter((n) => n.lane === 2 && n.kind !== 'tool').sort((a, b) => a.id - b.id);
    const filesTools = nodes
      .filter((n) => n.lane === 0 || n.kind === 'tool')
      .sort((a, b) => a.id - b.id);

    const x = 16;
    const vw =
      typeof viewportWidth === 'number' && viewportWidth > 0
        ? viewportWidth
        : (typeof window !== 'undefined' && window.innerWidth) || 360;
    const w = Math.min(480, Math.max(280, vw - 32));
    const cards = [];
    const labels = [];
    let y = 40;

    labels.push({ text: 'Agents', x, y: 24, cls: 'gb-lane-label' });
    for (const n of agents) {
      cards.push({ node: n, x, y, w });
      y += CARD_H + GAP;
    }

    labels.push({ text: 'Memory (collapsed)', x, y: y + 8, cls: 'gb-lane-label' });
    y += 28;
    for (const [seq, arr] of groupTurns(mems)) {
      cards.push({ node: arr[0], x, y, w, collapsed: arr, turn: seq });
      y += CARD_H + GAP;
    }

    labels.push({ text: 'Files & Tools', x, y: y + 8, cls: 'gb-lane-label' });
    y += 28;
    for (const n of filesTools) {
      cards.push({ node: n, x, y, w });
      y += CARD_H + GAP;
    }
    return { cards, labels, width: x + w + 16, height: y + 16 };
  }

  function relClass(rel) {
    const r = String(rel || '');
    if (r.includes('memory')) return 'rel-memory';
    if (r.includes('tool')) return 'rel-tool';
    if (r.includes('approval')) return 'rel-approval';
    if (r.includes('delegat')) return 'rel-delegate';
    return '';
  }

  function edgeGeometry(a, b) {
    const aw = a.w || CARD_W;
    const bw = b.w || CARD_W;
    if (b.x >= a.x + aw) {
      const x1 = a.x + aw;
      const y1 = a.y + CARD_H / 2;
      const x2 = b.x - 6;
      const y2 = b.y + CARD_H / 2;
      const dx = Math.max(36, (x2 - x1) * 0.45);
      return {
        d: 'M ' + x1 + ' ' + y1 + ' C ' + (x1 + dx) + ' ' + y1 + ', ' + (x2 - dx) + ' ' + y2 + ', ' + x2 + ' ' + y2,
        arrow:
          'M ' +
          (x2 + 8) +
          ' ' +
          y2 +
          ' L ' +
          (x2 - 1) +
          ' ' +
          (y2 - 4.5) +
          ' L ' +
          (x2 - 1) +
          ' ' +
          (y2 + 4.5) +
          ' Z',
      };
    }
    const x1 = a.x + aw / 2;
    const y1 = a.y + CARD_H;
    const x2 = b.x + bw / 2;
    const y2 = b.y - 6;
    const dy = Math.max(28, (y2 - y1) * 0.45);
    return {
      d: 'M ' + x1 + ' ' + y1 + ' C ' + x1 + ' ' + (y1 + dy) + ', ' + x2 + ' ' + (y2 - dy) + ', ' + x2 + ' ' + y2,
      arrow:
        'M ' +
        x2 +
        ' ' +
        (y2 + 8) +
        ' L ' +
        (x2 - 4.5) +
        ' ' +
        (y2 - 1) +
        ' L ' +
        (x2 + 4.5) +
        ' ' +
        (y2 - 1) +
        ' Z',
    };
  }

  function nodeSub(n) {
    const bits = [n.kind];
    if (n.state) bits.push(n.state);
    if (n.mem_seq != null) bits.push('seq ' + n.mem_seq);
    if (n.mem_tick != null) bits.push('@t' + n.mem_tick);
    if (Array.isArray(n.badges) && n.badges.includes('dirty')) bits.push('dirty');
    return bits.join(' · ');
  }

  function fitLabel(text) {
    const s = String(text || '');
    return s.length > 34 ? s.slice(0, 33) + '…' : s;
  }

  function drawCard(world, c, neigh, selectedId, onCardClick) {
    const n = c.node;
    const w = c.w || CARD_W;
    const badges = Array.isArray(n.badges) ? n.badges : [];
    const selected = selectedId === n.id;
    const dim = neigh != null && !neigh.has(n.id);

    const classes = ['gb-card', 'gb-svg-node'];
    if (selected) classes.push('is-selected');
    if (dim) classes.push('is-dimmed');
    if (badges.includes('dedup_stub')) classes.push('has-dedup');
    if (badges.includes('approval_pending')) classes.push('has-approval');
    if (badges.includes('requires_approval')) classes.push('has-needs-approval');

    const g = svgEl('g', {
      class: classes.join(' '),
      transform: 'translate(' + c.x + ' ' + c.y + ')',
      'aria-label': fitLabel(n.label),
      'data-node-id': String(n.id),
    });
    g.appendChild(svgEl('rect', { class: 'gb-node-box', width: w, height: CARD_H, rx: 12, ry: 12 }));
    g.appendChild(
      svgEl('rect', {
        class: 'gb-node-accent gb-kind-' + n.kind,
        x: 0,
        y: 0,
        width: 5,
        height: CARD_H,
        rx: 2.5,
      })
    );

    const label = svgEl('text', { class: 'gb-node-label', x: 16, y: 24 });
    label.textContent = c.collapsed ? 'turn ' + c.turn : fitLabel(n.label);
    g.appendChild(label);

    const sub = svgEl('text', { class: 'gb-node-sub', x: 16, y: 42 });
    sub.textContent = c.collapsed
      ? c.collapsed.length + (c.collapsed.length === 1 ? ' memory · call → observe' : ' memories · call → observe')
      : nodeSub(n);
    g.appendChild(sub);

    if (badges.includes('dedup_stub')) {
      const badge = svgEl('text', { class: 'gb-badge-dedup', x: w - 12, y: 42, 'text-anchor': 'end' });
      badge.textContent = 'dedup @t' + (n.dedup_since_tick == null ? '?' : n.dedup_since_tick);
      g.appendChild(badge);
    }
    if (badges.includes('dirty')) {
      g.appendChild(svgEl('circle', { class: 'gb-dirty-dot', cx: w - 14, cy: 16, r: 5 }));
    }

    if (typeof onCardClick === 'function') {
      g.addEventListener('click', () => onCardClick(n));
    }
    world.appendChild(g);
    return g;
  }

  // ── Mounted instance state (isolated inside the Classic module) ────────────
  let mounted = false;
  let hostEl = null;
  let svgNode = null;
  let worldNode = null;
  let zoomHudNode = null;
  let callbacks = null;
  let lastFrame = null;
  let lastSelectedId = null;

  let viewport = { x: 0, y: 0, scale: 1 };
  let fitted = false;
  const pointers = new Map();
  let pinchBase = null;
  let panMoved = 0;

  let boundPointerDown = null;
  let boundPointerMove = null;
  let boundPointerEnd = null;
  let boundWheel = null;

  function applyViewportTransform() {
    if (!worldNode) return;
    worldNode.setAttribute(
      'transform',
      'translate(' + viewport.x + ' ' + viewport.y + ') scale(' + viewport.scale + ')'
    );
    if (zoomHudNode) {
      zoomHudNode.textContent = Math.round(viewport.scale * 100) + '%';
    }
  }

  function mount(stageEl, api) {
    if (!stageEl) return null;
    if (mounted) unmount();

    hostEl = stageEl;
    callbacks = api || {};
    viewport = { x: 0, y: 0, scale: 1 };
    fitted = false;
    pointers.clear();
    pinchBase = null;
    panMoved = 0;

    svgNode = svgEl('svg', {
      id: 'gb-svg',
      class: 'gb-svg',
      role: 'img',
      'aria-label': 'Glass-Box concept graph (Classic)',
      tabindex: '-1',
    });
    worldNode = svgEl('g', { id: 'gb-world' });
    svgNode.appendChild(worldNode);

    zoomHudNode = document.createElement('div');
    zoomHudNode.id = 'gb-zoom-hud';
    zoomHudNode.className = 'gb-zoom-hud';
    zoomHudNode.setAttribute('aria-hidden', 'true');
    zoomHudNode.textContent = '100%';

    stageEl.appendChild(svgNode);
    stageEl.appendChild(zoomHudNode);

    boundPointerDown = (e) => {
      if (e.pointerType === 'mouse' && e.button !== 0) return;
      pointers.set(e.pointerId, { x: e.clientX, y: e.clientY });
      panMoved = 0;
      if (pointers.size === 2) {
        const vals = Array.from(pointers.values());
        const a = vals[0];
        const b = vals[1];
        pinchBase = {
          dist: Math.hypot(a.x - b.x, a.y - b.y) || 1,
          scale: viewport.scale,
          mid: { x: (a.x + b.x) / 2, y: (a.y + b.y) / 2 },
        };
      }
      if (svgNode) svgNode.classList.add('is-grabbing');
    };

    boundPointerMove = (e) => {
      if (!pointers.has(e.pointerId) || !svgNode) return;
      const prev = pointers.get(e.pointerId);
      const cur = { x: e.clientX, y: e.clientY };
      pointers.set(e.pointerId, cur);
      panMoved += Math.abs(cur.x - prev.x) + Math.abs(cur.y - prev.y);
      if (pointers.size === 1 && pinchBase === null) {
        viewport = {
          x: viewport.x + (cur.x - prev.x),
          y: viewport.y + (cur.y - prev.y),
          scale: viewport.scale,
        };
        applyViewportTransform();
      } else if (pointers.size === 2 && pinchBase) {
        const vals = Array.from(pointers.values());
        const a = vals[0];
        const b = vals[1];
        const dist = Math.hypot(a.x - b.x, a.y - b.y) || 1;
        const rect = svgNode.getBoundingClientRect();
        const mx = pinchBase.mid.x - rect.left;
        const my = pinchBase.mid.y - rect.top;
        const scale = clamp(pinchBase.scale * (dist / pinchBase.dist), 0.2, 4);
        const k = scale / viewport.scale;
        viewport = {
          x: mx - (mx - viewport.x) * k,
          y: my - (my - viewport.y) * k,
          scale,
        };
        applyViewportTransform();
      }
    };

    boundPointerEnd = (e) => {
      pointers.delete(e.pointerId);
      if (pointers.size < 2) pinchBase = null;
      if (pointers.size === 0 && svgNode) svgNode.classList.remove('is-grabbing');
    };

    boundWheel = (e) => {
      if (!svgNode) return;
      e.preventDefault();
      const rect = svgNode.getBoundingClientRect();
      const mx = e.clientX - rect.left;
      const my = e.clientY - rect.top;
      const scale = clamp(viewport.scale * Math.exp(-e.deltaY * 0.0012), 0.2, 4);
      const k = scale / viewport.scale;
      viewport = {
        x: mx - (mx - viewport.x) * k,
        y: my - (my - viewport.y) * k,
        scale,
      };
      applyViewportTransform();
    };

    svgNode.addEventListener('pointerdown', boundPointerDown);
    svgNode.addEventListener('wheel', boundWheel, { passive: false });
    window.addEventListener('pointermove', boundPointerMove);
    window.addEventListener('pointerup', boundPointerEnd);
    window.addEventListener('pointercancel', boundPointerEnd);

    mounted = true;
    return svgNode;
  }

  function unmount() {
    if (svgNode && boundPointerDown) {
      svgNode.removeEventListener('pointerdown', boundPointerDown);
    }
    if (svgNode && boundWheel) {
      svgNode.removeEventListener('wheel', boundWheel);
    }
    if (boundPointerMove) window.removeEventListener('pointermove', boundPointerMove);
    if (boundPointerEnd) {
      window.removeEventListener('pointerup', boundPointerEnd);
      window.removeEventListener('pointercancel', boundPointerEnd);
    }
    if (svgNode && svgNode.parentNode) svgNode.parentNode.removeChild(svgNode);
    if (zoomHudNode && zoomHudNode.parentNode) zoomHudNode.parentNode.removeChild(zoomHudNode);

    mounted = false;
    hostEl = null;
    svgNode = null;
    worldNode = null;
    zoomHudNode = null;
    callbacks = null;
    lastFrame = null;
    lastSelectedId = null;
    pointers.clear();
    pinchBase = null;
    panMoved = 0;
    boundPointerDown = null;
    boundPointerMove = null;
    boundPointerEnd = null;
    boundWheel = null;
  }

  function render(frame, selectedIds) {
    if (!mounted || !worldNode) return;
    lastFrame = frame || null;
    const primarySel =
      Array.isArray(selectedIds) && selectedIds.length > 0
        ? selectedIds[0]
        : typeof selectedIds === 'number'
        ? selectedIds
        : null;
    lastSelectedId = primarySel;

    while (worldNode.firstChild) worldNode.removeChild(worldNode.firstChild);

    if (!frame || !Array.isArray(frame.nodes) || frame.nodes.length === 0) {
      applyViewportTransform();
      if (zoomHudNode) zoomHudNode.textContent = '100%';
      return;
    }

    const mobile = isMobileViewport();
    const layout = mobile ? layoutMobile(frame) : layoutDesktop(frame);

    if (!fitted && hostEl) {
      const rect = hostEl.getBoundingClientRect();
      if (rect.width > 0 && rect.height > 0) {
        const scale = clamp(Math.min(rect.width / layout.width, rect.height / layout.height, 1) * 0.94, 0.1, 1);
        viewport = {
          x: (rect.width - layout.width * scale) / 2,
          y: (rect.height - layout.height * scale) / 2,
          scale,
        };
        fitted = true;
      }
    }

    applyViewportTransform();

    const pos = new Map();
    for (let i = 0; i < layout.cards.length; i += 1) {
      pos.set(layout.cards[i].node.id, layout.cards[i]);
    }

    let neigh = null;
    const edges = Array.isArray(frame.edges) ? frame.edges : [];
    if (primarySel != null) {
      neigh = new Set([primarySel]);
      for (let i = 0; i < edges.length; i += 1) {
        const e = edges[i];
        if (e.src === primarySel) neigh.add(e.dst);
        if (e.dst === primarySel) neigh.add(e.src);
      }
    }

    for (let i = 0; i < edges.length; i += 1) {
      const e = edges[i];
      const a = pos.get(e.src);
      const b = pos.get(e.dst);
      if (!a || !b) continue;
      const hot = neigh != null && (e.src === primarySel || e.dst === primarySel);
      const dim = neigh != null && !hot;
      const base = 'gb-edge ' + relClass(e.rel) + (hot ? ' is-hot' : '') + (dim ? ' is-dim' : '');
      const geo = edgeGeometry(a, b);
      worldNode.appendChild(svgEl('path', { d: geo.d, class: base }));
      worldNode.appendChild(svgEl('path', { d: geo.arrow, class: base + ' gb-edge-arrow' }));
    }

    for (let i = 0; i < layout.labels.length; i += 1) {
      const l = layout.labels[i];
      const t = svgEl('text', { x: l.x, y: l.y, class: l.cls });
      t.textContent = l.text;
      worldNode.appendChild(t);
    }

    const onCardClick = (node) => {
      if (panMoved > 8) return;
      if (callbacks && typeof callbacks.onSelectNode === 'function') {
        callbacks.onSelectNode(node);
      }
    };

    for (let i = 0; i < layout.cards.length; i += 1) {
      drawCard(worldNode, layout.cards[i], neigh, primarySel, onCardClick);
    }
  }

  root.OnyxGraphClassic = {
    mount,
    unmount,
    render,
    layoutDesktop,
    layoutMobile,
    groupTurns,
    drawCard,
    edgeGeometry,
    getViewport: () => ({ x: viewport.x, y: viewport.y, scale: viewport.scale, fitted }),
    getLastFrame: () => lastFrame,
    getSelectedId: () => lastSelectedId,
    isMounted: () => mounted,
  };
})(globalThis);
