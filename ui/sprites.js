// The mascot, drawn on a 64x44 grid of art pixels. Feet touch the bottom edge, centred on x = 32.
import { behind, before, lift } from './angel.js';
const C = { body: '#d97757', dark: '#b85c3f', eye: '#1f1410', cup: '#2f3542', cupHi: '#6c7689', wood: '#9a6a42', woodDark: '#74492b',
  metal: '#3a3f4b', metalHi: '#5a6272', chair: '#2b2f3a', note: '#8ab4f8', z: '#9fb3d9', white: '#f4f0e8' };
const SCREEN = ['#5ad1ff', '#7cf29a', '#ffd166', '#ff6b6b', '#b48cff'];
const LED = ['#ff4d6d', '#ffb84d', '#5dff9b', '#4dc3ff', '#b36bff'];

export function draw(ctx, { pose, dir = 1, headphones = false, badge = false, talk = false, look: style = '' }, t) {
  const angel = style === 'angel', up = angel ? lift(pose, t) : 0;
  const R = (c, x, y, w, h) => { ctx.fillStyle = c; ctx.fillRect(Math.round(x), Math.round(y), w, h); };
  const f = n => Math.floor(t * n);                    // frame counter at n fps
  const blink = t % 3.7 > 3.55;

  /* x, y: top-left of the 18x11 body. o: leg lifts, arm heights (0 = resting, negative = raised), eyes, look */
  const mascot = (x, y, o = {}) => {
    const { legs = [0, 0, 0, 0], legLen = 4, armL = 0, armR = 0, eyes = 'open', look = 0, h = 11, cans = headphones } = o;
    if (angel) {
      behind(R, x, y, h, pose, t, Math.min(armL, armR) < -1);
      before(R, x, y, h, pose, t, { eyes, look, talk: talk || pose === 'talk' });
      if (cans) phones(x, y);
      return;
    }
    [1, 5, 11, 15].forEach((lx, i) => { const l = legLen - legs[i]; if (l > 0) R(C.dark, x + lx, y + h, 2, l); });
    R(C.body, x - 3, y + 5 + armL, 3, 3);
    R(C.body, x + 18, y + 5 + armR, 3, 3);
    R(C.body, x, y, 18, h);
    const ex = [x + 4 + look, x + 12 + look], ey = y + 3;
    for (const e of ex) {
      if (eyes === 'closed' || (blink && eyes === 'open')) R(C.eye, e, ey + 2, 2, 1);
      else if (eyes === 'happy') { R(C.eye, e, ey, 2, 1); R(C.eye, e - 1, ey + 1, 1, 1); R(C.eye, e + 2, ey + 1, 1, 1); }
      else if (eyes === 'up') R(C.eye, e, ey - 1, 2, 3);
      else if (eyes === 'wide') R(C.eye, e, ey - 1, 2, 4);
      else R(C.eye, e, ey, 2, 3);
    }
    if (cans) phones(x, y);
  };
  const phones = (x, y) => {
    R(C.cup, x + 1, y - 2, 16, 1); R(C.cup, x - 1, y - 1, 3, 1); R(C.cup, x + 16, y - 1, 3, 1);
    R(C.cup, x - 2, y, 2, 2); R(C.cup, x + 18, y, 2, 2);
    R(C.cup, x - 3, y + 1, 3, 5); R(C.cup, x + 18, y + 1, 3, 5);
    R(C.cupHi, x - 3, y + 2, 1, 3); R(C.cupHi, x + 20, y + 2, 1, 3);
  };
  const note = (x, y, c) => { R(c, x + 2, y, 1, 4); R(c, x + 3, y, 2, 1); R(c, x + 4, y + 1, 1, 1); R(c, x, y + 3, 3, 2); };
  const zed = (x, y, n) => { R(C.z, x, y, n, 1); for (let i = 1; i < n - 1; i++) R(C.z, x + n - 1 - i, y + i, 1, 1); R(C.z, x, y + n - 1, n, 1); };

  const X = 23, Y = 29 - up;                                // standing
  const sitY = Y + 3;                                  // sitting: legs mostly tucked in

  if (badge) { // he has something to tell: a match recap
    const bx = pose === 'game' ? 14 : 29, by = (pose === 'game' ? 4 : angel ? 1 : 11) + f(2) % 2;
    R(C.white, bx, by, 7, 8); R(C.white, bx + 2, by + 8, 3, 1); R(C.white, bx + 3, by + 9, 1, 1); R('#c2452d', bx + 3, by + 1, 1, 4); R('#c2452d', bx + 3, by + 6, 1, 1);
  }

  switch (pose) {
    case 'walk': case 'run': {
      const k = f(pose === 'run' ? 12 : 7) % 4, up = pose === 'run' ? 3 : 2;
      const legs = [[up, 0, up, 0], [0, 0, 0, 0], [0, up, 0, up], [0, 0, 0, 0]][k];
      const a = [1, 0, -1, 0][k];
      mascot(X, Y - (k % 2), { legs, legLen: 4 + (k % 2), look: dir * 2, armL: a, armR: -a });
      break;
    }
    case 'air': mascot(X, Y - 1, { legLen: 3, legs: [0, 1, 1, 0], armL: -4, armR: -4, eyes: 'wide', look: dir }); break;
    case 'land': mascot(X, Y + 4, { h: 9, legLen: 2, armL: 1, armR: 1, eyes: 'closed' }); break;
    case 'drag': {
      const k = f(8) % 2;
      mascot(X, Y - 1, { legLen: 5, legs: k ? [1, 0, 1, 0] : [0, 1, 0, 1], armL: -4 + k, armR: -3 - k, eyes: 'wide' });
      break;
    }
    case 'sit': mascot(X, sitY, { legLen: 1, armL: 2, armR: 2, look: [0, 0, 2, 0, -2][f(0.6) % 5] }); break;
    case 'sleep': {
      const b = f(1) % 2;
      mascot(X, Y + 4 + b, { h: 11 - b, legLen: 0, armL: 3, armR: 3, eyes: 'closed' });
      const k = (t * 0.5) % 1;
      zed(43 + k * 2, Y - k * 6, 3); if (k > 0.3) zed(50, Y - 8 - k * 8, 4);
      break;
    }
    case 'attend': mascot(X, Y, { eyes: 'up', armR: f(4) % 2 && t < 1.2 ? -5 : t < 1.2 ? -3 : 0 }); break;
    case 'think': {
      mascot(X, Y, { eyes: 'up', look: 1, armR: -2 });
      for (let i = 0; i < 3; i++) R(C.white, 27 + i * 4, (angel ? 4 : 23) - (f(5) % 3 === i ? 2 : 0), 2, 2);
      break;
    }
    case 'talk': {
      const k = f(6) % 4;
      mascot(X, Y - (k === 1 ? 1 : 0), { legLen: k === 1 ? 5 : 4, armL: k > 1 ? -2 : 0, armR: k < 2 ? -2 : 0 });
      if (!angel) if (k % 2) R(C.eye, X + 7, Y + 7, 4, 2); else R(C.eye, X + 7, Y + 7, 4, 1);
      break;
    }
    case 'puton': case 'takeoff': {
      // headphones travel between the side and his head
      let k = Math.min(t / 1.0, 1); if (pose === 'takeoff') k = 1 - k;
      mascot(X, sitY, { legLen: 1, armL: -3, armR: -3, eyes: k > 0.8 ? 'happy' : 'up', cans: false });
      phones(X, sitY - Math.round((1 - k) * 12));
      break;
    }
    case 'listen': {
      const k = f(4) % 4, bob = k === 1 || k === 2 ? 1 : 0;
      mascot(X, sitY + bob, { h: 11 - bob, legLen: 1, eyes: 'happy', armL: bob ? 1 : 2, armR: bob ? 2 : 1, look: k < 2 ? 0 : 1, cans: true });
      for (let i = 0; i < 2; i++) {
        const p = (t * 0.45 + i * 0.5) % 1;
        if (p < 0.85) note(i ? 48 + Math.sin(p * 9) * 2 : 12 + Math.sin(p * 9) * 2, Y + 1 - p * 20, i ? C.note : '#f2b8d0');
      }
      break;
    }
    case 'watch': {
      // on a beanbag with popcorn, looking over at the game; the red dot means he is taking screenshots
      R('#4a5578', 14, 36, 32, 8); R('#4a5578', 17, 33, 26, 3); R('#5d6a94', 17, 34, 24, 1); R('#3c4664', 14, 42, 32, 2);
      const bite = f(3) % 9, jump = t % 19 > 18 ? -(f(8) % 2) * 2 : 0;
      mascot(X - 1, 25 + jump, { legLen: 2, look: -2, eyes: jump ? 'wide' : 'open', armL: 1, armR: bite === 7 ? -2 : bite === 8 ? -1 : 2 });
      if (talk && !angel) R(C.eye, X + 6, 32 + jump, 4, 1 + f(6) % 2);
      R(C.white, 41, 31, 8, 7); for (const s of [42, 45, 48]) R('#d8402f', s, 31, 1, 7);
      for (const [px, py] of [[41, 30], [43, 29], [45, 30], [47, 29], [44, 30], [48, 30]]) R('#ffe08a', px, py, 1, 1);
      if (bite === 7) R('#ffe08a', 42, 26, 1, 1);
      if (f(1.5) % 2) R('#ff3b3b', 57, 12, 3, 3); R('#ff3b3b', 58, 13, 1, 1);
      break;
    }
    case 'setup': case 'game': case 'packup': {
      // the desk slides up out of the floor, and back down when he is done
      const k = pose === 'setup' ? Math.min(t / 0.8, 1) : pose === 'packup' ? Math.max(1 - t / 0.8, 0) : 1;
      const d = Math.round((1 - k) * 30), on = pose === 'game';
      const act = f(1 / 7) % 5, mood = on && t % 7 < 1.3 ? (act === 2 ? 'cheer' : act === 4 ? 'rage' : '') : '';
      const glow = SCREEN[f(5) % 7 % 5];
      // chair
      R(C.chair, 3, 20 + d, 4, 17); R('#e0453a', 4, 22 + d, 1, 12); R(C.chair, 4, 35 + d, 20, 3);
      R(C.metal, 13, 38 + d, 2, 4); R(C.metal, 8, 42 + d, 12, 2);
      const hop = mood === 'cheer' ? -(f(8) % 2) * 2 : 0, shake = mood === 'rage' ? f(14) % 2 : 0;
      const seat = Math.round(24 * k + 29 * (1 - k)), sx = Math.round(9 * k + X * (1 - k));
      mascot(sx + shake, seat + hop, { legLen: k > 0.5 ? 2 : 4, look: 2, eyes: mood === 'cheer' ? 'happy' : mood === 'rage' ? 'wide' : 'open',
        armL: mood ? -4 : 1, armR: mood ? -4 : on ? f(9) % 2 : 0 });
      if (on && !mood && !angel) R(C.body, 30, 29 + f(9) % 2, 4, 2);    // arm reaching for the keyboard
      // desk
      R(C.wood, 29, 32 + d, 33, 2); R(C.woodDark, 29, 34 + d, 33, 1); R(C.woodDark, 31, 35 + d, 2, 9); R(C.woodDark, 59, 35 + d, 2, 9);
      // keyboard and mouse
      R(C.metal, 32, 31 + d, 9, 1); if (on) R(LED[f(6) % 5], 33 + f(10) % 7, 31 + d, 1, 1); R(C.metalHi, 43 + (on ? f(5) % 2 : 0), 31 + d, 2, 1);
      // monitor, turned so a slice of the screen shows
      R(C.metal, 54, 29 + d, 3, 3); R(C.metal, 51, 31 + d, 8, 1); R(C.metal, 47, 15 + d, 11, 14);
      R(on ? '#14202e' : '#0c0f14', 48, 16 + d, 8, 12);
      if (on) {
        R(glow, 48, 24 + d, 8, 4); R(SCREEN[(f(3) + 2) % 5], 49 + f(6) % 5, 18 + f(4) % 4 + d, 2, 2);
        R(C.white, 52, 21 + d, 1, 1); R(SCREEN[3], 48, 16 + d, 3 + f(2) % 4, 1);
      }
      // PC with lights
      R(C.chair, 46, 36 + d, 11, 8); R(C.metalHi, 46, 36 + d, 11, 1);
      R(LED[f(3) % 5], 48, 38 + d, 3, 3); R(LED[(f(3) + 2) % 5], 52, 38 + d, 3, 3); R(C.chair, 49, 39 + d, 1, 1); R(C.chair, 53, 39 + d, 1, 1);
      if (mood === 'rage') { R('#ff4d4d', 13, 17, 1, 3); R('#ff4d4d', 17, 15, 1, 4); R('#ff4d4d', 21, 17, 1, 3); }
      if (mood === 'cheer') for (let i = 0; i < 5; i++) R(LED[i], 8 + i * 5, 12 + (f(10) + i * 3) % 9, 1, 1);
      break;
    }
    default: {
      const b = f(1.2) % 2;
      mascot(X, Y + b, { h: 11, legLen: 4 - b, look: t % 6 > 4.5 ? dir * 2 : 0 });
    }
  }
}
