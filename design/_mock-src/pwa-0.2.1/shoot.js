// Design-mock screenshots with Chrome headless. This is a DESIGNER TOOL, not part of the product test chain
// (the product front is tested only with Chrome headless from Rust; see openspec change add-front-chrome-headless-tests).
// Usage: PUPPETEER_CORE=<path to puppeteer-core> CHROME_BIN=<chrome> node shoot.js [name-prefix]
// Output: each PNG is written to design/<owning-openspec-change>/ (see OWNER below), i.e. in place.
const puppeteer = require(process.env.PUPPETEER_CORE || 'puppeteer-core');
const path = require('path');
const sleep = ms => new Promise(r => setTimeout(r, ms));
const DIR = __dirname, URL = f => 'file://' + path.join(DIR, f);
const only = process.argv[2];
const OWNER = {
  '01-escritorio-plegado': 'add-collapsible-side-panels', '02-escritorio-desplegado': 'add-collapsible-side-panels',
  '03-chat-on-disk': 'add-workspace-chat-block', '04-grafo-carriles': 'add-graph-lanes-grid',
  '05-grafo-antes-despues': 'add-graph-view-switcher', '06-movil-drawer': 'add-mobile-panels-drawer',
  '06b-movil-plegado': 'add-mobile-panels-drawer', '07-movil-grafo': 'add-graph-lanes-grid',
  '08-grafo-protanopia': 'add-graph-lanes-grid', '09-grafo-lista': 'add-graph-list-view',
};
const OUT_ROOT = path.resolve(__dirname, '..', '..'); // design/
async function shot(name, file, w, h, scale, prep, opts = {}) {
  if (only && !name.startsWith(only)) return;
  const b = await puppeteer.launch({ executablePath: process.env.CHROME_BIN || '/usr/bin/google-chrome', headless: 'new', args: ['--no-sandbox', '--font-render-hinting=none'] });
  const p = await b.newPage();
  await p.setViewport({ width: w, height: h, deviceScaleFactor: scale, hasTouch: !!opts.touch, isMobile: !!opts.touch });
  p.on('console', m => { if (m.type() === 'error') console.log('console.error', name, m.text()); });
  p.on('pageerror', e => console.log('pageerror', name, e.message));
  await p.goto(URL(file), { waitUntil: 'load' });
  await sleep(300);
  if (prep) await prep(p);
  await sleep(300);
  await p.screenshot({ path: path.join(OUT_ROOT, OWNER[name], name + '.png'), fullPage: !!opts.full });
  console.log('ok', name);
  await b.close();
}
(async () => {
  await shot('01-escritorio-plegado', 'app.html?v=plegado', 1440, 900, 2);
  await shot('02-escritorio-desplegado', 'app.html?v=desplegado', 1440, 900, 2, p => p.evaluate(() => document.getElementById('session-menu').showPopover()));
  await shot('03-chat-on-disk', 'chat-on-disk.html', 1160, 900, 2, null, { full: true });
  await shot('04-grafo-carriles', 'graph.html', 1440, 900, 2);
  await shot('09-grafo-lista', 'graph.html?view=list', 1440, 900, 2);
  await shot('08-grafo-protanopia', 'graph.html?protan=1', 1440, 900, 2);
  await shot('07-movil-grafo', 'graph.html?mobile=1', 360, 740, 3, null, { touch: true });
  await shot('05-grafo-antes-despues', 'before-after.html', 2200, 900, 2);
  await shot('06b-movil-plegado', 'app.html?v=movil-cerrado', 360, 740, 3, null, { touch: true });
  await shot('06-movil-drawer', 'app.html?v=movil', 360, 740, 3, p => p.evaluate(() => document.getElementById('panels-drawer').showModal()), { touch: true });
})();
