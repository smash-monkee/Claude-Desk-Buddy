import { draw } from './sprites.js';
const ctx = document.getElementById('c').getContext('2d');
const { invoke } = window.__TAURI__.core;
let now = { pose: 'idle', dir: 1, headphones: false }, since = performance.now(), timer;
function frame() {
  const t = (performance.now() - since) / 1000;
  ctx.clearRect(0, 0, 64, 44);
  draw(ctx, now, t);
  clearTimeout(timer);
  timer = setTimeout(frame, now.pose === 'sleep' ? 250 : 80);
}
function set(p) {
  if (!p) return;
  if (p.pose !== now.pose) since = performance.now();
  now = p;
  frame();
}
window.__TAURI__.event.listen('pose', e => set(e.payload));
set(await invoke('pose'));
frame();
