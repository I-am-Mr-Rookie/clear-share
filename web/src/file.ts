// One file: the figure, what is still open, and the path from the starting owner with its papers.

import { enc, type Claim, type State, type Step } from './api.js';
import { avatar, badge, el, money, stats, type Child } from './dom.js';
import { historyList, paperLink, type Update } from './desk.js';
import { correctFact } from './paper.js';

const WEIGHT = { office: 'office record', witness: 'first-hand, gains nothing', gains: 'gains by saying it', hearsay: 'heard from others' };
const STATUS = { true: 'Settled: true', false: 'Settled: not true', open: 'Still open' };

/** "47/3" -> "15.67" for reading; the exact fraction stays in the title. */
const decimal = (frac: string): string => {
  const [n, d] = frac.split('/').map(Number);
  return String(+(n! / (d ?? 1)).toFixed(2));
};

function path(s: State, fileId: string, steps: Step[], update: Update): HTMLElement {
  return el(
    'ol',
    { class: 'path' },
    steps.map((step) =>
      el(
        'li',
        {},
        el('div', {}, step.text),
        el('div', {}, step.docs.map((d) => paperLink(s, d, fileId, update))),
        el(
          'div',
          { class: 'muted small' },
          Object.entries(step.owners).map(([who, part]) => el('span', { class: 'owner', title: `${part} decimals` }, `${who} ${decimal(part)}`)),
        ),
      ),
    ),
  );
}

function claim(s: State, fileId: string, c: Claim, update: Update): HTMLElement {
  return el(
    'div',
    { class: `row claim ${c.moves ? 'moves' : ''}` },
    el('b', {}, c.text),
    el('div', { class: 'small' }, `${STATUS[c.status]}${c.moves ? ' · changes the amount' : ''}. ${c.reason}`),
    c.evidence.map((e) =>
      el(
        'div',
        { class: 'evidence' },
        el('blockquote', {}, e.quote),
        el('div', { class: 'small' }, `${e.speaker} · ${e.supports ? 'says yes' : 'says no'} · ${WEIGHT[e.weight] ?? e.weight} `),
        paperLink(s, e.doc_id, fileId, update),
        s.papers.some((p) => p.facts.some((f) => f.id === e.fact_id))
          ? el('button', { type: 'button', class: 'link', onclick: () => correctFact(s, e.fact_id, update) }, 'Correct this')
          : null,
      ),
    ),
  );
}

export function fileView(s: State, fileId: string, update: Update): Child {
  const back = el('a', { class: 'small', href: `#/d/${enc(s.id)}` }, '← All files');
  const f = s.files.find((x) => x.file_id === fileId);
  if (!f) return [back, el('p', {}, 'This file is not on the desk.')];
  const r = f.result;
  const head = [
    el(
      'header',
      { class: 'split' },
      el('div', { class: 'who' }, avatar(f.borrower), el('h1', {}, f.borrower), badge(f.decision)),
      el('a', { class: 'btn', href: `#/d/${enc(s.id)}/add?file=${enc(f.file_id)}` }, 'Add a paper'),
    ),
    el('p', { class: 'muted small' }, `File ${f.file_id} · plot ${f.plot}${f.next_check ? ` · next check ${f.next_check}` : ''}`),
    r
      ? stats(
          ['Safe to lend today', el('span', { class: 'big', 'data-amount': f.file_id }, money(r.safe_amount))],
          ['Asks', money(f.requested)],
          ['Lowest case', `${r.low_decimals} dec. · ${money(r.low_limit)}`],
          ['Highest case', `${r.high_decimals} dec. · ${money(r.high_limit)}`],
        )
      : el('p', {}, f.problem ?? 'Not decided: a paper that could change this file has not been read.'),
    r && f.problem ? el('p', { class: 'bad' }, f.problem) : null,
    r?.doubt ? el('p', { class: 'card warn' }, r.doubt) : null,
  ];
  const changed = el('section', { class: 'card' }, el('h2', {}, 'What changed'), historyList(s, fileId, update));
  if (!r) return [back, head, changed];

  const open = r.claims.filter((c) => c.status === 'open');
  const settled = r.claims.filter((c) => c.status !== 'open');
  const same = JSON.stringify(r.low_path) === JSON.stringify(r.high_path);
  return [
    back,
    head,
    el(
      'div',
      { class: 'columns case' },
      el(
        'div',
        {},
        el(
          'section',
          { class: 'card' },
          el('h2', {}, same ? 'From the starting owner to the figure' : 'Lowest case, from the starting owner'),
          path(s, fileId, r.low_path, update),
          same ? null : el('details', { 'data-key': 'high' }, el('summary', {}, 'Highest case'), path(s, fileId, r.high_path, update)),
        ),
        changed,
      ),
      el(
        'div',
        {},
        el(
          'section',
          { class: 'card' },
          el('h2', {}, 'Still open'),
          open.length ? open.map((c) => claim(s, fileId, c, update)) : el('p', { class: 'muted' }, 'Nothing is open.'),
        ),
        settled.length
          ? el('details', { class: 'card', 'data-key': 'settled' }, el('summary', {}, `Settled points (${settled.length})`), settled.map((c) => claim(s, fileId, c, update)))
          : null,
      ),
    ),
  ];
}
