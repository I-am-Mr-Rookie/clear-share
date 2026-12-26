// The desk: files and their decisions, the week plan, papers, history and the failure switch.

import { api, enc, type Call, type DeskFile, type State } from './api.js';
import { alertUser, avatar, badge, beforeAfter, busy, button, el, icon, money, stats, type Child } from './dom.js';
import { openPaper } from './paper.js';

export type Update = (next: State) => void;

export function paperLink(s: State, docId: string, fileId: string | null, update: Update): HTMLElement {
  if (!s.papers.some((p) => p.doc_id === docId)) {
    return el('span', { class: 'chip' }, docId.endsWith('-START') ? 'Loan file: starting owner' : docId);
  }
  return el('button', { type: 'button', class: 'chip', onclick: () => openPaper(s, docId, fileId, update) }, docId);
}

export function historyList(s: State, fileId: string | null, update: Update): Child {
  const entries = [...s.history]
    .reverse()
    .map((h) => ({ ...h, changes: h.changes.filter((c) => !fileId || c.file_id === fileId) }))
    .filter((h) => !fileId || h.changes.length);
  if (!entries.length) return el('p', { class: 'muted' }, 'Nothing has changed yet.');
  return entries.map((h) =>
    el(
      'div',
      { class: 'row' },
      el('div', {}, h.what, ' ', h.doc_id ? paperLink(s, h.doc_id, fileId, update) : null),
      el('div', { class: 'muted small' }, h.at),
      h.changes.map((c) => beforeAfter(c.file_id, c.from, c.to, c.because)),
    ),
  );
}

function progress(s: State, update: Update): Child {
  const unread = new Map(s.unread.map((u) => [u.doc_id, u]));
  const ids = [...new Set([...s.papers.map((p) => p.doc_id), ...s.reading, ...unread.keys()])].sort();
  return el(
    'section',
    { class: 'card reading' },
    el('h2', { id: 'reading', role: 'status' }, `Reading papers: ${s.read} of ${s.total} read`),
    el('progress', { max: s.total || 1, value: s.read, 'aria-labelledby': 'reading' }),
    el('p', { class: 'muted small' }, 'A new desk is read as a whole, which usually takes one to two minutes. You can leave this page and come back.'),
    el(
      'ul',
      { class: 'papers' },
      ids.map((id) => {
        const state = s.reading.includes(id) ? 'reading…' : unread.has(id) ? 'not read' : 'read';
        const status = state === 'read' ? 'done' : state === 'not read' ? 'bad' : 'muted';
        return el('li', { 'data-paper': id }, paperLink(s, id, null, update), el('span', { class: status }, ` ${state}`));
      }),
    ),
  );
}

function clearerPhoto(s: State, docId: string, update: Update): HTMLElement {
  const input = el('input', {
    type: 'file',
    accept: 'image/*',
    onchange: () => {
      const file = input.files?.[0];
      if (!file) return;
      const data = new FormData();
      data.append('photo', file);
      void busy(input, async () => update(await api<State>(`/api/desks/${enc(s.id)}/papers/${enc(docId)}/photo`, 'POST', data)));
    },
  });
  return el('label', { class: 'small' }, 'Or choose a clearer photo of it ', input);
}

function unreadBox(s: State, update: Update): Child {
  if (!s.unread.length) return null;
  // One failed request can cover the whole desk, and trying again reads all of its papers.
  const groups = new Map<string, State['unread']>();
  for (const u of s.unread) {
    const key = JSON.stringify([u.reason, u.may_affect]);
    groups.set(key, [...(groups.get(key) ?? []), u]);
  }
  return el(
    'section',
    { class: 'card warn unread' },
    el('h2', {}, `${s.unread.length} paper${s.unread.length > 1 ? 's' : ''} not read`),
    el('p', {}, 'Nothing is lost. Files these papers could change are not decided yet.'),
    [...groups.values()].map((group) => {
      const u = group[0]!;
      return el(
        'div',
        { class: 'row' },
        el('div', {}, group.map((x) => [paperLink(s, x.doc_id, null, update), ' ']), u.reason),
        el('div', { class: 'muted small' }, `Could affect: ${u.may_affect.join(', ') || 'any file'}`),
        button('Try reading again', async () => update(await api<State>(`/api/desks/${enc(s.id)}/papers/${enc(u.doc_id)}/retry`, 'POST'))),
        group.length === 1 && s.papers.some((p) => p.doc_id === u.doc_id && p.photo_url) ? clearerPhoto(s, u.doc_id, update) : null,
      );
    }),
  );
}

function fileRow(s: State, f: DeskFile): HTMLElement {
  const r = f.result;
  const open = r?.claims.filter((c) => c.moves).map((c) => c.text) ?? [];
  const waiting = s.unread.filter((u) => u.may_affect.includes(f.file_id)).map((u) => u.doc_id);
  const note =
    f.problem ??
    (r
      ? [r.doubt ? 'Two readings are not in agreement, open the file' : '', open.length ? `Still open: ${open.join('; ')}` : '', f.next_check ? `Next check: ${f.next_check}` : ''].filter(Boolean).join(' · ')
      : waiting.length
        ? `Waiting for ${waiting.join(', ')}`
        : 'Waiting for papers to be read');
  return el(
    'a',
    { class: 'file', href: `#/d/${enc(s.id)}/f/${enc(f.file_id)}` },
    el('span', { class: 'who' }, avatar(f.borrower), el('span', {}, el('b', {}, f.borrower), el('span', { class: 'muted small' }, ` ${f.file_id} · plot ${f.plot}`))),
    el('span', {}, badge(f.decision)),
    el('span', { class: 'num' }, el('span', { class: 'label' }, 'Safe '), el('b', { 'data-amount': f.file_id }, money(r?.safe_amount))),
    el('span', { class: 'num muted' }, el('span', { class: 'label' }, 'Asks '), money(f.requested)),
    el('span', { class: 'num muted' }, el('span', { class: 'label' }, 'Clear land '), r ? `${r.low_decimals}–${r.high_decimals}` : '—'),
    note ? el('span', { class: `note small ${f.problem ? 'bad' : 'muted'}` }, note) : null,
  );
}

export function shell(s: State, page: string, content: Child): HTMLElement {
  const base = `#/d/${enc(s.id)}`;
  const link = (name: Parameters<typeof icon>[0], label: string, href: string, here = false) =>
    el('a', { href, 'aria-current': here ? 'page' : null }, icon(name), label);
  return el(
    'div',
    { class: 'shell' },
    el(
      'aside',
      {},
      el('div', { class: 'org' }, el('img', { src: '/plots.svg', width: 28, height: 28, alt: '' }), `Desk ${s.desk_id}`),
      el(
        'nav',
        {},
        link('files', 'Files', base, page === '' || page === 'f'),
        link('add', 'Add a paper', `${base}/add`, page === 'add'),
        link('circular', 'Circular', `${base}/circular`, page === 'circular'),
        link('proof', 'How accurate?', '/proof'),
        el('a', { href: `/api/desks/${enc(s.id)}/decisions.json`, download: 'decisions.json' }, icon('download'), 'decisions.json'),
        link('desk', 'Another desk', '#/'),
      ),
    ),
    el('div', { class: 'page' }, content),
  );
}

function callButton(s: State, personId: string, update: Update): HTMLElement {
  const holder = el('div', {});
  holder.append(
    button('Start call', async () => {
      const call = await api<Call>(`/api/desks/${enc(s.id)}/calls`, 'POST', { person_id: personId });
      const url = `${location.origin}/call/${enc(call.call_id)}`;
      holder.replaceChildren(
        el('p', { class: 'small' }, 'Give this link to the person:'),
        el('a', { href: url, target: '_blank', rel: 'noopener' }, url),
        el(
          'div',
          {},
          button('Copy link', () => navigator.clipboard.writeText(url)),
          button('Refresh desk', async () => update(await api<State>(`/api/desks/${enc(s.id)}`))),
        ),
      );
    }),
  );
  return holder;
}

function plan(s: State, update: Update): HTMLElement {
  const check = (id: string, status: 'started' | 'back') => async () =>
    update(await api<State>(`/api/desks/${enc(s.id)}/checks/${enc(id)}`, 'POST', { status }));
  const person = (id: string) => s.people.find((p) => p.person_id === id);
  const calls = s.plan.calls.map((c) =>
    el(
      'div',
      { class: 'row' },
      el('b', {}, `Call ${person(c.person_id)?.name ?? c.person_id}`),
      el('div', { class: 'small' }, c.why),
      callButton(s, c.person_id, update),
    ),
  );
  const others = s.people.filter((p) => !s.plan.calls.some((c) => c.person_id === p.person_id));
  const day = el(
    'select',
    {
      onchange: async () => {
        try {
          update(await api<State>(`/api/desks/${enc(s.id)}/day`, 'POST', { day: +day.value }));
        } catch (e) {
          day.value = String(s.day);
          alertUser(e instanceof Error ? e.message : String(e));
        }
      },
    },
    Array.from({ length: s.assistant_days + 1 }, (_, i) => el('option', { value: i + 1, selected: i + 1 === s.day }, `Day ${i + 1}`)),
  );
  return el(
    'section',
    { class: 'card week' },
    el('div', { class: 'split' }, el('h2', {}, 'This week'), el('label', { class: 'inline' }, 'Today is ', day)),
    calls,
    s.plan.checks.map((c) => {
      const description = s.files.flatMap((f) => f.checks).find((x) => x.check_id === c.check_id);
      const started = s.check_status[c.check_id] === 'started';
      return el(
        'div',
        { class: 'row' },
        el('b', {}, `${c.check_id} · day ${c.start_day}${c.back_day > c.start_day ? `–${c.back_day}` : ''}`),
        description ? el('div', {}, `${description.what} · fee ${money(description.fee)}`) : null,
        el('div', { class: 'small' }, c.why),
        el(
          'div',
          {},
          started ? null : button('It has started', check(c.check_id, 'started')),
          button('Answer is back', async () => {
            await check(c.check_id, 'back')();
            location.hash = `#/d/${enc(s.id)}/add?check=${enc(c.check_id)}`;
          }),
        ),
      );
    }),
    !calls.length && !s.plan.checks.length ? el('p', { class: 'muted' }, 'No call or check is planned.') : null,
    el(
      'details',
      { 'data-key': 'no' },
      el('summary', {}, `Not worth it (${s.plan.not_worth_it.length})`),
      s.plan.not_worth_it.map((n) => el('div', { class: 'row small' }, el('b', {}, person(n.id)?.name ?? n.id), ` ${n.why}`)),
    ),
    others.length
      ? el(
          'details',
          { 'data-key': 'people' },
          el('summary', {}, `Call someone else (${others.length})`),
          others.map((p) =>
            el('div', { class: 'row' }, el('b', {}, `${p.name} · ${p.file_id}`), el('div', { class: 'small' }, p.known_as), callButton(s, p.person_id, update)),
          ),
        )
      : null,
  );
}

export function deskView(s: State, update: Update): Child {
  const failState = el('p', { class: 'small' });
  return [
    el('header', { class: 'split' }, el('h1', {}, 'Files'), el('a', { class: 'btn primary', href: `#/d/${enc(s.id)}/add` }, icon('add'), 'Add a paper')),
    stats(
      ['Working day', s.day > s.assistant_days ? 'Week over' : `${s.day} of ${s.assistant_days}`],
      ['Papers read', `${s.read} of ${s.total}`],
      ['Calls used', `${s.calls_used} of ${s.calls_allowed}`],
    ),
    s.reading.length ? progress(s, update) : null,
    unreadBox(s, update),
    el(
      'div',
      { class: 'columns' },
      el(
        'section',
        { class: 'files' },
        el('div', { class: 'file head', 'aria-hidden': 'true' }, ['Borrower', 'Decision', 'Safe amount', 'Asks', 'Clear land (dec.)'].map((h) => el('span', {}, h))),
        s.files.map((f) => fileRow(s, f)),
        s.files.length ? null : el('p', { class: 'empty' }, 'No files on this desk.'),
      ),
      plan(s, update),
    ),
    el(
      'details',
      { class: 'card', 'data-key': 'papers' },
      el('summary', {}, `All papers (${s.papers.length})`),
      s.papers.map((p) => el('div', { class: 'row' }, paperLink(s, p.doc_id, null, update), ` ${p.kind} · ${p.given_by} · ${p.received_on}`)),
    ),
    el('details', { class: 'card', 'data-key': 'history' }, el('summary', {}, `History (${s.history.length})`), historyList(s, null, update)),
    el(
      'details',
      { class: 'card', 'data-key': 'tools' },
      el('summary', {}, 'Test a failure, or start over'),
      el('p', {}, 'The next AI request from this desk will really fail. Your work is kept.'),
      button('Make the next AI request fail', async () => {
        await api(`/api/desks/${enc(s.id)}/fail-next`, 'POST');
        failState.textContent = 'Armed. The next AI request of this desk will fail.';
      }),
      failState,
      el('p', {}, 'Put the desk back to how it was when uploaded.'),
      button('Reset desk', async () => {
        if (confirm('Remove all added papers, corrections and circulars from this desk?')) {
          update(await api<State>(`/api/desks/${enc(s.id)}/reset`, 'POST'));
        }
      }),
    ),
  ];
}
