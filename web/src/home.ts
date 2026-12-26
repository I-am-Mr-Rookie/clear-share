// The front page: open a desk, try the practice one, and what the app does.

import { api, enc } from './api.js';
import { alertUser, badge, busy, button, el, money, type Child } from './dom.js';

async function open(zip: Blob): Promise<void> {
  const data = new FormData();
  data.append('desk', zip, 'desk.zip');
  const { id } = await api<{ id: string }>('/api/desks', 'POST', data);
  try {
    localStorage.setItem('desk', id);
  } catch {
    // Private browsing: the address still holds the desk.
  }
  location.hash = `#/d/${enc(id)}`;
}

function readLast(): string | null {
  try {
    return localStorage.getItem('desk');
  } catch {
    return null;
  }
}

/** A made-up family, to show what an answer looks like before any desk is open. */
function example(): HTMLElement {
  const step = (what: string, paper: string) => el('li', {}, el('div', {}, what), el('span', { class: 'chip' }, paper));
  const fact = (name: string, value: Child) => el('div', {}, el('dt', {}, name), el('dd', {}, value));
  return el(
    'section',
    { class: 'example', 'aria-label': 'A made-up example of one file' },
    el('div', { class: 'split' }, el('div', { class: 'who' }, el('b', {}, 'Jamal Uddin'), badge('CHECK')), el('span', { class: 'muted small' }, 'Made-up example')),
    el('dl', { class: 'stats' }, fact('Safe to lend today', el('span', { class: 'big' }, money(400_000))), fact('Asks', money(600_000)), fact('Lowest case', '32 decimals'), fact('Highest case', '48 decimals')),
    el(
      'div',
      { class: 'columns' },
      el(
        'ol',
        { class: 'path' },
        step('Karim Uddin owns 48 decimals', 'Old survey record'),
        step('Karim dies. His son Jamal gets 32, his daughter Nasima 16', 'Death certificate'),
        step('Jamal surely owns 32, so lend on 32', 'Land office search'),
      ),
      el(
        'div',
        { class: 'claim moves' },
        el('b', {}, 'Did Nasima give her 16 decimals to Jamal?'),
        el('blockquote', { lang: 'bn' }, '“আমার বোন ২০১৯ সালে তার ভাগ আমাকে দিয়ে দিয়েছে।”'),
        el('div', { class: 'small' }, 'Only Jamal says so, and he gains by it. No office has confirmed it.'),
        el('div', { class: 'small' }, el('b', {}, 'Next: '), `ask the land office. A yes makes ${money(600_000)} safe.`),
      ),
    ),
  );
}

const WHAT: [string, string][] = [
  ['Every paper is read', 'Bangla or English, typed or photographed. If a photo cannot be read, the files it could change stay on Waiting until it can.'],
  ['The words behind each figure', 'Open any step to see the paper with its exact words marked. If the AI misread something, correct it and the figures follow.'],
  ['A plan for the week', 'Which checks are worth their fee, in what order, and which ones not to buy.'],
  ['Calls in Bangla', 'A witness gets a link and answers in their own words. The bank asks neutral questions, and the talk becomes a paper on the desk.'],
  ['Head office circulars', 'Paste one to see every file before and after. Nothing changes until you accept it.'],
];

export function homeView(): Child {
  const file = el('input', { type: 'file', id: 'desk-zip', class: 'unseen', accept: '.zip' });
  const choose = button('Open a desk', () => file.click(), 'primary');
  file.addEventListener('change', () => {
    const zip = file.files?.[0];
    file.value = '';
    if (zip) void busy(choose, () => open(zip));
  });
  const practice = button('Try practice desk A', async () => {
    const zip = await fetch('/practice-desk-A.zip');
    if (!zip.ok) return alertUser('The practice desk could not be loaded. Please try again.');
    await open(await zip.blob());
  });
  const last = readLast();
  return el(
    'div',
    { class: 'home' },
    el(
      'header',
      {},
      el('a', { class: 'wordmark', href: '#/' }, 'Clear Share'),
      el('nav', {}, last ? el('a', { href: `#/d/${enc(last)}` }, 'Your last desk') : null, el('a', { href: '/proof' }, 'How accurate?')),
    ),
    el(
      'section',
      { class: 'hero' },
      el('h1', {}, 'How much can the bank safely lend on this land?'),
      el('p', {}, 'Clear Share reads a loan officer’s whole desk of land papers and gives the safe amount for every file, with the exact words that decided it.'),
      el('div', {}, choose, practice, file),
      el('p', { class: 'muted small' }, 'A desk is one zip file: desk.json and its photos. Reading it usually takes one to two minutes.'),
      example(),
    ),
    el('section', { class: 'what' }, el('h2', {}, 'What you get from one desk'), el('dl', {}, WHAT.map(([name, text]) => el('div', {}, el('dt', {}, name), el('dd', {}, text))))),
    el(
      'section',
      { class: 'tested' },
      el('div', {}, el('h2', {}, 'Tested on desks with known answers'), el('p', {}, 'See how often the figures were right, where it failed, and how to run the test yourself.')),
      el('a', { class: 'btn', href: '/proof' }, 'See the results'),
    ),
    el('footer', { class: 'small muted' }, 'Clear Share, by rookieCoders'),
  );
}
