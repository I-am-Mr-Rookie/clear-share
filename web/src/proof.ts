// The public results page: our own measurements, exactly as the benchmark wrote them.

import { api } from './api.js';
import { busy, el, land, money, type Child } from './dom.js';

interface Arm { arm: string; files: number; low_right: number; high_right: number; safe_right: number; failed: number; lent_above_true: number; held_back: number; cost_usd: number }
interface Got { low_decimals: number; high_decimals: number; safe_amount: number }
interface Row { file: string; arm: string; low_ok: boolean; high_ok: boolean; safe_ok: boolean; lent_above_true: number; got: Got | null; want: Got; error: string | null }
interface Proof {
  results: {
    desks: number;
    model: string;
    commit: string | null;
    command: string;
    summary: Arm[];
    lend: { files: number; above_true: number; at_most_in_100: number };
    rows: Row[];
  };
  notes: { about: string[]; failures: { title: string; what: string; notice: string }[] } | null;
}

const NAMES: Record<string, string> = { app: 'Clear Share', single: 'One prompt' };
const says = (g: Got | null, error: string | null): string =>
  g ? `${land(g.low_decimals)}–${land(g.high_decimals)} decimals, ${money(g.safe_amount)}` : `no figure (${error ?? 'unknown'})`;

function results({ results: r, notes }: Proof): Child {
  const arms = ['app', 'single'].flatMap((name) => r.summary.filter((s) => s.arm === name));
  const line = (label: string, value: (a: Arm) => string) =>
    el('tr', {}, el('th', { scope: 'row' }, label), arms.map((a) => el('td', {}, value(a))));
  const of = (key: 'low_right' | 'high_right' | 'safe_right') => (a: Arm) => `${a[key]} of ${a.files}`;
  const misses = (arm: string) => r.rows.filter((x) => x.arm === arm && !(x.low_ok && x.high_ok && x.safe_ok));
  return [
    el(
      'p',
      {},
      `${arms[0]?.files ?? 0} loan files on ${r.desks} desks that were never used while the app was being built. Each file has a written true history, so the right answer is known. Both columns use the same AI model, ${r.model}.`,
    ),
    el(
      'table',
      {},
      el('thead', {}, el('tr', {}, el('td', {}), arms.map((a) => el('th', { scope: 'col' }, NAMES[a.arm] ?? a.arm)))),
      el(
        'tbody',
        {},
        line('Low figure right', of('low_right')),
        line('High figure right', of('high_right')),
        line('Safe amount right', of('safe_right')),
        line('Lent above the true limit', (a) => money(a.lent_above_true)),
        line('Safe money held back', (a) => money(a.held_back)),
        line('Files with no answer', (a) => String(a.failed)),
        line('AI cost for one desk', (a) => `$${(a.cost_usd / r.desks).toFixed(3)}`),
      ),
    ),
    el('h2', {}, 'If the app says Lend on 100 files'),
    el(
      'p',
      {},
      `At most ${Math.ceil(r.lend.at_most_in_100)} would be lent above the true limit, with 95% confidence. In this test it said Lend on ${r.lend.files} files and ${r.lend.above_true} went above. That many files cannot support a smaller figure.`,
    ),
    notes?.failures.length
      ? [
          el('h2', {}, 'Where it is wrong'),
          notes.failures.map((f) => el('div', { class: 'row' }, el('b', {}, f.title), el('p', {}, f.what), el('p', {}, el('b', {}, 'How Nasrin would notice: '), f.notice))),
        ]
      : null,
    arms.map((a) => {
      const wrong = misses(a.arm);
      return el(
        'details',
        {},
        el('summary', {}, `Every wrong file: ${NAMES[a.arm] ?? a.arm} (${wrong.length})`),
        wrong.map((x) => el('div', { class: 'row small' }, el('b', {}, x.file), el('div', {}, `Said: ${says(x.got, x.error)}`), el('div', {}, `Right: ${says(x.want, null)}`))),
      );
    }),
    el('h2', {}, 'How it was measured'),
    notes?.about.map((t) => el('p', {}, t)),
    el('p', {}, 'The cases, the answers and the program are in our repository. To run it again:'),
    el('pre', {}, r.command),
    r.commit ? el('p', { class: 'small muted' }, `Code version ${r.commit.slice(0, 7)}`) : null,
  ];
}

export function proofView(): HTMLElement {
  document.title = 'Clear Share: measured results';
  const body = el('div', {}, el('p', {}, 'Loading…'));
  void busy(null, async () => {
    try {
      body.replaceChildren(el('div', {}, results(await api<Proof>('/api/proof'))));
    } catch (e) {
      body.replaceChildren(el('p', {}, 'The results could not be loaded.'));
      throw e;
    }
  });
  return el('section', { class: 'card narrow' }, el('a', { href: '/' }, '← Clear Share'), el('h1', {}, 'How often is it right?'), body);
}
