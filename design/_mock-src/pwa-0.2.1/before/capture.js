const puppeteer = require(process.env.PUPPETEER_CORE || 'puppeteer-core');
const sleep = ms => new Promise(r => setTimeout(r, ms));
const BASE = 'http://127.0.0.1:18788', KEY = 'onyx-mock-key-0123456789';
const dock = p => p.$eval('#approval-dock', e => !e.classList.contains('hidden')).catch(() => false);
(async () => {
  const b = await puppeteer.launch({ executablePath: process.env.CHROME_BIN || '/usr/bin/google-chrome', headless: 'new', args: ['--no-sandbox', '--font-render-hinting=none'] });
  const p = await b.newPage(); await p.setViewport({ width: 1440, height: 900, deviceScaleFactor: 2 });
  await p.goto(BASE + '/', { waitUntil: 'networkidle2' });
  await p.type('#api-key-input', KEY); await p.click('#login-submit'); await sleep(1500);
  await p.evaluate(() => localStorage.setItem('onyx_theme', 'dark')); await p.reload({ waitUntil: 'networkidle2' }); await sleep(800);
  await p.type('#prompt-input', 'Fix the failing test in test_stats.py: average([]) should return None.'); await p.click('#send-btn');
  // aprobar fs_edit #1 y #2; el tercero (report.py) queda pendiente
  for (let i = 0; i < 2; i++) { for (let k = 0; k < 600 && !(await dock(p)); k++) await sleep(100); await sleep(400); await p.click('#approve-btn'); for (let k = 0; k < 100 && (await dock(p)); k++) await sleep(60); }
  for (let k = 0; k < 600 && !(await dock(p)); k++) await sleep(100);
  await sleep(1500);
  const g = await b.newPage(); await g.setViewport({ width: 1440, height: 900, deviceScaleFactor: 2 });
  await g.goto(BASE + '/graph', { waitUntil: 'networkidle2' }); await sleep(2500);
  await g.screenshot({ path: __dirname + '/real-before-graph.png' });
  const s = await p.evaluate(async () => { const s = await (await fetch('/api/v1/state')).json(); const a = (s.agents || []).find(a => a.is_root); return { mem: a.memory.length, state: a.state }; });
  console.log('state', JSON.stringify(s)); await b.close();
})();
