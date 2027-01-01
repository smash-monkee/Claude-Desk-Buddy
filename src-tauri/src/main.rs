#![windows_subsystem = "windows"]
mod apps;
mod brain;
mod claude;
mod watch;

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
struct Settings { autostart: bool, browser_music: bool, click_chat: bool, model: String, size: f64 }
impl Default for Settings {
    fn default() -> Self { Settings { autostart: true, browser_music: true, click_chat: true, model: "sonnet".into(), size: 4.0 } }
}

#[derive(Default)]
struct Shared { settings: Mutex<Settings>, chat: Mutex<Chat>, chat_h: Mutex<f64>, visible: Mutex<bool>, pose: Mutex<serde_json::Value> }
type Sh = Arc<Shared>;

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
fn close_chat(app: AppHandle, sh: State<Sh>, claude: State<Claude>) {
    claude.stop();
    *sh.chat.lock().unwrap() = Chat::Closed;
    if let Some(w) = app.get_webview_window("chat") { let _ = w.hide(); }
}

#[tauri::command]
fn stop(sh: State<Sh>, claude: State<Claude>) { claude.stop(); open_if_busy(&sh); }

#[tauri::command]
fn new_chat(sh: State<Sh>, claude: State<Claude>) { claude.new_chat(); open_if_busy(&sh); }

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
        let mut answer = String::new();
        claude.ask(&text, &model, dir().join("chat-cwd"), |o| match o {
            Out::Text(t) => { answer += &t; send("text", t, Chat::Talking) }
            Out::Error(e) => send("error", e, Chat::Open),
            Out::Done { .. } => {
                let names = apps::markers(&answer);
                let list = if names.is_empty() { vec![] } else { apps::installed() };
                for n in names {
                    send("app", apps::find(&list, &n).map_or_else(|| format!("I couldn't find {n} on this PC."), |(a, _)| opened(a)), Chat::Open);
                }
                send("done", String::new(), Chat::Open);
            }
        });
    });
}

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
        let mut media = watch::Media::default();
        loop {
            let v = match &sim {
                // --sim <file>: pretend, for testing. {"music":true,"game":false}
                Some(f) => {
                    let j: serde_json::Value = fs::read_to_string(f).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default();
                    (j["music"] == true, j["game"] == true)
                }
                None => { let b = sh.settings.lock().unwrap().browser_music; (media.playing(b), watch::game_running()) }
            };
            *o.lock().unwrap() = v;
            thread::sleep(Duration::from_millis(1000));
        }
    });
    out
}

fn live(app: AppHandle, sh: Sh, buddy: WebviewWindow, chat: WebviewWindow, sim: Option<PathBuf>) {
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
        }
        if !visible { thread::sleep(Duration::from_millis(200)); last = Instant::now(); continue; }

        let dt = last.elapsed().as_secs_f64().min(0.05);
        last = Instant::now();
        (env.music, env.game) = *signals.lock().unwrap();
        env.chat = *sh.chat.lock().unwrap();
        b.size = sh.settings.lock().unwrap().size;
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
        let over = if desk { ax > 3.0 && ax < 61.0 && ay > 14.0 && ay < 44.0 } else { ax > 19.0 && ax < 45.0 && ay > 25.0 && ay < 44.0 };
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

        let now = json!({ "pose": b.pose(&env), "dir": b.dir, "headphones": b.headphones });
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

        if env.chat != Chat::Closed {
            if let Some(m) = b.mon(&env) {
                let (w, h) = (380.0 * m.scale, *sh.chat_h.lock().unwrap() * m.scale);
                let head = if desk { 32.0 } else { 20.0 } * px;
                let x = (b.x - w / 2.0).clamp(m.r.l as f64 + 8.0, m.r.r as f64 - w - 8.0);
                let mut y = b.y - head - h;
                if y < m.r.t as f64 + 8.0 { y = (b.y + 8.0).min(m.r.b as f64 - h - 8.0); }
                place(ch, x, y, w, h);
            }
        }
        thread::sleep(Duration::from_millis(if b.moving() || drag.is_some() { 15 } else { 33 }));
    }
}

fn tray(app: &tauri::App, sh: &Sh) -> tauri::Result<()> {
    let s = sh.settings.lock().unwrap().clone();
    let show = CheckMenuItem::with_id(app, "show", "Show buddy", true, true, None::<&str>)?;
    let click = CheckMenuItem::with_id(app, "click", "Chat when clicked", true, s.click_chat, None::<&str>)?;
    let auto = CheckMenuItem::with_id(app, "auto", "Start with Windows", true, s.autostart, None::<&str>)?;
    let brow = CheckMenuItem::with_id(app, "brow", "Browser audio counts as music", true, s.browser_music, None::<&str>)?;
    let radio = |list: &[(&str, &str)], cur: &str| -> tauri::Result<Vec<CheckMenuItem<tauri::Wry>>> {
        list.iter().map(|(id, name)| CheckMenuItem::with_id(app, *id, *name, true, *id == cur, None::<&str>)).collect()
    };
    let models = radio(&[("sonnet", "Sonnet"), ("opus", "Opus"), ("haiku", "Haiku")], &s.model)?;
    let sizes = radio(&[("3", "Small"), ("4", "Medium"), ("6", "Large")], &s.size.to_string())?;
    let sub = |name: &str, items: &[CheckMenuItem<tauri::Wry>]| {
        Submenu::with_items(app, name, true, &items.iter().map(|i| i as &dyn tauri::menu::IsMenuItem<_>).collect::<Vec<_>>())
    };
    let menu = Menu::with_items(app, &[&show, &click, &auto, &brow, &sub("Model", &models)?, &sub("Size", &sizes)?,
        &PredefinedMenuItem::separator(app)?, &MenuItem::with_id(app, "quit", "Quit", true, None::<&str>)?])?;
    let sh = sh.clone();
    TrayIconBuilder::new().icon(app.default_window_icon().unwrap().clone()).tooltip("Claude Buddy").menu(&menu)
        .on_menu_event(move |app, e| {
            let id = e.id().as_ref();
            let on = |i: &CheckMenuItem<tauri::Wry>| i.is_checked().unwrap_or(true);
            let pick = |items: &[CheckMenuItem<tauri::Wry>]| for i in items { let _ = i.set_checked(i.id().as_ref() == id); };
            let mut s = sh.settings.lock().unwrap().clone();
            match id {
                "quit" => { app.state::<Claude>().stop(); app.exit(0); return; }
                "show" => {
                    *sh.visible.lock().unwrap() = on(&show);
                    if !on(&show) { close_chat(app.clone(), app.state(), app.state()); }
                    return;
                }
                "click" => s.click_chat = on(&click),
                "auto" => { s.autostart = on(&auto); watch::set_autostart(s.autostart); }
                "brow" => s.browser_music = on(&brow),
                "sonnet" | "opus" | "haiku" => { s.model = id.into(); pick(&models); }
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
    let sh: Sh = Arc::new(Shared { settings: Mutex::new(settings), chat_h: Mutex::new(120.0), visible: Mutex::new(true), ..Default::default() });

    tauri::Builder::default()
        .manage(sh.clone())
        .manage(Claude::default())
        .invoke_handler(tauri::generate_handler![pose, chat_height, close_chat, stop, new_chat, ask])
        .setup(move |app| {
            let win = |label: &str, page: &str, focus: bool| {
                WebviewWindowBuilder::new(app, label, WebviewUrl::App(page.into())).title("Claude Buddy")
                    .decorations(false).transparent(true).shadow(false).always_on_top(true).skip_taskbar(true)
                    .resizable(false).focused(false).focusable(focus).visible(!focus).inner_size(256.0, 176.0)
            };
            let buddy = win("buddy", "index.html", false).build()?;
            let chat = win("chat", "chat.html", true).build()?;
            tray(app, &sh)?;
            let (h, sh) = (app.handle().clone(), sh.clone());
            thread::spawn(move || live(h, sh, buddy, chat, sim));
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("could not start Claude Buddy");
}
