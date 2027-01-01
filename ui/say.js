// The small bubble for things he says by himself. Plain text only.
const { invoke } = window.__TAURI__.core, b = document.getElementById('bubble');
window.__TAURI__.event.listen('say', ({ payload }) => {
  b.hidden = !payload;
  b.textContent = payload;
  if (payload) invoke('say_height', { h: b.offsetHeight + 12 });
});
