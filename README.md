# Claude Desk Buddy

A little pixel-art Claude buddy that lives on your Windows desktop. He walks around, answers questions, opens your apps, puts on headphones when you play music, and sets up his own PC when you play a game.

![The buddy walking, talking, sleeping, listening to music, thinking, being dragged and gaming](docs/poses.png)

## Install

1. Download `Claude-Buddy.exe` from the [latest release](https://github.com/smash-monkee/Claude-Desk-Buddy/releases/latest).
2. Double-click it. He installs himself and drops onto your screen.
3. If Windows says it "protected your PC", choose **More info > Run anyway**. This appears because the exe isn't signed. If you'd rather not, you can [build it yourself](#build-it-yourself).

**You need:** 64-bit Windows 10 or 11. Windows 10 may also need Microsoft's free [WebView2 Runtime](https://developer.microsoft.com/microsoft-edge/webview2/).

**To ask him questions** you also need [Claude Code](https://claude.com/claude-code) installed and logged in: run `claude` in a terminal once. Everything else works without it.

## How to use him

| Do this | What happens |
|---|---|
| Click him | A chat bubble opens. Type, then press Enter. Shift+Enter adds a line, Esc closes it. |
| Type `open spotify` | He opens that app. This works for Start menu apps and Steam games, and small typos are fine. |
| Drag him | Drop him anywhere. He falls and lands on a window or the bottom of the screen. |
| Play music | After 5 to 30 seconds he sits down and puts on headphones. |
| Start Valorant or a Steam game | He runs to his desk and starts gaming too. |
| Leave him alone | He strolls, sits, naps and hops between windows and monitors. |

With two monitors, his desk goes on the second one, so he doesn't cover your game. With one monitor it goes in the bottom-right corner, and a game in exclusive fullscreen will hide him.

### Tray icon

Right-click the icon near the clock to change his size or the Claude model, hide him, or quit. You can also turn these on or off:

- **Start with Windows** (on by default)
- **Chat when clicked**
- **Browser audio counts as music**: untick it if YouTube videos shouldn't trigger the headphones

## Privacy

- Your questions go to Claude through your own Claude Code login and count toward your plan's usage.
- He checks which windows are open and where, whether media is playing, and whether a game is running. That stays on your PC. He doesn't read window titles or what's on your screen.
- For games, he only looks at Steam's "running" flag and the list of running programs. He never opens or changes a game.
- He can only open installed apps and games. He can't run commands or open files.

## Uninstall

1. In the tray menu, untick **Start with Windows**, then choose **Quit**.
2. Delete `%LOCALAPPDATA%\Programs\ClaudeBuddy` and `%APPDATA%\claude-buddy`.

## Build it yourself

You need [Rust](https://rustup.rs) with the `x86_64-pc-windows-gnu` toolchain, and [MSYS2](https://www.msys2.org) in `C:\msys64` with `mingw-w64-ucrt-x86_64-gcc`. Then run `build.cmd`, which creates `Claude Buddy.exe`.

- `src-tauri/`: the app, written in Rust with Tauri (movement, detection, chat, app opening)
- `ui/`: the pixel art and the chat bubble
- `launcher/`: packs everything into one exe

To run the tests, put `C:\msys64\ucrt64\bin` first on your PATH and run `cargo test` in `src-tauri`. To fake music and games, start `claude-buddy.exe --sim file.json` with a file containing `{"music":true,"game":false}`.

---

This is an unofficial fan project, not made or endorsed by Anthropic. Claude and the Claude Code mascot belong to Anthropic.
