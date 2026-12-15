/* openOnyx 0.2.1 — Workspace "On disk" chat block (`add-workspace-chat-block`).
 *
 * Vanilla JS classic script (no framework, no build step, strict CSP + Trusted Types):
 * - Builds all DOM strictly with createElement, createTextNode, textContent, and setAttribute.
 * - Closed blocks render only <summary> and issue zero network requests; closing destroys the body.
 * - Focus-preserving atomic re-placement using moveBefore() when supported (modern-web-guidance).
 * - Non-colour cues everywhere (words + shapes + border styles + forced-colors support).
 */
(function (root) {
  'use strict';

  const WS_REDACTION_MARK = '\u2588\u2588 redacted';
  const DIFF_FETCH_TIMEOUT_MS = 8000;
  const COALESCE_MS = 200;
  const LRU_CAPACITY = 16;

  // ── Pure helpers (tested directly in Level H) ───────────────────────────────

  function sameRev(a, b) {
    if (!a || !b) return false;
    return (
      typeof a.boot === 'string' &&
      a.boot.length > 0 &&
      a.boot === b.boot &&
      typeof a.rev === 'number' &&
      a.rev === b.rev
    );
  }

  function classifyDiffLine(line) {
    const s = String(line || '');
    if (s.startsWith('@@')) return 'hunk';
    if (s.startsWith('+') && !s.startsWith('+++')) return 'add';
    if (s.startsWith('-') && !s.startsWith('---')) return 'del';
    return 'ctx';
  }

  function safeLabel(raw, opts) {
    const s = String(raw == null ? '' : raw);
    // `allowTab` (solo para el contenido de líneas de diff, que se pinta con
    // `white-space: pre`): un tabulador es indentación legítima, no un control
    // a visualizar como `⟦U+0009⟧`; el resto de controles/BiDi se siguen escapando.
    const allowTab = Boolean(opts && opts.allowTab);
    let out = '';
    for (let i = 0; i < s.length; i++) {
      const code = s.charCodeAt(i);
      const isCtrl =
        (code <= 0x1f && !(allowTab && code === 0x09)) ||
        (code >= 0x7f && code <= 0x9f) ||
        (code >= 0x202a && code <= 0x202e) ||
        (code >= 0x2066 && code <= 0x2069);
      if (isCtrl) {
        out += '\u27e6U+' + code.toString(16).toUpperCase().padStart(4, '0') + '\u27e7';
      } else {
        out += s[i];
      }
    }
    return out;
  }

  function runAnnounceKey(lastRun) {
    if (!lastRun || typeof lastRun !== 'object') return '';
    const id = lastRun.run_id != null ? String(lastRun.run_id) : '';
    const status =
      lastRun.state != null
        ? String(lastRun.state)
        : lastRun.status != null
          ? String(lastRun.status)
          : '';
    const exit = lastRun.exit_code != null ? String(lastRun.exit_code) : '';
    const inTimeline = lastRun.in_timeline === false ? '0' : '1';
    if (!id && !status) return '';
    return `${id}:${status}:${exit}:${inTimeline}`;
  }

  function runAnnounceText(lastRun) {
    if (!lastRun || typeof lastRun !== 'object') return '';
    if (lastRun.in_timeline === false) return '';
    const status = String(lastRun.state || lastRun.status || '').toLowerCase();
    const isTest = lastRun.is_test !== false;
    const label = safeLabel(
      lastRun.command || lastRun.label || (isTest ? 'tests' : 'command')
    ).slice(0, 64);
    const exitPart =
      typeof lastRun.exit_code === 'number' ? `, exit ${lastRun.exit_code}` : '';
    if (status === 'pass' || status === 'passed') {
      return isTest ? `Tests passed: ${label}.` : `Last command passed: ${label}.`;
    }
    if (status === 'fail' || status === 'failed') {
      return isTest
        ? `Tests failed: ${label}${exitPart}.`
        : `Last command failed: ${label}${exitPart}.`;
    }
    if (status === 'blocked') {
      return isTest ? `Tests blocked: ${label}.` : `Last command blocked: ${label}.`;
    }
    return '';
  }

  function lastRunAnnouncer(announceFn) {
    let seeded = false;
    let lastKey = '';
    let lastStatus = '';
    return {
      update(lastRun, opts) {
        const o = opts || {};
        const frozen = Boolean(o.frozen || o.scrubbing);
        const key = runAnnounceKey(lastRun);
        const status =
          lastRun && (lastRun.state || lastRun.status)
            ? String(lastRun.state || lastRun.status).toLowerCase()
            : '';
        if (!seeded) {
          seeded = true;
          lastKey = key;
          lastStatus = status;
          return null;
        }
        if (frozen) {
          return null;
        }
        if (!key || key === lastKey) {
          return null;
        }
        const prevStatus = lastStatus;
        lastKey = key;
        lastStatus = status;
        if (lastRun && lastRun.in_timeline === false) {
          return null;
        }
        if (status === 'running') {
          return null;
        }
        if (status === prevStatus && !lastRun.run_id) {
          return null;
        }
        const text = runAnnounceText(lastRun);
        if (text && typeof announceFn === 'function') {
          announceFn(text, { priority: 'normal', pinned: true });
        }
        return text || null;
      },
      reset() {
        seeded = false;
        lastKey = '';
        lastStatus = '';
      },
    };
  }

  function reasonText(reason) {
    switch (String(reason || '')) {
      case 'not_git':
        return 'Not a Git repository';
      case 'git_missing':
        return 'Git executable not found';
      case 'git_error':
        return 'Git command failed or timed out';
      case 'no_workspace':
        return 'No workspace configured';
      case 'busy':
        return 'Workspace diff busy — try again in a moment';
      case 'stale':
        return 'Workspace changed — refreshing';
      case 'bad_path':
        return 'Invalid file path';
      case 'not_changed':
        return 'File is no longer in the change set';
      case 'timeout':
        return 'Request timed out';
      case 'no_checkpoint':
        return 'No checkpoint recorded after this tick';
      case 'tick_unavailable':
        return 'Time debugger unavailable for historical view';
      case 'bad_tick':
        return 'Invalid tick parameter';
      default:
        return reason ? safeLabel(reason) : 'Workspace status unavailable';
    }
  }

  function extractCounts(input) {
    if (!input || typeof input !== 'object') {
      return { files: 0, added: 0, removed: 0, hidden: 0, truncated: false };
    }
    if (input.summary && typeof input.summary === 'object') {
      return {
        files: Number(input.summary.files || 0),
        added: Number(input.summary.added || 0),
        removed: Number(input.summary.removed || 0),
        hidden: Number(input.summary.hidden || 0),
        truncated: Boolean(input.summary.truncated),
      };
    }
    if (Array.isArray(input.files)) {
      let added = 0;
      let removed = 0;
      for (let i = 0; i < input.files.length; i++) {
        const f = input.files[i];
        if (f && typeof f.added === 'number' && Number.isFinite(f.added)) added += f.added;
        if (f && typeof f.removed === 'number' && Number.isFinite(f.removed)) removed += f.removed;
      }
      const files =
        typeof input.total === 'number' && Number.isFinite(input.total)
          ? input.total
          : input.files.length;
      return {
        files,
        added,
        removed,
        hidden: Number(input.hidden || 0),
        truncated: Boolean(input.truncated),
      };
    }
    const rawFiles = typeof input.files === 'number' ? input.files : input.total;
    return {
      files: Number.isFinite(Number(rawFiles)) ? Number(rawFiles) : 0,
      added: Number.isFinite(Number(input.added)) ? Number(input.added) : 0,
      removed: Number.isFinite(Number(input.removed)) ? Number(input.removed) : 0,
      hidden: Number.isFinite(Number(input.hidden)) ? Number(input.hidden) : 0,
      truncated: Boolean(input.truncated),
    };
  }

  function headline(input) {
    if (!input || typeof input !== 'object') {
      return 'No workspace data yet';
    }
    if (input.available === false) {
      return `Unavailable — ${reasonText(input.reason)}`;
    }
    const { files, added, removed, hidden, truncated } = extractCounts(input);
    if (files === 0) {
      return hidden > 0
        ? `No visible changes (${hidden} hidden)`
        : 'Clean working tree';
    }
    const noun = files === 1 ? 'file' : 'files';
    const counts = `(+${added} \u2212${removed})`;
    const trunc = truncated ? ' \u00b7 truncated' : '';
    const hid = hidden > 0 ? ` \u00b7 ${hidden} hidden` : '';
    return `${files} ${noun} changed ${counts}${trunc}${hid}`;
  }

  function sideBadgeText(input) {
    if (!input || typeof input !== 'object') {
      return '\u2014';
    }
    if (input.available === false) {
      return 'Unavailable';
    }
    const { files, added, removed, hidden } = extractCounts(input);
    if (files === 0) {
      return hidden > 0 ? `0 (${hidden} hidden)` : 'Clean';
    }
    const noun = files === 1 ? 'file' : 'files';
    return `${files} ${noun} (+${added} \u2212${removed})`;
  }

  function splitDisplayName(filePath, allPaths) {
    const raw = String(filePath || '');
    const norm = raw.replace(/\\/g, '/');
    const slash = norm.lastIndexOf('/');
    const name = slash >= 0 ? norm.slice(slash + 1) : norm;
    const dirFull = slash >= 0 ? norm.slice(0, slash) : '';
    let duplicate = false;
    if (Array.isArray(allPaths) && dirFull) {
      let count = 0;
      for (let i = 0; i < allPaths.length; i++) {
        const p = String(allPaths[i] || '').replace(/\\/g, '/');
        const idx = p.lastIndexOf('/');
        const base = idx >= 0 ? p.slice(idx + 1) : p;
        if (base === name) {
          count += 1;
          if (count > 1) {
            duplicate = true;
            break;
          }
        }
      }
    }
    let dir = '';
    if (duplicate && dirFull) {
      const segs = dirFull.split('/').filter(Boolean);
      dir = segs.length > 2 ? `\u2026/${segs.slice(-2).join('/')}` : dirFull;
    }
    return { name: safeLabel(name), dir: safeLabel(dir) };
  }

  function gitVisualState(file) {
    if (!file || typeof file !== 'object') {
      return { bucket: 'tracked', letter: 'M', label: 'MODIFIED', cls: 'ws-git--unstaged' };
    }
    if (file.untracked === true) {
      return { bucket: 'untracked', letter: 'U', label: 'UNTRACKED', cls: 'ws-git--untracked' };
    }
    const st = String(file.status || '').toLowerCase();
    if (file.staged === true || st === 'added') {
      const letter = st === 'deleted' ? 'D' : st === 'modified' ? 'M' : st === 'type_changed' ? 'T' : 'A';
      const label = st === 'added' ? 'ADDED' : `STAGED (${letter})`;
      return { bucket: 'tracked', letter, label, cls: 'ws-git--added' };
    }
    if (st === 'deleted') {
      return { bucket: 'tracked', letter: 'D', label: 'DELETED', cls: 'ws-git--unstaged' };
    }
    if (st === 'type_changed') {
      return { bucket: 'tracked', letter: 'T', label: 'TYPE', cls: 'ws-git--unstaged' };
    }
    return { bucket: 'tracked', letter: 'M', label: 'MODIFIED', cls: 'ws-git--unstaged' };
  }

  function buildFileTree(files) {
    function makeDir(name, fullDir) {
      return { name, label: name, fullDir, dirsMap: new Map(), dirs: [], files: [], count: 0 };
    }
    const rootNode = makeDir('', '');
    const list = Array.isArray(files) ? files : [];
    for (let i = 0; i < list.length; i++) {
      const f = list[i];
      if (!f || typeof f.path !== 'string') continue;
      const segs = f.path.replace(/\\/g, '/').split('/').filter(Boolean);
      if (segs.length === 0) continue;
      let cur = rootNode;
      let acc = '';
      for (let d = 0; d < segs.length - 1; d++) {
        const part = segs[d];
        acc = acc ? `${acc}/${part}` : part;
        let next = cur.dirsMap.get(part);
        if (!next) {
          next = makeDir(part, acc);
          cur.dirsMap.set(part, next);
        }
        cur = next;
      }
      cur.files.push({ name: safeLabel(segs[segs.length - 1]), file: f });
    }

    function finalize(node, isRoot) {
      const childDirs = Array.from(node.dirsMap.values())
        .sort((a, b) => a.name.localeCompare(b.name))
        .map((d) => finalize(d, false));
      const childFiles = node.files.sort((a, b) => a.name.localeCompare(b.name));
      let count = childFiles.length;
      for (let i = 0; i < childDirs.length; i++) {
        count += childDirs[i].count;
      }
      let out = {
        name: safeLabel(node.name),
        label: safeLabel(node.name),
        fullDir: node.fullDir,
        dirs: childDirs,
        files: childFiles,
        count,
      };
      // VS Code / Zed compact folders: merge single-child directory chains with no direct files.
      while (!isRoot && out.files.length === 0 && out.dirs.length === 1) {
        const only = out.dirs[0];
        out = {
          name: out.name,
          label: `${out.label}/${only.label}`,
          fullDir: only.fullDir,
          dirs: only.dirs,
          files: only.files,
          count: only.count,
        };
      }
      return out;
    }

    return finalize(rootNode, true);
  }

  function flattenTreeFiles(node, out) {
    const acc = out || [];
    if (!node) return acc;
    for (let i = 0; i < node.dirs.length; i++) {
      flattenTreeFiles(node.dirs[i], acc);
    }
    for (let i = 0; i < node.files.length; i++) {
      acc.push(node.files[i].file);
    }
    return acc;
  }

  function rowSig(file) {
    if (!file || typeof file !== 'object') return '';
    return [
      file.path || '',
      file.status || '',
      file.kind || '',
      file.fp || '',
      file.untracked ? 'u' : 't',
      file.staged ? 's' : 'n',
      file.size == null ? '' : file.size,
      file.added == null ? '' : file.added,
      file.removed == null ? '' : file.removed,
    ].join('|');
  }

  function Generation() {
    this._gen = 0;
    this._ctrl = null;
  }

  Generation.prototype.next = function next(timeoutMs) {
    this.abort();
    const gen = this._gen;
    const ctrl = typeof AbortController === 'function' ? new AbortController() : null;
    this._ctrl = ctrl;
    let signal = ctrl ? ctrl.signal : undefined;
    const ms = typeof timeoutMs === 'number' && timeoutMs > 0 ? timeoutMs : 0;
    if (ctrl && ms > 0 && typeof AbortSignal !== 'undefined') {
      if (typeof AbortSignal.any === 'function' && typeof AbortSignal.timeout === 'function') {
        signal = AbortSignal.any([ctrl.signal, AbortSignal.timeout(ms)]);
      } else if (typeof setTimeout === 'function') {
        const timer = setTimeout(() => {
          try {
            ctrl.abort(new Error('timeout'));
          } catch (_) {}
        }, ms);
        ctrl.signal.addEventListener(
          'abort',
          () => clearTimeout(timer),
          { once: true }
        );
      }
    }
    return { gen, signal };
  };

  Generation.prototype.isCurrent = function isCurrent(gen) {
    return gen === this._gen;
  };

  Generation.prototype.abort = function abort() {
    // Invalidar la generación en vuelo: abortar sin incrementar `_gen` dejaba
    // `isCurrent(gen) === true` y los catch de los loaders escribían sobre
    // nodos ya anulados por `destroyBlockBody` (TypeError no capturado).
    this._gen += 1;
    if (this._ctrl) {
      try {
        this._ctrl.abort();
      } catch (_) {}
      this._ctrl = null;
    }
  };

  function lruCache(max) {
    const cap = Math.max(1, Number(max || LRU_CAPACITY));
    const map = new Map();
    return {
      get(key) {
        if (!map.has(key)) return undefined;
        const val = map.get(key);
        map.delete(key);
        map.set(key, val);
        return val;
      },
      set(key, val) {
        if (map.has(key)) map.delete(key);
        map.set(key, val);
        while (map.size > cap) {
          const oldest = map.keys().next().value;
          map.delete(oldest);
        }
      },
      delete(key) {
        map.delete(key);
      },
      clear() {
        map.clear();
      },
      size() {
        return map.size;
      },
    };
  }

  // ── DOM helpers (strictly createElement + textContent + setAttribute) ───────

  function statusVisual(status) {
    switch (String(status || '').toLowerCase()) {
      case 'added':
        return { label: 'ADDED', short: 'A', glyph: '+', cls: 'ws-status--added' };
      case 'deleted':
        return { label: 'DELETED', short: 'D', glyph: '\u2212', cls: 'ws-status--deleted' };
      case 'type_changed':
        return { label: 'TYPE', short: 'T', glyph: '\u21c4', cls: 'ws-status--type' };
      case 'no_checkpoint':
        return 'No checkpoint recorded after this tick';
      case 'tick_unavailable':
        return 'Time debugger unavailable for historical view';
      case 'bad_tick':
        return 'Invalid tick parameter';
      default:
        return { label: 'MODIFIED', short: 'M', glyph: '~', cls: 'ws-status--modified' };
    }
  }

  function formatFileCounts(file) {
    if (file.kind === 'binary') return 'binary';
    if (file.kind === 'symlink') return 'symlink';
    if (file.kind === 'too_large') return 'too large';
    const a = file.added == null ? 0 : Number(file.added);
    const r = file.removed == null ? 0 : Number(file.removed);
    return `+${a} \u2212${r}`;
  }

  function formatTestsBadge(lastRun) {
    if (!lastRun || typeof lastRun !== 'object') return null;
    const st = String(lastRun.state || lastRun.status || '').toLowerCase();
    if (!st) return null;
    const prefix = lastRun.is_test === false ? 'Last cmd' : 'Tests';
    if (lastRun.in_timeline === false) {
      return { glyph: '\u25cc', text: `${prefix}: other timeline`, cls: 'ws-tests--muted' };
    }
    if (st === 'running') {
      return { glyph: '\u25d4', text: `${prefix}: RUNNING`, cls: 'ws-tests--muted' };
    }
    if (st === 'pass' || st === 'passed') {
      return { glyph: '\u2713', text: `${prefix}: PASS`, cls: 'ws-tests--pass' };
    }
    if (st === 'fail' || st === 'failed') {
      return { glyph: '\u2715', text: `${prefix}: FAILED`, cls: 'ws-tests--fail' };
    }
    if (st === 'blocked') {
      return { glyph: '\u2298', text: `${prefix}: BLOCKED`, cls: 'ws-tests--warn' };
    }
    return null;
  }

  function appendLineWithRedaction(lineEl, rawLine) {
    const parts = rawLine.split(WS_REDACTION_MARK);
    for (let i = 0; i < parts.length; i++) {
      if (parts[i].length > 0) {
        lineEl.appendChild(document.createTextNode(safeLabel(parts[i], { allowTab: true })));
      }
      if (i + 1 < parts.length) {
        const span = document.createElement('span');
        span.className = 'ws-redacted';
        span.setAttribute('aria-label', 'redacted');
        span.textContent = WS_REDACTION_MARK;
        lineEl.appendChild(span);
      }
    }
  }

  function buildDiffFragment(diffPayload, filePath) {
    const frag = document.createDocumentFragment();
    if (!diffPayload) {
      const p = document.createElement('p');
      p.className = 'ws-note';
      p.textContent = 'Diff unavailable.';
      frag.appendChild(p);
      return frag;
    }

    if (diffPayload.redacted === true) {
      const banner = document.createElement('p');
      banner.className = 'ws-note ws-redacted-banner';
      const mark = document.createElement('span');
      mark.className = 'g';
      mark.setAttribute('aria-hidden', 'true');
      mark.textContent = '\u2588\u2588';
      const txt = document.createElement('span');
      txt.textContent = 'Secrets redacted in this view';
      banner.append(mark, txt);
      frag.appendChild(banner);
    }

    if (diffPayload.diff == null) {
      const note = document.createElement('p');
      note.className = 'ws-note';
      if (diffPayload.kind === 'binary') {
        note.textContent = 'Binary file — diff not shown.';
      } else if (diffPayload.kind === 'symlink') {
        note.textContent = 'Symbolic link — target is never read.';
      } else if (diffPayload.kind === 'too_large') {
        note.textContent = 'File exceeds 256 KiB preview limit.';
      } else {
        note.textContent = 'No textual diff available.';
      }
      frag.appendChild(note);
      return frag;
    }

    const viewer = document.createElement('div');
    viewer.className = 'ws-diff diff-viewer';
    viewer.setAttribute('role', 'region');
    viewer.setAttribute('aria-label', `Diff for ${safeLabel(filePath)}`);
    viewer.tabIndex = 0;

    const rawLines = String(diffPayload.diff).split('\n');
    if (rawLines.length > 0 && rawLines[rawLines.length - 1] === '') {
      rawLines.pop();
    }
    if (rawLines.length === 0) {
      const empty = document.createElement('div');
      empty.className = 'diff-line is-ctx';
      empty.textContent = '(empty diff)';
      viewer.appendChild(empty);
    } else {
      for (let i = 0; i < rawLines.length; i++) {
        const rawLine = rawLines[i];
        const kind = classifyDiffLine(rawLine);
        const lineEl = document.createElement('div');
        lineEl.className = `diff-line is-${kind}`;
        appendLineWithRedaction(lineEl, rawLine);
        viewer.appendChild(lineEl);
      }
    }
    frag.appendChild(viewer);

    if (diffPayload.truncated === true) {
      const trunc = document.createElement('p');
      trunc.className = 'ws-note';
      trunc.textContent = 'Diff truncated to server preview limits.';
      frag.appendChild(trunc);
    }

    return frag;
  }

  function movePreservingFocus(parent, node, beforeNode) {
    if (!parent || !node) return;
    if (node.parentNode === parent && node.nextSibling === beforeNode) {
      return;
    }
    const active = document.activeElement;
    const hadFocus = Boolean(active && node.contains(active));
    if (typeof parent.moveBefore === 'function' && node.parentNode) {
      try {
        parent.moveBefore(node, beforeNode);
      } catch (_) {
        parent.insertBefore(node, beforeNode);
      }
    } else {
      parent.insertBefore(node, beforeNode);
    }
    if (hadFocus && active && document.activeElement !== active && active.isConnected) {
      try {
        active.focus({ preventScroll: true });
      } catch (_) {}
    }
  }

  // ── Mountable workspace panel controller ────────────────────────────────────

  function mount(opts) {
    const historyContainer = opts.historyContainer;
    const currentSlot = opts.currentSlot;
    const getEntries = opts.getEntries;
    const announce = opts.announce;
    const onAuthExpired = opts.onAuthExpired;
    const sidePanelOpt = opts.sidePanel || null;
    const diffDialogOpt = opts.diffDialog || null;

    const announcer = lastRunAnnouncer(announce);
    const diffCache = lruCache(LRU_CAPACITY);
    const diskBlocks = new Map(); // key `${boot}:${rev}` -> block state
    const diskOpen = new Map(); // key -> boolean

    let currentAgentId = null;
    let currentIsRoot = false;
    let currentBoot = '';
    let latestEvent = null;
    let latestLastRun = null;
    let currentFrozen = false;
    let currentCursorTick = null;
    let currentBlock = null;
    let refreshCoalesceTimer = null;
    let scrubCoalesceTimer = null;

    const inspector =
      diffDialogOpt && diffDialogOpt.dialogEl && diffDialogOpt.bodyEl
        ? {
            dialogEl: diffDialogOpt.dialogEl,
            statusEl: diffDialogOpt.statusEl || null,
            titleEl: diffDialogOpt.titleEl || null,
            countsEl: diffDialogOpt.countsEl || null,
            subEl: diffDialogOpt.subEl || null,
            bodyEl: diffDialogOpt.bodyEl,
            prevBtn: diffDialogOpt.prevBtn || null,
            nextBtn: diffDialogOpt.nextBtn || null,
            closeBtn: diffDialogOpt.closeBtn || null,
            gen: new Generation(),
            activeBlock: null,
            activePath: null,
            returnFocusEl: null,
          }
        : null;

    function closeDiffInspector() {
      if (!inspector) return;
      inspector.gen.abort();
      inspector.bodyEl.replaceChildren();
      inspector.activePath = null;
      inspector.activeBlock = null;
      if (inspector.dialogEl.open) {
        inspector.dialogEl.close();
      }
    }

    async function loadInspectorFile(blk, file, isRetry) {
      if (!inspector || !blk || !file) return;
      const status = blk.lastStatus;
      if (!status || !status.available) return;

      const gitVis = gitVisualState(file);
      const { name } = splitDisplayName(file.path, null);
      if (inspector.statusEl) {
        inspector.statusEl.className = `ws-status ${gitVis.cls}`;
        inspector.statusEl.textContent = gitVis.label;
      }
      if (inspector.titleEl) {
        inspector.titleEl.textContent = name || safeLabel(file.path);
      }
      if (inspector.countsEl) {
        inspector.countsEl.textContent = formatFileCounts(file);
      }
      if (inspector.subEl) {
        const baseLabel = status.base === 'empty-tree' ? 'empty-tree' : 'git HEAD';
        const viewLabel =
          status.view && status.view.kind === 'tick'
            ? `tick ${status.view.resolved_tick}`
            : 'live';
        inspector.subEl.textContent = `${safeLabel(file.path)} \u00b7 vs ${baseLabel} (${viewLabel})`;
      }

      const files =
        blk.isSide && Array.isArray(blk.orderedFiles) && blk.orderedFiles.length > 0
          ? blk.orderedFiles
          : Array.isArray(status.files)
            ? status.files
            : [];
      const idx = files.findIndex((f) => f.path === file.path);
      if (inspector.prevBtn) {
        inspector.prevBtn.disabled = idx <= 0;
      }
      if (inspector.nextBtn) {
        inspector.nextBtn.disabled = idx < 0 || idx >= files.length - 1;
      }

      inspector.activeBlock = blk;
      inspector.activePath = file.path;

      if (file.kind !== 'text') {
        inspector.bodyEl.replaceChildren(
          buildDiffFragment({ kind: file.kind, diff: null, redacted: false }, file.path)
        );
        return;
      }

      const isTickView = Boolean(
        status.view && status.view.kind === 'tick' && typeof status.view.tick === 'number'
      );
      const rev = status.rev;
      const boot = status.boot || currentBoot;
      const cacheKey = isTickView
        ? `tick:${boot}:${status.view_id || status.view.tick}:${file.path}`
        : `${boot}:${rev}:${file.path}`;
      const cached = diffCache.get(cacheKey);
      if (cached) {
        inspector.bodyEl.replaceChildren(buildDiffFragment(cached, file.path));
        return;
      }

      const loading = document.createElement('p');
      loading.className = 'ws-note';
      loading.textContent = 'Loading diff\u2026';
      inspector.bodyEl.replaceChildren(loading);

      const { gen, signal } = inspector.gen.next(DIFF_FETCH_TIMEOUT_MS);
      const url = isTickView
        ? `/api/v1/workspace/diff?path=${encodeURIComponent(file.path)}&tick=${encodeURIComponent(String(status.view.tick))}`
        : `/api/v1/workspace/diff?path=${encodeURIComponent(file.path)}&rev=${encodeURIComponent(String(rev))}`;

      try {
        const res = await fetchJson(url, signal);
        if (!inspector.gen.isCurrent(gen) || !inspector.dialogEl.open) return;

        if (res.status === 409 && !isRetry) {
          await loadBlockStatus(blk, false);
          if (
            inspector.dialogEl.open &&
            blk.lastStatus &&
            blk.lastStatus.available &&
            blk.lastStatus.rev !== rev
          ) {
            const refreshed = (blk.lastStatus.files || []).find((f) => f.path === file.path);
            if (refreshed) {
              await loadInspectorFile(blk, refreshed, true);
              return;
            }
          }
          const gone = document.createElement('p');
          gone.className = 'ws-note';
          gone.textContent = reasonText('not_changed');
          inspector.bodyEl.replaceChildren(gone);
          return;
        }
        if (res.ok && res.json) {
          diffCache.set(cacheKey, res.json);
          inspector.bodyEl.replaceChildren(buildDiffFragment(res.json, file.path));
        } else {
          const p = document.createElement('p');
          p.className = 'ws-note';
          p.textContent = reasonText((res.json && res.json.error) || `HTTP ${res.status}`);
          inspector.bodyEl.replaceChildren(p);
        }
      } catch (err) {
        if (!inspector.gen.isCurrent(gen) || !inspector.dialogEl.open) return;
        const p = document.createElement('p');
        p.className = 'ws-note';
        p.textContent =
          err && err.name === 'AbortError'
            ? reasonText('timeout')
            : reasonText((err && err.message) || 'git_error');
        inspector.bodyEl.replaceChildren(p);
      }
    }

    function openDiffInspector(blk, file, triggerEl) {
      if (!inspector || !blk || !file) return;
      inspector.returnFocusEl = triggerEl || document.activeElement || null;
      if (!inspector.dialogEl.open) {
        inspector.dialogEl.showModal();
      }
      loadInspectorFile(blk, file, false);
    }

    if (inspector) {
      if (inspector.closeBtn) {
        inspector.closeBtn.addEventListener('click', () => {
          closeDiffInspector();
        });
      }
      if (inspector.prevBtn) {
        inspector.prevBtn.addEventListener('click', () => {
          const blk = inspector.activeBlock;
          const files =
            blk && blk.isSide && Array.isArray(blk.orderedFiles) && blk.orderedFiles.length > 0
              ? blk.orderedFiles
              : (blk && blk.lastStatus && blk.lastStatus.files) || [];
          const idx = files.findIndex((f) => f.path === inspector.activePath);
          if (idx > 0) loadInspectorFile(blk, files[idx - 1], false);
        });
      }
      if (inspector.nextBtn) {
        inspector.nextBtn.addEventListener('click', () => {
          const blk = inspector.activeBlock;
          const files =
            blk && blk.isSide && Array.isArray(blk.orderedFiles) && blk.orderedFiles.length > 0
              ? blk.orderedFiles
              : (blk && blk.lastStatus && blk.lastStatus.files) || [];
          const idx = files.findIndex((f) => f.path === inspector.activePath);
          if (idx >= 0 && idx + 1 < files.length) loadInspectorFile(blk, files[idx + 1], false);
        });
      }
      inspector.dialogEl.addEventListener('close', () => {
        inspector.gen.abort();
        inspector.bodyEl.replaceChildren();
        inspector.activePath = null;
        inspector.activeBlock = null;
        const ret = inspector.returnFocusEl;
        inspector.returnFocusEl = null;
        if (ret && ret.isConnected && typeof ret.focus === 'function') {
          try {
            ret.focus();
          } catch (_) {}
        }
      });
    }

    const sideBlock =
      sidePanelOpt && sidePanelOpt.detailsEl && sidePanelOpt.bodyHostEl
        ? {
            key: '__side__',
            isCurrent: true,
            isSide: true,
            historyEntry: null,
            el: sidePanelOpt.detailsEl,
            summaryEl: sidePanelOpt.detailsEl.querySelector('summary'),
            headlineEl: null,
            badgeEl: sidePanelOpt.badgeEl || null,
            bodyParent: sidePanelOpt.bodyHostEl,
            isHostVisible:
              typeof sidePanelOpt.isHostVisible === 'function'
                ? sidePanelOpt.isHostVisible
                : () => true,
            testsBadgeEl: null,
            bodyEl: null,
            refreshBtnEl: null,
            toolbarMetaEl: null,
            filesListEl: null,
            statusNoteEl: null,
            statusGen: new Generation(),
            rows: new Map(),
            treeOpen: new Map(),
            orderedFiles: [],
            lastStatus: null,
          }
        : null;

    function isSideActive() {
      return Boolean(
        sideBlock &&
          sideBlock.el.open &&
          currentIsRoot &&
          latestEvent &&
          sideBlock.isHostVisible()
      );
    }

    function updateSideSummary() {
      if (!sideBlock) return;
      if (!currentIsRoot) {
        sideBlock.el.classList.add('hidden');
        destroyBlockBody(sideBlock);
        return;
      }
      sideBlock.el.classList.remove('hidden');
      if (sideBlock.badgeEl) {
        sideBlock.badgeEl.textContent = sideBadgeText(latestEvent);
      }
    }

    if (sideBlock) {
      sideBlock.el.addEventListener('toggle', () => {
        if (isSideActive()) {
          loadBlockStatus(sideBlock, false);
        } else if (!sideBlock.el.open) {
          destroyBlockBody(sideBlock);
        }
      });
    }

    async function fetchJson(url, signal) {
      const res = await fetch(url, {
        method: 'GET',
        credentials: 'same-origin',
        headers: { Accept: 'application/json' },
        signal,
      });
      if (res.status === 401) {
        if (typeof onAuthExpired === 'function') onAuthExpired();
        const err = new Error('Unauthorized');
        err.status = 401;
        throw err;
      }
      const text = await res.text();
      let json = null;
      try {
        json = text ? JSON.parse(text) : null;
      } catch (_) {}
      return { ok: res.ok, status: res.status, json, text };
    }

    function clearAllForBootOrAgent() {
      if (refreshCoalesceTimer) {
        clearTimeout(refreshCoalesceTimer);
        refreshCoalesceTimer = null;
      }
      for (const blk of diskBlocks.values()) {
        destroyBlockBody(blk);
        if (blk.el.parentNode) blk.el.remove();
      }
      diskBlocks.clear();
      diskOpen.clear();
      diffCache.clear();
      if (currentBlock) {
        destroyBlockBody(currentBlock);
        if (currentBlock.el.parentNode) currentBlock.el.remove();
        currentBlock = null;
      }
      if (sideBlock) {
        destroyBlockBody(sideBlock);
      }
      closeDiffInspector();
    }

    function destroyBlockBody(blk) {
      blk.statusGen.abort();
      for (const row of blk.rows.values()) {
        row.diffGen.abort();
      }
      blk.rows.clear();
      if (blk.bodyEl && blk.bodyEl.parentNode) {
        blk.bodyEl.remove();
      }
      blk.bodyEl = null;
      blk.refreshBtnEl = null;
      blk.filesListEl = null;
      blk.toolbarMetaEl = null;
      blk.statusNoteEl = null;
      blk.lastStatus = null;
    }

    function updateBlockSummary(blk, eventOrEntry, lastRun) {
      if (blk.isSide) {
        if (blk.badgeEl) {
          blk.badgeEl.textContent = sideBadgeText(eventOrEntry);
        }
        return;
      }
      if (blk.headlineEl) {
        blk.headlineEl.textContent = headline(eventOrEntry);
      }
      if (blk.isCurrent) {
        const badge = formatTestsBadge(lastRun);
        if (badge) {
          if (!blk.testsBadgeEl) {
            const span = document.createElement('span');
            blk.summaryEl.appendChild(span);
            blk.testsBadgeEl = span;
          }
          blk.testsBadgeEl.className = `ws-tests ${badge.cls}`;
          blk.testsBadgeEl.replaceChildren();
          const g = document.createElement('span');
          g.setAttribute('aria-hidden', 'true');
          g.textContent = `${badge.glyph} `;
          blk.testsBadgeEl.append(g, document.createTextNode(badge.text));
        } else if (blk.testsBadgeEl) {
          blk.testsBadgeEl.remove();
          blk.testsBadgeEl = null;
        }
      }
    }

    function createBlockState(key, isCurrent, historyEntry) {
      const details = document.createElement('details');
      details.className = isCurrent ? 'ws-block ws-current' : 'ws-block tick-disk';
      details.setAttribute('data-ws-key', key);

      const summary = document.createElement('summary');

      const label = document.createElement('span');
      label.className = 'ws-disk-label';
      label.textContent = 'On disk';

      const sep = document.createElement('span');
      sep.className = 'ws-sum-sep';
      sep.setAttribute('aria-hidden', 'true');
      sep.textContent = ' \u00b7 ';

      summary.append(label, sep);

      let tickEl = null;
      if (!isCurrent && historyEntry && typeof historyEntry.tick === 'number') {
        tickEl = document.createElement('span');
        tickEl.className = 'ws-sum-dim';
        tickEl.textContent = `tick ${historyEntry.tick} \u00b7 `;
        summary.appendChild(tickEl);
      }

      const headlineEl = document.createElement('span');
      headlineEl.className = 'ws-headline';
      headlineEl.textContent = headline(historyEntry || latestEvent);
      summary.appendChild(headlineEl);

      details.appendChild(summary);

      const blk = {
        key,
        isCurrent,
        historyEntry: historyEntry || null,
        el: details,
        summaryEl: summary,
        headlineEl,
        testsBadgeEl: null,
        bodyEl: null,
        toolbarMetaEl: null,
        filesListEl: null,
        statusNoteEl: null,
        statusGen: new Generation(),
        rows: new Map(), // path -> { sig, el, summaryEl, diffWrapEl, diffGen }
        lastStatus: null,
      };

      details.addEventListener('toggle', () => {
        diskOpen.set(blk.key, details.open);
        if (details.open) {
          loadBlockStatus(blk, false);
        } else {
          destroyBlockBody(blk);
        }
      });

      return blk;
    }

    function ensureBlockBody(blk) {
      if (blk.bodyEl) return blk.bodyEl;
      const body = document.createElement('div');
      body.className = 'ws-body';

      const toolbar = document.createElement('div');
      toolbar.className = 'ws-toolbar';

      let refreshBtn = null;
      if (blk.isCurrent) {
        refreshBtn = document.createElement('button');
        refreshBtn.type = 'button';
        refreshBtn.className = 'chip-btn ws-refresh-btn';
        if (currentFrozen) refreshBtn.classList.add('hidden');
        refreshBtn.textContent = 'Refresh';
        refreshBtn.addEventListener('click', () => {
          loadBlockStatus(blk, true);
        });
        toolbar.appendChild(refreshBtn);
      }

      const meta = document.createElement('span');
      meta.className = 'ws-toolbar-meta';
      meta.textContent = 'Loading workspace status\u2026';
      toolbar.appendChild(meta);

      const note = document.createElement('p');
      note.className = 'ws-note hidden';

      const filesList = document.createElement(blk.isSide ? 'div' : 'ul');
      filesList.className = blk.isSide ? 'ws-tree-root' : 'ws-files';

      body.append(toolbar, note, filesList);
      if (blk.bodyParent) {
        blk.bodyParent.replaceChildren(body);
      } else {
        blk.el.appendChild(body);
      }
      blk.bodyEl = body;
      blk.refreshBtnEl = refreshBtn;
      blk.toolbarMetaEl = meta;
      blk.statusNoteEl = note;
      blk.filesListEl = filesList;
      return body;
    }

    function buildFileRow(blk, file) {
      const li = document.createElement('li');
      li.className = 'ws-file-item';

      const details = document.createElement('details');
      details.className = 'ws-file';
      details.setAttribute('data-path', file.path);

      const summary = document.createElement('summary');
      const vis = statusVisual(file.status);

      const statusBadge = document.createElement('span');
      statusBadge.className = `ws-status ${vis.cls}`;
      statusBadge.textContent = vis.label;

      const glyph = document.createElement('span');
      glyph.className = 'ws-glyph';
      glyph.setAttribute('aria-hidden', 'true');
      glyph.textContent = vis.glyph;

      const pathSpan = document.createElement('span');
      pathSpan.className = 'ws-path';
      pathSpan.title = safeLabel(file.path);
      pathSpan.textContent = safeLabel(file.path);

      const countsSpan = document.createElement('span');
      countsSpan.className = 'ws-counts';
      countsSpan.textContent = formatFileCounts(file);

      summary.append(statusBadge, glyph, pathSpan, countsSpan);
      details.appendChild(summary);
      li.appendChild(details);

      const row = {
        path: file.path,
        sig: rowSig(file),
        file,
        li,
        el: details,
        summaryEl: summary,
        diffWrapEl: null,
        diffGen: new Generation(),
      };

      details.addEventListener('toggle', () => {
        if (details.open) {
          loadFileDiff(blk, row, false);
        } else {
          row.diffGen.abort();
          if (row.diffWrapEl && row.diffWrapEl.parentNode) {
            row.diffWrapEl.remove();
          }
          row.diffWrapEl = null;
        }
      });

      return row;
    }

    function buildSideTreeLeaf(blk, leafName, file) {
      const li = document.createElement('li');
      li.className = 'ws-tree-leaf';

      const btn = document.createElement('button');
      btn.type = 'button';
      const gitVis = gitVisualState(file);
      btn.className = `ws-side-row ${gitVis.cls}`;
      btn.setAttribute('data-path', file.path);
      btn.title = `${gitVis.label}: ${safeLabel(file.path)}`;

      const countsText = formatFileCounts(file);
      btn.setAttribute(
        'aria-label',
        `${gitVis.label.toLowerCase()} ${safeLabel(file.path)} (${countsText})`
      );

      const st = document.createElement('span');
      st.className = `ws-side-st ${gitVis.cls}`;
      st.setAttribute('aria-hidden', 'true');
      st.textContent = gitVis.letter;

      const nameEl = document.createElement('span');
      nameEl.className = 'ws-side-name';
      nameEl.textContent = leafName;

      const countsEl = document.createElement('span');
      countsEl.className = 'ws-side-counts';
      countsEl.textContent = countsText;

      btn.append(st, nameEl, countsEl);
      li.appendChild(btn);

      btn.addEventListener('click', () => {
        openDiffInspector(blk, file, btn);
      });

      return li;
    }

    function buildSideTreeBranch(blk, node, groupKey) {
      const ul = document.createElement('ul');
      ul.className = 'ws-tree-list';

      for (let i = 0; i < node.dirs.length; i++) {
        const dirNode = node.dirs[i];
        const li = document.createElement('li');
        li.className = 'ws-tree-dir-item';

        const details = document.createElement('details');
        details.className = 'ws-tree-dir';
        const dirKey = `dir:${groupKey}:${dirNode.fullDir}`;
        details.setAttribute('data-dir', dirNode.fullDir);
        const isOpen = blk.treeOpen.has(dirKey) ? blk.treeOpen.get(dirKey) : true;
        details.open = Boolean(isOpen);

        const summary = document.createElement('summary');
        summary.className = 'ws-tree-dir-summary';
        summary.title = safeLabel(dirNode.fullDir);

        const folderBox = document.createElement('span');
        folderBox.className = 'ws-folder-box';
        folderBox.setAttribute('aria-hidden', 'true');

        const dirLabel = document.createElement('span');
        dirLabel.className = 'ws-tree-dir-name';
        dirLabel.textContent = dirNode.label;

        const dirCount = document.createElement('span');
        dirCount.className = 'ws-tree-dir-count';
        dirCount.textContent = String(dirNode.count);

        summary.append(folderBox, dirLabel, dirCount);
        details.appendChild(summary);

        const childWrap = document.createElement('div');
        childWrap.className = 'ws-tree-children';
        if (details.open) {
          childWrap.appendChild(buildSideTreeBranch(blk, dirNode, groupKey));
        }
        details.appendChild(childWrap);

        details.addEventListener('toggle', () => {
          blk.treeOpen.set(dirKey, details.open);
          if (details.open) {
            if (!childWrap.hasChildNodes()) {
              childWrap.appendChild(buildSideTreeBranch(blk, dirNode, groupKey));
            }
          } else {
            childWrap.replaceChildren();
          }
        });

        li.appendChild(details);
        ul.appendChild(li);
      }

      for (let i = 0; i < node.files.length; i++) {
        const entry = node.files[i];
        ul.appendChild(buildSideTreeLeaf(blk, entry.name, entry.file));
      }

      return ul;
    }

    function renderSideTree(blk, files) {
      const active = document.activeElement;
      const focusedInside = Boolean(active && blk.filesListEl.contains(active));
      let focusedPath = null;
      let focusedDir = null;
      if (focusedInside) {
        const rowBtn = active.closest ? active.closest('button.ws-side-row') : null;
        if (rowBtn) focusedPath = rowBtn.getAttribute('data-path');
        const dirEl = active.closest ? active.closest('details.ws-tree-dir') : null;
        if (!focusedPath && dirEl) focusedDir = dirEl.getAttribute('data-dir');
      }

      const tracked = [];
      const untracked = [];
      for (let i = 0; i < files.length; i++) {
        const f = files[i];
        if (gitVisualState(f).bucket === 'untracked') {
          untracked.push(f);
        } else {
          tracked.push(f);
        }
      }

      const trackedTree = buildFileTree(tracked);
      const untrackedTree = buildFileTree(untracked);
      const ordered = [];
      flattenTreeFiles(trackedTree, ordered);
      flattenTreeFiles(untrackedTree, ordered);
      blk.orderedFiles = ordered;

      const frag = document.createDocumentFragment();
      const groups = [
        {
          key: 'tracked',
          title: 'Tracked',
          count: tracked.length,
          tree: trackedTree,
          defaultOpen: true,
        },
        {
          key: 'untracked',
          title: 'Untracked',
          count: untracked.length,
          tree: untrackedTree,
          defaultOpen: tracked.length === 0 || untracked.length <= 20,
        },
      ];

      for (let g = 0; g < groups.length; g++) {
        const grp = groups[g];
        if (grp.count === 0) continue;

        const details = document.createElement('details');
        details.className = `ws-tree-group ws-tree-group--${grp.key}`;
        details.setAttribute('data-group', grp.key);
        const grpKey = `group:${grp.key}`;
        details.open = blk.treeOpen.has(grpKey)
          ? Boolean(blk.treeOpen.get(grpKey))
          : grp.defaultOpen;

        const summary = document.createElement('summary');
        summary.className = 'ws-tree-group-summary';

        const titleSpan = document.createElement('span');
        titleSpan.className = 'ws-tree-group-title';
        titleSpan.textContent = grp.title;

        const countSpan = document.createElement('span');
        countSpan.className = 'ws-tree-group-count';
        countSpan.textContent = String(grp.count);

        summary.append(titleSpan, countSpan);
        details.appendChild(summary);

        const body = document.createElement('div');
        body.className = 'ws-tree-group-body';
        if (details.open) {
          body.appendChild(buildSideTreeBranch(blk, grp.tree, grp.key));
        }
        details.appendChild(body);

        details.addEventListener('toggle', () => {
          blk.treeOpen.set(grpKey, details.open);
          if (details.open) {
            if (!body.hasChildNodes()) {
              body.appendChild(buildSideTreeBranch(blk, grp.tree, grp.key));
            }
          } else {
            body.replaceChildren();
          }
        });

        frag.appendChild(details);
      }

      blk.filesListEl.replaceChildren(frag);

      if (focusedInside) {
        let target = null;
        if (focusedPath) {
          const btns = blk.filesListEl.querySelectorAll('button.ws-side-row');
          for (let i = 0; i < btns.length; i++) {
            if (btns[i].getAttribute('data-path') === focusedPath) {
              target = btns[i];
              break;
            }
          }
        } else if (focusedDir) {
          const dirs = blk.filesListEl.querySelectorAll('details.ws-tree-dir');
          for (let i = 0; i < dirs.length; i++) {
            if (dirs[i].getAttribute('data-dir') === focusedDir) {
              target = dirs[i].querySelector('summary');
              break;
            }
          }
        }
        if (!target) target = blk.summaryEl;
        if (target && typeof target.focus === 'function') {
          try {
            target.focus({ preventScroll: true });
          } catch (_) {}
        }
      }

      if (
        inspector &&
        inspector.dialogEl.open &&
        inspector.activeBlock === blk &&
        inspector.activePath
      ) {
        const updatedFile = files.find((f) => f.path === inspector.activePath);
        if (updatedFile) {
          loadInspectorFile(blk, updatedFile, false);
        }
      }
    }

    function renderStatusIntoBlock(blk, statusJson) {
      if (!blk.el.open) return;
      ensureBlockBody(blk);
      blk.lastStatus = statusJson;
      updateBlockSummary(blk, statusJson, latestLastRun);

      if (!statusJson || statusJson.available === false) {
        blk.toolbarMetaEl.textContent = reasonText(statusJson && statusJson.reason);
        blk.statusNoteEl.textContent = reasonText(statusJson && statusJson.reason);
        blk.statusNoteEl.classList.remove('hidden');
        for (const row of blk.rows.values()) {
          row.diffGen.abort();
        }
        blk.rows.clear();
        blk.filesListEl.replaceChildren();
        return;
      }

      const baseLabel = statusJson.base === 'empty-tree' ? 'empty-tree' : 'git HEAD';
      const viewLabel =
        statusJson.view && statusJson.view.kind === 'tick'
          ? `tick ${statusJson.view.tick} (ckpt ${statusJson.view.resolved_tick}${statusJson.view.approx ? ', approx' : ''})`
          : 'live';
      blk.toolbarMetaEl.textContent = `vs ${baseLabel} \u00b7 ${viewLabel}`;

      const files = Array.isArray(statusJson.files) ? statusJson.files : [];
      if (files.length === 0) {
        blk.statusNoteEl.textContent =
          statusJson.hidden > 0
            ? `No visible changes (${statusJson.hidden} hidden by policy).`
            : 'Working tree matches base cleanly.';
        blk.statusNoteEl.classList.remove('hidden');
      } else if (statusJson.truncated) {
        blk.statusNoteEl.textContent = `Showing first ${files.length} of ${statusJson.total} changed files.`;
        blk.statusNoteEl.classList.remove('hidden');
      } else {
        blk.statusNoteEl.textContent = '';
        blk.statusNoteEl.classList.add('hidden');
      }

      if (blk.isSide) {
        renderSideTree(blk, files);
        return;
      }

      // Preserve focus & reuse DOM nodes for unchanged rows (keyed by path + rowSig).
      const active = document.activeElement;
      const focusedInsideList = Boolean(active && blk.filesListEl.contains(active));
      let focusedPath = null;
      if (focusedInsideList) {
        const parentFile = active.closest ? active.closest('details.ws-file') : null;
        if (parentFile) focusedPath = parentFile.getAttribute('data-path');
      }

      const allPaths = files.map((f) => f.path);
      const nextPaths = new Set(allPaths);
      let fallbackFocusIndex = -1;
      let idxCounter = 0;
      for (const [oldPath, oldRow] of Array.from(blk.rows.entries())) {
        if (!nextPaths.has(oldPath)) {
          if (focusedPath === oldPath) fallbackFocusIndex = idxCounter;
          oldRow.diffGen.abort();
          oldRow.li.remove();
          blk.rows.delete(oldPath);
        }
        idxCounter += 1;
      }

      let prevLi = null;
      for (let i = 0; i < files.length; i++) {
        const f = files[i];
        const sig = rowSig(f);
        let row = blk.rows.get(f.path);
        const refNode = prevLi ? prevLi.nextSibling : blk.filesListEl.firstChild;

        if (row && row.sig === sig) {
          // Exact same rowSig: keep DOM node untouched (just ensure order).
          movePreservingFocus(blk.filesListEl, row.li, refNode);
        } else if (row) {
          // Same path, updated metadata: update summary in place, refresh open diff.
          row.sig = sig;
          row.file = f;
          const vis = statusVisual(f.status);
          const statusEl = row.summaryEl.querySelector('.ws-status');
          const glyphEl = row.summaryEl.querySelector('.ws-glyph');
          const countsEl = row.summaryEl.querySelector('.ws-counts');
          if (statusEl) {
            statusEl.className = `ws-status ${vis.cls}`;
            statusEl.textContent = vis.label;
          }
          if (glyphEl) glyphEl.textContent = vis.glyph;
          if (countsEl) countsEl.textContent = formatFileCounts(f);
          movePreservingFocus(blk.filesListEl, row.li, refNode);
          if (row.el.open) {
            loadFileDiff(blk, row, false);
          }
        } else {
          row = buildFileRow(blk, f);
          blk.rows.set(f.path, row);
          blk.filesListEl.insertBefore(row.li, refNode);
        }
        prevLi = row.li;
      }

      if (focusedInsideList && active && !active.isConnected) {
        const remaining = Array.from(
          blk.filesListEl.querySelectorAll('details.ws-file > summary')
        );
        const target =
          remaining[Math.min(Math.max(fallbackFocusIndex, 0), remaining.length - 1)] ||
          blk.summaryEl;
        if (target && typeof target.focus === 'function') {
          try {
            target.focus({ preventScroll: true });
          } catch (_) {}
        }
      }

      // If the modal diff inspector is open for this block, keep it fresh if the file updated.
      if (inspector && inspector.dialogEl.open && inspector.activeBlock === blk && inspector.activePath) {
        const updatedFile = files.find((f) => f.path === inspector.activePath);
        if (updatedFile) {
          loadInspectorFile(blk, updatedFile, false);
        }
      }
    }

    async function loadBlockStatus(blk, forceFresh) {
      if (!blk.el.open) return;
      ensureBlockBody(blk);
      const { gen, signal } = blk.statusGen.next(DIFF_FETCH_TIMEOUT_MS);

      let url = '/api/v1/workspace/status';
      if (!blk.isCurrent && blk.historyEntry && typeof blk.historyEntry.tick === 'number') {
        url = `/api/v1/workspace/status?tick=${encodeURIComponent(String(blk.historyEntry.tick))}`;
      } else if (currentFrozen && typeof currentCursorTick === 'number') {
        url = `/api/v1/workspace/status?tick=${encodeURIComponent(String(currentCursorTick))}`;
      } else if (forceFresh) {
        url = '/api/v1/workspace/status?fresh=1';
      }

      try {
        const res = await fetchJson(url, signal);
        if (!blk.statusGen.isCurrent(gen) || !blk.el.open) return;
        if (res.ok && res.json) {
          renderStatusIntoBlock(blk, res.json);
        } else if (blk.toolbarMetaEl && blk.statusNoteEl) {
          const errCode = (res.json && res.json.error) || `HTTP ${res.status}`;
          blk.toolbarMetaEl.textContent = reasonText(errCode);
          blk.statusNoteEl.textContent = reasonText(errCode);
          blk.statusNoteEl.classList.remove('hidden');
        }
      } catch (err) {
        if (
          !blk.statusGen.isCurrent(gen) ||
          !blk.el.open ||
          !blk.toolbarMetaEl ||
          !blk.statusNoteEl
        ) {
          return;
        }
        const msg =
          err && err.name === 'AbortError'
            ? reasonText('timeout')
            : reasonText((err && err.message) || 'git_error');
        blk.toolbarMetaEl.textContent = msg;
        blk.statusNoteEl.textContent = msg;
        blk.statusNoteEl.classList.remove('hidden');
      }
    }

    async function loadFileDiff(blk, row, isRetry) {
      if (!blk.el.open || !row.el.open) return;
      const status = blk.lastStatus;
      if (!status || !status.available) return;

      if (row.file.kind !== 'text') {
        const wrap = ensureDiffWrap(row);
        wrap.replaceChildren(
          buildDiffFragment({ kind: row.file.kind, diff: null, redacted: false }, row.path)
        );
        return;
      }

      const isTickView = Boolean(
        status.view && status.view.kind === 'tick' && typeof status.view.tick === 'number'
      );
      const rev = status.rev;
      const boot = status.boot || currentBoot;
      const cacheKey = isTickView
        ? `tick:${boot}:${status.view_id || status.view.tick}:${row.path}`
        : `${boot}:${rev}:${row.path}`;
      const cached = diffCache.get(cacheKey);
      if (cached) {
        const wrap = ensureDiffWrap(row);
        wrap.replaceChildren(buildInlineDiffHeader(blk, row), buildDiffFragment(cached, row.path));
        return;
      }

      const wrap = ensureDiffWrap(row);
      const loading = document.createElement('p');
      loading.className = 'ws-note';
      loading.textContent = 'Loading diff\u2026';
      wrap.replaceChildren(loading);

      const { gen, signal } = row.diffGen.next(DIFF_FETCH_TIMEOUT_MS);
      const url = isTickView
        ? `/api/v1/workspace/diff?path=${encodeURIComponent(row.path)}&tick=${encodeURIComponent(String(status.view.tick))}`
        : `/api/v1/workspace/diff?path=${encodeURIComponent(row.path)}&rev=${encodeURIComponent(String(rev))}`;

      try {
        const res = await fetchJson(url, signal);
        if (!row.diffGen.isCurrent(gen) || !row.el.open || !blk.el.open) return;

        if (res.status === 409 && !isRetry) {
          // Stale revision: refresh status once, then retry this row if still open on the new rev.
          await loadBlockStatus(blk, false);
          if (
            blk.el.open &&
            row.el.open &&
            blk.rows.get(row.path) === row &&
            blk.lastStatus &&
            blk.lastStatus.available &&
            blk.lastStatus.rev !== rev
          ) {
            await loadFileDiff(blk, row, true);
          }
          return;
        }
        if (res.ok && res.json) {
          diffCache.set(cacheKey, res.json);
          wrap.replaceChildren(
            buildInlineDiffHeader(blk, row),
            buildDiffFragment(res.json, row.path)
          );
        } else {
          const p = document.createElement('p');
          p.className = 'ws-note';
          p.textContent = reasonText((res.json && res.json.error) || `HTTP ${res.status}`);
          wrap.replaceChildren(p);
        }
      } catch (err) {
        if (!row.diffGen.isCurrent(gen) || !row.el.open || !blk.el.open) return;
        const p = document.createElement('p');
        p.className = 'ws-note';
        p.textContent =
          err && err.name === 'AbortError'
            ? reasonText('timeout')
            : reasonText((err && err.message) || 'git_error');
        wrap.replaceChildren(p);
      }
    }

    function buildInlineDiffHeader(blk, row) {
      const frag = document.createDocumentFragment();
      if (!inspector) return frag;
      const bar = document.createElement('div');
      bar.className = 'ws-diff-actions';
      const fullPath = document.createElement('span');
      fullPath.className = 'ws-diff-fullpath';
      fullPath.textContent = safeLabel(row.path);
      const expandBtn = document.createElement('button');
      expandBtn.type = 'button';
      expandBtn.className = 'chip-btn ws-expand-btn';
      expandBtn.textContent = 'Inspect';
      expandBtn.addEventListener('click', () => {
        openDiffInspector(blk, row.file, expandBtn);
      });
      bar.append(fullPath, expandBtn);
      frag.appendChild(bar);
      return frag;
    }

    function ensureDiffWrap(row) {
      if (row.diffWrapEl && row.diffWrapEl.parentNode === row.el) {
        return row.diffWrapEl;
      }
      const wrap = document.createElement('div');
      wrap.className = 'ws-diff-wrap';
      row.el.appendChild(wrap);
      row.diffWrapEl = wrap;
      return wrap;
    }

    function scheduleOpenRefresh() {
      if (refreshCoalesceTimer) return;
      refreshCoalesceTimer = setTimeout(() => {
        refreshCoalesceTimer = null;
        if (currentBlock && currentBlock.el.open) {
          loadBlockStatus(currentBlock, false);
        }
        if (isSideActive()) {
          loadBlockStatus(sideBlock, false);
        }
      }, COALESCE_MS);
    }

    function syncSideVisibility() {
      if (!sideBlock) return;
      if (isSideActive()) {
        if (!sideBlock.bodyEl) {
          loadBlockStatus(sideBlock, false);
        }
      } else if (sideBlock.bodyEl) {
        destroyBlockBody(sideBlock);
      }
    }

    function placeWorkspaceBlocks(focused) {
      const isSubagent = Boolean(focused && focused.is_root === false);
      const nextIsRoot = !isSubagent;
      const nextAgentId = focused ? focused.id : '__idle__';

      if (nextIsRoot !== currentIsRoot) {
        currentAgentId = nextAgentId;
        currentIsRoot = nextIsRoot;
        clearAllForBootOrAgent();
      } else {
        currentAgentId = nextAgentId;
      }

      if (!currentIsRoot || !latestEvent) {
        if (currentSlot.childNodes.length) currentSlot.replaceChildren();
        updateSideSummary();
        return;
      }

      updateSideSummary();

      const boot = latestEvent.boot || '';
      const curRev = latestEvent.rev || 0;
      const curKey = `${boot}:current`;

      if (!currentBlock || currentBlock.key !== curKey) {
        if (currentBlock) {
          destroyBlockBody(currentBlock);
          if (currentBlock.el.parentNode) currentBlock.el.remove();
        }
        currentBlock = createBlockState(curKey, true, null);
        currentSlot.replaceChildren(currentBlock.el);
      } else if (currentBlock.el.parentNode !== currentSlot) {
        movePreservingFocus(currentSlot, currentBlock.el, null);
      }
      updateBlockSummary(currentBlock, latestEvent, latestLastRun);

      // History blocks (all entries other than the current live revision).
      const history = Array.isArray(latestEvent.history) ? latestEvent.history : [];
      const entries = typeof getEntries === 'function' ? getEntries() : [];
      const activeKeys = new Set();

      for (let i = 0; i < history.length; i++) {
        const h = history[i];
        if (!h || h.rev === curRev) continue;
        // Skip empty initial tick-0 placeholder when there are no files changed yet.
        if (h.cause === 'initial' && Number(h.files || 0) === 0) continue;

        const key = `${boot}:${h.rev}`;
        activeKeys.add(key);

        let blk = diskBlocks.get(key);
        if (!blk) {
          blk = createBlockState(key, false, h);
          diskBlocks.set(key, blk);
        } else {
          blk.historyEntry = h;
          updateBlockSummary(blk, h, null);
        }

        // Anchor after the last rendered transcript entry with tick <= h.anchor_tick.
        const anchorTick = Number(h.anchor_tick != null ? h.anchor_tick : h.tick || 0);
        let anchorNode = null;
        for (let j = 0; j < entries.length; j++) {
          const ent = entries[j];
          if (ent && ent.node && ent.node.parentNode === historyContainer) {
            if (Number(ent.tick || 0) <= anchorTick) {
              anchorNode = ent.node;
            }
          }
        }
        const beforeNode = anchorNode ? anchorNode.nextSibling : null;
        if (anchorNode) {
          movePreservingFocus(historyContainer, blk.el, beforeNode);
        } else if (blk.el.parentNode) {
          blk.el.remove();
        }
      }

      // Remove stale history blocks dropped by rewind or cap.
      for (const [oldKey, oldBlk] of Array.from(diskBlocks.entries())) {
        if (!activeKeys.has(oldKey)) {
          destroyBlockBody(oldBlk);
          if (oldBlk.el.parentNode) oldBlk.el.remove();
          diskBlocks.delete(oldKey);
          diskOpen.delete(oldKey);
        }
      }
    }

    function onWorkspaceEvent(payload, focused) {
      if (!payload || typeof payload !== 'object') return;
      const incomingBoot = typeof payload.boot === 'string' ? payload.boot : '';
      if (currentBoot && incomingBoot && incomingBoot !== currentBoot) {
        clearAllForBootOrAgent();
      }
      if (incomingBoot) currentBoot = incomingBoot;

      const revChanged = !sameRev(latestEvent, payload);
      latestEvent = payload;

      placeWorkspaceBlocks(focused);

      if (revChanged && ((currentBlock && currentBlock.el.open) || isSideActive())) {
        scheduleOpenRefresh();
      } else if (isSideActive() && sideBlock && !sideBlock.bodyEl) {
        loadBlockStatus(sideBlock, false);
      }
    }

    function onState(stateSnap, focused) {
      if (!stateSnap || typeof stateSnap !== 'object') return;
      const td = stateSnap.time_debug || null;
      const frozen = Boolean(td && td.frozen);
      const cursorTick = td && typeof td.cursor_tick === 'number' ? td.cursor_tick : null;
      const cursorMoved = frozen !== currentFrozen || cursorTick !== currentCursorTick;
      currentFrozen = frozen;
      currentCursorTick = cursorTick;

      latestLastRun = stateSnap.last_run || null;
      announcer.update(latestLastRun, { frozen });

      if (currentBlock && currentIsRoot) {
        updateBlockSummary(currentBlock, latestEvent, latestLastRun);
        if (currentBlock.refreshBtnEl) {
          currentBlock.refreshBtnEl.classList.toggle('hidden', currentFrozen);
        }
      }

      if (sideBlock && currentIsRoot && sideBlock.refreshBtnEl) {
        sideBlock.refreshBtnEl.classList.toggle('hidden', currentFrozen);
      }

      if (cursorMoved && ((currentBlock && currentBlock.el.open) || isSideActive())) {
        if (scrubCoalesceTimer) clearTimeout(scrubCoalesceTimer);
        scrubCoalesceTimer = setTimeout(() => {
          scrubCoalesceTimer = null;
          if (currentBlock && currentBlock.el.open) {
            loadBlockStatus(currentBlock, false);
          }
          if (isSideActive()) {
            loadBlockStatus(sideBlock, false);
          }
        }, COALESCE_MS);
      }
    }

    return {
      onWorkspaceEvent,
      onState,
      placeWorkspaceBlocks,
      syncSideVisibility,
      getCurrentBlock: () => currentBlock,
      clearAll: clearAllForBootOrAgent,
    };
  }

  root.OnyxWorkspacePanel = {
    mount,
    pure: {
      WS_REDACTION_MARK,
      sameRev,
      classifyDiffLine,
      safeLabel,
      runAnnounceKey,
      runAnnounceText,
      lastRunAnnouncer,
      reasonText,
      headline,
      sideBadgeText,
      splitDisplayName,
      gitVisualState,
      buildFileTree,
      flattenTreeFiles,
      rowSig,
      Generation,
      lruCache,
    },
  };
})(globalThis);
