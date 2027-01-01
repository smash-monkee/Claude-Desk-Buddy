//! Watches VALORANT matches for a recap afterwards.
//! Timing comes from the game's own log file. Pictures come from Windows' desktop capture (as streaming apps use)
//! and only while VALORANT is in front. The game process itself is never opened. Frames stay in memory.
use crate::watch;
use image::{codecs::jpeg::JpegEncoder, imageops, RgbImage};
use serde_json::{json, Value};
use std::{collections::VecDeque, fs::File, io::{Read, Seek, SeekFrom}, path::PathBuf, sync::{Arc, Mutex},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH}};

const WIDTH: u32 = 960;
const PER_ROUND: usize = 4;
const MAX_SHEETS: usize = 24;

#[derive(Debug, PartialEq, Clone)]
pub enum Ev { Enter, Leave, Live, RoundEnd, MatchEnd, Map(String), Agent(String) }

/// Seconds since 1970 from `[2027.01.01-14.11.18:658]` (UTC).
fn stamp(l: &str) -> Option<f64> {
    let p: Vec<i64> = l.strip_prefix('[')?.split(']').next()?.split(['.', '-', ':']).map(|n| n.trim().parse().ok()).collect::<Option<_>>()?;
    let [y, m, d, h, mi, s, ms] = p[..] else { return None };
    let (y, m2) = if m <= 2 { (y - 1, m + 9) } else { (y, m - 3) };
    let days = 365 * y + y / 4 - y / 100 + y / 400 + (m2 * 153 + 2) / 5 + d - 1 - 719468;
    Some((days * 86400 + h * 3600 + mi * 60 + s) as f64 + ms as f64 / 1000.0)
}

pub fn parse(l: &str) -> Option<(f64, Ev)> {
    let after = |k: &str| l.split_once(k).map(|(_, r)| r);
    let ev = if let Some(s) = after("Broadcasting state changed to ") {
        match s.trim() { "InGame" => Ev::Enter, "TransitionToMainMenu" | "MainMenu" => Ev::Leave, _ => return None }
    } else if l.contains("AShooterGameState::OnRoundEnded") { Ev::RoundEnd }
    else if let Some(s) = after("Gameplay started at local time ") {
        // logged twice: when the buy phase starts (about 0) and when the round goes live
        if s.split(' ').next()?.parse::<f64>().ok()? < 1.0 { return None; }
        Ev::Live
    } else if l.contains("LogShooterGameState: Match Ended:") { Ev::MatchEnd }
    else if let Some(s) = after("LogMapLoadModel: Update: [Map Name: ") {
        let n = s.split([' ', ']']).next()?;
        if n.is_empty() || n.starts_with("MainMenu") || n.starts_with("CharacterSelect") || n == "Init" { return None; }
        Ev::Map(n.into())
    } else if let Some(s) = after("AcknowledgePossession('") {
        let n = s.split_once("_PC_")?.0;
        if n.contains("PostDeath") || n.contains("Pawn") { return None; }
        Ev::Agent(n.into())
    } else { return None };
    Some((stamp(l)?, ev))
}

/// The log uses development names.
fn map_name(n: &str) -> String {
    match n {
        "Ascent" => "Ascent", "Bonsai" => "Split", "Duality" => "Bind", "Triad" => "Haven", "Port" => "Icebox", "Foxtrot" => "Breeze",
        "Canyon" => "Fracture", "Pitt" => "Pearl", "Jam" => "Lotus", "Juliett" => "Sunset", "Infinity" => "Abyss", "Rook" => "Corrode",
        n if n.starts_with("Skirmish") => "Skirmish", _ => "",
    }.to_string()
}
fn agent_name(n: &str) -> &'static str {
    match n {
        "Clay" => "Raze", "Pandemic" => "Viper", "Wraith" => "Omen", "Hunter" => "Sova", "Thorne" => "Sage", "Phoenix" => "Phoenix",
        "Wushu" => "Jett", "Gumshoe" => "Cypher", "Vampire" => "Reyna", "Killjoy" => "Killjoy", "Guide" => "Skye", "Stealth" => "Yoru",
        "Rift" => "Astra", "Grenadier" => "KAY/O", "Deadeye" => "Chamber", "Sprinter" => "Neon", "BountyHunter" => "Fade", "Mage" => "Harbor",
        "AggroBot" | "Aggrobot" => "Gekko", "Cable" => "Deadlock", "Sequoia" => "Iso", "Smonk" => "Clove", "Nox" => "Vyse", "Cashew" => "Tejo",
        "Terra" => "Waylay", "Pine" => "Veto", "Sarge" => "Brimstone", "Breach" => "Breach", _ => "",
    }
}

pub struct Frame { t: f64, jpg: Vec<u8>, died: bool }

/// VALORANT shows a combat report with a solid red strip on the right once you die.
pub fn has_report(i: &RgbImage) -> bool {
    let (w, h) = (i.width() as f64, i.height() as f64);
    let (x0, x1) = ((w * 0.795) as u32, (w * 0.98) as u32);
    let mut run = 0;
    for y in (h * 0.30) as u32..(h * 0.62) as u32 {
        let red = (x0..x1).filter(|x| { let p = i.get_pixel(*x, y).0; p[0] > 190 && p[1] < 115 && p[2] < 130 }).count();
        run = if red as f64 > (x1 - x0) as f64 * 0.7 { run + 1 } else { 0 };
        if run as f64 >= h * 0.008 { return true; }
    }
    false
}

/// When the report first shows up. It lingers from the last round and the buy menu hides it for a moment,
/// so it only counts after a few clear frames.
fn death(f: &[Frame]) -> Option<usize> { (3..f.len()).find(|i| f[*i].died && !f[i - 3..*i].iter().any(|x| x.died)) }

/// Keeps the frames that say most about a round: the run-up to a death, or an even spread if he lived.
/// Afterwards `died` marks only the moment of death.
fn condense(mut f: Vec<Frame>) -> (bool, Vec<Frame>) {
    let d = death(&f);
    for (i, x) in f.iter_mut().enumerate() { x.died = d == Some(i); }
    let keep = pick(f.len(), d);
    (d.is_some(), f.into_iter().enumerate().filter(|(i, _)| keep.contains(i)).map(|x| x.1).collect())
}

fn pick(n: usize, death: Option<usize>) -> Vec<usize> {
    if n <= PER_ROUND { return (0..n).collect(); }
    let mut v = match death {
        Some(d) => vec![d.saturating_sub(5), d.saturating_sub(2), d - 1, d],
        None => (0..PER_ROUND).map(|k| n / 4 + (n - 1 - n / 4) * k / (PER_ROUND - 1)).collect(),
    };
    v.dedup();
    v
}

pub struct Round { n: usize, died: bool, frames: Vec<Frame>, start: f64 }
#[derive(Default)]
pub struct Match { map: String, agent: String, pub rounds: Vec<Round> }

/// Turns log events and frames into matches.
#[derive(Default)]
struct Tracker { in_game: bool, shots: usize, map: String, n: usize, live_at: f64, pending: VecDeque<Frame>, cur: Match, done: Option<Match> }

impl Tracker {
    fn event(&mut self, t: f64, e: Ev) {
        match e {
            Ev::Map(m) => self.map = m,
            Ev::Agent(a) => if self.in_game { self.cur.agent = a },
            Ev::Enter => {
                *self = Tracker { in_game: true, map: std::mem::take(&mut self.map), n: 1, live_at: t, ..Default::default() };
                self.cur.map = self.map.clone();
            }
            Ev::Live => if self.in_game { self.live_at = t; self.pending.retain(|f| f.t >= t); },
            Ev::RoundEnd => if self.in_game { self.close(t); self.n += 1; },
            Ev::MatchEnd => {}
            Ev::Leave => if self.in_game {
                self.close(t);
                self.in_game = false;
                let m = std::mem::take(&mut self.cur);
                if m.rounds.len() >= 2 { self.done = Some(m); }
            },
        }
    }
    /// Files everything seen up to `t` under the current round.
    fn close(&mut self, t: f64) {
        let mut f = vec![];
        while self.pending.front().is_some_and(|x| x.t <= t) { f.push(self.pending.pop_front().unwrap()); }
        if f.len() < 2 { return; }
        let (died, frames) = condense(f);
        self.cur.rounds.push(Round { n: self.n, died, frames, start: self.live_at });
    }
    fn frame(&mut self, f: Frame) {
        let t = f.t;
        self.shots += 1;
        self.pending.push_back(f);
        // modes without rounds (deathmatch): cut into pieces so memory stays small
        if self.pending.front().is_some_and(|x| t - x.t > 200.0) { self.close(t); }
    }
}

impl Match {
    pub fn title(&self) -> String {
        let m = map_name(&self.map);
        if m.is_empty() { "your match".into() } else { format!("your {m} match") }
    }

    /// Message for Claude: instructions, then one 2x2 picture per round.
    pub fn content(&self, question: &str) -> Vec<Value> {
        let text = |s: String| json!({ "type": "text", "text": s });
        let (map, agent) = (map_name(&self.map), agent_name(&self.agent));
        let mut v = vec![text(format!(
            "You were sitting next to me while I played VALORANT and took screenshots. The match is over. Map: {}. My agent: {}.\n\
             Below is one picture per round, each a grid of up to four moments (left to right, then top to bottom) from my point of view. \
             In the top bar my team is on the left and the enemy on the right. A red combat report on the right means I have just died; \
             it shows who killed me, the weapon and the damage dealt and taken. After that the view may be a teammate's.\n\
             Be honest about limits: you only saw a few moments, not video or sound. Never invent kills, scores, ranks or stats; \
             leave out what you can't make out. Use map callouts only if you are sure. Don't judge other players or repeat their names; call them by agent.\n\
             Answer what I ask. For a recap: two or three sentences on how the match went, one thing I did well, then the three habits that \
             would help most, each with the round where you saw it and what to do instead, then one drill for next time. Under 250 words.\n\n\
             My question: {question}",
            if map.is_empty() { "see the pictures" } else { &map }, if agent.is_empty() { "see the pictures" } else { agent }))];
        // too long for one message: rounds where he died teach the most
        let mut order: Vec<usize> = (0..self.rounds.len()).collect();
        order.sort_by_key(|i| !self.rounds[*i].died);
        order.truncate(MAX_SHEETS);
        order.sort();
        for r in order.into_iter().map(|i| &self.rounds[i]) {
            let Some(pic) = sheet(r.frames.iter().map(|f| &f.jpg[..])) else { continue };
            let at: Vec<String> = r.frames.iter().map(|f| {
                let s = (f.t - r.start).max(0.0) as u32;
                format!("{}:{:02}{}", s / 60, s % 60, if f.died { " (just died)" } else { "" })
            }).collect();
            v.push(text(format!("Round {}, time since it went live: {}", r.n, at.join(", "))));
            v.push(picture(&pic));
        }
        v
    }
}

pub fn jpeg(i: &RgbImage, q: u8) -> Vec<u8> {
    let mut v = vec![];
    let _ = JpegEncoder::new_with_quality(&mut v, q).encode_image(i);
    v
}

/// Puts up to four pictures in a 2x2 grid.
pub fn sheet<'a>(jpgs: impl Iterator<Item = &'a [u8]>) -> Option<Vec<u8>> {
    let pics: Vec<RgbImage> = jpgs.filter_map(|j| image::load_from_memory(j).ok()).map(|i| i.to_rgb8()).collect();
    let (w, h) = (pics.first()?.width(), pics.iter().map(|p| p.height()).max()?);
    let mut s = RgbImage::new(w * 2, h * pics.len().div_ceil(2) as u32);
    for (i, p) in pics.iter().enumerate() { imageops::replace(&mut s, p, (i as u32 % 2 * w) as i64, (i as u32 / 2 * h) as i64); }
    Some(jpeg(&s, 78))
}

/// A picture as Claude takes it.
pub fn picture(jpg: &[u8]) -> Value {
    json!({ "type": "image", "source": { "type": "base64", "media_type": "image/jpeg", "data": base64(jpg) } })
}

fn base64(d: &[u8]) -> String {
    const A: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut s = String::with_capacity(d.len() * 4 / 3 + 4);
    for c in d.chunks(3) {
        let n = (c[0] as u32) << 16 | (*c.get(1).unwrap_or(&0) as u32) << 8 | *c.get(2).unwrap_or(&0) as u32;
        for i in 0..4 { s.push(if i <= c.len() { A[(n >> (18 - 6 * i) & 63) as usize] as char } else { '=' }); }
    }
    s
}

/// Follows a log as the game writes it.
pub struct Tail { pub path: PathBuf, pos: u64, rest: Vec<u8> }
impl Tail {
    pub fn of(path: PathBuf) -> Self { Tail { path, pos: 0, rest: vec![] } }
    fn new() -> Self { Self::of(watch::local().join("VALORANT\\Saved\\Logs\\ShooterGame.log")) }
    /// What was added since the last call, in whole lines.
    pub fn read<T>(&mut self, parse: impl Fn(&str) -> Option<T>) -> Vec<T> {
        let Ok(mut f) = File::open(&self.path) else { return vec![] };
        let len = f.metadata().map(|m| m.len()).unwrap_or(0);
        if len < self.pos { self.pos = 0; self.rest.clear(); } // new game session, new file
        if len == self.pos || f.seek(SeekFrom::Start(self.pos)).is_err() { return vec![]; }
        let mut b = vec![];
        self.pos += f.take(len - self.pos).read_to_end(&mut b).unwrap_or(0) as u64;
        self.rest.extend(b);
        let Some(end) = self.rest.iter().rposition(|c| *c == b'\n') else { return vec![] };
        let lines: Vec<u8> = self.rest.drain(..=end).collect();
        String::from_utf8_lossy(&lines).lines().filter_map(|l| parse(l)).collect()
    }
}

#[derive(Default)]
pub struct State {
    /// VALORANT is open.
    pub open: bool,
    /// Screenshots taken in the current match.
    pub shots: usize,
    /// A match is being played right now.
    pub playing: bool,
    /// Taking screenshots at this moment.
    pub recording: bool,
    pub last: Option<Arc<Match>>,
    /// The last match hasn't been talked about yet.
    pub fresh: bool,
}
pub type Shared = Arc<Mutex<State>>;

impl State {
    /// A few words for the top of the chat bubble.
    pub fn short(&self, on: bool) -> String {
        match () {
            _ if !on => String::new(),
            _ if self.playing && self.shots > 0 => format!("Watching your match ({} screenshots)", self.shots),
            _ if self.playing => "In a match, no screenshots yet".into(),
            _ if self.last.is_some() => "Recap ready".into(),
            _ if self.open => "Waiting for your match to start".into(),
            _ => String::new(),
        }
    }
    /// What Claude should know when the user asks "can you see my game?". Sent along with every question.
    pub fn long(&self, on: bool, sent: bool) -> String {
        let s = match () {
            _ if !on => "You can watch the user's VALORANT matches, but it is turned off. They can tick \"Watch my VALORANT matches\" in your tray menu.".into(),
            _ if self.playing => format!("The user is in a VALORANT match and you are watching it: {} screenshots so far. You will look through them after the match, \
                when they ask for a recap. Until then you can't describe the game, and you must not give gameplay advice, because that would be unfair.", self.shots),
            _ if self.last.is_some() && !sent => "You watched the user's last VALORANT match and its screenshots are ready. To see them, reply with only [[recap]].".into(),
            _ if self.open => "VALORANT is open, but no match is running. You start watching by yourself when a match begins; you don't see the menus.".into(),
            _ => "You watch the user's VALORANT matches by yourself and can go over them afterwards. VALORANT isn't open now.".to_string(),
        };
        format!("[Your status, from the desktop app, not written by the user. Mention it only if it matters: {s}]")
    }
}

/// Runs forever on its own thread.
pub fn run(state: Shared, enabled: impl Fn() -> bool) {
    let (mut tail, mut tr, mut cam) = (Tail::new(), Tracker::default(), crate::capture::Camera::default());
    let mut last_shot = Instant::now();
    loop {
        std::thread::sleep(Duration::from_millis(500));
        let pid = if enabled() { watch::process_id("VALORANT-Win64-Shipping.exe") } else { None };
        let Some(pid) = pid else {
            if tr.in_game { tr.event(now(), Ev::Leave); publish(&state, &mut tr); } // closed the game mid-match
            if !enabled() { tail = Tail::new(); tr = Tracker::default(); }
            cam = Default::default();
            let mut s = state.lock().unwrap();
            (s.open, s.playing, s.recording) = (false, false, false);
            drop(s);
            std::thread::sleep(Duration::from_millis(1500));
            continue;
        };
        for (t, e) in tail.read(parse) { tr.event(t, e); }
        // "Range" is the practice range
        let want = tr.in_game && tr.map != "Range" && !tr.map.starts_with("Poveglia");
        let front = if want { watch::front_window(pid) } else { None };
        if last_shot.elapsed().as_millis() >= 1500 {
            if let Some(w) = front {
                last_shot = Instant::now();
                if let Some(i) = cam.shot(w, WIDTH) { tr.frame(Frame { t: now(), died: has_report(&i), jpg: jpeg(&i, 82) }); }
            }
        }
        if !want { cam = Default::default(); }
        publish(&state, &mut tr);
        let mut s = state.lock().unwrap();
        (s.open, s.shots, s.playing, s.recording) = (true, tr.shots, tr.in_game, front.is_some());
    }
}

fn publish(state: &Shared, tr: &mut Tracker) {
    if let Some(m) = tr.done.take() { let mut s = state.lock().unwrap(); s.last = Some(Arc::new(m)); s.fresh = true; }
}

pub fn now() -> f64 { SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_secs_f64() }

/// "give me a recap", "how did I play", "tips to get better"
pub fn wants_recap(t: &str) -> bool {
    let t = format!(" {} ", t.to_lowercase().replace(['?', '!', '.', ','], " "));
    if t.len() > 200 { return false; }
    let any = |l: &[&str]| l.iter().any(|w| t.contains(w));
    any(&[" recap", "how did i play", "how did i do", "how was my game", "how was my match", "review my game", "review my match", "coach me"])
        || (any(&[" tips", " improve", " get better", " wrong", " advice"]) && any(&[" match", " game", " round", " valo"]))
}

#[cfg(test)]
mod tests {
    use super::*;
    fn fr(t: f64, died: bool) -> Frame { Frame { t, died, jpg: jpeg(&RgbImage::new(32, 18), 50) } }

    #[test] fn reads_log_lines() {
        let p = |s: &str| parse(s).map(|(_, e)| e);
        assert_eq!(stamp("[1970.01.02-00.00.01:500][  1]x"), Some(86401.5));
        assert_eq!(stamp("[2027.01.01-14.11.18:658][660]"), Some(1798812678.658));
        assert_eq!(p("[2027.01.01-14.12.48:876][851]LogGameFlowStateManager: [PlatformTime: 8042.9] Broadcasting state changed to InGame"), Some(Ev::Enter));
        assert_eq!(p("[2027.01.01-14.13.23:535][460]LogShooterGameState: Warning: AShooterGameState::OnRoundEnded for round '0'"), Some(Ev::RoundEnd));
        assert_eq!(p("[2027.01.01-14.13.23:575][471]LogShooterGameState: Warning: Gameplay started at local time 0.015625 (server time 0.0)"), None);
        assert_eq!(p("[2027.01.01-14.13.27:790][666]LogShooterGameState: Warning: Gameplay started at local time 4.25 (server time 4.29)"), Some(Ev::Live));
        assert_eq!(p("[2027.01.01-14.13.27:790][666]LogMapLoadModel: Update: [Map Name: Bonsai | Changed: TRUE]"), Some(Ev::Map("Bonsai".into())));
        assert_eq!(p("[2027.01.01-14.13.27:790][666]LogPlayerController: Warning: [1] AcknowledgePossession('Smonk_PC_C_1')"), Some(Ev::Agent("Smonk".into())));
        assert_eq!(p("half a li"), None);
    }
    #[test] fn a_match_becomes_rounds() {
        let mut t = Tracker::default();
        t.event(0.0, Ev::Map("Ascent".into()));
        t.event(1.0, Ev::Enter);
        t.event(1.0, Ev::Agent("Wushu".into()));
        for r in 0..3 {
            let s = 100.0 * r as f64 + 10.0;
            t.frame(fr(s - 5.0, false)); // buy phase, dropped
            t.event(s, Ev::Live);
            for k in 0..30 { t.frame(fr(s + 0.1 + k as f64 * 1.5, r == 1 && k >= 20)); }
            t.event(s + 50.0, Ev::RoundEnd);
        }
        assert!(t.done.is_none());
        t.event(400.0, Ev::Leave);
        let m = t.done.take().unwrap();
        assert_eq!(m.rounds.iter().map(|r| (r.n, r.frames.len(), r.died)).collect::<Vec<_>>(), [(1, 4, false), (2, 4, true), (3, 4, false)]);
        assert_eq!(m.rounds[1].frames.iter().filter(|f| f.died).count(), 1);
        assert_eq!(m.title(), "your Ascent match");
        let c = m.content("recap?");
        assert_eq!(c.len(), 7);
        assert!(c[0]["text"].as_str().unwrap().contains("My agent: Jett"));
        assert!(c[3]["text"].as_str().unwrap().contains("just died"));
    }
    #[test] fn old_reports_are_not_deaths() {
        let d = |s: &str| death(&s.chars().enumerate().map(|(i, c)| fr(i as f64, c == 'X')).collect::<Vec<_>>());
        assert_eq!(d("XX..XXXXXX"), None); // buy menu opened over last round's report
        assert_eq!(d("XX........XX"), Some(10));
        assert_eq!(d("............"), None);
        assert!(!condense("XX......".chars().map(|c| fr(0.0, c == 'X')).collect()).0);
    }
    #[test] fn long_modes_stay_small() {
        let mut t = Tracker::default();
        t.event(0.0, Ev::Enter);
        for k in 0..800 { t.frame(fr(k as f64 * 1.5, false)); assert!(t.pending.len() < 140); }
        t.event(1300.0, Ev::Leave);
        assert!(t.done.unwrap().content("x").len() <= 1 + 2 * MAX_SHEETS);
    }
    #[test] fn knows_what_he_is_doing() {
        let mut s = State::default();
        assert!(s.long(false, false).contains("turned off") && s.short(false).is_empty());
        s.open = true;
        assert!(s.long(true, false).contains("no match is running"));
        (s.playing, s.shots) = (true, 12);
        assert!(s.long(true, false).contains("12 screenshots") && s.short(true).contains("12"));
        s.playing = false;
        s.last = Some(Arc::new(Match::default()));
        assert!(s.long(true, false).contains("[[recap]]") && !s.long(true, true).contains("[[recap]]"));
    }
    /// Asks the real Claude the question that went wrong.
    #[test] #[ignore] fn real_status() {
        let mut s = State { open: true, ..Default::default() };
        for playing in [false, true] {
            (s.playing, s.shots) = (playing, 40);
            let mut a = String::new();
            crate::claude::Claude::default().ask(vec![json!({ "type": "text", "text": s.long(true, false) }), json!({ "type": "text", "text": "can you see my valorant" })],
                "sonnet", std::env::temp_dir().join("claude-buddy-test"), |o| if let crate::claude::Out::Text(t) = o { a += &t });
            println!("playing={playing}: {a}\n");
        }
    }
    #[test] fn recap_words() {
        for q in ["give me a recap", "How did I play?", "tips to get better at valo", "what did i do wrong that game"] { assert!(wants_recap(q), "{q}"); }
        for q in ["open spotify", "tips for pasta", "what's a good game"] { assert!(!wants_recap(q), "{q}"); }
    }
    #[test] fn encodes_base64() { assert_eq!([base64(b"Man"), base64(b"Ma"), base64(b"M")], ["TWFu", "TWE=", "TQ=="]); }

    /// Replays this PC's real VALORANT logs. cargo test real_logs -- --ignored --nocapture
    #[test] #[ignore] fn real_logs() {
        for f in std::fs::read_dir(Tail::new().path.parent().unwrap()).unwrap().flatten().filter(|f| f.file_name().to_string_lossy().starts_with("ShooterGame")) {
            let mut tail = Tail::of(f.path());
            let (mut t, mut last) = (Tracker::default(), 0.0);
            for (at, e) in tail.read(parse) {
                while t.in_game && last + 1.5 < at { last += 1.5; t.frame(fr(last, false)); }
                last = at;
                t.event(at, e);
                if let Some(m) = t.done.take() { println!("{} / {} ({}): {} rounds", m.title(), m.map, agent_name(&m.agent), m.rounds.last().unwrap().n); }
            }
        }
    }
    /// Real gameplay frames in ../shots/clips/<n>/*.jpg, one folder per pretend round, through the real Claude.
    #[test] #[ignore] fn real_footage() {
        let mut m = Match { map: String::new(), agent: String::new(), rounds: vec![] };
        for n in 1.. {
            let Ok(d) = std::fs::read_dir(format!("../shots/clips/{n}")) else { break };
            let mut p: Vec<_> = d.flatten().map(|f| f.path()).collect();
            p.sort();
            let f: Vec<Frame> = p.iter().enumerate().map(|(k, p)| {
                let i = imageops::resize(&image::open(p).unwrap().to_rgb8(), WIDTH, 540, imageops::FilterType::Triangle);
                Frame { t: k as f64 * 1.5, died: has_report(&i), jpg: jpeg(&i, 82) }
            }).collect();
            let s: String = f.iter().map(|f| if f.died { 'X' } else { '.' }).collect();
            println!("round {n}: {s} death {:?} picked {:?}", death(&f), pick(f.len(), death(&f)));
            let (died, frames) = condense(f);
            std::fs::write(format!("../shots/sheet{n}.jpg"), sheet(frames.iter().map(|f| &f.jpg[..])).unwrap()).unwrap();
            m.rounds.push(Round { n, died, frames, start: 0.0 });
        }
        let c = crate::claude::Claude::default();
        let dir = std::env::temp_dir().join("claude-buddy-test");
        let ask = |w: Vec<Value>| { let mut s = String::new(); c.ask(w, "sonnet", dir.clone(), |o| match o { crate::claude::Out::Text(t) => s += &t, crate::claude::Out::Error(e) => panic!("{e}"), _ => {} }); s };
        println!("{}\n---", ask(m.content("give me a recap and tips")));
        println!("{}", ask(vec![json!({ "type": "text", "text": "what killed me in round 1? one sentence" })]));
    }
}
