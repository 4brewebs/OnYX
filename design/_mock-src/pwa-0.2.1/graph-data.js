// Sesión de ejemplo (MOCK): un agente arregla un test de Python. Ticks, ids y textos inventados pero coherentes con SDD-G.
const COLS = [3079, 3128, 3134, 3139, 3143, 3147, 'now'];
const NOW = 3158, MILESTONES = [3079, 3139];
const STATES = {
  ok: { g: '✓', t: 'ok', long: 'answered' },
  dedup: { g: '≡', t: 'dedup', long: 'same result' },
  error: { g: '✖', t: 'error', long: 'tool failed' },
  denied: { g: '⊘', t: 'denied', long: 'refused' },
  running: { g: '…', t: 'running', long: 'pending' },
  waiting: { g: '‖', t: 'approval', long: 'needs you' },
  orphan: { g: '·', t: 'no reply', long: 'lost' },
};
// lane: llm | calls | unplaced ; from/to: ticks ancla (columnas); group: n
const ROWS = [
  { id: 'llm:1', lane: 'llm', head: 'LLM', short: 'LLM #1', agent: '#1 root', items: [
    { key: '1:3', lane: 'llm', from: 3079, to: 3134, group: 5, label: '5 messages', sub: 't3079–t3134' },
    { key: '1:21', lane: 'llm', from: 3139, label: 'say', sub: 't3139' },
    { key: '1:25', lane: 'llm', from: 3143, label: 'say', sub: 't3143' },
  ] },
  { id: 'llm:2', lane: 'llm', head: 'LLM', short: 'LLM #2', agent: '#2', items: [
    { key: '2:2', lane: 'llm', from: 3134, label: 'say', sub: 't3134' },
  ] },
  { id: 'calls:1', lane: 'calls', head: 'Tool calls', short: 'Calls #1', agent: '#1 root', items: [
    { key: '1:4', lane: 'calls', from: 3079, to: 3128, group: 12, label: '12 × fs_read', sub: 't3079–t3128', short: '×12', state: 'ok' },
    { key: '1:18', lane: 'calls', from: 3134, label: 'fs_read', sub: 'legacy.py', state: 'orphan' },
    { key: '1:22', lane: 'calls', from: 3139, label: 'fs_read', sub: 'test_stats.py', state: 'dedup', stateText: '≡ dedup t3079' },
    { key: '1:41', lane: 'calls', from: 3143, label: 'fs_edit', sub: 'stats.py', state: 'error', selected: true },
    { key: '1:43', lane: 'calls', from: 3147, label: 'fs_edit', sub: 'stats.py', state: 'ok' },
    { key: '1:45', lane: 'calls', from: 'now', label: 'fs_edit', sub: 'report.py', state: 'waiting' },
  ] },
  { id: 'calls:2', lane: 'calls', head: 'Tool calls', short: 'Calls #2', agent: '#2', items: [
    { key: '2:3', lane: 'calls', from: 3134, label: 'shell_exec', sub: 'pip install ruff', state: 'denied' },
    { key: '2:5', lane: 'calls', from: 'now', label: 'shell_exec', sub: 'ruff check .', state: 'running' },
  ] },
  { id: 'unplaced', lane: 'unplaced', head: 'Unplaced (server v1)', short: 'Unplaced', agent: '', items: [
    { key: '1:0', lane: 'unplaced', from: 3079, to: 3128, label: '2 memories without tick', sub: '', state: 'unplaced', glyph: '?' },
  ] },
];
const TOOLS = [['fs_read'], ['fs_list'], ['fs_search'], ['fs_edit', 1], ['fs_write', 1], ['shell_exec', 1], ['plan_update'], ['mem_search'], ['sprout_ctl']];
// vista de lista (orden por tick y carril)
const LIST = [
  { t: 't3079–t3134', lane: 'llm', ag: '#1 root', glyph: '❝', name: '5 messages', group: true, state: 'none', sm: 'Looking for the callers of average() before touching it.' },
  { t: 't3079–t3128', lane: 'calls', ag: '#1 root', glyph: '▶', name: '12 × fs_read', group: true, state: 'ok', stateText: '✓ 12 ok', sm: 'stats.py, test_stats.py, report.py, … (grouped, ▸ to expand)' },
  { t: 't3134', lane: 'calls', ag: '#1 root', glyph: '▶', name: 'fs_read', state: 'orphan', sm: 'legacy.py · interrupted with Stop, no result recorded' },
  { t: 't3134', lane: 'llm', ag: '#2', glyph: '❝', name: 'say', state: 'none', sm: 'Installing ruff first.' },
  { t: 't3134', lane: 'calls', ag: '#2', glyph: '▶', name: 'shell_exec', state: 'denied', sm: 'pip install ruff · denied by you' },
  { t: 't3139', lane: 'llm', ag: '#1 root', glyph: '❝', name: 'say', state: 'none', sm: 'Re-reading the test before editing.' },
  { t: '◆ t3139', lane: 'calls', ag: '#1 root', glyph: '▶', name: 'fs_read', state: 'dedup', stateText: '≡ dedup t3079', sm: 'test_stats.py · unchanged since t3079' },
  { t: 't3143', lane: 'llm', ag: '#1 root', glyph: '❝', name: 'say', state: 'none', sm: 'Guarding the empty case in average().' },
  { t: 't3143', lane: 'calls', ag: '#1 root', glyph: '▶', name: 'fs_edit', state: 'error', sel: true, sm: 'stats.py · old_text not found (0 matches)' },
  { t: 't3147', lane: 'calls', ag: '#1 root', glyph: '▶', name: 'fs_edit', state: 'ok', sm: 'stats.py · 1 edit · [verify: PASS]' },
  { t: 'now · t3158', lane: 'calls', ag: '#1 root', glyph: '▶', name: 'fs_edit', state: 'waiting', sm: 'report.py · waits for your approval' },
  { t: 'now · t3158', lane: 'calls', ag: '#2', glyph: '▶', name: 'shell_exec', state: 'running', sm: 'ruff check .' },
  { t: 'no tick', lane: 'unplaced', ag: '#1 root', glyph: '?', name: '2 memories', state: 'none', sm: 'Server v1 sends no mem_tick for these' },
];
