// A stand-in server for working on the page: `npm run build && npm run mock`. Invented data only.

import { createServer } from 'node:http';
import { readFile } from 'node:fs/promises';
import { extname, join, resolve, sep } from 'node:path';
import { fileURLToPath } from 'node:url';

const dist = resolve(fileURLToPath(new URL('../dist', import.meta.url)));
const fixture = JSON.parse(await readFile(new URL('./fixture.json', import.meta.url), 'utf8'));
let state = structuredClone(fixture);
let failNext = false;
const call = { call_id: 'c1', link: '/call/c1', questions_left: 3, ended: false, messages: [{ from: 'bank', text: 'আসসালামু আলাইকুম। ব্যাংক থেকে বলছি। করিম সাহেবের পরিবার সম্পর্কে আপনার কী মনে আছে?' }] };

const types = { '.html': 'text/html', '.js': 'text/javascript', '.css': 'text/css', '.woff2': 'font/woff2', '.webp': 'image/webp', '.svg': 'image/svg+xml', '.zip': 'application/zip' };
const send = (res, code, body) => res.writeHead(code, { 'content-type': 'application/json; charset=utf-8' }).end(JSON.stringify(body));

createServer(async (req, res) => {
  const path = new URL(req.url, 'http://x').pathname;
  const chunks = [];
  for await (const c of req) chunks.push(c);
  const text = Buffer.concat(chunks).toString();

  if (path === '/api/proof') {
    const arm = (name, right, above) => ({ arm: name, files: 40, low_right: right, high_right: right, safe_right: right, failed: 0, lent_above_true: above, held_back: 90000, cost_usd: 0.4 });
    const figures = { low_decimals: 40, high_decimals: 64, safe_amount: 400000 };
    const row = (name) => ({ file: 'H17', arm: name, low_ok: false, high_ok: true, safe_ok: false, lent_above_true: 0, got: figures, want: { ...figures, low_decimals: 24 }, error: null });
    return send(res, 200, {
      results: { desks: 10, model: 'a model', commit: 'abcdef0123', command: 'bench --desks somewhere', summary: [arm('app', 39, 0), arm('single', 38, 410000)], lend: { files: 22, above_true: 0, at_most_in_100: 12.7 }, rows: [row('app'), row('single')] },
      notes: { about: ['Invented text.'], failures: [{ title: 'Blurred stamps', what: 'A long description of one failure that has to wrap on a narrow phone without scrolling sideways.', notice: 'The paper page shows the words beside the photo.' }] },
    });
  }
  if (path === '/api/calls/c1') return send(res, 200, call);
  if (path === '/api/calls/c1/reply') {
    call.messages.push({ from: 'person', text: JSON.parse(text).text }, { from: 'bank', text: 'ধন্যবাদ। আপনি কি নিজে দেখেছেন?' });
    call.ended = --call.questions_left <= 1;
    return send(res, 200, call);
  }
  if (path === '/api/desks') {
    // Two papers are still being read; each poll finishes one.
    state = { ...structuredClone(fixture), reading: ['M-02', 'M-03'], read: 1 };
    return send(res, 200, { id: 'demo' });
  }
  const m = path.match(/^\/api\/desks\/[^/]+(?:\/(.*))?$/);
  if (m) {
    const rest = m[1] ?? '';
    if (req.method === 'GET') {
      send(res, 200, state);
      if (state.reading.length) {
        state.reading.shift();
        state.read++;
      }
      return;
    }
    if (rest === 'fail-next') return send(res, 200, { armed: (failNext = true) });
    if (rest === 'reset') return send(res, 200, (state = structuredClone(fixture)));
    if (rest.endsWith('retry')) {
      if (failNext) {
        failNext = false;
        return send(res, 502, { error: 'The AI service did not answer. Your work is kept.' });
      }
      state.unread = [];
      state.read = state.total;
    }
    if (rest === 'day') state.day = JSON.parse(text).day;
    if (rest === 'calls') return send(res, 200, call);
    if (rest === 'circulars') {
      const before = { decision: 'CHECK', safe_amount: 300000 };
      return send(res, 200, /inherit|উত্তরাধিকার/i.test(text) ? { circular_id: 'n', understood: 'It changes who inherits.', can_apply: false, refusal: 'A circular cannot change who inherits.', choices: [], changes: [] } : { circular_id: 'k', understood: 'Lend 40% of the value of clear land instead of 50%, on every file.', can_apply: true, refusal: null, choices: [], changes: [{ file_id: 'M1', before, after: { decision: 'CHECK', safe_amount: 240000 } }] });
    }
    if (rest.startsWith('facts/')) state.history.push({ at: 'day 1', what: 'Fact corrected by Nasrin', doc_id: 'M-02', changes: [{ file_id: 'M1', from: { safe_amount: 300000 }, to: { safe_amount: 350000 }, because: 'Corrected by Nasrin' }] });
    return send(res, 200, state);
  }

  // Unknown paths get the page, so /call/{id} and /proof open directly.
  let file = join(dist, path);
  if (!file.startsWith(dist + sep) || !types[extname(file)]) file = join(dist, 'index.html');
  try {
    res.writeHead(200, { 'content-type': `${types[extname(file)]}; charset=utf-8` }).end(await readFile(file));
  } catch {
    send(res, 404, { error: 'Not found. Run npm run build first.' });
  }
}).listen(Number(process.env.PORT ?? 8787), '127.0.0.1', function () {
  console.log(`mock on http://localhost:${this.address().port}/#/d/demo`);
});
