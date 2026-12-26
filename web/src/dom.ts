// Every string reaches the page through text nodes: paper text is untrusted.

import type { Decision, Figures } from './api.js';

export type Child = Node | string | number | null | undefined | false | Child[];
type Attrs = Record<string, string | number | boolean | null | undefined | ((e: Event) => void)>;

export function el<K extends keyof HTMLElementTagNameMap>(tag: K, attrs: Attrs = {}, ...children: Child[]): HTMLElementTagNameMap[K] {
  const node = document.createElement(tag);
  for (const [name, value] of Object.entries(attrs)) {
    if (typeof value === 'function') node.addEventListener(name.slice(2), value);
    else if (value === true) node.setAttribute(name, '');
    else if (value !== false && value !== null && value !== undefined) node.setAttribute(name, String(value));
  }
  add(node, children);
  return node;
}

function add(node: Node, children: Child[]): void {
  for (const c of children) {
    if (Array.isArray(c)) add(node, c);
    else if (c instanceof Node) node.appendChild(c);
    else if (c !== null && c !== undefined && c !== false) node.appendChild(document.createTextNode(String(c)));
  }
}

export const money = (n: number | null | undefined): string => (n === null || n === undefined ? '—' : `Tk ${n.toLocaleString('en-IN')}`);
export const land = (n: number | null | undefined): string => (n === null || n === undefined ? '—' : `${+n.toFixed(2)}`);

const WORDS: Record<Decision, string> = { LEND: 'Lend', CHECK: 'Check first', DECLINE: 'Decline', PENDING: 'Waiting' };

export const badge = (d: Decision): HTMLElement => el('span', { class: `badge ${d}` }, WORDS[d] ?? d);

export const avatar = (name: string): HTMLElement =>
  el('span', { class: 'avatar', 'aria-hidden': 'true' }, name.trim().split(/\s+/).slice(0, 2).map((w) => [...w][0]).join(''));

const paths = {
  files: 'M3 6h6l2 2h10v11H3z M3 11h18',
  add: 'M13 3H5v18h14V9z M13 3v6h6 M9 14h6m-3-3v6',
  circular: 'M4 10v5h4l11 4V5L8 10z M8 10v5l1 5H6l-1-5',
  proof: 'M4 4v16h16 M8 16v-3m5 3V7m5 9v-6',
  download: 'M12 3v12m-5-5 5 5 5-5 M4 16v4h16v-4',
  desk: 'M3 8h17l-4-4m4 12H3l4 4',
  call: 'M6 4h12q3 0 3 3v8q0 3-3 3h-7l-6 3v-3q-2-1-2-3V7q0-3 3-3z M8 9h8m-8 4h5',
};

export function icon(name: keyof typeof paths): SVGSVGElement {
  const ns = 'http://www.w3.org/2000/svg';
  const svg = document.createElementNS(ns, 'svg');
  svg.setAttribute('viewBox', '0 0 24 24');
  svg.setAttribute('aria-hidden', 'true');
  const path = document.createElementNS(ns, 'path');
  path.setAttribute('d', paths[name]);
  svg.append(path);
  return svg;
}

/** A strip of label and value pairs under a page title. */
export const stats = (...pairs: [string, Child][]): HTMLElement =>
  el('dl', { class: 'stats' }, pairs.map(([label, content]) => el('div', {}, el('dt', {}, label), el('dd', {}, content))));

/** One line for the figures before or after a change. */
export function figures(f: Figures | null | undefined): string {
  if (!f) return 'no figure';
  const r = f.result ?? undefined;
  const safe = f.safe_amount ?? r?.safe_amount;
  const low = f.low_decimals ?? r?.low_decimals;
  const high = f.high_decimals ?? r?.high_decimals;
  const parts = [
    f.decision && (WORDS[f.decision] ?? f.decision),
    safe !== undefined && safe !== null && `safe ${money(safe)}`,
    low !== undefined && low !== null && `land ${land(low)}–${land(high)} dec.`,
  ].filter(Boolean);
  return parts.length ? parts.join(', ') : 'no figure';
}

export function beforeAfter(file: string, from: Figures | null, to: Figures | null, because?: string | null): HTMLElement {
  return el(
    'div',
    { class: 'change' },
    el('b', {}, file),
    el('div', {}, el('span', { class: 'muted' }, 'Before: '), figures(from)),
    el('div', {}, el('span', { class: 'muted' }, 'After: '), figures(to)),
    because ? el('blockquote', {}, because) : null,
  );
}

export function alertUser(message: string): void {
  const box = document.getElementById('alert')!;
  box.replaceChildren(el('span', {}, message), el('button', { type: 'button', onclick: () => (box.hidden = true) }, 'Close'));
  box.hidden = false;
}

export const clearAlert = (): void => void (document.getElementById('alert')!.hidden = true);

/** Runs one request with the button held down, so a slow answer is never sent twice. */
export async function busy(button: HTMLButtonElement | HTMLInputElement | null, work: () => Promise<void>): Promise<void> {
  clearAlert();
  const label = button?.textContent ?? '';
  if (button) {
    button.disabled = true;
    button.textContent = button.lang === 'bn' ? 'পাঠানো হচ্ছে…' : 'Working…';
  }
  try {
    await work();
  } catch (e) {
    alertUser(e instanceof Error ? e.message : String(e));
  } finally {
    if (button?.isConnected) {
      button.disabled = false;
      button.textContent = label;
    }
  }
}

export function button(label: string, work: () => Promise<void> | void, cls = ''): HTMLButtonElement {
  const b: HTMLButtonElement = el('button', { type: 'button', class: cls, onclick: () => busy(b, async () => work()) }, label);
  return b;
}
