//! What the buddy does and where he stands. No OS calls, so it can be unit tested.
//! Coordinates are physical pixels; (x, y) is the point between his feet.

#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct Rect { pub l: i32, pub t: i32, pub r: i32, pub b: i32 }

#[derive(Clone, Debug, PartialEq)]
pub struct Monitor { pub r: Rect, pub scale: f64, pub primary: bool }

#[derive(Clone, Debug, PartialEq)]
pub struct Win { pub id: isize, pub r: Rect }

#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub enum Chat { #[default] Closed, Open, Thinking, Talking }

/// Everything the brain can see. `wins` is ordered front to back.
#[derive(Clone, Debug, Default)]
pub struct Env { pub mons: Vec<Monitor>, pub wins: Vec<Win>, pub music: bool, pub game: bool, pub chat: Chat }

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum On { Floor, Win(isize, f64) }

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum S {
    Idle, Walk { to: f64, run: bool }, Sit, Sleep,
    Jump { x0: f64, y0: f64, x1: f64, y1: f64, on: On }, Fall { v: f64 }, Land,
    Drag, PutOn, TakeOff, Listen, SetUp, Gaming, PackUp,
}

pub struct Rng(pub u64);
impl Rng {
    pub fn f(&mut self) -> f64 {
        self.0 ^= self.0 << 13; self.0 ^= self.0 >> 7; self.0 ^= self.0 << 17;
        (self.0 >> 11) as f64 / (1u64 << 53) as f64
    }
    pub fn range(&mut self, a: f64, b: f64) -> f64 { a + (b - a) * self.f() }
}

pub struct Brain {
    pub x: f64, pub y: f64, pub dir: i32, pub s: S, pub on: On, pub headphones: bool,
    pub size: f64,
    t: f64, dur: f64, music_on: f64, music_off: f64, music_delay: f64, rng: Rng,
}

fn hypot(a: f64, b: f64) -> f64 { (a * a + b * b).sqrt() }

impl Brain {
    pub fn new(x: f64, y: f64, size: f64, seed: u64) -> Self {
        let mut rng = Rng(seed | 1);
        let music_delay = rng.range(5.0, 30.0);
        Brain { x, y, dir: 1, s: S::Fall { v: 0.0 }, on: On::Floor, headphones: false, size,
            t: 0.0, dur: 0.0, music_on: 0.0, music_off: 99.0, music_delay, rng }
    }

    fn set(&mut self, s: S, dur: f64) { self.s = s; self.t = 0.0; self.dur = dur; }

    pub fn mon<'a>(&self, env: &'a Env) -> Option<&'a Monitor> { mon_at(env, self.x, self.y) }

    /// Screen pixels per art pixel.
    pub fn px(&self, env: &Env) -> f64 { self.size * self.mon(env).map_or(1.0, |m| m.scale) }

    fn half(&self, env: &Env) -> f64 { 12.0 * self.px(env) }

    pub fn grab(&mut self) { self.set(S::Drag, 0.0); }
    pub fn release(&mut self) { if self.s == S::Drag { self.set(S::Fall { v: 0.0 }, 0.0); } }

    pub fn moving(&self) -> bool {
        matches!(self.s, S::Walk { .. } | S::Jump { .. } | S::Fall { .. } | S::Drag) || matches!(self.on, On::Win(..))
    }

    pub fn pose(&self, env: &Env) -> &'static str {
        match self.s {
            S::Drag => "drag", S::Jump { .. } | S::Fall { .. } => "air", S::Land => "land",
            S::SetUp => "setup", S::Gaming => "game", S::PackUp => "packup",
            _ if env.chat == Chat::Thinking => "think",
            _ if env.chat == Chat::Talking => "talk",
            _ if env.chat == Chat::Open => "attend",
            S::Idle => "idle", S::Walk { run: false, .. } => "walk", S::Walk { .. } => "run",
            S::Sit => "sit", S::Sleep => "sleep", S::PutOn => "puton", S::TakeOff => "takeoff", S::Listen => "listen",
        }
    }

    fn jump(&mut self, x1: f64, y1: f64, on: On) {
        if (x1 - self.x).abs() > 1.0 { self.dir = if x1 > self.x { 1 } else { -1 }; }
        let d = hypot(x1 - self.x, y1 - self.y);
        self.set(S::Jump { x0: self.x, y0: self.y, x1, y1, on }, (0.45 + d / 1800.0).min(1.1));
    }

    pub fn step(&mut self, dt: f64, env: &Env) {
        if env.mons.is_empty() { return; }
        self.t += dt;
        if env.music { self.music_on += dt; self.music_off = 0.0 } else { self.music_off += dt; self.music_on = 0.0 }

        match self.s {
            S::Drag => return,
            S::Jump { x0, y0, x1, y1, on } => {
                let k = (self.t / self.dur).min(1.0);
                let h = 18.0 * self.px(env) + (y0 - y1).max(0.0) * 0.15;
                self.x = x0 + (x1 - x0) * k;
                self.y = y0 + (y1 - y0) * k - 4.0 * h * k * (1.0 - k);
                if k >= 1.0 {
                    self.on = on;
                    // the window may have moved or closed while he was in the air
                    let ok = match on {
                        On::Floor => true,
                        On::Win(id, _) => match env.wins.iter().find(|w| w.id == id) {
                            Some(w) if (w.r.t as f64 - self.y).abs() < 40.0 => {
                                self.on = On::Win(id, self.x - w.r.l as f64);
                                true
                            }
                            _ => false,
                        },
                    };
                    if ok { self.set(S::Land, 0.22) } else { self.set(S::Fall { v: 0.0 }, 0.0) }
                }
                return;
            }
            S::Fall { v } => {
                self.clamp(env);
                let v = (v + 2600.0 * dt).min(2400.0);
                let (y0, y1) = (self.y, self.y + v * dt);
                let floor = self.mon(env).unwrap().r.b as f64;
                let hit = surfaces(env, self.half(env)).into_iter()
                    .filter(|s| self.x >= s.l && self.x <= s.r && s.y >= y0 - 1.0 && s.y <= y1)
                    .min_by(|a, b| a.y.total_cmp(&b.y));
                if let Some(s) = hit {
                    self.y = s.y;
                    self.on = On::Win(s.id, self.x - s.win_l);
                    self.set(S::Land, 0.22);
                } else if y1 >= floor {
                    self.y = floor;
                    self.on = On::Floor;
                    self.set(S::Land, 0.22);
                } else {
                    self.y = y1;
                    self.s = S::Fall { v };
                }
                return;
            }
            _ => {}
        }

        // Is there still something under his feet?
        match self.on {
            On::Win(id, rel) => match env.wins.iter().find(|w| w.id == id) {
                Some(w) if supported(env, id, w.r.l as f64 + rel, self.half(env)) => {
                    let nx = w.r.l as f64 + rel;
                    if let S::Walk { to, .. } = &mut self.s { *to += nx - self.x; }
                    self.x = nx;
                    self.y = w.r.t as f64;
                }
                _ => { self.on = On::Floor; self.set(S::Fall { v: 0.0 }, 0.0); return; }
            },
            On::Floor => {
                self.clamp(env);
                let f = self.mon(env).unwrap().r.b as f64;
                if self.y < f - 2.0 { self.set(S::Fall { v: 0.0 }, 0.0); return; }
                self.y = f;
            }
        }

        if self.s == S::Land { if self.t >= self.dur { self.idle(); } return; }
        let at_desk = matches!(self.s, S::SetUp | S::Gaming | S::PackUp);

        if env.chat != Chat::Closed && !at_desk {
            if self.s != S::Idle { self.idle(); }
            return;
        }

        if env.game {
            match self.s {
                S::SetUp if self.t >= self.dur => self.set(S::Gaming, 0.0),
                S::SetUp | S::Gaming => {}
                S::PackUp => self.set(S::SetUp, 1.2),
                _ => self.travel_to_desk(dt, env),
            }
            if matches!(self.s, S::SetUp | S::Gaming) { self.headphones = env.music; }
            return;
        }
        match self.s {
            S::SetUp | S::Gaming => { self.set(S::PackUp, 1.0); return; }
            S::PackUp => { if self.t >= self.dur { self.idle(); } return; }
            _ => {}
        }

        match self.s {
            S::PutOn => { if self.t >= self.dur { self.headphones = true; self.listen(); } return; }
            S::TakeOff => { if self.t >= self.dur { self.headphones = false; self.idle(); } return; }
            _ => {}
        }
        if self.headphones && self.music_off > 10.0 {
            self.music_delay = self.rng.range(5.0, 30.0);
            self.set(S::TakeOff, 1.0);
            return;
        }
        if !self.headphones && self.music_on > self.music_delay { self.set(S::PutOn, 1.4); return; }

        match self.s {
            S::Walk { to, run } => {
                if self.walk(to, if run { 260.0 } else { 90.0 }, dt, env) { self.idle(); }
            }
            _ if self.t >= self.dur => self.decide(env),
            _ => {}
        }
    }

    fn idle(&mut self) { let d = self.rng.range(1.5, 5.0); self.set(S::Idle, d); }
    fn listen(&mut self) { let d = self.rng.range(30.0, 120.0); self.set(S::Listen, d); }

    /// Moves towards `to`; true once there.
    fn walk(&mut self, to: f64, speed: f64, dt: f64, env: &Env) -> bool {
        let d = to - self.x;
        let step = speed * self.px(env) / 4.0 * dt;
        if d.abs() <= step.max(1.0) { self.shift(d); return true; }
        self.dir = if d > 0.0 { 1 } else { -1 };
        self.shift(step * d.signum());
        false
    }

    fn shift(&mut self, dx: f64) {
        self.x += dx;
        if let On::Win(_, rel) = &mut self.on { *rel += dx; }
    }

    fn decide(&mut self, env: &Env) {
        let r = self.rng.f();
        if !matches!(self.s, S::Idle) { self.idle(); return; }
        if self.headphones && r < 0.45 { self.listen(); return; }
        if r < 0.58 {
            let (l, rr) = self.span(env);
            let reach = 160.0 * self.px(env);
            let to = self.rng.range((self.x - reach).max(l), (self.x + reach).min(rr).max(l + 1.0));
            self.set(S::Walk { to, run: false }, 0.0);
        } else if r < 0.78 { self.hop(env) }
        else if r < 0.92 { let d = self.rng.range(6.0, 20.0); self.set(S::Sit, d) }
        else if !self.headphones { let d = self.rng.range(20.0, 60.0); self.set(S::Sleep, d) }
        else { self.idle() }
    }

    /// Left and right limits of whatever he is standing on.
    fn span(&self, env: &Env) -> (f64, f64) {
        let h = self.half(env);
        if let On::Win(id, _) = self.on {
            if let Some(s) = surfaces(env, h).into_iter().find(|s| s.id == id && self.x >= s.l && self.x <= s.r) {
                return (s.l, s.r);
            }
        }
        let m = self.mon(env).unwrap().r;
        (m.l as f64 + h, m.r as f64 - h)
    }

    /// Jump to a window top, back to the floor, or to the next monitor.
    fn hop(&mut self, env: &Env) {
        let h = self.half(env);
        let here = match self.on { On::Win(id, _) => id, _ => 0 };
        let mut to: Vec<(f64, f64, On)> = vec![];
        for s in surfaces(env, h).iter().filter(|s| s.id != here) {
            let x = self.x.clamp(s.l, s.r);
            let x = (x + self.rng.range(-150.0, 150.0)).clamp(s.l, s.r);
            if hypot(x - self.x, s.y - self.y) < 1300.0 { to.push((x, s.y, On::Win(s.id, x - s.win_l))); }
        }
        for m in &env.mons {
            let (l, r) = (m.r.l as f64 + h, m.r.r as f64 - h);
            let same = self.mon(env) == Some(m);
            if same && self.on == On::Floor { continue; }
            let x = self.x.clamp(l, r);
            if same || (x - self.x).abs() < 700.0 { to.push((x, m.r.b as f64, On::Floor)); }
        }
        if to.is_empty() { self.idle(); return; }
        let i = (self.rng.f() * to.len() as f64) as usize;
        let (x, y, on) = to[i.min(to.len() - 1)];
        self.jump(x, y, on);
    }

    fn travel_to_desk(&mut self, dt: f64, env: &Env) {
        let Some(m) = desk_monitor(env) else { return };
        let cur = self.mon(env).unwrap();
        let h = self.half(env);
        if let On::Win(..) = self.on { let (x, y) = (self.x, cur.r.b as f64); self.jump(x, y, On::Floor); return; }
        let px = self.size * m.scale;
        let gx = if m.primary { m.r.r as f64 - 34.0 * px } else { m.r.l as f64 + 36.0 * px };
        let (to, land) = if cur == m { (gx, None) }
            else if m.r.l >= cur.r.r { (cur.r.r as f64 - h, Some(m.r.l as f64 + 12.0 * px)) }
            else if m.r.r <= cur.r.l { (cur.r.l as f64 + h, Some(m.r.r as f64 - 12.0 * px)) }
            else { (self.x, Some(gx)) };
        if !matches!(self.s, S::Walk { run: true, .. }) { self.set(S::Walk { to, run: true }, 0.0); }
        if self.walk(to, 260.0, dt, env) {
            match land {
                Some(x) => self.jump(x, m.r.b as f64, On::Floor),
                None => { self.dir = 1; self.set(S::SetUp, 1.2) }
            }
        }
    }

    /// Keep him on a real monitor (one may have been unplugged, or he was dragged off).
    fn clamp(&mut self, env: &Env) {
        let m = self.mon(env).unwrap().r;
        let h = self.half(env);
        self.x = self.x.clamp(m.l as f64 + h, m.r as f64 - h);
        self.y = self.y.clamp(m.t as f64, m.b as f64);
    }
}

/// The side monitor if there is one (portrait preferred), so he never covers the game.
pub fn desk_monitor(env: &Env) -> Option<&Monitor> {
    let side = || env.mons.iter().filter(|m| !m.primary);
    side().find(|m| m.r.b - m.r.t > m.r.r - m.r.l).or_else(|| side().next()).or_else(|| env.mons.first())
}

/// Monitor containing the point, otherwise the closest one.
pub fn mon_at(env: &Env, x: f64, y: f64) -> Option<&Monitor> {
    let d = |m: &Monitor| {
        let dx = (m.r.l as f64 - x).max(x - m.r.r as f64 + 1.0).max(0.0);
        let dy = (m.r.t as f64 - y).max(y - m.r.b as f64).max(0.0);
        hypot(dx, dy)
    };
    env.mons.iter().min_by(|a, b| d(a).total_cmp(&d(b)))
}

#[derive(Debug, Clone, PartialEq)]
pub struct Surface { pub id: isize, pub win_l: f64, pub y: f64, pub l: f64, pub r: f64 }

/// Parts of window top edges that are visible and wide enough to stand on.
pub fn surfaces(env: &Env, half: f64) -> Vec<Surface> {
    let mut out = vec![];
    for (i, w) in env.wins.iter().enumerate() {
        for m in &env.mons {
            // needs headroom, and must not sit right on the floor
            if (w.r.t as f64) < m.r.t as f64 + half * 1.6 || w.r.t as f64 > m.r.b as f64 - half { continue; }
            let mut parts = vec![(w.r.l.max(m.r.l) as f64, w.r.r.min(m.r.r) as f64)];
            for f in &env.wins[..i] {
                if f.r.t > w.r.t || f.r.b <= w.r.t { continue; }
                let (fl, fr) = (f.r.l as f64, f.r.r as f64);
                parts = parts.into_iter().flat_map(|(l, r)| [(l, r.min(fl)), (l.max(fr), r)]).filter(|(l, r)| r > l).collect();
            }
            for (l, r) in parts {
                if r - l >= half * 3.0 {
                    out.push(Surface { id: w.id, win_l: w.r.l as f64, y: w.r.t as f64, l: l + half, r: r - half });
                }
            }
        }
    }
    out
}

fn supported(env: &Env, id: isize, x: f64, half: f64) -> bool {
    surfaces(env, half).iter().any(|s| s.id == id && x >= s.l - half && x <= s.r + half)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn rc(l: i32, t: i32, r: i32, b: i32) -> Rect { Rect { l, t, r, b } }
    /// The real two-monitor layout this was made for.
    fn env() -> Env {
        Env { mons: vec![
            Monitor { r: rc(0, 0, 2560, 1440), scale: 1.0, primary: true },
            Monitor { r: rc(2560, -779, 3712, 1269), scale: 1.0, primary: false }], ..Default::default() }
    }
    fn run(b: &mut Brain, e: &Env, secs: f64) { for _ in 0..(secs * 60.0) as usize { b.step(1.0 / 60.0, e) } }
    fn until(b: &mut Brain, e: &Env, secs: f64, f: impl Fn(&Brain) -> bool) -> bool {
        for _ in 0..(secs * 60.0) as usize { b.step(1.0 / 60.0, e); if f(b) { return true } }
        false
    }
    fn on_floor() -> Brain { let mut b = Brain::new(500.0, 1440.0, 4.0, 7); run(&mut b, &env(), 0.3); b }
    fn on_window(e: &mut Env) -> Brain {
        e.wins = vec![Win { id: 9, r: rc(400, 800, 1200, 1300) }];
        let mut b = Brain::new(800.0, 300.0, 4.0, 3);
        assert!(until(&mut b, e, 3.0, |b| matches!(b.on, On::Win(9, _)) && b.s == S::Land));
        b
    }

    #[test] fn falls_to_the_floor_of_each_monitor() {
        for (x, floor) in [(500.0, 1440.0), (3000.0, 1269.0)] {
            let mut b = Brain::new(x, 100.0, 4.0, 1);
            assert!(until(&mut b, &env(), 3.0, |b| b.s == S::Land));
            assert_eq!(b.y, floor);
        }
    }
    #[test] fn games_on_the_portrait_monitor_then_packs_up() {
        let (mut b, mut e) = (on_floor(), env());
        e.game = true;
        assert!(until(&mut b, &e, 30.0, |b| b.s == S::Gaming));
        assert!(b.x > 2560.0 && b.y == 1269.0);
        e.game = false;
        run(&mut b, &e, 0.1);
        assert_eq!(b.s, S::PackUp);
        assert!(until(&mut b, &e, 2.0, |b| b.s == S::Idle));
    }
    #[test] fn games_on_main_when_side_monitor_is_missing() {
        let (mut b, mut e) = (on_floor(), env());
        e.mons.pop(); e.game = true;
        assert!(until(&mut b, &e, 30.0, |b| b.s == S::Gaming));
        assert!(b.x < 2560.0);
    }
    #[test] fn unplugging_the_desk_monitor_brings_him_back() {
        let (mut b, mut e) = (on_floor(), env());
        e.game = true;
        assert!(until(&mut b, &e, 30.0, |b| b.s == S::Gaming));
        e.mons.pop(); e.game = false;
        run(&mut b, &e, 5.0);
        assert!(b.x < 2560.0 && b.y <= 1440.0);
    }
    #[test] fn music_waits_then_headphones_then_off() {
        let (mut b, mut e) = (on_floor(), env());
        e.music = true;
        run(&mut b, &e, 4.0);
        assert!(!b.headphones);
        assert!(until(&mut b, &e, 40.0, |b| b.s == S::Listen && b.headphones));
        e.music = false;
        run(&mut b, &e, 8.0);
        assert!(b.headphones);
        run(&mut b, &e, 4.0);
        assert!(!b.headphones);
    }
    #[test] fn chat_beats_music_and_travel_but_not_the_desk() {
        let (mut b, mut e) = (on_floor(), env());
        e.music = true; e.game = true; e.chat = Chat::Thinking;
        let x = b.x;
        run(&mut b, &e, 40.0);
        assert_eq!((b.x, b.pose(&e)), (x, "think"));
        e.chat = Chat::Closed;
        assert!(until(&mut b, &e, 30.0, |b| b.s == S::Gaming));
        e.chat = Chat::Open;
        run(&mut b, &e, 1.0);
        assert_eq!(b.s, S::Gaming);
    }
    #[test] fn game_beats_music_and_he_wears_headphones_at_the_desk() {
        let (mut b, mut e) = (on_floor(), env());
        e.music = true; e.game = true;
        assert!(until(&mut b, &e, 40.0, |b| b.s == S::Gaming));
        assert!(b.headphones);
    }
    #[test] fn rides_a_moving_window() {
        let mut e = env();
        let mut b = on_window(&mut e);
        let x = b.x;
        e.chat = Chat::Open;
        e.wins[0].r = rc(450, 700, 1250, 1200);
        run(&mut b, &e, 0.1);
        assert_eq!((b.x, b.y), (x + 50.0, 700.0));
    }
    #[test] fn falls_when_the_window_closes_or_is_covered() {
        for cover in [false, true] {
            let mut e = env();
            let mut b = on_window(&mut e);
            if cover { e.wins.insert(0, Win { id: 1, r: rc(0, 0, 2560, 1440) }) } else { e.wins.clear() }
            assert!(until(&mut b, &e, 3.0, |b| b.s == S::Land && b.y == 1440.0), "cover={cover}");
        }
    }
    #[test] fn only_visible_parts_count() {
        let mut e = env();
        e.wins = vec![Win { id: 1, r: rc(600, 700, 900, 1000) }, Win { id: 2, r: rc(400, 800, 1400, 1200) }, Win { id: 3, r: rc(0, 0, 2560, 1440) }];
        let s: Vec<_> = surfaces(&e, 48.0).into_iter().filter(|s| s.id != 1).map(|s| (s.id, s.l, s.r)).collect();
        assert_eq!(s, vec![(2, 448.0, 552.0), (2, 948.0, 1352.0)]);
    }
    #[test] fn dragging_interrupts_everything() {
        let (mut b, mut e) = (on_floor(), env());
        e.game = true;
        run(&mut b, &e, 1.0);
        b.grab(); b.x = 3000.0; b.y = 200.0;
        run(&mut b, &e, 1.0);
        assert_eq!((b.x, b.y), (3000.0, 200.0));
        b.release();
        assert!(until(&mut b, &e, 20.0, |b| b.s == S::Gaming));
    }
    /// An hour of wandering with windows coming and going: always on a screen.
    #[test] fn never_gets_lost() {
        for seed in 1..6 {
            let mut e = env();
            let mut b = Brain::new(100.0, 0.0, 4.0, seed * 7919);
            let mut r = Rng(seed);
            let (mut windows, mut screens) = (0, [0, 0]);
            for i in 0..(3600 * 30) {
                if i % 600 == 0 {
                    e.wins = (0..4).map(|k| { let (l, t) = (r.range(-200.0, 3300.0) as i32, r.range(-700.0, 1300.0) as i32);
                        Win { id: k + 1, r: rc(l, t, l + 700, t + 500) } }).collect();
                    e.music = r.f() < 0.3;
                }
                b.step(1.0 / 30.0, &e);
                if let On::Win(..) = b.on { windows += 1 }
                screens[(b.x >= 2560.0) as usize] += 1;
                assert!(b.x >= 0.0 && b.x <= 3712.0 && b.y <= 1440.0, "{} {} {:?}", b.x, b.y, b.s);
            }
            assert!(windows > 0 && screens[0] > 0 && screens[1] > 0);
        }
    }
}
