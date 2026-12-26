// A paper with the exact words marked, and the form that corrects what the AI read from it.

import { api, enc, type Fact, type Paper, type State } from './api.js';
import { button, busy, el, type Child } from './dom.js';

const dialog = (): HTMLDialogElement => document.getElementById('paper') as HTMLDialogElement;

/** The paper on the left, what is known about it on the right. */
function show(sheet: Child, title: string, ...details: Child[]): void {
  const d = dialog();
  d.replaceChildren(
    el('header', {}, el('h2', {}, title), el('button', { type: 'button', onclick: () => d.close() }, 'Close')),
    el('div', { class: 'sheet' }, el('div', {}, sheet)),
    el('div', { class: 'details' }, details),
  );
  if (!d.open) d.showModal();
  d.scrollTop = 0;
}

function sheetOf(p: Paper, quotes: string[]): Child {
  const missing = quotes.filter((q) => !p.text.includes(q) && !p.transcript?.includes(q));
  return [
    p.photo_url ? el('img', { src: p.photo_url, alt: `Photo of paper ${p.doc_id}` }) : null,
    el('p', { class: 'papertext' }, marked(p.text, quotes)),
    p.transcript ? [el('h3', {}, 'Read from the photo'), el('p', { class: 'papertext' }, marked(p.transcript, quotes))] : null,
    missing.length ? [el('h3', {}, 'Words taken from this paper'), missing.map((q) => el('blockquote', {}, q))] : null,
  ];
}

/** The text with every quote wrapped in <mark>, built from text nodes only. */
export function marked(text: string, quotes: string[]): Child[] {
  const ranges = quotes
    .filter((q) => q && text.includes(q))
    .map((q) => [text.indexOf(q), text.indexOf(q) + q.length] as [number, number])
    .sort((a, b) => a[0] - b[0]);
  const out: Child[] = [];
  let at = 0;
  for (const [from, to] of ranges) {
    if (to <= at) continue;
    const start = Math.max(from, at);
    out.push(text.slice(at, start), el('mark', {}, text.slice(start, to)));
    at = to;
  }
  out.push(text.slice(at));
  return out;
}

export function openPaper(s: State, docId: string, fileId: string | null, update: (n: State) => void): void {
  const p = s.papers.find((x) => x.doc_id === docId);
  if (!p) return;
  const facts = p.facts.filter((f) => !fileId || f.file_id === fileId);
  const claimed = s.files
    .filter((f) => !fileId || f.file_id === fileId)
    .flatMap((f) => f.result?.claims.flatMap((c) => c.evidence) ?? [])
    .filter((e) => e.doc_id === docId);
  const quotes = [...new Set([...facts, ...claimed].map((x) => x.quote))];
  show(
    sheetOf(p, quotes),
    `${p.doc_id} · ${p.kind}`,
    el('p', { class: 'muted small' }, `From ${p.given_by}, received ${p.received_on}`),
    facts.length ? el('h3', {}, 'What was understood') : null,
    facts.map((f) =>
      el(
        'div',
        { class: 'row' },
        el('div', { class: 'small' }, summary(f)),
        el('blockquote', {}, f.quote),
        el('button', { type: 'button', onclick: () => correctFact(s, f.id, update) }, 'Correct this'),
      ),
    ),
  );
}

const LABELS: [string, string, 'text' | 'number'][] = [
  ['a', 'Main person', 'text'],
  ['b', 'Other person', 'text'],
  ['sex', 'Sex of main person (m or f)', 'text'],
  ['date', 'Date (YYYY-MM-DD)', 'text'],
  ['date_before', 'Before date', 'text'],
  ['bn_year', 'Bangla year', 'number'],
  ['bn_month', 'Bangla month (1-12)', 'number'],
  ['bn_day', 'Bangla day', 'number'],
  ['registered', 'Registered (yes or no)', 'text'],
  ['decimals', 'Land in decimals', 'number'],
  ['share', 'Share (all, 1/3 or anna)', 'text'],
  ['deed_no', 'Deed number', 'text'],
  ['loan_no', 'Loan number', 'text'],
  ['survey', 'Survey (SA or RS)', 'text'],
  ['from_year', 'From year', 'number'],
  ['to_year', 'To year', 'number'],
];

const summary = (f: Fact): string =>
  [String(f['kind'] ?? '').replace(/_/g, ' '), ...LABELS.filter(([k]) => f[k] !== null && f[k] !== undefined).map(([k, label]) => `${label.replace(/ \(.*/, '')}: ${f[k]}`), f['denies'] ? 'denies it' : '']
    .filter(Boolean)
    .join(' · ');

export function correctFact(s: State, factId: string, update: (n: State) => void): void {
  const paper = s.papers.find((p) => p.facts.some((f) => f.id === factId));
  const fact = paper?.facts.find((f) => f.id === factId);
  if (!paper || !fact) return;
  const error = el('p', { class: 'bad', role: 'alert' });
  const send = async (body: Record<string, unknown>) => {
    try {
      const next = await api<State>(`/api/desks/${enc(s.id)}/facts/${enc(factId)}`, 'PATCH', body);
      dialog().close();
      update(next);
    } catch (e) {
      error.textContent = e instanceof Error ? e.message : String(e);
    }
  };
  const inputs = LABELS.map(([key, label, type]) => ({
    key,
    label,
    type,
    input: el('input', { type, step: type === 'number' ? 'any' : null, value: fact[key] === null || fact[key] === undefined ? '' : String(fact[key]) }),
  }));
  const denies = el('input', { type: 'checkbox', checked: Boolean(fact['denies']) });
  const save = el('button', { type: 'submit', class: 'primary' }, 'Save correction');
  const form = el(
    'form',
    {
      onsubmit: (e) => {
        e.preventDefault();
        const body: Record<string, unknown> = {};
        for (const { key, type, input } of inputs) {
          if (input.value === input.defaultValue) continue;
          const value = input.value.trim();
          body[key] = value === '' ? null : type === 'number' ? Number(value) : value;
        }
        if (denies.checked !== denies.defaultChecked) body['denies'] = denies.checked;
        if (!Object.keys(body).length) error.textContent = 'Nothing was changed.';
        else void busy(save, () => send(body));
      },
    },
    inputs.map(({ label, input }) => el('label', {}, label, input)),
    el('label', { class: 'inline' }, denies, ' The paper says this is NOT so'),
    error,
    save,
    button('This reading is wrong, remove it', () => send({ removed: true })),
  );
  show(sheetOf(paper, [fact.quote]), `Correct a reading from ${fact.doc_id}`, el('p', { class: 'muted small' }, 'The record will say you changed it.'), form);
}
