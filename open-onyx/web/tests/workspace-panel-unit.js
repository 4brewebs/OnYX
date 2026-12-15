/* Level H headless-Chrome unit tests for `OnyxWorkspacePanel.pure` and DOM mounting
 * under the production CSP + Trusted Types policy (`add-workspace-chat-block`).
 */
(function () {
  'use strict';

  const cspViolations = [];
  window.addEventListener('securitypolicyviolation', (e) => {
    cspViolations.push({
      directive: e.violatedDirective,
      effectiveDirective: e.effectiveDirective,
      blockedURI: e.blockedURI,
    });
  });

  const assertions = [];
  function assert(cond, msg) {
    assertions.push({ ok: Boolean(cond), msg });
    if (!cond) {
      throw new Error(`Assertion failed: ${msg}`);
    }
  }

  let ok = false;
  let errorMessage = null;

  try {
    const api = window.OnyxWorkspacePanel;
    assert(api && typeof api.mount === 'function', 'OnyxWorkspacePanel.mount exists');
    const P = api.pure;
    assert(P && typeof P === 'object', 'OnyxWorkspacePanel.pure exists');

    // 1. sameRev
    assert(P.sameRev({ boot: 'b1', rev: 3 }, { boot: 'b1', rev: 3 }) === true, 'sameRev equal');
    assert(P.sameRev({ boot: 'b1', rev: 3 }, { boot: 'b1', rev: 4 }) === false, 'sameRev diff rev');
    assert(P.sameRev({ boot: 'b1', rev: 3 }, { boot: 'b2', rev: 3 }) === false, 'sameRev diff boot');
    assert(P.sameRev(null, { boot: 'b1', rev: 1 }) === false, 'sameRev null');

    // 2. classifyDiffLine
    assert(P.classifyDiffLine('@@ -1,2 +1,3 @@ fn main()') === 'hunk', 'classify hunk');
    assert(P.classifyDiffLine('+added line') === 'add', 'classify add');
    assert(P.classifyDiffLine('+++ b/foo.rs') === 'ctx', 'classify +++ header as ctx');
    assert(P.classifyDiffLine('-removed line') === 'del', 'classify del');
    assert(P.classifyDiffLine('--- a/foo.rs') === 'ctx', 'classify --- header as ctx');
    assert(P.classifyDiffLine(' context line') === 'ctx', 'classify ctx');

    // 3. safeLabel — BiDi & control chars escaped, HTML stays inert text
    const bidi = P.safeLabel('a\u202eb\u0007c');
    assert(bidi === 'a\u27e6U+202E\u27e7b\u27e6U+0007\u27e7c', `safeLabel escapes bidi/ctrl: ${bidi}`);
    const xssInput = '<img src=x onerror=alert(1)>';
    const xssLabel = P.safeLabel(xssInput);
    assert(xssLabel === xssInput, 'safeLabel preserves inert text characters');
    // Diff lines se pintan con `white-space: pre`: el tabulador es indentación
    // legítima y no debe convertirse en `⟦U+0009⟧`; el resto sigue escapándose.
    const tabLine = P.safeLabel('+\tlet x = 1;\u202e', { allowTab: true });
    assert(
      tabLine === '+\tlet x = 1;\u27e6U+202E\u27e7',
      `safeLabel allowTab keeps tabs and escapes the rest: ${tabLine}`
    );
    assert(
      P.safeLabel('+\tx').indexOf('\u27e6U+0009\u27e7') !== -1,
      'default safeLabel still escapes tabs for labels'
    );
    const mount = document.getElementById('mount');
    const probeSpan = document.createElement('span');
    probeSpan.textContent = xssLabel;
    mount.appendChild(probeSpan);
    assert(mount.querySelectorAll('img').length === 0, 'XSS payload rendered as text node, not <img>');

    // 4. runAnnounceKey / runAnnounceText / lastRunAnnouncer
    const announced = [];
    const ann = P.lastRunAnnouncer((msg, opts) => announced.push({ msg, opts }));
    // Initial reload state must stay silent even if failed
    assert(
      ann.update({ run_id: 'r1', status: 'fail', exit_code: 1, label: 'cargo test', is_test: true }, { frozen: false }) === null,
      'lastRunAnnouncer silent on initial reload'
    );
    assert(announced.length === 0, '0 announcements on reload');
    // Scrubbing (frozen) must stay silent
    assert(
      ann.update({ run_id: 'r2', status: 'fail', exit_code: 2, label: 'cargo test', is_test: true }, { frozen: true }) === null,
      'lastRunAnnouncer silent while frozen/scrubbing'
    );
    assert(announced.length === 0, '0 announcements while scrubbing');
    // Other timeline must stay silent
    assert(
      ann.update({ run_id: 'r3', status: 'fail', exit_code: 1, label: 'cargo test', in_timeline: false }, { frozen: false }) === null,
      'lastRunAnnouncer silent when in_timeline === false'
    );
    assert(announced.length === 0, '0 announcements for other timeline');
    // Live failure transition announces once
    const liveMsg = ann.update(
      { run_id: 'r4', status: 'fail', exit_code: 101, label: 'cargo test', is_test: true, in_timeline: true },
      { frozen: false }
    );
    assert(
      typeof liveMsg === 'string' && liveMsg.includes('Tests failed') && liveMsg.includes('101'),
      `live fail announced: ${liveMsg}`
    );
    assert(announced.length === 1, 'exactly 1 announcement on live fail');
    // Duplicate tick with same run_id does not re-announce
    assert(
      ann.update(
        { run_id: 'r4', status: 'fail', exit_code: 101, label: 'cargo test', is_test: true, in_timeline: true },
        { frozen: false }
      ) === null,
      'duplicate run_id silent'
    );

    // 5. reasonText, headline & sideBadgeText
    assert(P.reasonText('not_git').includes('Not a Git'), 'reasonText not_git');
    assert(P.reasonText('busy').includes('busy'), 'reasonText busy');
    assert(P.headline({ available: false, reason: 'not_git' }).includes('Unavailable'), 'headline unavailable');
    assert(P.headline({ available: true, summary: { files: 0, added: 0, removed: 0, hidden: 0 } }) === 'Clean working tree', 'headline clean');
    const hl = P.headline({ available: true, summary: { files: 2, added: 14, removed: 3, hidden: 1, truncated: false } });
    assert(hl.includes('2 files changed') && hl.includes('+14') && hl.includes('1 hidden'), `headline populated: ${hl}`);
    assert(P.sideBadgeText({ available: false, reason: 'not_git' }) === 'Unavailable', 'sideBadgeText unavailable');
    assert(P.sideBadgeText({ available: true, summary: { files: 0, added: 0, removed: 0, hidden: 0 } }) === 'Clean', 'sideBadgeText clean');
    assert(P.sideBadgeText({ available: true, summary: { files: 1, added: 4, removed: 2, hidden: 0 } }).includes('1 file (+4'), 'sideBadgeText dirty');
    // LiveStatusResponse shape (files is an array of WsFile, not a count) must never produce NaN or +0 -0
    const statusPayload = {
      available: true,
      total: 2,
      hidden: 0,
      truncated: false,
      files: [
        { path: 'a.rs', added: 7, removed: 2 },
        { path: 'b.rs', added: 3, removed: 1 },
      ],
    };
    const statusHl = P.headline(statusPayload);
    const statusSide = P.sideBadgeText(statusPayload);
    assert(statusHl === '2 files changed (+10 \u22123)', `headline handles LiveStatusResponse: ${statusHl}`);
    assert(statusSide === '2 files (+10 \u22123)', `sideBadgeText handles LiveStatusResponse: ${statusSide}`);
    const uniqueDisp = P.splitDisplayName('open-onyx/web/app.js', ['open-onyx/web/app.js', 'open-onyx/src/web.rs']);
    assert(uniqueDisp.name === 'app.js' && uniqueDisp.dir === '', 'splitDisplayName unique basename has empty dir');
    const dupDisp = P.splitDisplayName('open-onyx/tests/common_web/mod.rs', ['open-onyx/tests/common_web/mod.rs', 'open-onyx/tests/common_browser/mod.rs']);
    assert(dupDisp.name === 'mod.rs' && dupDisp.dir.includes('common_web'), 'splitDisplayName duplicate basename includes parent dir');

    // 5b. gitVisualState (green staged/added, red tracked unstaged, white/neutral untracked)
    const stAdded = P.gitVisualState({ path: 'a.rs', status: 'added', untracked: false, staged: true });
    assert(stAdded.bucket === 'tracked' && stAdded.cls === 'ws-git--added' && stAdded.letter === 'A', 'staged added is green tracked');
    const stStagedMod = P.gitVisualState({ path: 'b.rs', status: 'modified', untracked: false, staged: true });
    assert(stStagedMod.bucket === 'tracked' && stStagedMod.cls === 'ws-git--added', 'staged modified is green tracked');
    const stUnstaged = P.gitVisualState({ path: 'c.rs', status: 'modified', untracked: false, staged: false });
    assert(stUnstaged.bucket === 'tracked' && stUnstaged.cls === 'ws-git--unstaged' && stUnstaged.letter === 'M', 'unstaged modified is red tracked');
    const stUntracked = P.gitVisualState({ path: 'd.rs', status: 'added', untracked: true, staged: false });
    assert(stUntracked.bucket === 'untracked' && stUntracked.cls === 'ws-git--untracked' && stUntracked.letter === 'U', 'untracked is neutral white');

    // 5c. buildFileTree + flattenTreeFiles (VS Code / Zed style with compact folders)
    const tree = P.buildFileTree([
      { path: 'open-onyx/src/main.rs' },
      { path: 'open-onyx/src/ui.rs' },
      { path: 'open-onyx/web/app.js' },
      { path: 'onyx-core/src/main.rs' },
      { path: 'README.md' },
    ]);
    assert(tree.count === 5, 'tree root count is 5');
    assert(tree.dirs.length === 2, 'tree has 2 top-level dirs (onyx-core/src and open-onyx)');
    assert(tree.dirs[0].label === 'onyx-core/src' && tree.dirs[0].files[0].name === 'main.rs', 'single-child dir compacted to onyx-core/src');
    assert(tree.dirs[1].label === 'open-onyx' && tree.dirs[1].dirs.length === 2, 'branching dir open-onyx keeps src and web children');
    assert(tree.dirs[1].dirs[0].label === 'src' && tree.dirs[1].dirs[0].files.length === 2, 'open-onyx/src holds main.rs and ui.rs');
    assert(tree.files.length === 1 && tree.files[0].name === 'README.md', 'root file README.md sits at root');
    const flat = P.flattenTreeFiles(tree).map((f) => f.path);
    assert(flat.length === 5 && flat[0] === 'onyx-core/src/main.rs' && flat[4] === 'README.md', 'flattenTreeFiles follows visual DFS order');

    // 6. rowSig
    const s1 = P.rowSig({ path: 'a.rs', status: 'modified', kind: 'text', fp: '1', added: 2, removed: 1 });
    const s2 = P.rowSig({ path: 'a.rs', status: 'modified', kind: 'text', fp: '2', added: 2, removed: 1 });
    assert(s1 !== s2, 'rowSig changes when fp changes');

    // 7. Generation aborts prior controller
    const gen = new P.Generation();
    const first = gen.next(5000);
    assert(gen.isCurrent(first.gen) === true, 'first gen current');
    const second = gen.next(5000);
    assert(gen.isCurrent(first.gen) === false, 'first gen stale after next');
    assert(gen.isCurrent(second.gen) === true, 'second gen current');
    assert(first.signal && first.signal.aborted === true, 'first AbortSignal aborted');
    gen.abort();
    assert(gen.isCurrent(second.gen) === false, 'current gen stale after abort');
    assert(second.signal && second.signal.aborted === true, 'second AbortSignal aborted');

    // 8. lruCache eviction & touch
    const cache = P.lruCache(2);
    cache.set('a', 1);
    cache.set('b', 2);
    assert(cache.get('a') === 1, 'lru get touches a');
    cache.set('c', 3);
    assert(cache.get('b') === undefined, 'lru evicted oldest (b)');
    assert(cache.get('a') === 1 && cache.get('c') === 3, 'lru retains a and c');

    // 9. Mount smoke: non-root stays hidden, root renders closed .ws-current with zero network
    const historyEl = document.createElement('div');
    const currentSlot = document.createElement('div');
    mount.append(historyEl, currentSlot);
    const ctrl = api.mount({
      historyContainer: historyEl,
      currentSlot,
      getEntries: () => [],
      announce: () => {},
      onAuthExpired: () => {},
    });
    ctrl.onWorkspaceEvent(
      { boot: 'b-unit', rev: 1, available: true, summary: { files: 1, added: 3, removed: 0, hidden: 0, truncated: false }, history: [] },
      { id: 'sub-1', is_root: false }
    );
    assert(currentSlot.children.length === 0, 'non-root agent renders no workspace block');

    ctrl.placeWorkspaceBlocks({ id: 'root-0', is_root: true });
    const cur = currentSlot.querySelector('details.ws-block.ws-current');
    assert(cur && cur.open === false, 'root agent renders closed .ws-current block');
    assert(cur.querySelector('.ws-body') === null, 'closed block has no .ws-body in DOM');

    ok = cspViolations.length === 0;
  } catch (err) {
    errorMessage = String(err && err.stack ? err.stack : err);
    ok = false;
  }

  document.getElementById('result').textContent = JSON.stringify({
    ok,
    passed: assertions.filter((a) => a.ok).length,
    total: assertions.length,
    error: errorMessage,
    cspViolations,
  });
})();
