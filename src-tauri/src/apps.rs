//! Opens installed apps by name: everything in the Start menu, plus Steam games.
//! Only things found in those two lists can be started, never a path, command or arguments.
use std::{fs, path::Path};
use windows::{core::*, Win32::{System::{Com::*, Registry::*}, UI::{Shell::*, WindowsAndMessaging::SW_SHOWNORMAL}}};

#[derive(Clone, Debug, PartialEq)]
pub struct App { pub name: String, target: String }

fn start_menu() -> Result<Vec<App>> {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let folder: IShellItem = SHGetKnownFolderItem(&FOLDERID_AppsFolder, KF_FLAG_DEFAULT, None)?;
        let items: IEnumShellItems = folder.BindToHandler(None, &BHID_EnumItems)?;
        let text = |i: &IShellItem, kind| -> Result<String> {
            let p = i.GetDisplayName(kind)?;
            let s = p.to_string().unwrap_or_default();
            CoTaskMemFree(Some(p.0 as *const _));
            Ok(s)
        };
        let mut out = vec![];
        loop {
            let mut one = [None];
            let _ = items.Next(&mut one, None);
            let Some(i) = one[0].take() else { break };
            if let (Ok(name), Ok(id)) = (text(&i, SIGDN_NORMALDISPLAY), text(&i, SIGDN_PARENTRELATIVEPARSING)) {
                // some installers pin web links there; those are not apps
                if !id.starts_with("http") { out.push(App { name, target: format!("shell:AppsFolder\\{id}") }); }
            }
        }
        Ok(out)
    }
}

/// `"key"   "value"` lines of Steam's text files.
fn vdf<'a>(text: &'a str, key: &str) -> Vec<&'a str> {
    text.lines().filter_map(|l| {
        let p: Vec<&str> = l.trim().split('"').collect();
        (p.len() >= 5 && p[1].eq_ignore_ascii_case(key)).then(|| p[3])
    }).collect()
}

fn steam_games() -> Vec<App> {
    let mut buf = [0u16; 512];
    let mut n = 1024u32;
    let r = unsafe { RegGetValueW(HKEY_CURRENT_USER, w!("Software\\Valve\\Steam"), w!("SteamPath"), RRF_RT_REG_SZ, None,
        Some(buf.as_mut_ptr() as *mut _), Some(&mut n)) };
    if r.is_err() { return vec![]; }
    let steam = String::from_utf16_lossy(&buf[..(n as usize / 2).saturating_sub(1)]);
    let libs = fs::read_to_string(Path::new(&steam).join("steamapps/libraryfolders.vdf")).unwrap_or_default();
    let mut out = vec![];
    for lib in vdf(&libs, "path") {
        let Ok(files) = fs::read_dir(Path::new(&lib.replace("\\\\", "\\")).join("steamapps")) else { continue };
        for f in files.flatten().filter(|f| f.file_name().to_string_lossy().starts_with("appmanifest_")) {
            let t = fs::read_to_string(f.path()).unwrap_or_default();
            if let (Some(id), Some(name)) = (vdf(&t, "appid").first(), vdf(&t, "name").first()) {
                let tool = name.contains("Redistributable") || name.starts_with("Proton ") || name.starts_with("Steam Linux");
                if !tool && id.parse::<u32>().is_ok() { out.push(App { name: name.to_string(), target: format!("steam://rungameid/{id}") }); }
            }
        }
    }
    out
}

pub fn installed() -> Vec<App> { let mut a = start_menu().unwrap_or_default(); a.extend(steam_games()); a }

fn norm(s: &str) -> String {
    let s: String = s.to_lowercase().replace(['\'', '’', '™', '®'], "").chars().map(|c| if c.is_alphanumeric() { c } else { ' ' }).collect();
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Scores from here up are opened without asking Claude what was meant.
pub const SURE: u32 = 75;

fn typos(a: &str, b: &str) -> usize {
    let (a, b): (Vec<char>, Vec<char>) = (a.chars().collect(), b.chars().collect());
    let mut row: Vec<usize> = (0..=b.len()).collect();
    for i in 1..=a.len() {
        let mut diag = row[0];
        row[0] = i;
        for j in 1..=b.len() {
            let up = row[j];
            row[j] = (diag + (a[i - 1] != b[j - 1]) as usize).min(up + 1).min(row[j - 1] + 1);
            diag = up;
        }
    }
    row[b.len()]
}

fn score(query: &str, name: &str) -> u32 {
    let (q, n) = (norm(query), norm(name));
    if q.is_empty() || n.is_empty() { return 0; }
    let junk = ["uninstall", "readme", "documentation", "manual", "website", "release notes"];
    if junk.iter().any(|j| n.contains(j) && !q.contains(j)) { return 0; }
    let (qs, ns) = (q.replace(' ', ""), n.replace(' ', ""));
    if qs == ns { 100 }
    else if n.starts_with(&format!("{q} ")) { 90 }
    else if format!(" {n} ").contains(&format!(" {q} ")) { 80 }
    else if qs.len() >= 5 && typos(&qs, &ns) <= qs.len() / 5 { 75 }
    else if qs.len() >= 4 && q.split(' ').all(|w| n.split(' ').any(|x| x.starts_with(w))) { 65 }
    else { 0 }
}

pub fn find<'a>(apps: &'a [App], query: &str) -> Option<(&'a App, u32)> {
    apps.iter().map(|a| (a, score(query, &a.name))).filter(|(_, s)| *s > 0)
        .max_by_key(|(a, s)| (*s, std::cmp::Reverse(a.name.len())))
}

/// "open spotify", "can you launch spotify please" -> "spotify"
pub fn request(text: &str) -> Option<String> {
    let t = text.trim().trim_end_matches(['.', '!', '?']);
    if t.len() > 80 || t.contains('\n') { return None; }
    let mut w: Vec<&str> = t.split_whitespace().collect();
    let is = |s: &str, list: &[&str]| list.contains(&s.trim_matches(',').to_lowercase().as_str());
    while w.first().is_some_and(|s| is(s, &["hey", "can", "could", "you", "please", "pls", "claude", "gabriel"])) { w.remove(0); }
    while w.last().is_some_and(|s| is(s, &["please", "pls", "app", "now", "me", "for"])) { w.pop(); }
    if w.len() < 2 || !is(w[0], &["open", "launch", "start", "run"]) { return None; }
    w.remove(0);
    if is(w[0], &["up", "the", "my"]) && w.len() > 1 { w.remove(0); }
    Some(w.join(" "))
}

/// Names Claude asked to open with [[open:Name]].
pub fn markers(text: &str) -> Vec<String> {
    text.split("[[open:").skip(1).filter_map(|p| p.split_once("]]")).map(|(n, _)| n.trim().to_string())
        .filter(|n| !n.is_empty()).take(3).collect()
}

pub fn launch(app: &App) -> bool {
    let t = HSTRING::from(app.target.as_str());
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        ShellExecuteW(None, w!("open"), &t, None, None, SW_SHOWNORMAL).0 as isize > 32
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn list(n: &[&str]) -> Vec<App> { n.iter().map(|n| App { name: n.to_string(), target: String::new() }).collect() }
    #[test] fn matches_names() {
        let a = list(&["Spotify", "VALORANT", "Uninstall Spotify", "Google Chrome", "Visual Studio Code", "Counter-Strike 2", "Word", "WordPad", "Overwolf"]);
        let f = |q: &str| find(&a, q).map(|(a, _)| a.name.as_str());
        for (q, want) in [("spotify", "Spotify"), ("spotfy", "Spotify"), ("valorent", "VALORANT"), ("chrome", "Google Chrome"),
            ("counter strike", "Counter-Strike 2"), ("word", "Word"), ("over", "Overwolf"), ("studio code", "Visual Studio Code")] { assert_eq!(f(q), Some(want), "{q}"); }
        for q in ["a story", "", "cmd /c del", "C:\\Windows\\System32\\cmd.exe"] { assert_eq!(f(q), None, "{q}"); }
    }
    #[test] fn vague_requests_go_to_claude() {
        assert!(find(&list(&["Overwolf"]), &request("start over").unwrap()).unwrap().1 < SURE);
        assert!(find(&list(&["Spotify"]), &request("open spotfy").unwrap()).unwrap().1 >= SURE);
    }
    #[test] fn understands_requests() {
        assert_eq!(request("open spotify").as_deref(), Some("spotify"));
        assert_eq!(request("Can you launch the Google Chrome app please?").as_deref(), Some("Google Chrome"));
        assert_eq!(request("what is an open source licence"), None);
        assert_eq!(request("open"), None);
    }
    #[test] fn reads_markers() {
        assert_eq!(markers("Sure! [[open:Spotify]] enjoy"), vec!["Spotify"]);
        assert!(markers("[[open:Spot").is_empty());
    }
    #[test] fn lists_this_pc() {
        let a = installed();
        assert!(a.len() > 10 && a.iter().all(|a| a.target.starts_with("shell:AppsFolder\\") || a.target.starts_with("steam://rungameid/")));
        for q in ["spotify", "valorant", "notepad"] { println!("{q} -> {:?}", find(&a, q)); }
        println!("{} apps, {} steam games", a.len(), a.iter().filter(|a| a.target.starts_with("steam")).count());
        assert!(find(&a, "notepad").is_some());
    }
}
