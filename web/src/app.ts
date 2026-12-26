// Routes: /call/{id}, /proof, and #/d/{desk}[/f/{file} | /add | /circular].

import { api, enc, type State } from './api.js';
import { callView } from './call.js';
import { deskView, shell } from './desk.js';
import { alertUser, button, clearAlert, el, type Child } from './dom.js';
import { fileView } from './file.js';
import { addPaperView, circularView } from './forms.js';
import { homeView } from './home.js';
import { proofView } from './proof.js';

const app = document.getElementById('app')!;
let route = 0;
let timer = 0;

function put(content: Child): void {
  const open = new Set([...app.querySelectorAll('details[open]')].map((d) => d.getAttribute('data-key')));
  app.replaceChildren(el('div', {}, content));
  for (const d of app.querySelectorAll('details')) if (open.has(d.getAttribute('data-key'))) d.open = true;
}

async function desk(mine: number, id: string, rest: string[], query: URLSearchParams): Promise<void> {
  let shown = '';
  // Forms are drawn once, so a poll never wipes what Nasrin is typing.
  const isForm = rest[0] === 'add' || rest[0] === 'circular';
  const draw = (s: State): void => {
    if (mine !== route) return;
    shown = JSON.stringify(s);
    const content =
      rest[0] === 'add'
        ? addPaperView(s, query, update)
        : rest[0] === 'circular'
          ? circularView(s, update)
          : rest[0] === 'f'
            ? fileView(s, rest[1] ?? '', update)
            : deskView(s, update);
    put(shell(s, rest[0] ?? '', content));
    poll(s);
  };
  const poll = (s: State): void => {
    clearTimeout(timer);
    if (isForm || !s.reading.length) return;
    timer = window.setTimeout(async () => {
      try {
        const next = await api<State>(`/api/desks/${enc(id)}`);
        if (mine !== route) return;
        if (JSON.stringify(next) === shown) poll(next);
        else draw(next);
      } catch (e) {
        if (mine !== route) return;
        alertUser(e instanceof Error ? e.message : String(e));
        poll(s);
      }
    }, 2000);
  };
  const update = (next: State): void => {
    if (!isForm) draw(next);
  };
  try {
    draw(await api<State>(`/api/desks/${enc(id)}`));
  } catch (e) {
    if (mine !== route) return;
    put([el('p', {}, e instanceof Error ? e.message : String(e)), button('Try again', () => start()), el('p', {}, el('a', { href: '#/' }, 'Open another desk'))]);
  }
}

function start(): void {
  const mine = ++route;
  clearTimeout(timer);
  clearAlert();
  (document.getElementById('paper') as HTMLDialogElement).close();
  const call = location.pathname.match(/^\/call\/([^/]+)\/?$/);
  if (call) return put(callView(decodeURIComponent(call[1]!)));
  if (location.pathname.replace(/\/$/, '') === '/proof') return put(proofView());

  const [hash = '', search = ''] = location.hash.slice(1).split('?');
  const [d, id, ...rest] = hash.split('/').filter(Boolean).map(decodeURIComponent);
  if (d === 'd' && id) {
    put(el('p', {}, 'Opening the desk…'));
    void desk(mine, id, rest, new URLSearchParams(search));
  } else {
    put(homeView());
  }
}

window.addEventListener('hashchange', () => {
  app.replaceChildren();
  window.scrollTo(0, 0);
  start();
});
start();
