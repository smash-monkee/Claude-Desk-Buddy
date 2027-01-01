import { render } from './markdown.js';
const { invoke } = window.__TAURI__.core, { listen } = window.__TAURI__.event;
const $ = id => document.getElementById(id), log = $('log'), q = $('q'), send = $('send');
let turn = 0, box = null, text = '', busy = false;

const fit = () => { q.style.height = 'auto'; q.style.height = Math.min(q.scrollHeight + 2, 110) + 'px'; };
new ResizeObserver(() => invoke('chat_height', { h: $('bubble').offsetHeight + 12 })).observe($('bubble'));
const add = (cls, s) => { const d = document.createElement('div'); d.className = cls; d.textContent = s; log.append(d); log.scrollTop = log.scrollHeight; return d; };
const setBusy = b => { busy = b; send.textContent = b ? 'Stop' : 'Ask'; };
function halt() { turn++; if (busy && !text) box?.remove(); setBusy(false); }

$('form').onsubmit = e => {
  e.preventDefault();
  if (busy) { halt(); invoke('stop'); return; }
  const s = q.value.trim();
  if (!s) return;
  q.value = ''; fit();
  add('you', s);
  text = ''; box = add('bot wait', 'Thinking…');
  setBusy(true);
  invoke('ask', { text: s, turn: ++turn });
};
q.oninput = fit;
q.onkeydown = e => { if (e.key === 'Enter' && !e.shiftKey && !e.isComposing) { e.preventDefault(); if (!busy) $('form').requestSubmit(); } };
const close = () => { halt(); invoke('close_chat'); };
addEventListener('keydown', e => { if (e.key === 'Escape') close(); });
$('close').onclick = close;
$('new').onclick = () => { halt(); log.replaceChildren(); invoke('new_chat'); q.focus(); };

// [[open:App]] is an instruction to the buddy, not something to read (it may be half-streamed)
const shown = () => text.replace(/\[\[open:[^\]]*(\]\]?|$)/g, '').replace(/\[(\[(o(p(en?)?)?)?)?$/, '').trim();
const show = () => { const s = shown(); if (s) { box.className = 'bot'; render(box, s); } };

listen('opened', () => { if (busy) halt(); q.focus(); fit(); });
listen('answer', ({ payload: p }) => {
  if (p.turn !== turn) return;
  const stick = log.scrollHeight - log.scrollTop - log.clientHeight < 30;
  if (p.kind === 'text') { text += p.text; show(); }
  else if (p.kind === 'app') { if (!shown()) box.remove(); add('app', p.text); }
  else {
    if (p.kind === 'error') { if (!shown()) box.remove(); add('err', p.text); }
    setBusy(false);
  }
  if (stick) log.scrollTop = log.scrollHeight;
});
