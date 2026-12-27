#!/usr/bin/env node
// Zero-dependency persistent Headless Chrome CDP worker for vstruc high-fidelity AI UI rendering.
// Protocol: NDJSON over stdin/stdout.
// Request:  { id, outPng, width, height, dpr, state }
// Response: { ok: true, id, outPng, metrics } | { ok: false, id, error }

import http from 'node:http';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import readline from 'node:readline';
import { spawn } from 'node:child_process';

const uiDir = path.resolve(process.argv[2] || path.dirname(new URL(import.meta.url).pathname));

const MIME = {
  '.html': 'text/html; charset=utf-8',
  '.css': 'text/css; charset=utf-8',
  '.js': 'application/javascript; charset=utf-8',
  '.mjs': 'application/javascript; charset=utf-8',
  '.png': 'image/png',
  '.jpg': 'image/jpeg',
  '.jpeg': 'image/jpeg',
  '.webp': 'image/webp',
  '.svg': 'image/svg+xml',
  '.json': 'application/json; charset=utf-8',
};

function findChrome() {
  const candidates = [
    process.env.VSTRUC_CHROME_BIN,
    process.env.CHROME_BIN,
    '/Applications/Google Chrome.app/Contents/MacOS/Google Chrome',
    '/Applications/Chromium.app/Contents/MacOS/Chromium',
    '/Applications/Microsoft Edge.app/Contents/MacOS/Microsoft Edge',
    '/usr/bin/google-chrome',
    '/usr/bin/google-chrome-stable',
    '/usr/bin/chromium',
    '/usr/bin/chromium-browser',
  ].filter(Boolean);
  for (const bin of candidates) {
    if (fs.existsSync(bin)) return bin;
  }
  throw new Error('No headless Chromium/Chrome binary found (set VSTRUC_CHROME_BIN to override)');
}

function startStaticServer() {
  return new Promise((resolve, reject) => {
    const server = http.createServer((req, res) => {
      try {
        const url = new URL(req.url || '/', 'http://127.0.0.1');
        let filePath;
        if (url.pathname === '/local') {
          const p = url.searchParams.get('p');
          if (!p) { res.writeHead(400); res.end('missing p'); return; }
          filePath = path.resolve(p);
        } else {
          const rel = url.pathname === '/' ? 'index.html' : url.pathname.replace(/^\/+/, '');
          filePath = path.resolve(uiDir, rel);
          if (!filePath.startsWith(uiDir)) { res.writeHead(403); res.end('forbidden'); return; }
        }
        if (!fs.existsSync(filePath) || !fs.statSync(filePath).isFile()) {
          res.writeHead(404); res.end('not found'); return;
        }
        const ext = path.extname(filePath).toLowerCase();
        res.writeHead(200, { 'Content-Type': MIME[ext] || 'application/octet-stream', 'Cache-Control': 'no-store' });
        fs.createReadStream(filePath).pipe(res);
      } catch (err) {
        res.writeHead(500);
        res.end(String(err));
      }
    });
    server.on('error', reject);
    server.listen(0, '127.0.0.1', () => {
      const addr = server.address();
      resolve({ server, port: addr.port });
    });
  });
}

function launchChrome(chromeBin) {
  const userDataDir = fs.mkdtempSync(path.join(os.tmpdir(), 'vstruc-chrome-'));
  const args = [
    '--headless=new',
    '--disable-gpu',
    '--no-sandbox',
    '--disable-dev-shm-usage',
    '--disable-extensions',
    '--disable-background-networking',
    '--disable-sync',
    '--hide-scrollbars',
    '--mute-audio',
    '--no-first-run',
    '--no-default-browser-check',
    '--remote-debugging-port=0',
    `--user-data-dir=${userDataDir}`,
    'about:blank',
  ];
  const proc = spawn(chromeBin, args, { stdio: ['ignore', 'ignore', 'pipe'] });
  return new Promise((resolve, reject) => {
    let settled = false;
    let stderrBuf = '';
    const timer = setTimeout(() => {
      if (!settled) {
        settled = true;
        try { proc.kill('SIGKILL'); } catch {}
        reject(new Error(`Timed out waiting for Chrome DevTools port. stderr=${stderrBuf.slice(-400)}`));
      }
    }, 15000);

    proc.stderr.setEncoding('utf8');
    proc.stderr.on('data', chunk => {
      stderrBuf += chunk;
      const m = stderrBuf.match(/DevTools listening on ws:\/\/127\.0\.0\.1:(\d+)\//);
      if (m && !settled) {
        settled = true;
        clearTimeout(timer);
        resolve({ proc, debugPort: Number(m[1]), userDataDir });
      }
    });
    proc.on('exit', code => {
      if (!settled) {
        settled = true;
        clearTimeout(timer);
        reject(new Error(`Chrome exited early (${code}). stderr=${stderrBuf.slice(-400)}`));
      }
    });
    proc.on('error', err => {
      if (!settled) {
        settled = true;
        clearTimeout(timer);
        reject(err);
      }
    });
  });
}

async function connectCdp(debugPort) {
  const res = await fetch(`http://127.0.0.1:${debugPort}/json/list`);
  const targets = await res.json();
  const page = targets.find(t => t.type === 'page' && t.webSocketDebuggerUrl) || targets[0];
  if (!page?.webSocketDebuggerUrl) {
    throw new Error('No CDP page target available');
  }
  const ws = new WebSocket(page.webSocketDebuggerUrl);
  await new Promise((resolve, reject) => {
    ws.addEventListener('open', resolve, { once: true });
    ws.addEventListener('error', reject, { once: true });
  });

  let nextId = 1;
  const pending = new Map();
  const eventWaiters = new Map();

  ws.addEventListener('message', ev => {
    const msg = JSON.parse(String(ev.data));
    if (msg.id && pending.has(msg.id)) {
      const { resolve, reject } = pending.get(msg.id);
      pending.delete(msg.id);
      if (msg.error) reject(new Error(msg.error.message || JSON.stringify(msg.error)));
      else resolve(msg.result);
    } else if (msg.method && eventWaiters.has(msg.method)) {
      const list = eventWaiters.get(msg.method);
      eventWaiters.delete(msg.method);
      for (const fn of list) fn(msg.params);
    }
  });

  function send(method, params = {}) {
    const id = nextId++;
    return new Promise((resolve, reject) => {
      pending.set(id, { resolve, reject });
      ws.send(JSON.stringify({ id, method, params }));
    });
  }

  function onceEvent(method, timeoutMs = 15000) {
    return new Promise((resolve, reject) => {
      const timer = setTimeout(() => reject(new Error(`Timed out waiting for CDP event ${method}`)), timeoutMs);
      const list = eventWaiters.get(method) || [];
      list.push(params => { clearTimeout(timer); resolve(params); });
      eventWaiters.set(method, list);
    });
  }

  return { ws, send, onceEvent };
}

async function main() {
  const chromeBin = findChrome();
  const { server, port: httpPort } = await startStaticServer();
  const { proc: chromeProc, debugPort, userDataDir } = await launchChrome(chromeBin);
  let ws;

  const cleanup = () => {
    try { ws?.close(); } catch {}
    try { server.close(); } catch {}
    try { chromeProc.kill('SIGKILL'); } catch {}
    try { fs.rmSync(userDataDir, { recursive: true, force: true }); } catch {}
  };
  process.on('SIGTERM', () => { cleanup(); process.exit(0); });
  process.on('SIGINT', () => { cleanup(); process.exit(0); });

  try {
    const cdp = await connectCdp(debugPort);
    ws = cdp.ws;
    await cdp.send('Page.enable');
    await cdp.send('Runtime.enable');
    await cdp.send('Emulation.setDefaultBackgroundColorOverride', { color: { r: 15, g: 15, b: 15, a: 1 } });

    const loadDone = cdp.onceEvent('Page.loadEventFired');
    await cdp.send('Page.navigate', { url: `http://127.0.0.1:${httpPort}/index.html?clean=1` });
    await loadDone;

    let lastW = 0, lastH = 0, lastDpr = 0;

    const rl = readline.createInterface({ input: process.stdin, crlfDelay: Infinity });
    for await (const line of rl) {
      const trimmed = line.trim();
      if (!trimmed) continue;
      let job;
      try {
        job = JSON.parse(trimmed);
      } catch (err) {
        process.stdout.write(JSON.stringify({ ok: false, error: `Invalid JSON: ${err.message}` }) + '\n');
        continue;
      }
      if (job && job.cmd === 'quit') {
        break;
      }

      try {
        const w = Math.max(240, Math.round(job.width || 720));
        const h = Math.max(200, Math.round(job.height || 540));
        const dpr = Number(job.dpr || 2);
        if (w !== lastW || h !== lastH || dpr !== lastDpr) {
          await cdp.send('Emulation.setDeviceMetricsOverride', {
            width: w,
            height: h,
            deviceScaleFactor: dpr,
            mobile: false,
          });
          lastW = w; lastH = h; lastDpr = dpr;
        }

        const evalExpr = `(async () => {
          const st = ${JSON.stringify(job.state)};
          await window.renderState(st);
          const imgs = Array.from(document.images);
          await Promise.all(imgs.map(img => img.complete ? Promise.resolve() : new Promise(r => { img.onload = img.onerror = r; })));
          await new Promise(r => requestAnimationFrame(() => requestAnimationFrame(r)));
          return window.__VSTRUC_MEASURE__();
        })()`;
        const evalRes = await cdp.send('Runtime.evaluate', {
          expression: evalExpr,
          awaitPromise: true,
          returnByValue: true,
        });
        if (evalRes.exceptionDetails) {
          throw new Error(evalRes.exceptionDetails.text || 'JS renderState failed');
        }
        const metrics = evalRes.result?.value || null;

        const shot = await cdp.send('Page.captureScreenshot', {
          format: 'png',
          fromSurface: true,
        });
        const buf = Buffer.from(shot.data, 'base64');
        fs.mkdirSync(path.dirname(job.outPng), { recursive: true });
        const tmp = `${job.outPng}.${process.pid}.tmp`;
        fs.writeFileSync(tmp, buf);
        fs.renameSync(tmp, job.outPng);

        process.stdout.write(JSON.stringify({ ok: true, id: job.id, outPng: job.outPng, metrics }) + '\n');
      } catch (err) {
        process.stdout.write(JSON.stringify({ ok: false, id: job.id, error: String(err?.message || err) }) + '\n');
      }
    }
  } finally {
    cleanup();
  }
}

main().catch(err => {
  process.stderr.write(`vstruc web_ui worker error: ${err?.stack || err}\n`);
  process.exit(1);
});
