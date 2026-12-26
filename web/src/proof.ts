// The public results page. /api/proof has no fixed shape, so every field is shown as it comes.

import { api } from './api.js';
import { busy, el, type Child } from './dom.js';

const title = (key: string): string => key.replace(/_/g, ' ').replace(/^./, (c) => c.toUpperCase());

function show(v: unknown): Child {
  if (v === null || v === undefined) return '—';
  if (Array.isArray(v)) return v.map((item) => el('div', { class: 'row' }, show(item)));
  if (typeof v === 'object') return el('dl', {}, Object.entries(v).map(([k, x]) => el('div', { class: 'pair' }, el('dt', {}, title(k)), el('dd', {}, show(x)))));
  return String(v);
}

export function proofView(): HTMLElement {
  document.title = 'Clear Share: measured results';
  const body = el('div', {}, el('p', {}, 'Loading…'));
  void busy(null, async () => {
    try {
      body.replaceChildren(el('div', {}, show(await api<unknown>('/api/proof'))));
    } catch (e) {
      body.replaceChildren(el('p', {}, 'The results could not be loaded. Reload the page to try again.'));
      throw e;
    }
  });
  return el('section', { class: 'card narrow' }, el('a', { href: '/' }, '← Clear Share'), el('h1', {}, 'How often is it right?'), body);
}
