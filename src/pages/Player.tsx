import React, { memo, useEffect, useRef, useState } from "react";
import { t, tMsg } from "../lib/i18n";
import { api, EVT, type Lyrics, type PlayerState } from "../lib/api";
import { formatTime, useEvent, usePosition } from "../lib/hooks";
import { AddToPlaylist, Artwork, useAction } from "../components/ui";
import {
  IconExternal,
  IconHeart,
  IconMute,
  IconNext,
  IconPause,
  IconPlay,
  IconPrev,
  IconReload,
  IconRepeat,
  IconVolume,
} from "../components/Icons";

const REPEAT_LABEL = { off: "Repeat off", all: "Repeat all", one: "Repeat one (loop this track)" } as const;

/**
 * Volume slider. While you drag (and until the player confirms), the thumb
 * shows *your* value, never a stale report, so it can't jump back.
 * Changes are sent live but throttled (~12/s) so the music follows the
 * thumb without flooding the player.
 */
function Volume({ p }: { p: PlayerState }) {
  const run = useAction();
  const [local, setLocal] = useState<number | null>(null);
  const dragging = useRef(false);
  const lastSent = useRef(0);
  const trailing = useRef(0);
  const release = useRef(0);
  const target = useRef<number | null>(null);

  useEffect(
    () => () => {
      window.clearTimeout(trailing.current);
      window.clearTimeout(release.current);
    },
    [],
  );

  // Hand control back to the reported value once the player confirms ours
  // (or after a safety timeout), never while the user is still dragging.
  const reported = p.muted ? 0 : p.volume;
  useEffect(() => {
    if (local == null || dragging.current) return;
    if (reported != null && target.current != null && Math.abs(reported - target.current) <= 1) {
      setLocal(null);
      target.current = null;
    }
  }, [reported, local]);

  if (p.volume == null) return null;
  const value = local ?? (p.muted ? 0 : p.volume);

  const push = (v: number) => {
    lastSent.current = Date.now();
    target.current = v;
    run(() => api.player("volume", v));
  };
  const scheduleRelease = () => {
    window.clearTimeout(release.current);
    release.current = window.setTimeout(() => {
      if (!dragging.current) {
        setLocal(null);
        target.current = null;
      }
    }, 1500);
  };
  const change = (raw: number) => {
    const v = Math.max(0, Math.min(100, Math.round(raw)));
    setLocal(v);
    window.clearTimeout(trailing.current);
    const wait = 80 - (Date.now() - lastSent.current);
    if (wait <= 0) push(v);
    else trailing.current = window.setTimeout(() => push(v), wait);
    scheduleRelease();
  };
  const endDrag = () => {
    dragging.current = false;
    scheduleRelease();
  };

  return (
    <div className="volume">
      <button
        className="icon-btn sm"
        aria-label={p.muted ? t("Unmute") : t("Mute")}
        title={p.muted ? t("Unmute") : t("Mute")}
        onClick={() => run(() => api.player("mute"))}
      >
        {p.muted || value === 0 ? <IconMute size={18} /> : <IconVolume size={18} level={value < 40 ? 1 : 2} />}
      </button>
      <input
        type="range"
        min={0}
        max={100}
        step={1}
        value={value}
        aria-label={t("Volume")}
        onPointerDown={() => (dragging.current = true)}
        onPointerUp={endDrag}
        onPointerCancel={endDrag}
        onLostPointerCapture={endDrag}
        onChange={(e) => change(Number(e.target.value))}
        onWheel={(e) => change(value + (e.deltaY < 0 ? 5 : -5))}
        style={{ "--fill": `${value}%` } as React.CSSProperties}
      />
      <span className="slider-val">{value}</span>
    </div>
  );
}

function LyricsPanel({ p }: { p: PlayerState }) {
  const [lyrics, setLyrics] = useState<Lyrics | null>(null);
  const [open, setOpen] = useState(true);
  useEffect(() => {
    api.getLyrics().then(setLyrics).catch(() => {});
  }, []);
  useEvent<Lyrics | null>(EVT.lyrics, setLyrics);
  if (!p.track) return null;
  const mine = lyrics && lyrics.trackId === p.track.id ? lyrics : null;
  let body: React.ReactNode;
  if (p.source !== "embedded") body = <p className="muted small">{t("Lyrics are available with the YouTube Music source.")}</p>;
  else if (!mine || mine.status === "loading") body = <p className="muted small">{t("Loading lyrics…")}</p>;
  else if (mine.status === "none") body = <p className="muted small">{t("No lyrics for this track.")}</p>;
  else if (mine.status === "unavailable" || !mine.text) body = <p className="muted small">{t("Couldn't load lyrics for this track.")}</p>;
  else
    body = (
      <>
        <pre className="lyrics-text">{mine.text}</pre>
        {mine.source && <p className="lyrics-source">{mine.source}</p>}
      </>
    );
  return (
    <section className={`lyrics${open ? " is-open" : ""}`}>
      <button className="lyrics-head" aria-expanded={open} onClick={() => setOpen((o) => !o)}>
        <span>{t("Lyrics")}</span>
        <span className="lyrics-chevron" aria-hidden>
          {open ? "▾" : "▸"}
        </span>
      </button>
      {open && <div className="lyrics-body">{body}</div>}
    </section>
  );
}

export function StatusBanner({ p }: { p: PlayerState }) {
  const run = useAction();
  if (p.stillThere) {
    return (
      <div className="banner banner-warn">
        <span>{t("YouTube Music paused and is asking if you're still listening.")}</span>
        <button className="btn sm" onClick={() => run(() => api.ytmStillThere())}>
          {t("Continue")}
        </button>
      </div>
    );
  }
  if (p.needsAttention) {
    return (
      <div className="banner banner-warn">
        <span>{p.detail ? tMsg(p.detail) : t("YouTube Music needs your attention")}</span>
        <button className="btn sm" onClick={() => run(() => api.ytmShow())}>
          {t("Open")}
        </button>
      </div>
    );
  }
  if (p.source === "spotify" && p.connection === "no-session") {
    return (
      <div className="banner">
        <span>{p.detail ? tMsg(p.detail) : t("Spotify isn't running")}</span>
        <button className="btn sm" onClick={() => run(() => api.openSpotify())}>
          {t("Open Spotify")}
        </button>
      </div>
    );
  }
  if (p.connection === "error") {
    return (
      <div className="banner banner-error">
        <span>{p.detail ? tMsg(p.detail) : t("Connection problem")}</span>
        {p.source === "embedded" && (
          <button className="btn sm" onClick={() => run(() => api.ytmReload())}>
            <IconReload size={14} /> {t("Retry")}
          </button>
        )}
      </div>
    );
  }
  if (p.source === "embedded" && p.signedIn === false) {
    return (
      <div className="banner">
        <span>{t("Not signed in to YouTube Music.")}</span>
        <button className="btn sm" onClick={() => run(() => api.ytmShow())}>
          {t("Sign in")}
        </button>
      </div>
    );
  }
  return null;
}

const Progress = memo(function Progress({ p }: { p: PlayerState }) {
  const pos = usePosition(p);
  const [drag, setDrag] = useState<number | null>(null);
  const bar = useRef<HTMLDivElement>(null);
  const run = useAction();
  const dur = p.duration ?? p.track?.duration ?? null;
  const shown = drag ?? pos;
  const pct = dur ? Math.min(100, (shown / dur) * 100) : 0;
  const seekable = !!dur && p.canControl;

  const fromEvent = (clientX: number) => {
    const r = bar.current!.getBoundingClientRect();
    return Math.max(0, Math.min(1, (clientX - r.left) / r.width)) * (dur ?? 0);
  };

  return (
    <div className="progress-wrap">
      <div
        ref={bar}
        className={`progress${seekable ? " seekable" : ""}`}
        role="slider"
        aria-label={t("Seek")}
        aria-valuemin={0}
        aria-valuemax={Math.round(dur ?? 0)}
        aria-valuenow={Math.round(shown)}
        tabIndex={seekable ? 0 : -1}
        onPointerDown={(e) => {
          if (!seekable) return;
          e.currentTarget.setPointerCapture(e.pointerId);
          setDrag(fromEvent(e.clientX));
        }}
        onPointerMove={(e) => drag !== null && setDrag(fromEvent(e.clientX))}
        onPointerUp={(e) => {
          if (drag === null) return;
          const to = fromEvent(e.clientX);
          setDrag(null);
          run(() => api.player("seek", to));
        }}
        onKeyDown={(e) => {
          if (!seekable) return;
          if (e.key === "ArrowRight") run(() => api.player("seek", Math.min(dur!, pos + 5)));
          if (e.key === "ArrowLeft") run(() => api.player("seek", Math.max(0, pos - 5)));
        }}
      >
        <div className="progress-fill" style={{ width: `${pct}%` }} />
        {seekable && <div className="progress-thumb" style={{ left: `${pct}%` }} />}
      </div>
      <div className="times">
        <span>{formatTime(shown)}</span>
        <span>{formatTime(dur)}</span>
      </div>
    </div>
  );
});

export function PlayerPage({ p, showLyrics }: { p: PlayerState; showLyrics: boolean }) {
  const run = useAction();
  const trk = p.track;
  const controllable = p.canControl;

  return (
    <div className="page player-page">
      {trk?.artwork && <div className="ambient" style={{ backgroundImage: `url("${trk.artwork.replace(/"/g, "")}")` }} />}
      <StatusBanner p={p} />

      <div className="hero">
        <div className={`hero-art${p.playing ? " is-playing" : ""}`}>
          <Artwork src={trk?.artwork} className="hero-img" />
        </div>
      </div>

      <div className="meta">
        <div className="meta-text">
          <h1 className="title ellipsis" title={trk?.title}>
            {trk?.title ?? (p.ad ? t("Advertisement") : p.connection === "loading" ? t("Connecting…") : t("Nothing playing"))}
          </h1>
          <div className="artist ellipsis" title={trk?.artist ?? undefined}>
            {trk ? [trk.artist, trk.album].filter(Boolean).join(" · ") || t("Unknown artist") : emptyHint(p)}
          </div>
        </div>
        <button
          className={`icon-btn fav${p.favorite ? " is-on" : ""}`}
          aria-label={p.favorite ? t("Remove from favorites") : t("Add to favorites")}
          aria-pressed={p.favorite}
          title={t("Favorite")}
          disabled={!trk}
          onClick={() => run(() => api.toggleFavorite())}
        >
          <IconHeart filled={p.favorite} size={22} />
        </button>
      </div>

      <Progress p={p} />

      <div className="transport">
        <button
          className={`icon-btn repeat-btn${p.repeat && p.repeat !== "off" ? " is-on" : ""}`}
          aria-label={p.repeat ? t(REPEAT_LABEL[p.repeat]) : t("Repeat (not supported by this player)")}
          title={p.repeat ? t("{mode} · click to change", { mode: t(REPEAT_LABEL[p.repeat]) }) : t("This player doesn't support repeat")}
          aria-pressed={!!p.repeat && p.repeat !== "off"}
          disabled={!p.repeat}
          onClick={() => run(() => api.player("repeat"))}
        >
          <IconRepeat size={20} one={p.repeat === "one"} />
        </button>
        <button className="icon-btn lg" aria-label={t("Previous track")} disabled={!controllable} onClick={() => run(() => api.player("previous"))}>
          <IconPrev size={26} />
        </button>
        <button
          className="play-btn"
          aria-label={p.playing ? t("Pause") : t("Play")}
          disabled={!controllable}
          onClick={() => run(() => api.player("toggle"))}
        >
          {p.playing ? <IconPause size={28} /> : <IconPlay size={28} />}
        </button>
        <button className="icon-btn lg" aria-label={t("Next track")} disabled={!controllable} onClick={() => run(() => api.player("next"))}>
          <IconNext size={26} />
        </button>
        <AddToPlaylist current />
      </div>

      <Volume p={p} />

      <div className="player-foot">
        <span className={`dot conn-${p.connection}`} />
        <span className="ellipsis">
          {p.source === "embedded" ? t("YouTube Music") : (p.appName ?? t("Windows media"))}
          {" · "}
          {connLabel(p)}
        </span>
        {p.queue && (
          <span className="chip" title={t("VYBE queue")}>
            {p.queue.name} {p.queue.index + 1}/{p.queue.length}
            <button className="chip-x" aria-label={t("Stop queue")} onClick={() => run(() => api.clearQueue())}>
              ×
            </button>
          </span>
        )}
        {(p.source === "embedded" || p.source === "spotify") && (
          <button
            className="icon-btn sm foot-open"
            aria-label={p.source === "embedded" ? t("Open YouTube Music window") : t("Open Spotify")}
            title={p.source === "embedded" ? t("Open YouTube Music") : t("Open Spotify")}
            onClick={() => run(() => (p.source === "embedded" ? api.ytmShow() : api.openSpotify()))}
          >
            <IconExternal size={15} />
          </button>
        )}
      </div>
      {showLyrics && <LyricsPanel p={p} />}
    </div>
  );
}

function emptyHint(p: PlayerState) {
  if (p.source === "spotify") return p.connection === "ready" ? t("Pick something in Spotify or your library") : "";
  if (p.ad) return t("Your music continues after the ad");
  if (p.source === "system") return p.detail ? tMsg(p.detail) : t("Play something in YouTube Music");
  if (p.connection === "ready") return t("Pick something in YouTube Music or your library");
  return tMsg(p.detail);
}

export function connLabel(p: PlayerState) {
  switch (p.connection) {
    case "ready":
      return p.playing ? t("Playing") : t("Connected");
    case "loading":
      return t("Connecting");
    case "no-session":
      return t("No media session");
    case "error":
      return t("Error");
    default:
      return t("Disconnected");
  }
}
