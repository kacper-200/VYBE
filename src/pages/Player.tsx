import React, { memo, useEffect, useRef, useState } from "react";
import { api, type PlayerState } from "../lib/api";
import { formatTime, usePosition } from "../lib/hooks";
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
  IconVolume,
} from "../components/Icons";

function Volume({ p }: { p: PlayerState }) {
  const run = useAction();
  const [local, setLocal] = useState<number | null>(null);
  const timer = useRef(0);
  useEffect(() => () => window.clearTimeout(timer.current), []);
  if (p.volume == null) return null;
  const value = local ?? (p.muted ? 0 : p.volume);
  const send = (v: number) => {
    setLocal(v);
    window.clearTimeout(timer.current);
    timer.current = window.setTimeout(() => {
      run(() => api.player("volume", v)).finally(() => setLocal(null));
    }, 90);
  };
  return (
    <div className="volume">
      <button
        className="icon-btn sm"
        aria-label={p.muted ? "Unmute" : "Mute"}
        title={p.muted ? "Unmute" : "Mute"}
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
        aria-label="Volume"
        onChange={(e) => send(Number(e.target.value))}
        onWheel={(e) => send(Math.max(0, Math.min(100, value + (e.deltaY < 0 ? 5 : -5))))}
        style={{ "--fill": `${value}%` } as React.CSSProperties}
      />
      <span className="slider-val">{value}</span>
    </div>
  );
}

export function StatusBanner({ p }: { p: PlayerState }) {
  const run = useAction();
  if (p.stillThere) {
    return (
      <div className="banner banner-warn">
        <span>YouTube Music paused and is asking if you're still listening.</span>
        <button className="btn sm" onClick={() => run(() => api.ytmStillThere())}>
          Continue
        </button>
      </div>
    );
  }
  if (p.needsAttention) {
    return (
      <div className="banner banner-warn">
        <span>{p.detail ?? "YouTube Music needs your attention"}</span>
        <button className="btn sm" onClick={() => run(() => api.ytmShow())}>
          Open
        </button>
      </div>
    );
  }
  if (p.source === "spotify" && p.connection === "no-session") {
    return (
      <div className="banner">
        <span>{p.detail ?? "Spotify isn't running"}</span>
        <button className="btn sm" onClick={() => run(() => api.openSpotify())}>
          Open Spotify
        </button>
      </div>
    );
  }
  if (p.connection === "error") {
    return (
      <div className="banner banner-error">
        <span>{p.detail ?? "Connection problem"}</span>
        {p.source === "embedded" && (
          <button className="btn sm" onClick={() => run(() => api.ytmReload())}>
            <IconReload size={14} /> Retry
          </button>
        )}
      </div>
    );
  }
  if (p.source === "embedded" && p.signedIn === false) {
    return (
      <div className="banner">
        <span>Not signed in to YouTube Music.</span>
        <button className="btn sm" onClick={() => run(() => api.ytmShow())}>
          Sign in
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
        aria-label="Seek"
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
          const t = fromEvent(e.clientX);
          setDrag(null);
          run(() => api.player("seek", t));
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

export function PlayerPage({ p }: { p: PlayerState }) {
  const run = useAction();
  const t = p.track;
  const controllable = p.canControl;

  return (
    <div className="page player-page">
      {t?.artwork && <div className="ambient" style={{ backgroundImage: `url("${t.artwork.replace(/"/g, "")}")` }} />}
      <StatusBanner p={p} />

      <div className="hero">
        <div className={`hero-art${p.playing ? " is-playing" : ""}`}>
          <Artwork src={t?.artwork} className="hero-img" />
        </div>
      </div>

      <div className="meta">
        <div className="meta-text">
          <h1 className="title ellipsis" title={t?.title}>
            {t?.title ?? (p.ad ? "Advertisement" : p.connection === "loading" ? "Connecting…" : "Nothing playing")}
          </h1>
          <div className="artist ellipsis" title={t?.artist ?? undefined}>
            {t ? [t.artist, t.album].filter(Boolean).join(" · ") || "Unknown artist" : emptyHint(p)}
          </div>
        </div>
        <button
          className={`icon-btn fav${p.favorite ? " is-on" : ""}`}
          aria-label={p.favorite ? "Remove from favorites" : "Add to favorites"}
          aria-pressed={p.favorite}
          title="Favorite"
          disabled={!t}
          onClick={() => run(() => api.toggleFavorite())}
        >
          <IconHeart filled={p.favorite} size={22} />
        </button>
      </div>

      <Progress p={p} />

      <div className="transport">
        <AddToPlaylist current />
        <button className="icon-btn lg" aria-label="Previous track" disabled={!controllable} onClick={() => run(() => api.player("previous"))}>
          <IconPrev size={26} />
        </button>
        <button
          className="play-btn"
          aria-label={p.playing ? "Pause" : "Play"}
          disabled={!controllable}
          onClick={() => run(() => api.player("toggle"))}
        >
          {p.playing ? <IconPause size={28} /> : <IconPlay size={28} />}
        </button>
        <button className="icon-btn lg" aria-label="Next track" disabled={!controllable} onClick={() => run(() => api.player("next"))}>
          <IconNext size={26} />
        </button>
        {p.source === "embedded" ? (
          <button className="icon-btn" aria-label="Open YouTube Music window" title="Open YouTube Music" onClick={() => run(() => api.ytmShow())}>
            <IconExternal size={20} />
          </button>
        ) : p.source === "spotify" ? (
          <button className="icon-btn" aria-label="Open Spotify" title="Open Spotify" onClick={() => run(() => api.openSpotify())}>
            <IconExternal size={20} />
          </button>
        ) : (
          <span className="icon-btn-spacer" />
        )}
      </div>

      <Volume p={p} />

      <div className="player-foot">
        <span className={`dot conn-${p.connection}`} />
        <span className="ellipsis">
          {p.source === "embedded" ? "YouTube Music" : (p.appName ?? "Windows media")}
          {" · "}
          {connLabel(p)}
        </span>
        {p.queue && (
          <span className="chip" title="VYBE queue">
            {p.queue.name} {p.queue.index + 1}/{p.queue.length}
            <button className="chip-x" aria-label="Stop queue" onClick={() => run(() => api.clearQueue())}>
              ×
            </button>
          </span>
        )}
      </div>
    </div>
  );
}

function emptyHint(p: PlayerState) {
  if (p.source === "spotify") return p.connection === "ready" ? "Pick something in Spotify or your library" : "";
  if (p.ad) return "Your music continues after the ad";
  if (p.source === "system") return p.detail ?? "Play something in YouTube Music";
  if (p.connection === "ready") return "Pick something in YouTube Music or your library";
  return p.detail ?? "";
}

export function connLabel(p: PlayerState) {
  switch (p.connection) {
    case "ready":
      return p.playing ? "Playing" : "Connected";
    case "loading":
      return "Connecting";
    case "no-session":
      return "No media session";
    case "error":
      return "Error";
    default:
      return "Disconnected";
  }
}
