import { render } from './markdown.js';
import { draw } from './sprites.js';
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
  skins(false);
  add('you', s);
  text = ''; box = add('bot wait', 'Thinking…');
  setBusy(true);
  invoke('ask', { text: s, turn: ++turn });
};
q.oninput = fit;
q.onkeydown = e => { if (e.key === 'Enter' && !e.shiftKey && !e.isComposing) { e.preventDefault(); if (!busy) $('form').requestSubmit(); } };
const close = () => { halt(); skins(false); invoke('close_chat'); };
addEventListener('keydown', e => { if (e.key === 'Escape') close(); });
$('close').onclick = close;
$('new').onclick = () => { halt(); log.replaceChildren(); invoke('new_chat'); q.focus(); };

// [[open:App]], [[web:address]] and [[search:words]] are instructions to the buddy, not something to read (it may be half-streamed)
const shown = () => text.replace(/\[\[(open:|web:|search:|recap)[^\]]*(\]\]?|$)/g, '').replace(/\[(\[[a-z]*)?$/, '').trim();
const show = () => { const s = shown(); if (s) { box.className = 'bot'; render(box, s); } };

listen('opened', async () => {
  if (busy) halt();
  q.focus(); fit();
  status();
});
async function status() {
  const [m, s, look] = await invoke('match_ready');
  wear(look);
  $('recap').hidden = !m;
  $('recap').title = m ? `Go over ${m}` : '';
  $('status').textContent = $('status').title = s;
}

// The skins menu: a live preview of each look.
const SKINS = [['classic', 'Claude', 'The original'], ['angel', 'Gabriel', 'Biblically accurate angel']];
let skin = '', anim;
for (const [id, name, about] of SKINS) {
  const b = document.createElement('button'), c = document.createElement('canvas'), s = document.createElement('small');
  c.width = 64; c.height = 44; s.textContent = about; b.type = 'button'; b.dataset.id = id;
  b.append(c, name, s);
  b.onclick = async () => { await invoke('set_look', { look: id }); status(); };
  $('skins').append(b);
}
function wear(look) {
  if (look === skin) return;
  skin = look;
  const name = (SKINS.find(s => s[0] === look) ?? SKINS[0])[1];
  $('name').textContent = name;
  q.placeholder = `Ask ${name} anything`;
  for (const b of $('skins').children) b.setAttribute('aria-pressed', b.dataset.id === look);
}
function skins(open) {
  $('skins').hidden = !open;
  $('skin').setAttribute('aria-expanded', open);
  clearInterval(anim);
  const t0 = performance.now(), paint = () => {
    for (const b of $('skins').children) {
      const g = b.firstChild.getContext('2d');
      g.clearRect(0, 0, 64, 44);
      draw(g, { pose: 'idle', look: b.dataset.id }, (performance.now() - t0) / 1000);
    }
  };
  if (open) { paint(); anim = setInterval(paint, 80); }
}
$('skin').onclick = () => skins($('skins').hidden);

setInterval(() => { if (!document.hidden) status(); }, 2000);
$('recap').onclick = () => { if (!busy) { q.value = 'Give me a recap of my match and tips to get better.'; $('form').requestSubmit(); } };
listen('answer', ({ payload: p }) => {
  if (p.turn !== turn) return;
  const stick = log.scrollHeight - log.scrollTop - log.clientHeight < 30;
  if (p.kind === 'text') { text += p.text; show(); }
  else if (p.kind === 'status') { text = ''; box.className = 'bot wait'; box.textContent = p.text; }
  else if (p.kind === 'app') { if (!shown()) box.remove(); add('app', p.text); }
  else {
    if (p.kind === 'error') { if (!shown()) box.remove(); add('err', p.text); }
    setBusy(false);
  }
  if (stick) log.scrollTop = log.scrollHeight;
});
