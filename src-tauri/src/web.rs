//! Opens websites and searches in a browser. Only ordinary http(s) addresses, never files, programs or local addresses.
use windows::{core::*, Foundation::Uri, Win32::{System::Com::*, UI::{Shell::*, WindowsAndMessaging::SW_SHOWNORMAL}}};

#[derive(Debug, PartialEq, Clone)]
pub struct Page { url: String, pub label: String }

const BROWSERS: [(&str, &str); 5] = [("chrome", "chrome.exe"), ("edge", "msedge.exe"), ("firefox", "firefox.exe"), ("brave", "brave.exe"), ("opera", "opera.exe")];

/// "youtube.com/feed" or a full address. None for anything that isn't a plain public website.
pub fn site(text: &str) -> Option<Page> {
    let t = text.trim();
    if t.len() > 1500 || t.contains(|c: char| c.is_whitespace() || c.is_control() || matches!(c, '"' | '\\' | '<' | '>' | '`')) { return None; }
    let full = if t.contains("://") { t.to_string() } else { format!("https://{t}") };
    let u = Uri::CreateUri(&HSTRING::from(full)).ok()?;
    let host = u.Host().ok()?.to_string().to_lowercase();
    let end = host.rsplit_once('.')?.1;
    let public = end.len() >= 2 && end.starts_with(|c: char| c.is_alphabetic()) && !matches!(end, "local" | "localhost" | "internal" | "lan" | "home");
    let plain = matches!(u.SchemeName().ok()?.to_string().as_str(), "http" | "https") && u.UserName().ok()?.is_empty() && u.Password().ok()?.is_empty();
    let url = u.AbsoluteUri().ok()?.to_string();
    (public && plain && !url.contains(['"', ' '])).then(|| Page { url, label: host.trim_start_matches("www.").to_string() })
}

fn escape(s: &str) -> String {
    s.bytes().map(|b| if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") }).collect()
}

pub fn search(words: &str, youtube: bool) -> Option<Page> {
    let w: String = words.trim().chars().take(300).collect();
    if w.is_empty() { return None; }
    let (base, place) = if youtube { ("https://www.youtube.com/results?search_query=", "YouTube") } else { ("https://www.google.com/search?q=", "Google") };
    Some(Page { url: format!("{base}{}", escape(&w)), label: format!("{place} for \"{w}\"") })
}

/// Requests that need no thinking: "go to youtube.com", "search for cat videos on youtube".
pub fn request(text: &str) -> Option<Page> {
    let t = text.trim().trim_end_matches(['.', '!', '?']);
    if t.len() > 200 || t.contains('\n') { return None; }
    let mut w: Vec<&str> = t.split_whitespace().collect();
    let is = |s: Option<&&str>, l: &[&str]| s.is_some_and(|s| l.contains(&s.trim_matches(',').to_lowercase().as_str()));
    while is(w.first(), &["hey", "can", "could", "you", "please", "pls", "claude", "gabriel"]) { w.remove(0); }
    while is(w.last(), &["please", "pls"]) { w.pop(); }
    // "... in chrome": which browser is worked out separately
    if w.len() > 3 && is(w.get(w.len() - 2), &["in", "on", "with", "using"]) && BROWSERS.iter().any(|b| is(w.last(), &[b.0])) { w.truncate(w.len() - 2); }
    if is(w.first(), &["search"]) {
        w.remove(0);
        let mut yt = false;
        if w.len() > 2 && is(w.get(1), &["for"]) && is(w.first(), &["youtube", "google"]) { yt = is(w.first(), &["youtube"]); w.drain(..2); }
        else if is(w.first(), &["for", "up"]) { w.remove(0); }
        if w.len() > 2 && is(w.get(w.len() - 2), &["on", "in"]) && is(w.last(), &["youtube", "google"]) { yt = is(w.last(), &["youtube"]); w.truncate(w.len() - 2); }
        // "search for it" only makes sense to someone who followed the conversation
        if is(w.first(), &["it", "that", "this", "them", "these", "those"]) || w.contains(&"and") { return None; }
        return search(&w.join(" "), yt);
    }
    if is(w.first(), &["open", "visit"]) { w.remove(0); } else if w.len() > 2 && is(w.first(), &["go"]) && is(w.get(1), &["to"]) { w.drain(..2); } else { return None; }
    let [one] = w[..] else { return None };
    // other names with a dot in them, such as Node.js, are left to Claude
    let host = one.split("://").last()?.split(['/', '?', '#', ':']).next()?.to_lowercase();
    let known = ["com", "net", "org", "io", "gg", "tv", "nl", "be", "de", "uk", "eu", "co", "me", "app", "dev", "ai", "edu", "gov", "xyz", "info"];
    if known.contains(&host.rsplit_once('.')?.1) { site(one) } else { None }
}

/// What Claude asked to open with [[web:address]] and [[search:words]], in order.
/// The error is an address that was refused.
pub fn markers(text: &str) -> Vec<std::result::Result<Page, String>> {
    text.split("[[").skip(1).filter_map(|p| p.split_once("]]")).filter_map(|(m, _)| {
        let (kind, v) = m.split_once(':')?;
        match kind { "web" => Some(site(v).ok_or(v.chars().take(80).collect())), "search" => search(v, false).map(Ok), _ => None }
    }).take(3).collect()
}

/// The browser the user named, as in "in firefox" or "open chrome and ...". Otherwise the default one is used.
pub fn browser(text: &str) -> Option<&'static str> {
    let l = text.to_lowercase();
    let w: Vec<&str> = l.split_whitespace().map(|s| s.trim_matches(|c: char| !c.is_alphanumeric())).collect();
    let named = |i: usize| BROWSERS.iter().find(|b| b.0 == w[i]).map(|b| b.1);
    (1..w.len()).filter(|i| matches!(w[i - 1], "in" | "on" | "with" | "using" | "use" | "open" | "my" | "google" | "microsoft")).find_map(named)
}

/// A page already opens its browser, so "open chrome and search ..." needs no second window.
pub fn is_browser(app: &str) -> bool { app.to_lowercase().split_whitespace().any(|w| BROWSERS.iter().any(|b| b.0 == w)) }

pub fn open(p: &Page, browser: Option<&str>) -> bool {
    let run = |file: &str, arg: Option<&str>| unsafe {
        let (f, a) = (HSTRING::from(file), HSTRING::from(arg.unwrap_or("")));
        ShellExecuteW(None, w!("open"), &f, &a, None, SW_SHOWNORMAL).0 as isize > 32
    };
    unsafe { let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED); }
    browser.is_some_and(|b| run(b, Some(&p.url))) || run(&p.url, None)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn url(p: Option<Page>) -> String { p.map(|p| p.url).unwrap_or_default() }
    #[test] fn only_real_websites() {
        assert_eq!(url(site("youtube.com")), "https://youtube.com/");
        assert_eq!(url(site("https://www.roblox.com/games/1?a=b&c=d")), "https://www.roblox.com/games/1?a=b&c=d");
        assert_eq!(site("https://www.reddit.com/r/x").unwrap().label, "reddit.com");
        for bad in ["", "notepad", "file:///C:/Windows/System32/cmd.exe", "C:\\Windows\\notepad.exe", "javascript:alert(1)", "ms-settings:display", "https://localhost/x",
            "http://192.168.1.1/reboot", "http://2130706433/", "http://router.lan/", "https://google.com@evil.com/", "https://a.com/\" --flag", "steam://run/1", "ftp://a.com/x", "--version.com x"] {
            assert_eq!(site(bad), None, "{bad}");
        }
    }
    #[test] fn understands_requests() {
        for (q, want) in [("go to youtube.com", "https://youtube.com/"), ("Open twitch.tv please", "https://twitch.tv/"), ("open https://github.com/a", "https://github.com/a"),
            ("search for cute cats", "https://www.google.com/search?q=cute%20cats"), ("gabriel search up c++ & rust!", "https://www.google.com/search?q=c%2B%2B%20%26%20rust"),
            ("search minecraft music on youtube", "https://www.youtube.com/results?search_query=minecraft%20music"), ("search youtube for lofi", "https://www.youtube.com/results?search_query=lofi"),
            ("search valorant ranks in firefox", "https://www.google.com/search?q=valorant%20ranks")] { assert_eq!(url(request(q)), want, "{q}"); }
        for q in ["open spotify", "open node.js", "search for it", "go to sleep", "what is youtube.com", "search", "search for pizza and open the first result"] { assert_eq!(request(q), None, "{q}"); }
    }
    #[test] fn reads_markers() {
        let m = markers("Sure [[web:https://youtube.com]] and [[search:héllo]] [[open:Spotify]] [[web:file:///C:/x]] [[recap]]");
        assert_eq!((m.len(), m[1].as_ref().unwrap().url.as_str(), m[2].is_err()), (3, "https://www.google.com/search?q=h%C3%A9llo", true));
        assert!(markers("[[web:https://youtu").is_empty());
    }
    #[test] fn named_browser() {
        assert_eq!(browser("open chrome and go to youtube"), Some("chrome.exe"));
        assert_eq!(browser("search cats in Firefox."), Some("firefox.exe"));
        assert_eq!(browser("search for the movie brave"), None);
        assert!(is_browser("Google Chrome") && !is_browser("Spotify"));
    }
    /// What the real Claude does with everyday requests. Opens nothing.
    #[test] #[ignore] fn real_requests() {
        *crate::claude::SKIN.lock().unwrap() = crate::claude::GABRIEL;
        let t: Vec<_> = ["open youtube", "open chrome and search for the best valorant crosshair", "google how tall is mount everest", "find me lofi music on youtube",
            "open roblox website and spotify", "who are you?", "how tall is mount everest", "close chrome"].into_iter().map(|q| std::thread::spawn(move || {
            let mut a = String::new();
            crate::claude::Claude::default().ask(vec![serde_json::json!({ "type": "text", "text": q })], "sonnet", std::env::temp_dir().join("claude-buddy-test"),
                |o| match o { crate::claude::Out::Text(t) => a += &t, crate::claude::Out::Error(e) => a += &e, _ => {} });
            println!("> {q}\n{a}\n  opens: {:?} {:?} in {:?}\n", markers(&a), crate::apps::markers(&a), browser(q));
        })).collect();
        for t in t { t.join().unwrap(); }
    }
}
