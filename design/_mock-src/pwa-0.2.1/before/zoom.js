const puppeteer = require(process.env.PUPPETEER_CORE || 'puppeteer-core');
const sleep = ms => new Promise(r => setTimeout(r, ms));
(async () => {
  const b = await puppeteer.launch({ executablePath: process.env.CHROME_BIN || '/usr/bin/google-chrome', headless: 'new', args: ['--no-sandbox', '--font-render-hinting=none'] });
  const p = await b.newPage(); await p.setViewport({ width: 1440, height: 900, deviceScaleFactor: 2 });
  await p.goto('http://127.0.0.1:18788/', { waitUntil: 'networkidle2' });
  const needLogin = await p.$('#api-key-input'); if (needLogin) { await p.type('#api-key-input', 'onyx-mock-key-0123456789'); await p.click('#login-submit'); await sleep(1200); }
  await p.evaluate(() => localStorage.setItem('onyx_theme', 'dark'));
  await p.goto('http://127.0.0.1:18788/graph', { waitUntil: 'networkidle2' }); await sleep(2000);
  await p.mouse.move(560, 120);
  for (let i = 0; i < 9; i++) { await p.mouse.wheel({ deltaY: -240 }); await sleep(60); }
  await sleep(500);
  console.log(await p.$eval('#gb-zoom-hud', e => e.textContent));
  await p.screenshot({ path: __dirname + '/real-before-zoom.png' }); await b.close();
})();
