// Constructor DOM mínimo para los mocks (solo createElement/textContent, como exige la CSP del producto).
function h(tag, cls, text, ...kids) {
  const e = document.createElement(tag);
  if (cls) e.className = cls;
  if (text != null && text !== '') e.textContent = text;
  for (const k of kids) if (k) e.append(k);
  return e;
}
function attr(e, o) { for (const k in o) e.setAttribute(k, o[k]); return e; }
function msgUser(t) { const a = h('article', 'msg msg-user'); a.append(h('div', 'msg-meta', '', h('span', '', 'You')), h('div', 'msg-body', '', h('p', '', t))); return a; }
function msgAsst(t) { const a = h('article', 'msg msg-assistant'); a.append(h('div', 'msg-meta', '', h('span', '', 'openOnyx')), h('div', 'msg-body', '', h('p', '', t))); return a; }
function toolCard(kind, name, preview, tick, payload, open) {
  const d = h('details', 'tool-card' + (kind === 'observe' ? ' is-observe' : kind === 'error' ? ' is-error' : ''));
  if (open) d.open = true;
  const s = h('summary', '');
  s.append(attr(h('span', 'tool-chevron', '▸'), { 'aria-hidden': 'true' }), h('span', 'tool-tag', kind));
  if (name) s.append(h('span', 'tool-name', name));
  s.append(h('span', 'tool-preview', preview), h('span', 'tool-tick', 't' + tick));
  d.append(s, h('pre', 'tool-payload', payload || preview));
  return d;
}
function diffLines(lines) {
  const box = h('div', 'diff-viewer ws-diff');
  box.setAttribute('role', 'region'); box.setAttribute('tabindex', '0'); box.setAttribute('aria-label', 'Diff');
  for (const raw of lines) {
    const l = h('div', 'diff-line');
    if (raw.startsWith('+')) l.classList.add('is-add'); else if (raw.startsWith('-')) l.classList.add('is-del'); else if (raw.startsWith('@@')) l.classList.add('is-hunk');
    const i = raw.indexOf('\u2588\u2588 redacted');
    if (i >= 0) {
      l.append(document.createTextNode(raw.slice(0, i)));
      const r = h('span', 'redact', '\u2588\u2588 redacted'); r.title = 'Secret redacted by the server';
      l.append(r, document.createTextNode(raw.slice(i + '\u2588\u2588 redacted'.length)));
    } else l.textContent = raw || ' ';
    box.append(l);
  }
  return box;
}
function wsFile(status, glyph, path, counts, lines, open, extra) {
  const li = h('li');
  const d = h('details', 'ws-file'); if (open) d.open = true;
  d.append(h('summary', '', '', h('span', 'ws-status', status), attr(h('span', 'ws-glyph', glyph), { 'aria-hidden': 'true' }), h('span', 'ws-path', path), h('span', 'ws-counts', counts)));
  if (open) { d.append(diffLines(lines)); if (extra) d.append(extra); }
  li.append(d); return li;
}
function diskBlock(summaryParts, bodyKids, open, hist) {
  const d = h('details', 'ws-block ' + (hist ? 'tick-disk' : 'ws-current')); if (open) d.open = true;
  const s = h('summary', '');
  s.append(h('span', 'ws-disk-label', 'On disk'));
  for (const p of summaryParts) s.append(p.cls ? h('span', p.cls, p.t) : h('span', '', p.t));
  d.append(s);
  if (open) d.append(h('div', 'ws-body', '', ...bodyKids));
  return d;
}
const DIFF_STATS = ['@@ -1,3 +1,6 @@', ' def average(values):', '     """Mean of values; None if empty."""', '-    return sum(values) / len(values)', '+    if not values:', '+        return None', '+    total = sum(values)', '+    return total / len(values)'];
const DIFF_TESTS = ['@@ -9,3 +9,8 @@ class TestAverage(unittest.TestCase):', '     def test_empty(self):', '         self.assertIsNone(average([]))', ' ', '+    def test_single(self):', '+        self.assertEqual(average([5]), 5)', '+', '+    def test_floats(self):', '+        self.assertAlmostEqual(average([0.1, 0.2]), 0.15)'];
const DIFF_REPORT = ['@@ -1,12 +1,12 @@', ' import os', ' import urllib.request', ' ', ' from stats import average', ' ', '-API_URL = "http://localhost:8000/stats"', '-TOKEN = "\u2588\u2588 redacted"', '+API_URL = os.environ["STATS_URL"]', '+TOKEN = os.environ["STATS_TOKEN"]', ' ', ' ', ' def push(values):', '-    payload = {"mean": average(values)}', '+    payload = {"mean": average(values), "n": len(values)}'];
