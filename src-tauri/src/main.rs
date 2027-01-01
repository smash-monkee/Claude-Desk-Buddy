#![windows_subsystem = "windows"]
mod apps;
mod brain;
mod capture;
mod claude;
mod coach;
mod roblox;
mod watch;
mod web;

use brain::{Brain, Chat, Env, On, S};
use claude::{Claude, Out};
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::{fs, path::PathBuf, sync::{Arc, Mutex}, thread, time::{Duration, Instant}};
use tauri::{menu::{CheckMenuItem, Menu, MenuItem, PredefinedMenuItem, Submenu}, tray::TrayIconBuilder, AppHandle, Emitter,
    Manager, State, WebviewUrl, WebviewWindow, WebviewWindowBuilder};
use windows::{core::w, Win32::{Foundation::*, System::Threading::CreateMutexW,
    UI::{Input::KeyboardAndMouse::*, WindowsAndMessaging::*}}};

/// Size of the buddy's drawing area in art pixels (see ui/sprites.js).
const ART: (f64, f64) = (64.0, 44.0);

#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
struct Settings { autostart: bool, browser_music: bool, click_chat: bool, watch_valorant: bool, watch_roblox: bool, model: String, size: f64, look: String }
impl Default for Settings {
    fn default() -> Self { Settings { autostart: true, browser_music: true, click_chat: true, watch_valorant: false, watch_roblox: false, model: "sonnet".into(), size: 4.0, look: "classic".into() } }
}

#[derive(Default)]
struct Shared { settings: Mutex<Settings>, chat: Mutex<Chat>, chat_h: Mutex<f64>, visible: Mutex<bool>, coach: coach::Shared, sent: Mutex<bool>,
    roblox: roblox::Shared, seen: Mutex<f64>, say: Mutex<Option<(String, Instant)>>, say_h: Mutex<f64>, pose: Mutex<serde_json::Value> }
type Sh = Arc<Shared>;

impl Shared {
    /// Shows a line in the small bubble above him, long enough to read.
    fn speak(&self, text: String) {
        let t = Duration::from_millis(8000 + 60 * text.chars().count() as u64);
        *self.say.lock().unwrap() = Some((text, Instant::now() + t));
    }
}
impl roblox::Host for Shared {
    fn enabled(&self) -> bool { self.settings.lock().unwrap().watch_roblox && *self.visible.lock().unwrap() }
    fn busy(&self) -> bool { *self.chat.lock().unwrap() != Chat::Closed }
    fn model(&self) -> String { self.settings.lock().unwrap().model.clone() }
    fn cwd(&self) -> PathBuf { dir().join("chat-cwd") }
    fn say(&self, text: String) { self.speak(text) }
}

fn dir() -> PathBuf { PathBuf::from(std::env::var("APPDATA").unwrap_or_default()).join("claude-buddy") }
fn save(s: &Settings) {
    let _ = fs::create_dir_all(dir());
    let _ = fs::write(dir().join("settings.json"), serde_json::to_string_pretty(s).unwrap());
}

#[tauri::command]
fn pose(sh: State<Sh>) -> serde_json::Value { sh.pose.lock().unwrap().clone() }

#[tauri::command]
fn chat_height(h: f64, sh: State<Sh>) { *sh.chat_h.lock().unwrap() = h.clamp(60.0, 560.0); }

#[tauri::command]
fn say_height(h: f64, sh: State<Sh>) { *sh.say_h.lock().unwrap() = h.clamp(20.0, 300.0); }

#[tauri::command]
fn close_chat(app: AppHandle, sh: State<Sh>, claude: State<Claude>) {
    claude.stop();
    *sh.chat.lock().unwrap() = Chat::Closed;
    if let Some(w) = app.get_webview_window("chat") { let _ = w.hide(); }
}

#[tauri::command]
fn stop(sh: State<Sh>, claude: State<Claude>) { claude.stop(); open_if_busy(&sh); }

#[tauri::command]
fn new_chat(sh: State<Sh>, claude: State<Claude>) { claude.new_chat(); *sh.sent.lock().unwrap() = false; *sh.seen.lock().unwrap() = 0.0; open_if_busy(&sh); }

/// For the chat bubble: is there a match to go over?
#[tauri::command]
fn match_ready(sh: State<Sh>) -> (Option<String>, String, String) {
    let (on, rb, look) = { let s = sh.settings.lock().unwrap(); (s.watch_valorant, s.watch_roblox, s.look.clone()) };
    let roblox = sh.roblox.lock().unwrap().short(rb);
    let c = sh.coach.lock().unwrap();
    (if c.playing { None } else { c.last.as_ref().map(|m| m.title()) }, roblox.unwrap_or_else(|| c.short(on)), look)
}

/// The pictures of the last match, or why there are none.
fn recap(sh: &Sh, question: &str) -> Result<Vec<serde_json::Value>, String> {
    let mut c = sh.coach.lock().unwrap();
    // No advice during a match: that would be unfair, and Riot doesn't allow it.
    if c.playing { return Err("You're still in a match. Ask me when it's over and we'll go through it.".into()); }
    let Some(m) = c.last.clone() else {
        return Err(if sh.settings.lock().unwrap().watch_valorant { "I haven't watched a full match since I started. Play one and ask me again." }
            else { "I wasn't watching. Turn on \"Watch my VALORANT matches\" in my tray menu, play a match, then ask again." }.into());
    };
    c.fresh = false;
    drop(c);
    *sh.sent.lock().unwrap() = true;
    Ok(m.content(question))
}

fn open_if_busy(sh: &Sh) { let mut c = sh.chat.lock().unwrap(); if *c != Chat::Closed { *c = Chat::Open } }

#[tauri::command]
fn ask(text: String, turn: u32, app: AppHandle, sh: State<Sh>, claude: State<Claude>) {
    let (sh, claude) = (sh.inner().clone(), claude.inner().clone());
    let model = sh.settings.lock().unwrap().model.clone();
    *sh.chat.lock().unwrap() = Chat::Thinking;
    thread::spawn(move || {
        let send = |kind: &str, text: String, next: Chat| {
            { let mut c = sh.chat.lock().unwrap(); if *c != Chat::Closed { *c = next } }
            let _ = app.emit_to("chat", "answer", json!({ "kind": kind, "text": text, "turn": turn }));
        };
        // A plain "open spotify" needs no answer from Claude.
        if let Some(name) = apps::request(&text) {
            if let Some((a, _)) = apps::find(&apps::installed(), &name).filter(|(_, s)| *s >= apps::SURE) {
                claude.stop();
                send("app", opened(a), Chat::Open);
                send("done", String::new(), Chat::Open);
                return;
            }
        }
        if let Some(p) = web::request(&text) {
            claude.stop();
            send("app", visit(&p, &text), Chat::Open);
            send("done", String::new(), Chat::Open);
            return;
        }
        // Already sent in this chat unless a newer match came in: Claude still has those pictures.
        let pictures = || {
            let again = *sh.sent.lock().unwrap() && !sh.coach.lock().unwrap().fresh;
            if again { None } else { Some(recap(&sh, &text)) }
        };
        let status = {
            let (on, sent) = (sh.settings.lock().unwrap().watch_valorant, *sh.sent.lock().unwrap());
            let c = sh.coach.lock().unwrap();
            c.long(on, sent && !c.fresh)
        };
        let mut content = vec![json!({ "type": "text", "text": status })];
        {
            let on = sh.settings.lock().unwrap().watch_roblox;
            let (r, mut seen) = (sh.roblox.lock().unwrap(), sh.seen.lock().unwrap());
            let pic = r.newest(*seen);
            content.push(json!({ "type": "text", "text": format!("[Your status for Roblox, also from the desktop app: {}]", r.long(on, pic.is_some())) }));
            if let Some((t, p)) = pic { *seen = t; content.push(p); }
        }
        content.push(json!({ "type": "text", "text": text }));
        let mut asked = false;
        if coach::wants_recap(&text) {
            asked = true;
            match pictures() {
                Some(Ok(c)) => { send("status", "Going over your match…".into(), Chat::Thinking); content = c }
                Some(Err(e)) => { claude.stop(); send("app", e, Chat::Open); send("done", String::new(), Chat::Open); return; }
                None => {}
            }
        }
        let cwd = || dir().join("chat-cwd");
        let mut answer = String::new();
        if !asked {
            // Claude can ask for the pictures itself, whatever words or language the question used.
            let mut wants = false;
            claude.ask(content.clone(), &model, cwd(), |o| match o {
                Out::Text(t) => { answer += &t; send("text", t, Chat::Talking) }
                Out::Error(e) => send("error", e, Chat::Open),
                Out::Done { .. } if answer.contains("[[recap]]") => wants = true,
                Out::Done { .. } => finish(&answer, &text, &send),
            });
            if !wants { return; }
            match recap(&sh, &text) {
                Ok(c) => { send("status", "Going over your match…".into(), Chat::Thinking); content = c }
                Err(e) => { send("app", e, Chat::Open); send("done", String::new(), Chat::Open); return; }
            }
            answer.clear();
        }
        claude.ask(content, &model, cwd(), |o| match o {
            Out::Text(t) => { answer += &t; send("text", t, Chat::Talking) }
            Out::Error(e) => send("error", e, Chat::Open),
            Out::Done { .. } => finish(&answer, &text, &send),
        });
    });
}

/// Opens the apps and pages Claude named, then ends the answer.
fn finish(answer: &str, question: &str, send: &dyn Fn(&str, String, Chat)) {
    let pages = web::markers(answer);
    let mut names = apps::markers(answer);
    if pages.iter().any(|p| p.is_ok()) { names.retain(|n| !web::is_browser(n)); }
    let list = if names.is_empty() { vec![] } else { apps::installed() };
    for n in names {
        send("app", apps::find(&list, &n).map_or_else(|| format!("I couldn't find {n} on this PC."), |(a, _)| opened(a)), Chat::Open);
    }
    for p in pages {
        send("app", p.map_or_else(|bad| format!("I won't open {bad}: it isn't a normal website address."), |p| visit(&p, question)), Chat::Open);
    }
    send("done", String::new(), Chat::Open);
}

fn visit(p: &web::Page, question: &str) -> String {
    if !web::open(p, web::browser(question)) { format!("Windows wouldn't open {}.", p.label) }
    else if p.label.contains(" for ") { format!("Searching {}", p.label) } else { format!("Opening {}", p.label) }
}

/// The skin items in the tray menu.
struct Skins(Vec<CheckMenuItem<tauri::Wry>>);

#[tauri::command]
fn set_look(look: String, app: AppHandle, sh: State<Sh>) {
    let Some(skins) = app.try_state::<Skins>() else { return };
    if !skins.0.iter().any(|i| i.id().as_ref() == look) { return; }
    for i in &skins.0 { let _ = i.set_checked(i.id().as_ref() == look); }
    wear(&look);
    let s = { let mut s = sh.settings.lock().unwrap(); s.look = look; s.clone() };
    save(&s);
    if s.look == "angel" { sh.speak("BE NOT AFRAID.".into()); }
}
fn wear(look: &str) { *claude::SKIN.lock().unwrap() = if look == "angel" { claude::GABRIEL } else { "" }; }

fn opened(a: &apps::App) -> String {
    if apps::launch(a) { format!("Opening {}", a.name) } else { format!("Windows wouldn't open {}.", a.name) }
}

fn toggle_chat(app: &AppHandle) {
    let (sh, claude) = (app.state::<Sh>(), app.state::<Claude>());
    if *sh.chat.lock().unwrap() != Chat::Closed { close_chat(app.clone(), sh, claude); return; }
    *sh.chat.lock().unwrap() = Chat::Open;
    if let Some(w) = app.get_webview_window("chat") {
        let _ = w.show();
        let _ = w.set_focus();
        let _ = app.emit_to("chat", "opened", ());
    }
}

/// Moves without activating. Safe to call from any thread.
fn place(w: HWND, x: f64, y: f64, cw: f64, ch: f64) {
    let (x, y, cw, ch) = (x.round() as i32, y.round() as i32, cw.round() as i32, ch.round() as i32);
    let mut r = RECT::default();
    unsafe {
        let _ = GetWindowRect(w, &mut r);
        if (r.left, r.top, r.right - r.left, r.bottom - r.top) != (x, y, cw, ch) {
            let _ = SetWindowPos(w, Some(HWND_TOPMOST), x, y, cw, ch, SWP_NOACTIVATE | SWP_ASYNCWINDOWPOS | SWP_NOOWNERZORDER);
        }
    }
}
fn raise(w: HWND) {
    unsafe { let _ = SetWindowPos(w, Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_ASYNCWINDOWPOS); }
}
fn hwnd(w: &WebviewWindow) -> HWND { HWND(w.hwnd().unwrap().0 as *mut _) }

/// Slow checks (media, game) live on their own thread so movement never stutters.
fn watch_signals(sh: Sh, sim: Option<PathBuf>) -> Arc<Mutex<(bool, bool)>> {
    let out = Arc::new(Mutex::new((false, false)));
    let o = out.clone();
    thread::spawn(move || {
        let (mut media, mut said) = (watch::Media::default(), String::new());
        loop {
            let v = match &sim {
                // --sim <file>: pretend, for testing. {"music":true,"game":false}
                Some(f) => {
                    let j: serde_json::Value = fs::read_to_string(f).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default();
                    { let mut c = sh.coach.lock().unwrap(); c.recording = j["watch"] == true; c.fresh = j["badge"] == true; }
                    let line = j["say"].as_str().unwrap_or("").to_string();
                    if line != said { said = line.clone(); if !line.is_empty() { sh.speak(line); } }
                    (j["music"] == true, j["game"] == true)
                }
                None => { let b = sh.settings.lock().unwrap().browser_music; (media.playing(b), watch::game_running() || sh.roblox.lock().unwrap().game.is_some()) }
            };
            *o.lock().unwrap() = v;
            thread::sleep(Duration::from_millis(1000));
        }
    });
    out
}

fn live(app: AppHandle, sh: Sh, buddy: WebviewWindow, chat: WebviewWindow, say: WebviewWindow, sim: Option<PathBuf>) {
    let _ = say.set_ignore_cursor_events(true);
    let wh = hwnd(&say);
    let mut line = String::new();
    let (bh, ch) = (hwnd(&buddy).0 as isize, hwnd(&chat).0 as isize);
    let (bh, ch) = (HWND(bh as *mut _), HWND(ch as *mut _));
    let signals = watch_signals(sh.clone(), sim.clone());
    let mut env = Env { mons: watch::monitors(), ..Default::default() };
    let m = env.mons.iter().find(|m| m.primary).map(|m| m.r).unwrap_or_default();
    let seed = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos() as u64;
    let mut b = Brain::new((m.l + m.r) as f64 / 2.0, m.t as f64 + 200.0, sh.settings.lock().unwrap().size, seed);
    let (mut last, mut scan, mut slow) = (Instant::now(), Instant::now(), Instant::now());
    let (mut solid, mut was_down) = (true, false);
    let mut drag: Option<(POINT, f64, f64, bool)> = None;
    let mut shown = true;
    loop {
        let visible = *sh.visible.lock().unwrap();
        if visible != shown {
            shown = visible;
            let _ = if visible { buddy.show() } else { buddy.hide() };
            if !visible { *sh.say.lock().unwrap() = None; place(wh, 0.0, 0.0, 1.0, 1.0); }
        }
        if !visible { thread::sleep(Duration::from_millis(200)); last = Instant::now(); continue; }

        let dt = last.elapsed().as_secs_f64().min(0.05);
        last = Instant::now();
        (env.music, env.game) = *signals.lock().unwrap();
        env.chat = *sh.chat.lock().unwrap();
        let angel = { let s = sh.settings.lock().unwrap(); b.size = s.size; s.look == "angel" };
        if scan.elapsed().as_millis() > 200 {
            scan = Instant::now();
            env.wins = if env.game { vec![] } else { watch::windows() };
        } else if let On::Win(id, _) = b.on {
            // follow the window he stands on every frame
            match watch::win_rect(id) {
                Some(r) => if let Some(w) = env.wins.iter_mut().find(|w| w.id == id) { w.r = r },
                None => env.wins.retain(|w| w.id != id),
            }
        }
        if slow.elapsed().as_secs() >= 2 {
            slow = Instant::now();
            let m = watch::monitors();
            if !m.is_empty() { env.mons = m; }
            raise(bh);
            if env.chat != Chat::Closed { raise(ch); }
            if !line.is_empty() { raise(wh); }
        }

        // Mouse: solid only while the pointer is on him, so everything around him stays clickable.
        let px = b.px(&env);
        let (ox, oy) = (b.x - ART.0 / 2.0 * px, b.y - ART.1 * px);
        let mut p = POINT::default();
        let down = unsafe {
            let _ = GetCursorPos(&mut p);
            let key = if GetSystemMetrics(SM_SWAPBUTTON) != 0 { VK_RBUTTON } else { VK_LBUTTON };
            GetAsyncKeyState(key.0 as i32) < 0
        };
        let (ax, ay) = ((p.x as f64 - ox) / px, (p.y as f64 - oy) / px);
        let desk = matches!(b.s, S::SetUp | S::Gaming | S::PackUp);
        let over = if desk { ax > 3.0 && ax < 61.0 && ay > 14.0 && ay < 44.0 } else if angel { ax > 14.0 && ax < 50.0 && ay > 11.0 && ay < 44.0 } else { ax > 19.0 && ax < 45.0 && ay > 25.0 && ay < 44.0 };
        let want = over || drag.is_some();
        if want != solid && (want || !down) { solid = want; let _ = buddy.set_ignore_cursor_events(!want); }
        if down && !was_down && over && solid { drag = Some((p, b.x - p.x as f64, b.y - p.y as f64, false)); }
        if let Some((start, dx, dy, moved)) = &mut drag {
            if !*moved && (p.x - start.x).abs() + (p.y - start.y).abs() > 6 { *moved = true; b.grab(); }
            if *moved { b.x = p.x as f64 + *dx; b.y = p.y as f64 + *dy; }
            if !down {
                if *moved { b.release() } else if sh.settings.lock().unwrap().click_chat { toggle_chat(&app) }
                drag = None;
            }
        }
        was_down = down;

        b.step(dt, &env);

        let (rec, fresh) = { let c = sh.coach.lock().unwrap(); (c.recording, c.fresh && !c.playing) };
        let rec = rec || sh.roblox.lock().unwrap().recording;
        let pose = match b.pose(&env) { "game" if rec => "watch", p => p };
        let now = json!({ "pose": pose, "dir": b.dir, "headphones": b.headphones, "badge": fresh && env.chat == Chat::Closed && line.is_empty(), "talk": !line.is_empty(), "look": if angel { "angel" } else { "classic" } });
        if *sh.pose.lock().unwrap() != now {
            if sim.is_some() {
                use std::io::Write;
                if let Ok(mut f) = fs::OpenOptions::new().create(true).append(true).open(dir().join("sim.log")) {
                    let _ = writeln!(f, "{now} x={:.0} y={:.0} on={:?}", b.x, b.y, b.on);
                }
            }
            *sh.pose.lock().unwrap() = now.clone();
            let _ = app.emit_to("buddy", "pose", now);
        }
        let px = b.px(&env);
        place(bh, b.x - ART.0 / 2.0 * px, b.y - ART.1 * px, ART.0 * px, ART.1 * px);

        // Above his head, or below him if there is no room.
        let above = |win: HWND, w: f64, h: f64| if let Some(m) = b.mon(&env) {
            let (w, h) = (w * m.scale, h * m.scale);
            let head = if angel && !desk { 37.0 } else if desk { 32.0 } else { 20.0 } * px;
            let x = (b.x - w / 2.0).clamp(m.r.l as f64 + 8.0, m.r.r as f64 - w - 8.0);
            let mut y = b.y - head - h;
            if y < m.r.t as f64 + 8.0 { y = (b.y + 8.0).min(m.r.b as f64 - h - 8.0); }
            place(win, x, y, w, h);
        };
        if env.chat != Chat::Closed { above(ch, 380.0, *sh.chat_h.lock().unwrap()); }

        let want = {
            let mut s = sh.say.lock().unwrap();
            if env.chat != Chat::Closed || s.as_ref().is_some_and(|(_, end)| Instant::now() > *end) { *s = None; }
            s.as_ref().map_or(String::new(), |(t, _)| t.clone())
        };
        if want != line { line = want; let _ = app.emit_to("say", "say", &line); }
        // Empty it is fully transparent, lets clicks through and is one pixel big.
        if line.is_empty() { place(wh, b.x, b.y - px, 1.0, 1.0) } else { above(wh, 300.0, *sh.say_h.lock().unwrap()) }
        thread::sleep(Duration::from_millis(if b.moving() || drag.is_some() { 15 } else { 33 }));
    }
}

fn tray(app: &tauri::App, sh: &Sh, talker: Claude) -> tauri::Result<()> {
    let s = sh.settings.lock().unwrap().clone();
    let show = CheckMenuItem::with_id(app, "show", "Show buddy", true, true, None::<&str>)?;
    let click = CheckMenuItem::with_id(app, "click", "Chat when clicked", true, s.click_chat, None::<&str>)?;
    let auto = CheckMenuItem::with_id(app, "auto", "Start with Windows", true, s.autostart, None::<&str>)?;
    let brow = CheckMenuItem::with_id(app, "brow", "Browser audio counts as music", true, s.browser_music, None::<&str>)?;
    let watch = CheckMenuItem::with_id(app, "watch", "Watch my VALORANT matches (for recaps)", true, s.watch_valorant, None::<&str>)?;
    let watch_rb = CheckMenuItem::with_id(app, "watch_rb", "Watch me play Roblox (a comment every minute)", true, s.watch_roblox, None::<&str>)?;
    let radio = |list: &[(&str, &str)], cur: &str| -> tauri::Result<Vec<CheckMenuItem<tauri::Wry>>> {
        list.iter().map(|(id, name)| CheckMenuItem::with_id(app, *id, *name, true, *id == cur, None::<&str>)).collect()
    };
    let models = radio(&[("sonnet", "Sonnet"), ("opus", "Opus"), ("haiku", "Haiku")], &s.model)?;
    let sizes = radio(&[("3", "Small"), ("4", "Medium"), ("6", "Large")], &s.size.to_string())?;
    let looks = radio(&[("classic", "Claude"), ("angel", "Gabriel (biblically accurate angel)")], &s.look)?;
    app.manage(Skins(looks.clone()));
    let sub = |name: &str, items: &[CheckMenuItem<tauri::Wry>]| {
        Submenu::with_items(app, name, true, &items.iter().map(|i| i as &dyn tauri::menu::IsMenuItem<_>).collect::<Vec<_>>())
    };
    let menu = Menu::with_items(app, &[&show, &click, &auto, &brow, &watch, &watch_rb, &sub("Skin", &looks)?, &sub("Model", &models)?, &sub("Size", &sizes)?,
        &PredefinedMenuItem::separator(app)?, &MenuItem::with_id(app, "quit", "Quit", true, None::<&str>)?])?;
    let sh = sh.clone();
    TrayIconBuilder::new().icon(app.default_window_icon().unwrap().clone()).tooltip("Claudefied Buddies").menu(&menu)
        .on_menu_event(move |app, e| {
            let id = e.id().as_ref();
            let on = |i: &CheckMenuItem<tauri::Wry>| i.is_checked().unwrap_or(true);
            let pick = |items: &[CheckMenuItem<tauri::Wry>]| for i in items { let _ = i.set_checked(i.id().as_ref() == id); };
            let mut s = sh.settings.lock().unwrap().clone();
            match id {
                "quit" => { app.state::<Claude>().stop(); talker.stop(); app.exit(0); return; }
                "show" => {
                    *sh.visible.lock().unwrap() = on(&show);
                    if !on(&show) { close_chat(app.clone(), app.state(), app.state()); }
                    return;
                }
                "click" => s.click_chat = on(&click),
                "auto" => { s.autostart = on(&auto); watch::set_autostart(s.autostart); }
                "brow" => s.browser_music = on(&brow),
                "watch" => {
                    s.watch_valorant = on(&watch);
                    if !s.watch_valorant { let mut c = sh.coach.lock().unwrap(); c.last = None; c.fresh = false; } // forget what was seen
                }
                "watch_rb" => s.watch_roblox = on(&watch_rb),
                "sonnet" | "opus" | "haiku" => { s.model = id.into(); pick(&models); }
                "classic" | "angel" => { set_look(id.into(), app.clone(), app.state()); return; }
                _ => if let Ok(n) = id.parse() { s.size = n; pick(&sizes); },
            }
            save(&s);
            *sh.settings.lock().unwrap() = s;
        }).build(app)?;
    Ok(())
}

fn main() {
    unsafe {
        let _ = CreateMutexW(None, false, w!("Local\\ClaudeBuddy"));
        if GetLastError() == ERROR_ALREADY_EXISTS { return; }
    }
    let args: Vec<String> = std::env::args().collect();
    let sim = args.iter().position(|a| a == "--sim").and_then(|i| args.get(i + 1)).map(PathBuf::from);
    let stored = fs::read_to_string(dir().join("settings.json")).ok().and_then(|s| serde_json::from_str::<Settings>(&s).ok());
    let settings = stored.unwrap_or_default();
    // Refreshes the path too, in case the app was moved. Test runs leave Windows alone.
    if sim.is_none() && !cfg!(debug_assertions) { save(&settings); watch::set_autostart(settings.autostart); }
    wear(&settings.look);
    let sh: Sh = Arc::new(Shared { settings: Mutex::new(settings), chat_h: Mutex::new(120.0), say_h: Mutex::new(60.0), visible: Mutex::new(true), ..Default::default() });

    tauri::Builder::default()
        .manage(sh.clone())
        .manage(Claude::default())
        .invoke_handler(tauri::generate_handler![pose, chat_height, say_height, close_chat, stop, new_chat, ask, match_ready, set_look])
        .setup(move |app| {
            let win = |label: &str, page: &str, focus: bool| {
                WebviewWindowBuilder::new(app, label, WebviewUrl::App(page.into())).title("Claudefied Buddies")
                    .decorations(false).transparent(true).shadow(false).always_on_top(true).skip_taskbar(true)
                    .resizable(false).focused(false).focusable(focus).visible(!focus).inner_size(256.0, 176.0)
            };
            let buddy = win("buddy", "index.html", false).build()?;
            let chat = win("chat", "chat.html", true).build()?;
            let say = win("say", "say.html", false).build()?;
            let talker = Claude::default(); // separate, so comments never end up in the conversation
            tray(app, &sh, talker.clone())?;
            let (h, sh) = (app.handle().clone(), sh.clone());
            if sim.is_none() {
                let s = sh.clone();
                thread::spawn(move || coach::run(s.coach.clone(), || s.settings.lock().unwrap().watch_valorant));
                let (r, s) = (sh.roblox.clone(), sh.clone());
                thread::spawn(move || roblox::run(r, talker, s));
            }
            thread::spawn(move || live(h, sh, buddy, chat, say, sim));
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("could not start Claudefied Buddies");
}
