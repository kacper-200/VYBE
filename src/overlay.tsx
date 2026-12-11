import React, { useEffect, useRef, useState } from "react";
import { resolveLang, setLang, t, tMsg } from "./lib/i18n";
import { invoke } from "@tauri-apps/api/core";
import ReactDOM from "react-dom/client";
import { getCurrentWindow } from "@tauri-apps/api/window";
import "@fontsource-variable/inter";
import "./styles/overlay.css";
import { api, EVT, type PlayerState, type SettingsPayload } from "./lib/api";
import { useEvent } from "./lib/hooks";
import { Artwork } from "./components/ui";
import { IconHeart, IconNext, IconPause, IconPlay, IconPrev } from "./components/Icons";

window.addEventListener("contextmenu", (e) => e.preventDefault());

/**
 * Progress without per-frame JavaScript: a single CSS animation runs from the
 * current fraction to 100% over the remaining time and is re-keyed only when
 * the backend reports a change (play/pause/seek/track).
 */
function OverlayProgress({ p }: { p: PlayerState }) {
  const dur = p.duration ?? 0;
  if (!dur) return <div className="ov-progress" />;
  const pos = Math.min(dur, p.position + (p.playing ? (Date.now() - p.updatedAt) / 1000 : 0));
  const from = pos / dur;
  const remaining = Math.max(0, dur - pos);
  const key = `${p.track?.id}-${p.updatedAt}-${p.playing}`;
  return (
    <div className="ov-progress">
      <div
        key={key}
        className="ov-progress-fill"
        style={
          {
            "--from": from,
            animationDuration: `${remaining}s`,
            animationPlayState: p.playing ? "running" : "paused",
          } as React.CSSProperties
        }
      />
    </div>
  );
}

function Overlay() {
  const [p, setP] = useState<PlayerState | null>(null);
  const [s, setS] = useState<SettingsPayload | null>(null);
  const [volFlash, setVolFlash] = useState(false);
  const volTimer = useRef(0);
  const drag = useRef<{ wx: number; wy: number; mx: number; my: number; ready: boolean; raf: number; nx: number; ny: number } | null>(null);

  useEffect(() => {
    api.bootstrap().then((b) => {
      setP((x) => x ?? b.player);
      setS((x) => x ?? b.settings);
    });
  }, []);
  useEvent<PlayerState>(EVT.player, setP);
  useEvent<SettingsPayload>(EVT.settings, setS);
  // Pop-up mode: fade in, hold, fade out over the time Rust shows the window.
  const [pop, setPop] = useState<{ key: number; ms: number } | null>(null);
  const popTimer = useRef(0);
  useEvent<number>(EVT.overlayPopup, (ms) => {
    setPop({ key: Date.now(), ms });
    window.clearTimeout(popTimer.current);
    popTimer.current = window.setTimeout(() => setPop(null), ms);
  });

  const accent = s?.settings.accent ?? "violet";
  useEffect(() => {
    document.documentElement.dataset.accent = accent;
  }, [accent]);

  if (!p || !s) return null;
  setLang(resolveLang(s.settings.language));
  const o = s.settings.overlay;
  const interactive = o.mode === "interactive";
  const trk = p.track;
  // A pinned overlay never fades out.
  const popping = pop && !o.visible;
  const cmd = (fn: () => Promise<unknown>) => () => {
    fn().catch(() => {});
  };

  return (
    <div
      key={popping ? pop.key : "static"}
      className={popping ? "ov-pop" : "ov-wrap"}
      style={popping ? ({ animationDuration: `${pop.ms}ms` } as React.CSSProperties) : undefined}
    >
    <div
      className={`ov ov-${o.size}${interactive ? " is-interactive" : " is-passive"}`}
      style={{ opacity: o.opacity }}
      onPointerDown={(e) => {
        if (!interactive || e.button !== 0) return;
        if ((e.target as HTMLElement).closest("button")) return;
        e.currentTarget.setPointerCapture(e.pointerId);
        const d = { wx: 0, wy: 0, mx: e.screenX, my: e.screenY, ready: false, raf: 0, nx: 0, ny: 0 };
        drag.current = d;
        getCurrentWindow()
          .outerPosition()
          .then((p) => {
            d.wx = p.x;
            d.wy = p.y;
            d.ready = true;
          })
          .catch(() => (drag.current = null));
      }}
      onPointerMove={(e) => {
        const d = drag.current;
        if (!d || !d.ready) return;
        const k = window.devicePixelRatio || 1;
        d.nx = Math.round(d.wx + (e.screenX - d.mx) * k);
        d.ny = Math.round(d.wy + (e.screenY - d.my) * k);
        if (d.raf) return;
        d.raf = requestAnimationFrame(() => {
          d.raf = 0;
          invoke("overlay_move", { x: d.nx, y: d.ny }).catch(() => {});
        });
      }}
      onWheel={(e) => {
        if (!interactive || p.volume == null) return;
        invoke("player_command", { action: "volume-step", value: e.deltaY < 0 ? 5 : -5 }).catch(() => {});
        setVolFlash(true);
        window.clearTimeout(volTimer.current);
        volTimer.current = window.setTimeout(() => setVolFlash(false), 1400);
      }}
      onPointerUp={() => {
        drag.current = null;
      }}
      onPointerCancel={() => {
        drag.current = null;
      }}
    >
      <div className="ov-art">
        <Artwork src={trk?.artwork} />
        {o.showConnection && <span className={`ov-dot conn-${p.connection}`} title={p.connection} />}
      </div>
      <div className="ov-body">
        <div className="ov-title">{trk?.title ?? (p.ad ? t("Advertisement") : p.connection === "ready" ? t("Nothing playing") : "VYBE")}</div>
        <div className="ov-artist">
          {volFlash && p.volume != null
            ? t("Volume {n}%", { n: p.muted ? 0 : p.volume })
            : trk
            ? trk.artist ?? ""
            : p.ad
              ? t("Music continues after the ad")
              : p.needsAttention
                ? t("Open VYBE to continue")
                : p.connection === "loading"
                  ? t("Connecting…")
                  : p.connection === "ready"
                    ? ""
                    : tMsg(p.detail)}
        </div>
        {o.showProgress && <OverlayProgress p={p} />}
      </div>
      {interactive ? (
        <div className="ov-controls">
          <button className="ov-btn" aria-label={t("Previous")} disabled={!p.canControl} onClick={cmd(() => api.player("previous"))}>
            <IconPrev size={16} />
          </button>
          <button className="ov-btn ov-play" aria-label={p.playing ? t("Pause") : t("Play")} disabled={!p.canControl} onClick={cmd(() => api.player("toggle"))}>
            {p.playing ? <IconPause size={16} /> : <IconPlay size={16} />}
          </button>
          <button className="ov-btn" aria-label={t("Next")} disabled={!p.canControl} onClick={cmd(() => api.player("next"))}>
            <IconNext size={16} />
          </button>
          <button
            className={`ov-btn ov-fav${p.favorite ? " is-on" : ""}`}
            aria-label={t("Favorite")}
            disabled={!trk}
            onClick={cmd(() => api.toggleFavorite())}
          >
            <IconHeart size={15} filled={p.favorite} />
          </button>
        </div>
      ) : (
        <div className="ov-state" aria-label={p.playing ? t("Playing") : t("Paused")}>
          {p.playing ? <IconPlay size={14} /> : <IconPause size={14} />}
        </div>
      )}
    </div>
    </div>
  );
}

ReactDOM.createRoot(document.getElementById("root") as HTMLElement).render(
  <React.StrictMode>
    <Overlay />
  </React.StrictMode>,
);
