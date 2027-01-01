// Small markdown renderer. Builds text nodes only, so an answer can never inject HTML.
function inline(el, s) {
  for (const part of s.split(/(`[^`]+`|\*\*[^*]+\*\*|\*[^*\s][^*]*\*)/)) {
    if (!part) continue;
    const m = part.length > 2 && (part[0] === '`' ? ['code', 1] : part.startsWith('**') ? ['strong', 2] : part[0] === '*' && part.endsWith('*') ? ['em', 1] : null);
    if (!m) { el.append(part); continue; }
    const n = document.createElement(m[0]);
    n.textContent = part.slice(m[1], -m[1]);
    el.append(n);
  }
}
export function render(el, text) {
  el.replaceChildren();
  let list = null, para = null, code = null;
  for (const line of text.split('\n')) {
    if (/^\s*```/.test(line)) {
      if (code) code = null;
      else { const p = document.createElement('pre'); code = document.createElement('code'); p.append(code); el.append(p); }
      list = para = null; continue;
    }
    if (code) { code.append(line + '\n'); continue; }
    const li = line.match(/^\s*(?:[-*]|(\d+)[.)])\s+(.*)/), h = line.match(/^#{1,6}\s+(.*)/);
    if (li) {
      const tag = li[1] ? 'ol' : 'ul';
      if (!list || list.localName !== tag) { list = document.createElement(tag); if (li[1]) list.start = +li[1]; el.append(list); }
      const n = document.createElement('li'); inline(n, li[2]); list.append(n); para = null;
    } else if (!line.trim()) { para = null; }
    else if (h) { const p = document.createElement('p'), b = document.createElement('strong'); inline(b, h[1]); p.append(b); el.append(p); list = para = null; }
    else { if (para) para.append(document.createElement('br')); else { para = document.createElement('p'); el.append(para); list = null; } inline(para, line); }
  }
}
