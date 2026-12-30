// VYBE bridge for the official music.youtube.com web player.
// Runs inside VYBE's own YouTube Music window. It only *reads* what the page
// already publishes (Media Session metadata + the <video> element state) and
// triggers the page's own transport controls. It never touches audio data.
(() => {
  if (location.hostname !== 'music.youtube.com' || window.__vybe) return;

  // VYBE navigates this window itself (queue / library playback). The page's
  // "Leave site?" confirmation would silently block that in a hidden window,
  // so leave-confirmations are not registered here.
  try {
    const origAdd = window.addEventListener;
    window.addEventListener = function (type, listener, opts) {
      if (type === 'beforeunload') return;
      return origAdd.call(this, type, listener, opts);
    };
    Object.defineProperty(window, 'onbeforeunload', { configurable: true, get() { return null; }, set() {} });
  } catch (_) { /* best effort */ }

  const handlers = Object.create(null);
  // Track-relative position as YouTube Music publishes it for Windows' media
  // controls (setPositionState). Used as a fallback timing source.
  let posState = null;
  try {
    // Capture the handlers YouTube Music registers for media keys so VYBE can
    // trigger exactly the same actions as a hardware media key would.
    const orig = MediaSession.prototype.setActionHandler;
    MediaSession.prototype.setActionHandler = function (action, handler) {
      handlers[action] = handler;
      return orig.call(this, action, handler);
    };
    const origPos = MediaSession.prototype.setPositionState;
    if (typeof origPos === 'function') {
      MediaSession.prototype.setPositionState = function (st) {
        try {
          posState = st && Number.isFinite(st.duration) && Number.isFinite(st.position)
            ? { duration: st.duration, position: st.position, rate: st.playbackRate || 1, at: performance.now() }
            : null;
        } catch (_) {}
        return origPos.call(this, st);
      };
    }
    const desc = Object.getOwnPropertyDescriptor(MediaSession.prototype, 'metadata');
    if (desc && desc.set) {
      Object.defineProperty(MediaSession.prototype, 'metadata', {
        configurable: true,
        enumerable: desc.enumerable,
        get() { return desc.get.call(this); },
        set(v) { desc.set.call(this, v); queue('metadata'); },
      });
    }
  } catch (_) { /* best effort */ }

  const MAX = 300;
  const str = (v) => (typeof v === 'string' && v.trim() ? v.trim().slice(0, MAX) : null);
  const video = () => document.querySelector('video');

  const stillThereVisible = () => {
    const el = document.querySelector('ytmusic-you-there-renderer');
    if (!el) return false;
    const dlg = el.closest('tp-yt-paper-dialog') || el;
    return dlg.offsetParent !== null && getComputedStyle(dlg).display !== 'none';
  };

  // Volume through the page's own player API (what YouTube Music's slider
  // uses), so it persists across tracks; fall back to the media element.
  const player = () => {
    const mp = document.getElementById('movie_player');
    return mp && typeof mp.setVolume === 'function' ? mp : null;
  };
  // The volume the user chose. Every VYBE queue track is a fresh page load, and
  // the page starts each one at its own default (100), so this has to be known
  // before any media element exists: sessionStorage carries it across page
  // loads, and VYBE passes the saved value when it creates the window.
  const VOLUME_KEY = '__vybe_volume';
  const validVolume = (n) => (typeof n === 'number' && Number.isFinite(n) && n >= 0 && n <= 100 ? Math.round(n) : null);
  let wanted = validVolume(window.__vybeInitialVolume);
  try {
    const saved = sessionStorage.getItem(VOLUME_KEY);
    if (saved !== null && validVolume(Number(saved)) !== null) wanted = validVolume(Number(saved));
  } catch (_) {}
  const remember = (n) => {
    wanted = n;
    try { sessionStorage.setItem(VOLUME_KEY, String(n)); } catch (_) {}
  };

  // Only the user may change the volume from inside the page: YouTube Music's
  // slider (drag, click, wheel) or its -/= shortcuts. Anything else is the
  // page initialising itself.
  let sliderHeld = false;
  let userVolumeAt = -Infinity;
  const userAdjusting = () => sliderHeld || performance.now() - userVolumeAt < 1000;
  const onVolumeControl = (e) => e.composedPath().some((el) =>
    /volume/i.test(`${el.id || ''} ${(el.getAttribute && el.getAttribute('class')) || ''}`));
  document.addEventListener('pointerdown', (e) => {
    if (e.isTrusted && onVolumeControl(e)) { sliderHeld = true; userVolumeAt = performance.now(); }
  }, true);
  for (const ev of ['pointerup', 'pointercancel']) {
    document.addEventListener(ev, () => {
      if (sliderHeld) { sliderHeld = false; userVolumeAt = performance.now(); }
    }, true);
  }
  document.addEventListener('wheel', (e) => {
    if (e.isTrusted && onVolumeControl(e)) userVolumeAt = performance.now();
  }, { capture: true, passive: true });
  document.addEventListener('keydown', (e) => {
    if (e.isTrusted && (['-', '=', '+'].includes(e.key) || onVolumeControl(e))) userVolumeAt = performance.now();
  }, true);

  // Hard ceiling, applied before a single sample is heard: the element never
  // gets louder than the chosen volume, whatever the page sets. (The player
  // may go lower: it normalises loud tracks.)
  let volumeDesc = null;
  try {
    const d = Object.getOwnPropertyDescriptor(HTMLMediaElement.prototype, 'volume');
    if (d && d.get && d.set) {
      Object.defineProperty(HTMLMediaElement.prototype, 'volume', {
        configurable: true,
        enumerable: d.enumerable,
        get() { return d.get.call(this); },
        set(v) { d.set.call(this, wanted !== null && !userAdjusting() && v > wanted / 100 ? wanted / 100 : v); },
      });
      volumeDesc = d;
    }
  } catch (_) { /* best effort */ }

  const setPlayerVolume = (mp, n) => {
    // The ceiling may have lowered the element while the player still thinks
    // it is at `n`; step away first so the player really applies it.
    if (Number(mp.getVolume()) === n) mp.setVolume(n > 0 ? n - 1 : 1);
    mp.setVolume(n);
  };

  // Bring the page back to the chosen volume. Bounded, so it can never end up
  // in an endless tug-of-war with the page (the ceiling holds regardless).
  let fixes = [];
  const enforceVolume = (el) => {
    if (wanted === null || userAdjusting()) return;
    const cap = wanted / 100;
    if (el && volumeDesc && volumeDesc.get.call(el) > cap + 0.001) volumeDesc.set.call(el, cap);
    const mp = player();
    try {
      if (!mp || Number(mp.getVolume()) === wanted) return;
      const now = performance.now();
      fixes = fixes.filter((t) => now - t < 3000);
      if (fixes.length >= 10) return;
      fixes.push(now);
      mp.setVolume(wanted);
    } catch (_) {}
  };
  // Called for every `volumechange`: adopt the user's own change, undo others.
  const volumeChanged = (el) => {
    if (!userAdjusting()) { enforceVolume(el); return; }
    const n = validVolume(pageVolume().volume);
    if (n !== null) remember(n);
  };

  const pageVolume = () => {
    const mp = player();
    const v = video();
    try {
      if (mp) return { volume: Number(mp.getVolume()), muted: !!mp.isMuted() };
    } catch (_) {}
    return v ? { volume: Math.round(v.volume * 100), muted: v.muted } : { volume: null, muted: false };
  };
  // Report the chosen volume, never the page's momentary default.
  const volumeState = () => {
    const s = pageVolume();
    if (s.volume !== null && wanted !== null && !userAdjusting()) s.volume = wanted;
    return s;
  };
  const setVolume = (n) => {
    n = Math.max(0, Math.min(100, Math.round(n)));
    sliderHeld = false;
    userVolumeAt = -Infinity;
    remember(n);
    const mp = player();
    const v = video();
    if (mp) {
      setPlayerVolume(mp, n);
      if (n > 0 && mp.isMuted()) mp.unMute();
    } else if (v) {
      v.volume = n / 100;
      if (n > 0) v.muted = false;
    }
    // Note: YouTube Music's own slider is not touched; writing to it can make
    // the page re-apply its older value and fight the change.
  };

  // YouTube Music plays gapless: the next track is appended to the same
  // <video>, whose currentTime/duration keep counting across tracks. The
  // player's own API (what its progress bar uses) is track-relative.
  const fin = (n) => (typeof n === 'number' && Number.isFinite(n) ? n : null);
  const timing = () => {
    const v = video();
    const mp = document.getElementById('movie_player');
    let position = null;
    let duration = null;
    try {
      if (mp && typeof mp.getCurrentTime === 'function' && typeof mp.getDuration === 'function') {
        position = fin(Number(mp.getCurrentTime()));
        duration = fin(Number(mp.getDuration()));
      }
    } catch (_) {}
    if ((position == null || !(duration > 0)) && posState && posState.duration > 0) {
      const playing = !!v && !v.paused;
      const elapsed = playing ? ((performance.now() - posState.at) / 1000) * posState.rate : 0;
      position = Math.min(posState.duration, posState.position + elapsed);
      duration = posState.duration;
    }
    if (position == null || !(duration > 0)) {
      position = v ? fin(v.currentTime) : null;
      duration = v && v.duration > 0 ? fin(v.duration) : null;
    }
    if (position != null && duration != null) position = Math.max(0, Math.min(position, duration));
    return { position, duration: duration > 0 ? duration : null };
  };

  // Repeat uses YouTube Music's own button; its mode is mirrored in the
  // (language-independent) `repeat-mode` attribute: NONE / ALL / ONE.
  const repeatMode = () => {
    const bar = document.querySelector('ytmusic-player-bar');
    if (!bar) return null;
    const m = bar.getAttribute('repeat-mode') || bar.repeatMode;
    const up = typeof m === 'string' ? m.toUpperCase() : '';
    return ['NONE', 'ALL', 'ONE'].includes(up) ? up : null;
  };
  let repeatObserved = null;
  const watchRepeat = () => {
    const bar = document.querySelector('ytmusic-player-bar');
    if (!bar || bar === repeatObserved) return;
    repeatObserved = bar;
    new MutationObserver(() => queue('repeat')).observe(bar, { attributes: true, attributeFilter: ['repeat-mode'] });
  };
  const setRepeat = async (target) => {
    for (let i = 0; i < 3 && repeatMode() !== target; i++) {
      if (!click('ytmusic-player-bar .repeat')) break;
      await new Promise((r) => setTimeout(r, 120));
    }
    queue('repeat');
  };

  const snapshot = (reason) => {
    watchRepeat();
    const v = video();
    const md = navigator.mediaSession ? navigator.mediaSession.metadata : null;
    let artwork = null;
    if (md && md.artwork && md.artwork.length) {
      const best = md.artwork[md.artwork.length - 1];
      if (best && typeof best.src === 'string' && best.src.startsWith('https://')) artwork = best.src.slice(0, 2000);
    }
    let videoId = null;
    try {
      // The page's own player element knows the current video even while the
      // user browses other pages (where the URL has no ?v=).
      const mp = document.getElementById('movie_player');
      const data = mp && typeof mp.getVideoData === 'function' ? mp.getVideoData() : null;
      if (data && typeof data.video_id === 'string' && data.video_id) videoId = data.video_id;
    } catch (_) {}
    if (!videoId) {
      try { videoId = new URL(location.href).searchParams.get('v'); } catch (_) {}
    }
    let loggedIn = null;
    try {
      const cfg = window.ytcfg;
      const val = cfg && typeof cfg.get === 'function' ? cfg.get('LOGGED_IN') : undefined;
      if (typeof val === 'boolean') loggedIn = val;
    } catch (_) {}
    const t = timing();
    return {
      reason,
      hasPlayer: !!document.querySelector('ytmusic-app'),
      // Read-only: YouTube marks its own player while an ad plays. VYBE does
      // not skip or block anything; it just keeps ads out of the library.
      ad: !!document.querySelector('#movie_player.ad-showing, #movie_player.ad-interrupting'),
      videoId: videoId && /^[A-Za-z0-9_-]{6,20}$/.test(videoId) ? videoId : null,
      title: md ? str(md.title) : null,
      artist: md ? str(md.artist) : null,
      album: md ? str(md.album) : null,
      artwork,
      duration: t.duration,
      position: t.position,
      playing: !!v && !v.paused && !v.ended,
      loggedIn,
      stillThere: stillThereVisible(),
      repeat: repeatMode(),
      ...volumeState(),
      chosenVolume: wanted,
    };
  };

  const send = (reason) => {
    const ipc = window.__TAURI_INTERNALS__;
    if (!ipc || typeof ipc.invoke !== 'function') return;
    try {
      ipc.invoke('ytm_report', { report: snapshot(reason) }).catch(() => {});
    } catch (_) {}
  };

  // ---- Lyrics: read YouTube Music's own "Lyrics" tab (only when VYBE asks) ----
  const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
  const playerTabs = () => Array.from(document.querySelectorAll('ytmusic-player-page tp-yt-paper-tab'));
  const readLyricsPanel = () => {
    // Static lyrics: a description shelf inside the player page's lyrics section.
    const shelf = document.querySelector('ytmusic-player-page ytmusic-description-shelf-renderer');
    const text = shelf && shelf.querySelector('.description');
    if (text && text.innerText.trim()) {
      const footer = shelf.querySelector('.footer');
      return { status: 'ok', text: text.innerText.trim().slice(0, 20000), source: footer ? footer.innerText.trim().slice(0, 200) : null };
    }
    const msg = document.querySelector('ytmusic-player-page ytmusic-message-renderer');
    if (msg && msg.offsetParent !== null && msg.innerText.trim()) return { status: 'none', text: null, source: null };
    return null;
  };
  let lyricsBusy = false;
  const fetchLyrics = async (videoId) => {
    if (lyricsBusy) return;
    lyricsBusy = true;
    let result = { status: 'unavailable', text: null, source: null };
    try {
      const tabs = playerTabs();
      const lyricsTab = tabs[1];
      if (lyricsTab) {
        const disabled = lyricsTab.hasAttribute('disabled') || lyricsTab.getAttribute('aria-disabled') === 'true';
        if (disabled) {
          result = { status: 'none', text: null, source: null };
        } else {
          const prev = tabs.findIndex((t) => t.getAttribute('aria-selected') === 'true' || t.classList.contains('iron-selected'));
          lyricsTab.click();
          for (let i = 0; i < 40; i++) {
            await sleep(150);
            const r = readLyricsPanel();
            if (r) { result = r; break; }
          }
          // Put YouTube Music's side panel back the way it was.
          if (prev >= 0 && prev !== 1 && tabs[prev]) tabs[prev].click();
        }
      }
    } catch (_) {}
    lyricsBusy = false;
    const ipc = window.__TAURI_INTERNALS__;
    if (ipc && typeof ipc.invoke === 'function') {
      ipc.invoke('ytm_lyrics', { lyrics: { videoId, ...result } }).catch(() => {});
    }
  };

  // ---- Playlist import: read the playlist page VYBE opened ----
  const parseDuration = (s) => {
    const parts = String(s || '').trim().split(':').map(Number);
    if (!parts.length || parts.some((n) => !Number.isFinite(n))) return null;
    return parts.reduce((acc, n) => acc * 60 + n, 0) || null;
  };
  // Only the playlist's own rows: YouTube Music also shows "Suggestions"
  // (and other shelves) under your playlists with the same row element.
  const PLAYLIST_ROWS = 'ytmusic-playlist-shelf-renderer ytmusic-responsive-list-item-renderer';
  const playlistRows = () => {
    const own = document.querySelectorAll(PLAYLIST_ROWS);
    return own.length ? own : document.querySelectorAll('ytmusic-responsive-list-item-renderer');
  };
  const readPlaylistItems = () => {
    const out = [];
    const seen = new Set();
    for (const row of playlistRows()) {
      const link = row.querySelector('.title-column a[href*="watch?v="], a[href*="watch?v="]');
      const m = link && /[?&]v=([A-Za-z0-9_-]{6,20})/.exec(link.getAttribute('href') || '');
      if (!m || seen.has(m[1])) continue;
      seen.add(m[1]);
      const titleEl = row.querySelector('.title-column .title') || link;
      const cols = Array.from(row.querySelectorAll('.secondary-flex-columns yt-formatted-string'));
      const img = row.querySelector('img');
      const dur = row.querySelector('.fixed-columns yt-formatted-string, .fixed-column yt-formatted-string');
      const src = img && img.src && img.src.startsWith('https://') ? img.src : null;
      out.push({
        videoId: m[1],
        title: str(titleEl && titleEl.innerText),
        artist: str(cols[0] && cols[0].innerText),
        album: str(cols[1] && cols[1].innerText),
        artwork: src ? src.slice(0, 2000) : null,
        duration: parseDuration(dur && dur.innerText),
      });
      if (out.length >= 5000) break;
    }
    return out;
  };
  let importing = false;
  const importPlaylist = async (listId) => {
    if (importing) return;
    importing = true;
    let tracks = [];
    try {
      // Wait for the first rows, then scroll until no more rows load.
      for (let i = 0; i < 60 && !document.querySelector('ytmusic-responsive-list-item-renderer'); i++) await sleep(250);
      await sleep(500); // let the playlist shelf render before deciding which rows count
      let stable = 0;
      let last = -1;
      for (let round = 0; round < 400 && stable < 4; round++) {
        const rows = playlistRows();
        if (rows.length) rows[rows.length - 1].scrollIntoView({ block: 'end' });
        await sleep(700);
        const n = playlistRows().length;
        stable = n === last ? stable + 1 : 0;
        last = n;
        if (n >= 5000) break;
      }
      tracks = readPlaylistItems().filter((t) => t.title);
    } catch (_) {}
    const head = document.querySelector(
      'ytmusic-responsive-header-renderer h1, ytmusic-responsive-header-renderer .title, ytmusic-detail-header-renderer .title, ytmusic-editable-playlist-detail-header-renderer .title',
    );
    importing = false;
    window.scrollTo(0, 0);
    const ipc = window.__TAURI_INTERNALS__;
    if (ipc && typeof ipc.invoke === 'function') {
      const debug = `own=${document.querySelectorAll(PLAYLIST_ROWS).length} all=${document.querySelectorAll('ytmusic-responsive-list-item-renderer').length}`;
      ipc.invoke('ytm_import', { result: { listId, title: str(head && head.innerText), tracks, debug } }).catch(() => {});
    }
  };

  // Coalesce bursts of events (YouTube Music fires several per track change).
  let timer = 0;
  let pendingReason = 'event';
  const queue = (reason) => {
    pendingReason = reason;
    if (timer) return;
    timer = setTimeout(() => { timer = 0; send(pendingReason); }, 120);
  };

  // Media events don't bubble, but they can be captured at the document.
  for (const ev of ['play', 'playing', 'pause', 'seeked', 'loadedmetadata', 'durationchange', 'ratechange', 'volumechange']) {
    document.addEventListener(ev, (e) => {
      if (!(e.target instanceof HTMLMediaElement)) return;
      if (ev === 'volumechange') volumeChanged(e.target);
      else if (ev === 'play' || ev === 'playing' || ev === 'loadedmetadata') enforceVolume(e.target);
      queue(ev);
    }, true);
  }
  // A new element starts at full volume; lower it before it has any data.
  document.addEventListener('loadstart', (e) => {
    if (e.target instanceof HTMLMediaElement) enforceVolume(e.target);
  }, true);
  document.addEventListener('ended', (e) => {
    if (e.target instanceof HTMLMediaElement) send('ended');
  }, true);
  // YouTube Music's "Are you still listening?" prompt pauses playback.
  document.addEventListener('pause', () => setTimeout(() => queue('pause-check'), 800), true);

  const click = (sel) => {
    const el = document.querySelector(sel);
    if (el) { el.click(); return true; }
    return false;
  };

  window.__vybe = Object.freeze({
    cmd(name, arg) {
      const v = video();
      switch (name) {
        case 'toggle':
          if (!v) return;
          if (v.paused) { handlers.play ? handlers.play({ action: 'play' }) : v.play(); }
          else { handlers.pause ? handlers.pause({ action: 'pause' }) : v.pause(); }
          break;
        case 'play':
          if (v && v.paused) { handlers.play ? handlers.play({ action: 'play' }) : v.play(); }
          break;
        case 'pause':
          if (v && !v.paused) { handlers.pause ? handlers.pause({ action: 'pause' }) : v.pause(); }
          break;
        case 'next':
          if (handlers.nexttrack) handlers.nexttrack({ action: 'nexttrack' });
          else click('ytmusic-player-bar .next-button');
          break;
        case 'previous':
          if (handlers.previoustrack) handlers.previoustrack({ action: 'previoustrack' });
          else click('ytmusic-player-bar .previous-button');
          break;
        case 'seek': {
          if (!Number.isFinite(arg)) break;
          const mp = document.getElementById('movie_player');
          // Track-relative seek (the raw <video> time spans gapless tracks).
          if (mp && typeof mp.seekTo === 'function') mp.seekTo(Math.max(0, arg), true);
          else if (v) v.currentTime = Math.max(0, arg);
          break;
        }
        case 'import-playlist':
          if (typeof arg === 'string') importPlaylist(arg);
          return;
        case 'lyrics':
          if (typeof arg === 'string') fetchLyrics(arg);
          return;
        case 'repeat-set':
          if (['NONE', 'ALL', 'ONE'].includes(arg)) setRepeat(arg);
          return;
        case 'volume':
          if (Number.isFinite(arg)) setVolume(arg);
          break;
        case 'volume-step':
          if (Number.isFinite(arg)) setVolume((volumeState().volume ?? 50) + arg);
          break;
        case 'mute': {
          const mp = player();
          if (mp) { mp.isMuted() ? mp.unMute() : mp.mute(); }
          else if (v) v.muted = !v.muted;
          break;
        }
        case 'still-there':
          click('ytmusic-you-there-renderer button') ||
            click('ytmusic-you-there-renderer yt-button-renderer') ||
            click('ytmusic-you-there-renderer #button');
          break;
        case 'report':
          break;
      }
      queue('cmd');
    },
  });

  const ready = () => send('ready');
  if (document.readyState === 'loading') document.addEventListener('DOMContentLoaded', () => setTimeout(ready, 600));
  else setTimeout(ready, 600);
  // YouTube Music hydrates asynchronously; report again once the app shell exists.
  setTimeout(() => send('ready'), 3000);
  setTimeout(() => send('ready'), 9000);
  // In-app (SPA) navigation.
  document.addEventListener('yt-navigate-finish', () => queue('nav'));
})();
