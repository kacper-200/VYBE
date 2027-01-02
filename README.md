<p align="center">
  <img src="src-tauri/icons/128x128@2x.png" width="96" alt="VYBE icon" />
</p>

<h1 align="center">VYBE</h1>

<p align="center">
  A lightweight Windows music companion for <b>YouTube Music</b> and <b>Spotify</b>,
  built for gaming: an in-game overlay, global hotkeys and a tiny footprint.
</p>

<p align="center">
  <a href="https://github.com/kacper-200/VYBE/releases/latest"><b>Download for Windows</b></a>
  &nbsp;·&nbsp;
  <a href="https://github.com/kacper-200/VYBE/releases/tag/android-v1.0.0"><b>VYBE for Android</b></a>
</p>

---

## Features

- **YouTube Music**: the official player runs inside VYBE. Sign in once; your account,
  playlists and Premium work as usual.
- **Spotify**: controls the Spotify desktop app (Free or Premium).
- **Any app**: or control whatever Windows is currently playing (browser, YouTube Music app, …).
- **In-game overlay**: a small always-on-top card with cover art, title, artist, progress and
  controls. It never steals focus from your game. It can be click-through, dragged anywhere, and
  resized or made more transparent. Keep it on screen, or let it pop up for a few seconds only
  when the track changes.
- **Global hotkeys**: control music without leaving the game. All shortcuts can be customised.
- **Volume control**: slider, hotkeys, or the mouse wheel over the overlay.
- **Library**: favorites, playlists and listening history, stored locally with an automatic
  backup. Import any YouTube Music playlist by pasting its link.
- **Library file**: save favorites, playlists and stats to one file, as a backup or to move them
  between your PC and phone.
- **Listening stats**: listening time, plays, a per-day chart and your top tracks and artists for
  the last 7 days, 30 days or all time.
- **Three layouts**: a compact window, a wide one with a side menu and a now-playing bar, or two
  columns with the player next to your library.
- **Lyrics**: song lyrics under the player, from YouTube Music's Lyrics tab (can be turned off).
- **Separate stream volume (OBS)**: set how loud the music is on stream independently of what
  you hear. VYBE adjusts its audio source in OBS through OBS's built-in WebSocket server (OBS 28+)
  and can create that source for you. No extra audio software needed.
- **Polish and English**: the interface follows your Windows language, or pick one in Settings.
- **Discord status**: shows "Listening to VYBE" with the current song (optional).
- **Game-friendly**: no stutter while a game is focused, low CPU/RAM use, optional
  hardware-acceleration off switch, tray mode and start with Windows.
- **Safe**: no game injection, no DirectX/Vulkan hooks, no memory access. VYBE is a normal
  desktop window, so it doesn't interfere with anti-cheat.

## Download & install

1. Go to **[Releases](https://github.com/kacper-200/VYBE/releases/latest)** and download
   `VYBE_x.y.z_x64-setup.exe` (installer) or `VYBE_x.y.z_x64-portable.zip` (no install).
2. Run the installer. No administrator rights are needed.
3. Windows may show **"Windows protected your PC"** because VYBE isn't code-signed. Click
   **More info → Run anyway**.

**Requirements:** Windows 10 or 11 (64-bit). The WebView2 runtime is included with Windows 10/11;
the installer fetches it automatically if missing.

**Updates:** VYBE checks GitHub for new releases and shows your version and the latest one in
**Settings → Updates**. With *Automatic updates* on (default), a new version downloads in the
background and installs when you quit VYBE, never mid-game. You can also click **Check now** /
**Update now**. Every update is signature-verified before it installs. (Versions before 1.0.3
have no updater; install 1.0.3 once manually.)

**Uninstall:** *Settings → Apps → VYBE → Uninstall*. The uninstaller can also remove your
VYBE data.

## Getting started

Pick your music source in **Settings → Music source**:

| Source | What you need |
| --- | --- |
| **YouTube Music** | Nothing else. A YouTube Music window opens on first launch; sign in there. Closing it keeps the music playing. |
| **Spotify** | The Spotify desktop app, running (it can be minimized). |
| **Any app** | Any player that shows up in Windows' media controls. |

Turn on the overlay in **Settings → Gaming overlay** or press **Ctrl + Alt + H**.

## Default hotkeys

They work while a game is focused and can be changed in **Settings → Global shortcuts**.

| Action | Shortcut |
| --- | --- |
| Play / Pause | Ctrl + Alt + Space |
| Next track | Ctrl + Alt + → |
| Previous track | Ctrl + Alt + ← |
| Volume up / down | Ctrl + Alt + ↑ / ↓ |
| Show / hide overlay | Ctrl + Alt + H |

If another program already uses a combination, VYBE tells you in Settings so you can pick
another one. On keyboards with **AltGr** (Polish, German, Czech, …) Windows treats Ctrl+Alt+key
as AltGr+key, so VYBE refuses combinations that would type a character, such as Ctrl+Alt+O,
which is "ó" on a Polish keyboard.

## Stream volume in OBS

Keep the music on stream at its own level, no matter how loud you listen:

1. In OBS (28 or newer): **Tools → WebSocket Server Settings → Enable WebSocket server**.
   Click **Show Connect Info** and copy the password.
2. In VYBE: **Settings → Stream volume (OBS)**, turn it on and paste the password.
3. Click **Create VYBE source in OBS** (or pick an existing source that captures VYBE).
4. Set **On stream**. The slider also appears under the volume on the player.

VYBE then sets the OBS source's volume so the stream stays at that level when you change your
own volume. If OBS also records **Desktop Audio**, the music gets there too at your own volume:
capture your game with **Application Audio Capture** instead, or mute Desktop Audio.

## VYBE for Android

A companion app that controls **YouTube Music** on your phone and adds VYBE's library and listening
stats. Lists play in the background, with the screen off, without opening YouTube Music. It has no
internet permission: everything stays on the phone.

1. Download the APK from the
   [Android release](https://github.com/kacper-200/VYBE/releases/tag/android-v1.0.0) and open it
   (Android 8 or newer, YouTube Music installed).
2. Turn on **notification access** when VYBE asks. It's the only way Android shows what other apps
   play; VYBE doesn't read notifications. Greyed out? **App info → ⋮ → Allow restricted settings**.
3. To bring your PC library along: **Settings → Library file → Export** on the PC, copy the file to
   the phone, **Settings → Library file → Import** there.

YouTube Music doesn't tell other apps the link of a track, so tracks saved on the phone open its
search; tracks from the PC library start directly. Tested on Android 16; Spotify is untested.

To build it: `cd android`, then `gradlew assembleDebug` (JDK 17+ and the Android SDK 36).

## Troubleshooting

**I can't see the overlay in my game.**
The overlay works in **windowed** and **borderless fullscreen** modes. In *exclusive fullscreen*,
Windows draws the game above every other window. Switch the game to borderless; hotkeys keep
working either way.

**Music stutters while gaming.**
VYBE keeps its player running at full speed in the background. If you still hear stutter in a
very GPU-heavy game, turn off **Settings → Gaming performance → Hardware acceleration** and
restart VYBE.

**Spotify volume control doesn't appear.**
Windows creates Spotify's volume control after Spotify has played something. Press play once.

**YouTube Music asks "Are you still listening?"**
VYBE shows a *Continue* button in the player when that happens.

## Privacy

- VYBE never downloads, records or redistributes audio. Playback is done by YouTube Music or
  Spotify themselves.
- Your settings, favorites, playlists and history are stored only on your PC
  (`%APPDATA%\pl.veltrona.vybe`). Nothing is sent anywhere.
- The YouTube Music sign-in lives in VYBE's own browser profile (`%LOCALAPPDATA%\pl.veltrona.vybe`).
- Discord status is optional and only talks to the Discord app on your PC.

---

## Building from source

Requirements: Node.js 20+, Rust (stable, MSVC toolchain) and Visual Studio Build Tools with
the C++ workload.

```powershell
npm install
npm run tauri dev                # run in development
npm run tauri build              # production build + NSIS installer
cd src-tauri; cargo test --lib   # backend unit tests
```

The installer is written to `src-tauri\target\release\bundle\nsis\`, and the standalone exe to
`src-tauri\target\release\VYBE.exe`.

### Releasing an update

Releases are built and signed locally. Updates are signed with a private key that must stay
outside the repository; the public key is in `tauri.conf.json`.

```powershell
$env:TAURI_SIGNING_PRIVATE_KEY = Get-Content "$env:USERPROFILE\.tauri\vybe-updater.key" -Raw
$env:TAURI_SIGNING_PRIVATE_KEY_PASSWORD = ""
npm run tauri build                                   # also writes VYBE_x.y.z_x64-setup.exe.sig
python scripts/make-latest-json.py "What changed"     # writes release/latest.json
```

Release notes go in `release-notes/vX.Y.Z.md`. Upload the installer, a zip of `VYBE.exe` and
`latest.json` to a new GitHub release. The app reads `releases/latest/download/latest.json`, so
only the latest published release is offered. Losing the private key means existing installs can
no longer verify updates, so back it up.

### How it works

Built with **Tauri 2** (Rust), **React + TypeScript** and **SQLite**.

- **YouTube Music:** the official `music.youtube.com` player runs in a WebView2 window. A small
  read-only bridge script reads the page's Media Session metadata and `<video>` state and
  triggers the page's own media-key handlers. The page can call exactly one VYBE command
  (`ytm_report`); this is enforced by a Tauri capability scoped to `https://music.youtube.com/*`.
  Ads are detected from the player's own state and kept out of history; nothing is skipped or
  blocked.
- **Spotify / any app:** Windows *Global System Media Transport Controls* (GSMTC), event-driven.
  Spotify volume uses the Windows audio mixer (WASAPI audio sessions). Spotify's web player
  can't be embedded because it needs Widevine DRM, which WebView2 doesn't provide.
- **Overlay:** a separate transparent, always-on-top tool window. It uses `WS_EX_NOACTIVATE`,
  and `WM_MOUSEACTIVATE` returns `MA_NOACTIVATE`, so clicks never activate it. Passive mode uses
  `WS_EX_TRANSPARENT` (click-through).
- **No stutter while gaming:** WebView2 runs without occlusion/background throttling
  (`CalculateNativeWinOcclusion`, `IntensiveWakeUpThrottling` and
  `UseEcoQoSForBackgroundProcess` disabled; `--disable-renderer-backgrounding`,
  `--disable-backgrounding-occluded-windows`, `--disable-background-timer-throttling`). VYBE
  also turns off EcoQoS for its own WebView2 processes and keeps them at normal priority, never
  above the game.
- **Discord:** Rich Presence over the local Discord IPC pipe, rate-limited. The application ID
  is in `src-tauri/src/discord.rs`.

```
src/                     React UI
  App.tsx, pages/        main window: Player, Library, Settings
  overlay.tsx            overlay window
  lib/                   typed IPC + event hooks
src-tauri/src/
  lib.rs, commands.rs    app setup, IPC commands
  settings.rs, db.rs     settings model, SQLite storage
  player/                player state, YouTube Music bridge, GSMTC, app volume
  overlay.rs             overlay window (Win32 no-activate handling)
  shortcuts.rs, tray.rs  global hotkeys, tray menu
  discord.rs             Discord Rich Presence
  win_perf.rs            keeps WebView2 un-throttled during games
src-tauri/capabilities/  per-window permissions
```

## License

[MIT](LICENSE) © 2026 Veltrona

---

<sub>VYBE is an independent project and is not affiliated with, endorsed by, or sponsored by
YouTube, Google, Spotify or Discord. All trademarks belong to their respective owners.</sub>
