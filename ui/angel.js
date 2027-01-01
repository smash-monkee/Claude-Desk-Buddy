// The "biblically accurate angel" look: one great burning eye, six wings and two turning wheels full of eyes.
// Everything is plotted on the same art pixels as the mascot, around the spot of his body at (x, y), 18 wide and h high.
const G = { hi: '#ffd75e', lo: '#b9862b', wing: '#fbf6e9', wing2: '#dccfb4', tip: '#c9a24a', white: '#ffffff', iris: '#2b6cb0', iris2: '#63b3ed', shade: '#e6dcc6', vein: '#d98a7a', lid: '#3a2a1c' };
const FIRE = ['#fff2a8', '#ffc145', '#f2762e'];

/** An eye that looks around and blinks now and then. */
function eye(R, x, y, t, n, big) {
  x = Math.round(x); y = Math.round(y);
  const shut = (t * 0.7 + n * 1.37) % 4 > 3.8, look = Math.floor(t * 0.8 + n * 2.3) % 3 - 1;
  if (big) {
    R(G.lid, x - 2, y - 1, 5, 3); R(G.lid, x - 1, y - 2, 3, 5);
    if (!shut) { R(G.white, x - 2, y, 5, 1); R(G.white, x - 1, y - 1, 3, 3); R(G.iris, x + look, y - 1, 1, 3); R(G.lid, x + look, y, 1, 1); }
  } else if (shut) R(G.lid, x - 1, y, 3, 1);
  else { R(G.lid, x - 1, y - 1, 3, 1); R(G.white, x - 1, y, 3, 1); R(G.lid, x + look, y, 1, 1); R(G.lid, x - 1, y + 1, 3, 1); }
}

/** One wing: a raised arm with rows of feathers hanging off it. `a` is its angle in degrees, upwards positive; side is -1 or 1. */
function wing(R, x, y, side, a, len) {
  const rad = d => d * Math.PI / 180, arm = len * 0.78, at = j => {
    const k = j / arm, up = rad(a + 12 * (1 - 2 * k) + 6);
    return [x + side * Math.cos(up) * j, y - Math.sin(up) * j - Math.sin(k * Math.PI) * len * 0.06];
  };
  for (const part of [1, 0.55]) // long feathers, then a row of short ones on top
    for (let j = 0; j <= arm; j += 0.5) {
      const k = j / arm, [ax, ay] = at(j), fa = rad(a - 95 + 62 * k), n = Math.floor(j / 2.5);
      const fl = len * (0.2 + 0.24 * Math.sin(Math.PI * (0.15 + 0.68 * k))) * part;
      for (let d = 0; d <= fl; d += 0.5)
        R(part === 1 ? (d > fl - 1 ? G.tip : n % 2 ? G.wing2 : G.wing) : d > fl - 1 ? G.wing2 : G.wing, ax + side * Math.cos(fa) * d, ay - Math.sin(fa) * d, 1, 1);
    }
}

/** A wheel seen from an angle: the half behind him, or the half in front. `skip` hides what would cross his face. */
function wheel(R, cx, cy, r, tilt, roll, t, n, front, skip = () => false) {
  const c = Math.cos(roll), s = Math.sin(roll), at = a => {
    const u = Math.cos(a) * r, v = Math.sin(a) * r * Math.sin(tilt);
    return [Math.round(cx + u * c - v * s), Math.round(cy + u * s + v * c), Math.sin(a) * Math.cos(tilt)];
  };
  const mine = ([x, y, z]) => z >= 0 === front && !skip(x, y);
  for (const edge of [1, 0]) for (let a = 0; a < 6.283; a += 0.4 / r) { const p = at(a); if (mine(p)) R(edge ? G.lid : front ? G.hi : G.lo, p[0] - edge, p[1] - edge, 1 + edge * 2, 1 + edge * 2); }
  for (let i = 0; i < n; i++) {
    const p = at(i / n * 6.283 + t * 0.5);
    if (mine(p)) { R(G.lid, p[0] - 1, p[1] - 2, 3, 5); R(G.lid, p[0] - 2, p[1] - 1, 5, 3); R(G.white, p[0] - 1, p[1] - 1, 3, 3); R(G.iris, p[0], p[1], 1, 1); }
  }
}

const small = pose => ['setup', 'game', 'packup', 'watch'].includes(pose);
/** How far he floats above his normal spot. */
export const lift = (pose, t) => small(pose) ? 0 : pose === 'sleep' || pose === 'land' ? 1 : 8 + Math.round(Math.sin(t * 2));
const wheels = (R, x, y, h, pose, t, front) => {
  const cx = x + 8.5, cy = y + h / 2, r = small(pose) ? 12 : 16, v = pose === 'sleep' ? 0.3 : 1;
  const face = (px, py) => front && Math.hypot(px - x - 9, py - y - h / 2) < 9.5;
  wheel(R, cx, cy - 1, r - 1, 1.05 + Math.sin(t * 0.7 * v) * 0.2, 0.6, t * v, 5, front, face);
  wheel(R, cx, cy + 2, r, 0.42 + Math.sin(t * 0.5 * v) * 0.1, Math.sin(t * 0.6 * v) * 0.16, -t * v, 6, front, face);
};

export function behind(R, x, y, h, pose, t, raised) {
  const s = small(pose) ? 0.62 : 1, fast = pose === 'drag' || pose === 'air', asleep = pose === 'sleep';
  const f = Math.sin(t * (fast ? 18 : asleep ? 1 : 3.5)) * (fast ? 20 : asleep ? 2 : 7) + (raised ? 12 : 0), cy = y + h / 2;
  for (const side of [-1, 1]) {
    const rx = side < 0 ? x + 1 : x + 16;
    wing(R, rx, cy + 3, side, (asleep ? -8 : -28) - f * 0.6, 21 * s);
    wing(R, rx, cy, side, (asleep ? 2 : 8) + f, 25 * s);
    if (!asleep) wing(R, rx, cy - 3, side, 50 + f * 0.8, 24 * s);
    if (!small(pose)) {
      const on = (a, d, oy) => [rx + side * Math.cos(a * Math.PI / 180) * d, cy + oy - Math.sin(a * Math.PI / 180) * d];
      eye(R, ...on(4 + f, 14, 2), t, side + 3, true);
      if (!asleep) eye(R, ...on(46 + f * 0.8, 15, -1), t, side + 6, true);
    }
  }
  wheels(R, x, y, h, pose, t, false);
}

/** The great eye, with flames all around it. */
function core(R, x, y, h, pose, t, { eyes, look, talk }) {
  const cx = x + 9, cy = Math.round(y + h / 2), asleep = pose === 'sleep', r = 8;
  const shut = eyes === 'closed' || (t % 4.3 > 4.15 && eyes === 'open');
  if (!asleep) for (let i = 0; i < 16; i++) {
    const a = i / 16 * 6.283 + t * 0.25, n = (i % 2 ? 2 : 4) + (Math.floor(t * 8) * 3 + i * 5) % 3;
    for (let k = 0; k < n; k++) R(FIRE[Math.min(k >> 1, 2)], cx + Math.cos(a) * (r + k), cy + Math.sin(a) * (r + k), k < 2 ? 2 : 1, k < 2 ? 2 : 1);
  }
  const disc = (c, ox, oy, q) => { for (let j = -q; j <= q; j++) { const w = Math.round(Math.sqrt((q + 0.4) ** 2 - j * j)); R(c, cx + ox - w, cy + oy + j, w * 2 + 1, 1); } };
  disc(G.lid, 0, 0, r); disc(G.hi, 0, 0, r - 1); disc(shut ? G.tip : G.shade, 0, 0, r - 2);
  if (shut) { R(G.lid, cx - 6, cy + 1, 13, 1); for (const l of [-5, -2, 1, 4]) R(G.lid, cx + l + (l > 0), cy + 2, 1, 2); return; }
  disc(G.white, 0, -1, r - 3);
  R(G.vein, cx - 6, cy + 1, 2, 1); R(G.vein, cx + 5, cy - 1, 2, 1); R(G.vein, cx + 4, cy + 3, 1, 1);
  const ox = Math.round(look * 1.2), oy = eyes === 'up' ? -2 : 0, q = eyes === 'wide' ? 2 : talk && Math.floor(t * 6) % 2 ? 4 : 3;
  disc(G.iris, ox, oy, q); disc(G.iris2, ox, oy + 1, q - 2 || 0);
  R(G.lid, cx + ox - 1, cy + oy - (q > 2 ? 2 : 1), 2 + (q > 2), q > 2 ? 5 : 3); R(G.white, cx + ox + 1, cy + oy - 2, 1, 1);
  if (eyes === 'happy') for (let j = 3; j < r - 1; j++) { const w = Math.round(Math.sqrt((r - 1.6) ** 2 - j * j)); R(j === 3 ? G.lid : G.tip, cx - w, cy + j, w * 2 + 1, 1); }
}

export function before(R, x, y, h, pose, t, o) {
  core(R, x, y, h, pose, t, o);
  wheels(R, x, y, h, pose, t, true);
  // asleep he covers his face with two wings (Isaiah 6:2)
  if (pose === 'sleep') { wing(R, x - 1, y + 1, 1, -12, 15); wing(R, x + 18, y + 1, -1, -12, 15); }
}
