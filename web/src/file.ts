// One file: the figure, what is still open, and the path from the starting owner with its papers.

import { enc, type Claim, type State, type Step } from './api.js';
import { badge, el, money, type Child } from './dom.js';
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
  const back = el('a', { href: `#/d/${enc(s.id)}` }, '← All files');
  const f = s.files.find((x) => x.file_id === fileId);
  if (!f) return [back, el('p', {}, 'This file is not on the desk.')];
  const r = f.result;
  const head = el(
    'section',
    { class: 'card' },
    el('div', { class: 'split' }, el('h1', {}, `${f.borrower} · ${f.file_id}`), badge(f.decision)),
    el('p', { class: 'muted' }, `Plot ${f.plot} · asks ${money(f.requested)}`),
    r
      ? el(
          'dl',
          { class: 'figures' },
          el('div', {}, el('dt', {}, 'Safe to lend today'), el('dd', { class: 'big' }, money(r.safe_amount))),
          el('div', {}, el('dt', {}, 'Lowest case'), el('dd', {}, `${r.low_decimals} decimals · limit ${money(r.low_limit)}`)),
          el('div', {}, el('dt', {}, 'Highest case'), el('dd', {}, `${r.high_decimals} decimals · limit ${money(r.high_limit)}`)),
        )
      : el('p', {}, f.problem ?? 'Not decided: a paper that could change this file has not been read.'),
    r && f.problem ? el('p', { class: 'bad' }, f.problem) : null,
    f.next_check ? el('p', {}, `Next check: ${f.next_check}`) : null,
    el('a', { class: 'btn', href: `#/d/${enc(s.id)}/add?file=${enc(f.file_id)}` }, 'Add a paper'),
  );
  const changed = el('section', { class: 'card' }, el('h2', {}, 'What changed'), historyList(s, fileId, update));
  if (!r) return [back, head, changed];

  const open = r.claims.filter((c) => c.status === 'open');
  const settled = r.claims.filter((c) => c.status !== 'open');
  const same = JSON.stringify(r.low_path) === JSON.stringify(r.high_path);
  return [
    back,
    head,
    el(
      'section',
      { class: 'card' },
      el('h2', {}, 'Still open'),
      open.length ? open.map((c) => claim(s, fileId, c, update)) : el('p', { class: 'muted' }, 'Nothing is open.'),
    ),
    el(
      'section',
      { class: 'card' },
      el('h2', {}, same ? 'From the starting owner to the figure' : 'Lowest case, from the starting owner'),
      path(s, fileId, r.low_path, update),
      same ? null : el('details', { 'data-key': 'high' }, el('summary', {}, 'Highest case'), path(s, fileId, r.high_path, update)),
    ),
    settled.length
      ? el('details', { class: 'card', 'data-key': 'settled' }, el('summary', {}, `Settled points (${settled.length})`), settled.map((c) => claim(s, fileId, c, update)))
      : null,
    changed,
  ];
}
