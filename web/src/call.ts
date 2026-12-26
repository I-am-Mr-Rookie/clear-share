// The person on the phone sees only the talk: no desk, no file, no loan.

import { api, enc, type Call } from './api.js';
import { busy, el } from './dom.js';

export function callView(callId: string): HTMLElement {
  document.documentElement.lang = 'bn';
  document.title = 'ব্যাংক থেকে কথা';
  const log = el('div', { class: 'chat', 'aria-live': 'polite' });
  let drawnMessages = 0;
  const input = el('textarea', { rows: 2, required: true, placeholder: 'এখানে লিখুন', 'aria-label': 'আপনার উত্তর' });
  const send = el('button', { type: 'submit', class: 'primary' }, 'পাঠান');
  const form = el('form', { class: 'reply', hidden: true }, input, send);
  const ended = el('p', { hidden: true }, 'কথা শেষ হয়েছে। ধন্যবাদ।');
  const retry = el('button', { type: 'button', hidden: true, onclick: () => void load() }, 'আবার চেষ্টা করুন');

  const draw = (call: Call) => {
    log.replaceChildren(...call.messages.map((m, i) => el('p', { class: `${m.from === 'bank' ? 'bubble' : 'bubble mine'}${i >= drawnMessages ? ' new' : ''}` }, m.text)));
    drawnMessages = call.messages.length;
    form.hidden = call.ended;
    ended.hidden = !call.ended;
    log.lastElementChild?.scrollIntoView({ block: 'nearest' });
  };
  const load = () => {
    retry.hidden = true;
    return busy(null, async () => {
      try {
        draw(await api<Call>(`/api/calls/${enc(callId)}`));
      } catch (e) {
        retry.hidden = false;
        throw e;
      }
    });
  };

  form.addEventListener('submit', (e) => {
    e.preventDefault();
    const text = input.value.trim();
    if (!text || send.disabled) return;
    // The words stay in the box until the server has them.
    input.readOnly = true;
    void busy(send, async () => {
      draw(await api<Call>(`/api/calls/${enc(callId)}/reply`, 'POST', { text }));
      input.value = '';
    }).then(() => (input.readOnly = false));
  });
  input.addEventListener('keydown', (e) => {
    if (e.key === 'Enter' && !e.shiftKey && !e.isComposing) {
      e.preventDefault();
      form.requestSubmit();
    }
  });
  void load();
  return el('section', { class: 'card narrow' }, el('h1', {}, 'ব্যাংক থেকে বলছি'), log, ended, retry, form);
}
