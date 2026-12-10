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
  const volumeState = () => {
    const mp = player();
    const v = video();
    try {
      if (mp) return { volume: Number(mp.getVolume()), muted: !!mp.isMuted() };
    } catch (_) {}
    return v ? { volume: Math.round(v.volume * 100), muted: v.muted } : { volume: null, muted: false };
  };
  const setVolume = (n) => {
    n = Math.max(0, Math.min(100, Math.round(n)));
    const mp = player();
    const v = video();
    if (mp) {
      mp.setVolume(n);
      if (n > 0 && mp.isMuted()) mp.unMute();
    } else if (v) {
      v.volume = n / 100;
      if (n > 0) v.muted = false;
    }
    // Note: YouTube Music's own slider is not touched; writing to it can make
    // the page re-apply its older value and fight the change.
  };

  // Volume VYBE wants restored after a page load; applied once the media
  // element starts (YouTube Music initialises its own volume first).
  let pendingVolume = null;
  const applyPending = () => {
    if (pendingVolume == null) return;
    const n = pendingVolume;
    pendingVolume = null;
    setVolume(n);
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
    };
  };

  const send = (reason) => {
    const ipc = window.__TAURI_INTERNALS__;
    if (!ipc || typeof ipc.invoke !== 'function') return;
    try {
      ipc.invoke('ytm_report', { report: snapshot(reason) }).catch(() => {});
    } catch (_) {}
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
      if (ev === 'playing') applyPending();
      queue(ev);
    }, true);
  }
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
        case 'repeat-set':
          if (['NONE', 'ALL', 'ONE'].includes(arg)) setRepeat(arg);
          return;
        case 'volume':
          if (Number.isFinite(arg)) setVolume(arg);
          break;
        case 'init-volume':
          if (Number.isFinite(arg)) {
            pendingVolume = arg;
            if (v && !v.paused) applyPending();
          }
          return; // no report needed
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
