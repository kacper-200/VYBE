# VYBE

A compact Windows music companion for **YouTube Music** with an optional in-game overlay,
global hotkeys, a tray icon and a local library. Built with Tauri 2, Rust, React + TypeScript
(strict) and SQLite.

## How YouTube Music is integrated

VYBE does **not** download, extract, proxy or redistribute audio, and uses no private API.

- **YouTube Music in VYBE (default):** the official `music.youtube.com` web player runs in its own
  VYBE window (WebView2 / Edge engine). You sign in there once; Premium, ads, quality and
  restrictions are all handled by YouTube itself. A small bridge script only *reads* what the page
  already publishes (Media Session metadata, `<video>` state) and triggers the page's own media-key
  handlers (the same actions as a hardware Next/Play key). The page can call exactly one VYBE
  command (`ytm_report`), enforced by a Tauri capability scoped to `https://music.youtube.com/*`.
  Closing that window only hides it; playback continues.
- **Windows media session (GSMTC):** fallback that reads/controls whatever Windows reports as
  "now playing" (YouTube Music in Edge/Chrome/Opera or its installed PWA) through
  `GlobalSystemMediaTransportControlsSessionManager`. Event-driven, no injection. Useful if Google
  sign-in is ever refused inside the embedded window, and it uses far less RAM.

- **Spotify:** controls the Spotify desktop app (Microsoft Store or classic installer; Free or
  Premium) through its Windows media session, even when another app is Windows' "current"
  session. Title, artist, cover, progress, play/pause/next/previous/seek. Volume uses the Windows
  volume mixer for Spotify (Spotify creates its mixer entry after it first plays). Library tracks
  and VYBE search open `spotify:search:` in the app. Spotify's web player cannot be embedded
  (it requires Widevine DRM, which WebView2 does not provide), so the Spotify app must be
  running; it can stay minimized. VYBE's Discord status is skipped in this mode because Discord's
  own Spotify integration already shows the song.

Ads (non-Premium) are detected read-only from the player's own state and kept out of
history/favorites. Nothing is skipped or blocked.

## Overlay

A separate borderless, transparent, always-on-top tool window (`WS_EX_NOACTIVATE`,
`WM_MOUSEACTIVATE → MA_NOACTIVATE`): clicking or dragging it never takes focus from the game,
and it never appears in Alt-Tab or the taskbar. **No injection, no DirectX/Vulkan hooks, no game
memory access.**

- Interactive mode: buttons clickable, drag anywhere to move (position saved as "custom").
- Passive mode: click-through (`WS_EX_TRANSPARENT`), display only.
- Size S/M/L, opacity 20–100 %, corner presets, progress bar & connection dot toggles.
- Progress runs as one CSS animation re-keyed only on state changes (no per-frame JS).

**Limitation:** works over *windowed* and *borderless fullscreen* games. Games in **exclusive
fullscreen** own the display and Windows does not composite other windows above them. Switch the
game to borderless/windowed to see the overlay (hotkeys still work either way).

## Volume

Slider + mute on the Player page, mouse wheel over the overlay (interactive mode), and global
hotkeys (Ctrl+Alt+Up / Ctrl+Alt+Down, ±5). Uses YouTube Music's own player volume. VYBE remembers
the level and re-applies it after each page load (queued tracks load a fresh page). In
"Windows media session" mode use the app's own volume.

## Music stutter in games

Symptom: audio stutters while a fullscreen game is focused and recovers when the Start menu opens.
Cause: Chromium/WebView2 treats the hidden, game-covered player as an occluded background page:
lower priority, Windows Efficiency mode (EcoQoS) and throttled timers. The page then can't refill
the audio buffer in time. VYBE now:

- starts WebView2 with `CalculateNativeWinOcclusion`, `IntensiveWakeUpThrottling` and
  `UseEcoQoSForBackgroundProcess` disabled, plus `--disable-renderer-backgrounding`,
  `--disable-backgrounding-occluded-windows` and `--disable-background-timer-throttling`;
- turns off power throttling (EcoQoS) for its **own** WebView2 processes and keeps them at normal
  priority (never above the game);
- offers *Settings → Gaming performance → Hardware acceleration* (off = `--disable-gpu`, applied
  on restart) for GPU-heavy games.

## Discord Rich Presence

While music plays, Discord shows "Listening to VYBE" with the song title, artist, album art, a
progress bar and an optional "Listen on YouTube Music" button. It is cleared on pause, during
ads and on exit. It talks to the local Discord desktop app over its IPC pipe
(`\\.\pipe\discord-ipc-N`), with no token or login, and stays under Discord's rate limit
(max one update per 4 s, coalesced). Settings → *Discord status* turns it on/off.

Application ID `1580020914249273417` (Discord Developer Portal → application "VYBE") is set in
`src-tauri/src/discord.rs`. Tracks without web artwork fall back to an art asset named `vybe`;
upload `app-icon.png` under that name in the portal (Rich Presence → Art Assets).

## Default shortcuts (configurable, global: work while a game is focused)

| Action | Default |
| --- | --- |
| Play / Pause | Ctrl + Alt + Space |
| Next track | Ctrl + Alt + Right |
| Previous track | Ctrl + Alt + Left |
| Show / hide overlay | Ctrl + Alt + O |

If another app already owns a combination, VYBE shows it inline in Settings; click the shortcut
and press a new one (Esc cancels, Backspace disables).

## Data

Per Windows user, nothing hardcoded:

- `%APPDATA%\pl.veltrona.vybe\vybe.db`: settings, favorites, playlists, history (track
  references only).
- `%LOCALAPPDATA%\pl.veltrona.vybe\EBWebView`: the YouTube Music browser profile (sign-in
  cookies).

## Development

Developer-only requirements: Node 20+, Rust (stable, MSVC), Visual Studio Build Tools with the
C++ workload, WebView2 (preinstalled on Windows 10/11).

```powershell
npm install
npm run tauri dev                # run in development
npm run tauri build              # production build + installer
cd src-tauri; cargo test --lib   # backend unit tests
```

Outputs:

- Installer: `src-tauri\target\release\bundle\nsis\VYBE_1.0.0_x64-setup.exe`
- Portable exe: `src-tauri\target\release\VYBE.exe`
- Ready-to-share copies: `release\`

`scripts\make-icon.ps1` regenerates the icon (`npx tauri icon app-icon.png`);
`scripts\wintest.ps1` is the Win32 harness used for integration testing (window styles,
synthetic hotkeys, clicks, captures).

## Distributing to friends

Send `release\VYBE_1.0.0_x64-setup.exe`. It installs per-user (no admin) to
`%LOCALAPPDATA%\VYBE`, adds a Start-menu shortcut and an entry in *Settings → Apps*. Uninstalling
removes the program; the uninstaller has an option to also delete user data. If WebView2 is
missing (very old Windows 10), the installer downloads it from Microsoft.

The build is **not code-signed**, so SmartScreen shows "Windows protected your PC" →
*More info → Run anyway*. A code-signing certificate removes that.

`release\VYBE_1.0.0_x64-portable.zip` contains a single `VYBE.exe` that runs without installing
(needs the WebView2 runtime, which Windows 10/11 already have). Its data lives in the same
per-user folders as the installed version.

## Project layout

```
src/                     React UI (strict TS)
  App.tsx, pages/        main window: Player, Library, Settings
  overlay.tsx            overlay window
  lib/api.ts, hooks.ts   typed IPC + event hooks (push-based, no polling)
src-tauri/src/
  lib.rs                 app setup, state, window events
  commands.rs            IPC commands
  settings.rs, db.rs     settings model, SQLite storage (+ tests)
  player/mod.rs          shared player state, local queue, dispatch
  player/ytm.rs          embedded YouTube Music window + bridge
  player/ytm_inject.js   read-only bridge script
  player/gsmtc.rs        Windows media session (WinRT)
  overlay.rs             overlay window + Win32 no-activate handling
  shortcuts.rs           global hotkeys + conflict reporting
  tray.rs                tray icon/menu
src-tauri/capabilities/  per-window permissions (main / overlay / remote YTM page)
```
