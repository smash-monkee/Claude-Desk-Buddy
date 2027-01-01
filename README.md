# Claudefied Buddies

A little pixel-art buddy, powered by Claude, that lives on your Windows desktop. He walks around, answers questions, opens your apps and websites, puts on headphones when you play music, and sets up his own PC when you play a game. He can also comment on your Roblox games, and he has a second skin: Gabriel, a biblically accurate angel.

![The buddy walking, talking, sleeping, listening to music, thinking, being dragged and gaming](docs/poses.png)

## Install

1. Download `Claudefied-Buddies.exe` from the [latest release](https://github.com/smash-monkee/Claudefied-Buddies/releases/latest).
2. Double-click it. He installs himself and drops onto your screen.
3. If Windows says it "protected your PC", choose **More info > Run anyway**. This appears because the exe isn't signed. If you'd rather not, you can [build it yourself](#build-it-yourself).

**Updating?** Choose **Quit** in his tray menu first, then run the new exe. Your settings stay. (This project used to be called Claude Desk Buddy.)

**You need:** 64-bit Windows 10 or 11. Windows 10 may also need Microsoft's free [WebView2 Runtime](https://developer.microsoft.com/microsoft-edge/webview2/).

**To ask him questions** you also need [Claude Code](https://claude.com/claude-code) installed and logged in: run `claude` in a terminal once. Everything else works without it.

## How to use him

| Do this | What happens |
|---|---|
| Click him | A chat bubble opens. Type, then press Enter. Shift+Enter adds a line, Esc closes it. |
| Type `open spotify` | He opens that app. This works for Start menu apps and Steam games, and small typos are fine. |
| Type `search for cute cats` or `go to youtube.com` | He opens it in your browser. Add `in firefox` (or Chrome, Edge, Brave, Opera) to pick one, or just say what you want, like "find me lofi on YouTube". |
| Click him, then **Skins** | Pick how he looks: Claude or Gabriel. |
| Drag him | Drop him anywhere. He falls and lands on a window or the bottom of the screen. |
| Play music | After 5 to 30 seconds he sits down and puts on headphones. |
| Start Valorant or a Steam game | He runs to his desk and starts gaming too. |
| Play a Roblox game | He watches and says something about it every minute (see below). |
| Finish a VALORANT match | Ask for a recap and he gives you tips (see below). |
| Leave him alone | He strolls, sits, naps and hops between windows and monitors. |

With two monitors, his desk goes on the second one, so he doesn't cover your game. With one monitor it goes in the bottom-right corner, and a game in exclusive fullscreen will hide him.

### VALORANT recaps (experimental)

This is new and hasn't been tried much on real matches yet.

1. In the tray menu, tick **Watch my VALORANT matches (for recaps)**. It's off by default.
2. Play. During a match he sits on his beanbag with popcorn. A blinking red dot means he's taking screenshots.
3. When a **!** appears above him after the match, click him and press **Recap**, or ask something like "what should I work on?" You can ask follow-up questions in the same chat.

He sees a few moments from each round, not video or sound, so he can miss things. He doesn't give advice during a match, and he only remembers the last match until you quit him.

### Roblox commentary

1. In the tray menu, tick **Watch me play Roblox (a comment every minute)**. It's off by default.
2. Join a game. He works out which one it is, sits down with his popcorn, and after about 20 seconds says his first line in a small bubble. After that he comments once a minute.
3. Click him to talk about the game. He can see your latest screenshot, so "what game is this?" or "what should I do here?" works.

He stays quiet while you chat with him, when Roblox isn't the window in front, and after 3 minutes without keyboard or mouse input (a controller doesn't count as input). He can't see a game on a rotated monitor.

Every comment is a question to Claude with a picture, so an hour of playing is about 60 messages on your plan. Haiku, in the tray's **Model** menu, uses less but makes more mistakes.

### Gabriel, the biblically accurate angel

![The angel version floating, talking, sleeping under his wings, listening to music and gaming](docs/angel.png)

Click him and press **Skins**, or use **Skin** in the tray menu: one burning eye, six wings and turning wheels covered in more eyes. He does everything he normally does, and goes by Gabriel when you talk to him. Be not afraid.

### Tray icon

Right-click the icon near the clock to change his skin, his size or the Claude model, hide him, or quit. You can also turn these on or off:

- **Start with Windows** (on by default)
- **Chat when clicked**
- **Browser audio counts as music**: untick it if YouTube videos shouldn't trigger the headphones

## Privacy

- Your questions go to Claude through your own Claude Code login and count toward your plan's usage.
- He checks which windows are open and where, whether media is playing, and whether a game is running. That stays on your PC. He doesn't read window titles, and he doesn't look at your screen unless you turn on VALORANT recaps or Roblox commentary.
- **VALORANT recaps** (off by default): during a match, and only while VALORANT is in front, he takes a screenshot every 1.5 seconds and keeps up to 4 per round in memory. Anything drawn over the game, such as chat or notifications, can be in them. Nothing is sent until you ask for a recap; then the pictures go to Claude, and Claude Code keeps that conversation on your PC like any other. He reads VALORANT's log file to know when rounds start and end.
- **Roblox commentary** (off by default): while you're in a game and Roblox is in front, he takes a screenshot every 5 seconds and keeps the last 12 in memory. Once a minute, four of them go to Claude in one picture, and the newest one goes along when you ask him something during a game. Anything on that part of the screen, such as the game's chat or notifications, can be in them. Comments aren't saved on your PC; chats are, like any other Claude Code conversation. He reads Roblox's log file to see which game you joined, and sends that game's public ID to Roblox to get its name.
- For games, he only looks at Steam's "running" flag and the list of running programs. He never opens or changes a game.
- He can only open installed apps and games, normal website addresses and Google or YouTube searches, and only when you ask. He can't run commands, open files or see what's on the page.

## Uninstall

1. In the tray menu, untick **Start with Windows**, then choose **Quit**.
2. Delete `%LOCALAPPDATA%\Programs\ClaudeBuddy` and `%APPDATA%\claude-buddy`.

## Build it yourself

You need [Rust](https://rustup.rs) with the `x86_64-pc-windows-gnu` toolchain, and [MSYS2](https://www.msys2.org) in `C:\msys64` with `mingw-w64-ucrt-x86_64-gcc`. Then run `build.cmd`, which creates `Claudefied Buddies.exe`.

- `src-tauri/`: the app, written in Rust with Tauri (movement, detection, chat, app opening)
- `ui/`: the pixel art and the chat bubble
- `launcher/`: packs everything into one exe

To run the tests, put `C:\msys64\ucrt64\bin` first on your PATH and run `cargo test` in `src-tauri`. To fake music and games, start `claude-buddy.exe --sim file.json` with a file containing `{"music":true,"game":false}`.

---

This is an unofficial fan project, not made or endorsed by Anthropic. Claude and the Claude Code mascot belong to Anthropic.
