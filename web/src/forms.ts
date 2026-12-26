// Open a desk, add a paper, and apply a circular.

import { api, enc, type Preview, type PreviewChange, type PreviewWeek, type State } from './api.js';
import { alertUser, beforeAfter, busy, button, el, type Child } from './dom.js';
import type { Update } from './desk.js';

const value = (form: HTMLFormElement, name: string): string => (form.elements.namedItem(name) as HTMLInputElement).value;

export function openView(): Child {
  const submit = el('button', { type: 'submit', class: 'primary' }, 'Open desk');
  const last = readLast();
  return el(
    'section',
    { class: 'card narrow' },
    el('h1', {}, 'Clear Share'),
    el('p', {}, 'Upload one desk as a zip file. Reading a desk usually takes one to two minutes.'),
    el(
      'form',
      {
        onsubmit: (e) => {
          e.preventDefault();
          const data = new FormData(e.target as HTMLFormElement);
          void busy(submit, async () => {
            const { id } = await api<{ id: string }>('/api/desks', 'POST', data);
            try {
              localStorage.setItem('desk', id);
            } catch {
              // Private browsing: the address still holds the desk.
            }
            location.hash = `#/d/${enc(id)}`;
          });
        },
      },
      el('label', {}, 'Desk zip', el('input', { type: 'file', name: 'desk', accept: '.zip', required: true })),
      submit,
    ),
    last ? el('p', {}, el('a', { href: `#/d/${enc(last)}` }, 'Go back to your last desk')) : null,
    el('p', {}, el('a', { href: '/proof' }, 'How accurate is it?')),
  );
}

function readLast(): string | null {
  try {
    return localStorage.getItem('desk');
  } catch {
    return null;
  }
}

export function addPaperView(s: State, query: URLSearchParams, update: Update): Child {
  const submit = el('button', { type: 'submit', class: 'primary' }, 'Add paper');
  const file = query.get('file');
  const form = el(
    'form',
    {
      onsubmit: (e) => {
        e.preventDefault();
        const data = new FormData(e.target as HTMLFormElement);
        const photo = data.get('photo') as File;
        if (!String(data.get('text')).trim() && !photo.size) return alertUser('Type the text of the paper, or choose a photo.');
        if (!photo.size) data.delete('photo');
        // Only a paper that never passed through anyone's hands counts as the office's own record.
        if (data.has('office')) data.set('given_by', `${data.get('given_by')} (sent straight to the branch)`);
        data.delete('office');
        for (const key of ['file_id', 'check_id']) if (!data.get(key)) data.delete(key);
        void busy(submit, async () => {
          update(await api<State>(`/api/desks/${enc(s.id)}/papers`, 'POST', data));
          location.hash = `#/d/${enc(s.id)}`;
        });
      },
    },
    el('label', {}, 'Who gave it', el('input', { name: 'given_by', required: true, placeholder: 'A person, or an office' })),
    el(
      'label',
      { class: 'inline' },
      el('input', { name: 'office', type: 'checkbox' }),
      ' An office sent it straight to the branch, not through anyone',
    ),
    el('label', {}, 'Received on', el('input', { name: 'received_on', type: 'date', required: true, value: new Date().toLocaleDateString('en-CA') })),
    el('label', {}, 'What kind of paper', el('input', { name: 'kind', required: true, placeholder: 'Deed copy, phone note, search letter…' })),
    el('label', {}, 'The words on it', el('textarea', { name: 'text', rows: 8 })),
    el('label', {}, 'Photo (optional)', el('input', { type: 'file', name: 'photo', accept: 'image/*' })),
    el(
      'label',
      {},
      'Which file (leave if you do not know)',
      el('select', { name: 'file_id' }, el('option', { value: '' }, 'I do not know'), s.files.map((f) => el('option', { value: f.file_id, selected: f.file_id === file }, `${f.file_id} · ${f.borrower}`))),
    ),
    el('label', {}, 'Answer to check (optional)', el('input', { name: 'check_id', value: query.get('check') ?? '' })),
    submit,
  );
  return el('section', { class: 'narrow' }, el('h1', {}, 'Add a paper'), form);
}

const changes = (list: PreviewChange[], week: PreviewWeek | null): Child => {
  const named = (w: PreviewWeek['before']) => [...w.checks.map((c) => `check ${c}`), ...w.calls.map((c) => `call ${c}`)].join(', ') || 'nothing';
  return [
    list.length ? list.map((c) => beforeAfter(c.file_id, c.before, c.after)) : el('p', { class: 'muted' }, 'No file would change.'),
    week ? el('p', {}, el('b', {}, 'Plan for the week: '), `${named(week.before)} → ${named(week.after)}`) : null,
  ];
};

function previewCard(s: State, p: Preview, update: Update): HTMLElement {
  let choice: number | null = null;
  const accept = button(
    'Accept and apply',
    async () => {
      update(await api<State>(`/api/desks/${enc(s.id)}/circulars/${enc(p.circular_id)}/accept`, 'POST', choice === null ? {} : { choice }));
      location.hash = `#/d/${enc(s.id)}`;
    },
    'primary',
  );
  accept.disabled = p.choices.length > 0;
  return el(
    'section',
    { class: `card ${p.can_apply || p.choices.length ? '' : 'warn'}` },
    el('h2', {}, 'How it was understood'),
    el('p', {}, p.understood),
    p.can_apply || p.choices.length
      ? [
          p.choices.length ? el('p', {}, el('b', {}, 'It can be read in more than one way. Choose one.')) : null,
          p.choices.map((c, i) =>
            el(
              'div',
              { class: 'row' },
              el(
                'label',
                { class: 'inline' },
                el('input', {
                  type: 'radio',
                  name: 'choice',
                  onchange: () => {
                    choice = i;
                    accept.disabled = false;
                  },
                }),
                ` ${c.label}`,
              ),
              changes(c.changes, c.week),
            ),
          ),
          p.choices.length ? null : [el('h3', {}, 'What would change'), changes(p.changes, p.week)],
          el('p', { class: 'muted small' }, 'Nothing is changed until you accept.'),
          accept,
        ]
      : [el('p', { class: 'bad' }, p.refusal ?? 'This circular cannot be applied exactly.'), el('p', {}, el('b', {}, 'Nothing was changed.'))],
  );
}

export function circularView(s: State, update: Update): Child {
  const submit = el('button', { type: 'submit', class: 'primary' }, 'Show what it would change');
  const result = el('div', { 'aria-live': 'polite' });
  const form = el(
    'form',
    {
      // An edited circular must be previewed again before it can be accepted.
      oninput: () => result.replaceChildren(),
      onsubmit: (e) => {
        e.preventDefault();
        const f = e.target as HTMLFormElement;
        const body = { from: value(f, 'from'), text: value(f, 'text') };
        result.replaceChildren();
        void busy(submit, async () => result.replaceChildren(previewCard(s, await api<Preview>(`/api/desks/${enc(s.id)}/circulars`, 'POST', body), update)));
      },
    },
    el('label', {}, 'Who sent it', el('input', { name: 'from', required: true })),
    el('label', {}, 'The circular, Bangla or English', el('textarea', { name: 'text', rows: 8, required: true })),
    submit,
  );
  return [
    el('section', { class: 'narrow' }, el('h1', {}, 'Head office circular'), form),
    el('div', { class: 'narrow' }, result),
    s.circulars.length
      ? el(
          'section',
          { class: 'card narrow' },
          el('h2', {}, 'Already applied'),
          s.circulars.map((c) => el('div', { class: 'row' }, el('b', {}, c.from ?? 'Circular'), el('p', { class: 'papertext' }, c.understood ?? c.text ?? ''))),
        )
      : null,
  ];
}
