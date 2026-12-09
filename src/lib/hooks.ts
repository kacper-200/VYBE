import { useEffect, useRef, useState } from "react";
import { api, EVT, on, type Bootstrap, type PlayerState, type SettingsPayload } from "./api";

/** Subscribe to a backend event for the lifetime of the component. */
export function useEvent<T>(event: string, cb: (payload: T) => void) {
  const ref = useRef(cb);
  ref.current = cb;
  useEffect(() => {
    let disposed = false;
    let un: (() => void) | undefined;
    on<T>(event, (p) => ref.current(p)).then((u) => {
      if (disposed) u();
      else un = u;
    });
    return () => {
      disposed = true;
      un?.();
    };
  }, [event]);
}

/** Initial state + live updates pushed from Rust (no polling). */
export function useAppState() {
  const [boot, setBoot] = useState<Bootstrap | null>(null);
  const [player, setPlayer] = useState<PlayerState | null>(null);
  const [settings, setSettings] = useState<SettingsPayload | null>(null);
  const [overlayVisible, setOverlayVisible] = useState(false);

  useEffect(() => {
    api.bootstrap().then((b) => {
      setBoot(b);
      setPlayer((p) => p ?? b.player);
      setSettings((s) => s ?? b.settings);
      setOverlayVisible(b.overlayVisible);
    });
  }, []);

  useEvent<PlayerState>(EVT.player, setPlayer);
  useEvent<SettingsPayload>(EVT.settings, (s) => setSettings((prev) => ({ ...s, warnings: prev?.warnings ?? [] })));
  useEvent<boolean>(EVT.overlayVisible, setOverlayVisible);

  return { ready: boot !== null, player, settings, setSettings, overlayVisible };
}

/** Is the document visible? Used to stop all timers while hidden in tray. */
export function usePageVisible() {
  const [visible, setVisible] = useState(!document.hidden);
  useEffect(() => {
    const f = () => setVisible(!document.hidden);
    document.addEventListener("visibilitychange", f);
    return () => document.removeEventListener("visibilitychange", f);
  }, []);
  return visible;
}

/**
 * Extrapolated playback position. Ticks once per second only while the
 * window is visible and music is playing; otherwise it is completely idle.
 */
export function usePosition(p: PlayerState | null): number {
  const visible = usePageVisible();
  const [, force] = useState(0);
  const playing = !!p?.playing;
  useEffect(() => {
    if (!playing || !visible) return;
    const id = window.setInterval(() => force((n) => n + 1), 1000);
    return () => window.clearInterval(id);
  }, [playing, visible]);
  if (!p) return 0;
  let pos = p.position;
  if (p.playing) pos += (Date.now() - p.updatedAt) / 1000;
  if (p.duration) pos = Math.min(pos, p.duration);
  return Math.max(0, pos);
}

export function formatTime(sec: number | null | undefined): string {
  if (sec == null || !Number.isFinite(sec)) return "–:––";
  const s = Math.floor(sec);
  const h = Math.floor(s / 3600);
  const m = Math.floor((s % 3600) / 60);
  const r = String(s % 60).padStart(2, "0");
  return h > 0 ? `${h}:${String(m).padStart(2, "0")}:${r}` : `${m}:${r}`;
}

/** Apply theme + accent to the document root. */
export function useThemeAttrs(settings: SettingsPayload | null) {
  const theme = settings?.settings.theme ?? "graphite";
  const accent = settings?.settings.accent ?? "violet";
  useEffect(() => {
    document.documentElement.dataset.theme = theme;
    document.documentElement.dataset.accent = accent;
  }, [theme, accent]);
}
