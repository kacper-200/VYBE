import { useEffect, useRef, useState } from "react";
import {
  api,
  errorText,
  type Accent,
  type OverlayMode,
  type OverlayPosition,
  type OverlaySize,
  type Settings,
  type SettingsPayload,
  type ShortcutKey,
  type Source,
  type Theme,
} from "../lib/api";
import { Segmented, Toggle, useAction, useToast } from "../components/ui";
import { IconReload } from "../components/Icons";
import { UpdatesCard } from "../components/Updates";

// ---------- shortcut recorder ----------

const CODE_MAP: Record<string, string> = {
  ArrowLeft: "Left",
  ArrowRight: "Right",
  ArrowUp: "Up",
  ArrowDown: "Down",
  Space: "Space",
  Enter: "Enter",
  Tab: "Tab",
  Home: "Home",
  End: "End",
  PageUp: "PageUp",
  PageDown: "PageDown",
  Insert: "Insert",
  Delete: "Delete",
  MediaPlayPause: "MediaPlayPause",
  MediaTrackNext: "MediaTrackNext",
  MediaTrackPrevious: "MediaTrackPrevious",
};

function keyFromEvent(e: KeyboardEvent): string | null {
  const c = e.code;
  if (/^Key[A-Z]$/.test(c)) return c.slice(3);
  if (/^Digit\d$/.test(c)) return c.slice(5);
  if (/^F\d{1,2}$/.test(c)) return c;
  if (/^Numpad\d$/.test(c)) return c;
  if (CODE_MAP[c]) return CODE_MAP[c];
  if (["Minus", "Equal", "BracketLeft", "BracketRight", "Backslash", "Semicolon", "Quote", "Backquote", "Comma", "Period", "Slash"].includes(c))
    return c;
  return null;
}

function ShortcutInput({
  value,
  error,
  onChange,
}: {
  value: string;
  error?: string;
  onChange: (v: string) => void;
}) {
  const [recording, setRecording] = useState(false);
  const [local, setLocal] = useState<string | null>(null);
  const cb = useRef(onChange);
  cb.current = onChange;

  useEffect(() => {
    if (!recording) return;
    const onKey = async (e: KeyboardEvent) => {
      e.preventDefault();
      e.stopPropagation();
      if (e.code === "Escape") {
        setRecording(false);
        setLocal(null);
        return;
      }
      if ((e.code === "Backspace" || e.code === "Delete") && !e.ctrlKey && !e.altKey && !e.shiftKey && !e.metaKey) {
        setRecording(false);
        setLocal(null);
        cb.current("");
        return;
      }
      const mods = [e.ctrlKey && "Ctrl", e.altKey && "Alt", e.shiftKey && "Shift", e.metaKey && "Super"].filter(Boolean) as string[];
      const key = keyFromEvent(e);
      setLocal([...mods, key ?? "…"].join(" + "));
      if (!key || mods.length === 0) return;
      const accel = [...mods, key].join("+");
      try {
        await api.validateShortcut(accel);
        setRecording(false);
        setLocal(null);
        cb.current(accel);
      } catch (err) {
        setLocal(errorText(err));
      }
    };
    window.addEventListener("keydown", onKey, true);
    return () => window.removeEventListener("keydown", onKey, true);
  }, [recording]);

  return (
    <div className="shortcut-wrap">
      <button
        className={`shortcut${recording ? " is-recording" : ""}${error ? " has-error" : ""}`}
        onClick={() => setRecording((r) => !r)}
        onBlur={() => {
          setRecording(false);
          setLocal(null);
        }}
        aria-label={`Shortcut ${value || "disabled"}. Click to change`}
      >
        {recording ? local ?? "Press keys… (Esc cancel, ⌫ disable)" : value ? value.split("+").join(" + ") : "Disabled"}
      </button>
      {error && <div className="field-error">{error}</div>}
    </div>
  );
}

// ---------- page ----------

const SHORTCUT_ROWS: { key: ShortcutKey; label: string }[] = [
  { key: "playPause", label: "Play / Pause" },
  { key: "next", label: "Next track" },
  { key: "previous", label: "Previous track" },
  { key: "toggleOverlay", label: "Show / hide overlay" },
  { key: "volumeUp", label: "Volume up" },
  { key: "volumeDown", label: "Volume down" },
];

const ACCENTS: Accent[] = ["violet", "blue", "rose", "emerald", "amber"];

export function SettingsPage({
  payload,
  onPayload,
  overlayVisible,
}: {
  payload: SettingsPayload;
  onPayload: (p: SettingsPayload) => void;
  overlayVisible: boolean;
}) {
  const s = payload.settings;
  const toast = useToast();
  const run = useAction();
  const [opacity, setOpacity] = useState(s.overlay.opacity);
  useEffect(() => setOpacity(s.overlay.opacity), [s.overlay.opacity]);
  const opacityTimer = useRef<number>(0);
  const initialHw = useRef(s.hardwareAcceleration);

  const save = async (next: Settings) => {
    onPayload({ ...payload, settings: next }); // optimistic
    try {
      const res = await api.updateSettings(next);
      onPayload(res);
      res.warnings.forEach((w) => toast(w, "error"));
    } catch (e) {
      toast(errorText(e), "error");
      api.bootstrap().then((b) => onPayload(b.settings));
    }
  };
  const set = <K extends keyof Settings>(k: K, v: Settings[K]) => save({ ...s, [k]: v });
  const setOverlay = <K extends keyof Settings["overlay"]>(k: K, v: Settings["overlay"][K]) =>
    save({ ...s, overlay: { ...s.overlay, [k]: v } });

  return (
    <div className="page settings-page">
      <section className="card">
        <h3>Music source</h3>
        <Segmented<Source>
          ariaLabel="Music source"
          value={s.source}
          onChange={(v) => set("source", v)}
          options={[
            { value: "embedded", label: "YouTube Music" },
            { value: "spotify", label: "Spotify" },
            { value: "system", label: "Any app" },
          ]}
        />
        <p className="row-hint block">
          {s.source === "embedded"
            ? "The official YouTube Music web player runs in its own VYBE window. Sign in there once to use your account and Premium."
            : s.source === "spotify"
              ? "Controls the Spotify desktop app (Free or Premium) through Windows media controls; volume uses the Windows mixer. Keep Spotify running — it can stay minimized."
              : "Controls whatever Windows reports as now playing (e.g. YouTube Music in your browser or its installed app) via Windows media controls."}
        </p>
        {s.source === "spotify" && (
          <div className="btn-row">
            <button className="btn sm" onClick={() => run(() => api.openSpotify())}>
              Open Spotify
            </button>
          </div>
        )}
        {s.source === "embedded" && (
          <div className="btn-row">
            <button className="btn sm" onClick={() => run(() => api.ytmShow())}>
              Open YouTube Music window
            </button>
            <button className="btn sm ghost" onClick={() => run(() => api.ytmReload(), "Reloading YouTube Music")}>
              <IconReload size={14} /> Reload
            </button>
          </div>
        )}
      </section>

      <section className="card">
        <div className="card-head">
          <h3>Gaming overlay</h3>
          <input
            type="checkbox"
            className="switch"
            aria-label="Enable overlay"
            checked={s.overlay.enabled}
            onChange={(e) => setOverlay("enabled", e.target.checked)}
          />
        </div>
        <p className="row-hint block">
          A small always-on-top window. Works over windowed and borderless-fullscreen games; exclusive fullscreen games may draw
          over it. No game hooking or injection.
        </p>
        <fieldset disabled={!s.overlay.enabled} className="fieldset">
          <Toggle
            label="Visible now"
            hint={`Shortcut: ${s.shortcuts.toggleOverlay || "none"}`}
            checked={s.overlay.enabled && overlayVisible}
            onChange={(v) => run(() => api.overlaySetVisible(v))}
          />
          <div className="row">
            <span className="row-text">
              <span className="row-label">Interaction</span>
              <span className="row-hint">
                {s.overlay.mode === "passive" ? "Click-through, display only" : "Buttons clickable, drag to move"}
              </span>
            </span>
            <Segmented<OverlayMode>
              ariaLabel="Overlay interaction mode"
              value={s.overlay.mode}
              onChange={(v) => setOverlay("mode", v)}
              options={[
                { value: "interactive", label: "Interactive" },
                { value: "passive", label: "Passive" },
              ]}
            />
          </div>
          <div className="row">
            <span className="row-label">Size</span>
            <Segmented<OverlaySize>
              ariaLabel="Overlay size"
              value={s.overlay.size}
              onChange={(v) => setOverlay("size", v)}
              options={[
                { value: "compact", label: "S" },
                { value: "normal", label: "M" },
                { value: "large", label: "L" },
              ]}
            />
          </div>
          <div className="row">
            <span className="row-label">Opacity</span>
            <span className="slider-wrap">
              <input
                type="range"
                min={20}
                max={100}
                step={1}
                value={Math.round(opacity * 100)}
                aria-label="Overlay opacity"
                onChange={(e) => {
                  const v = Number(e.target.value) / 100;
                  setOpacity(v);
                  window.clearTimeout(opacityTimer.current);
                  opacityTimer.current = window.setTimeout(() => setOverlay("opacity", v), 180);
                }}
              />
              <span className="slider-val">{Math.round(opacity * 100)}%</span>
            </span>
          </div>
          <div className="row align-start">
            <span className="row-text">
              <span className="row-label">Position</span>
              <span className="row-hint">
                {s.overlay.position === "custom" ? "Custom (dragged)" : "Snap to a corner, or drag the overlay"}
              </span>
            </span>
            <div className="pos-grid" role="radiogroup" aria-label="Overlay position">
              {(["top-left", "top-right", "bottom-left", "bottom-right"] as OverlayPosition[]).map((pos) => (
                <button
                  key={pos}
                  role="radio"
                  aria-checked={s.overlay.position === pos}
                  aria-label={pos.replace("-", " ")}
                  className={`pos-cell pos-${pos}${s.overlay.position === pos ? " is-active" : ""}`}
                  onClick={() => run(() => api.overlaySetPosition(pos))}
                >
                  <span />
                </button>
              ))}
            </div>
          </div>
          <Toggle label="Progress bar" checked={s.overlay.showProgress} onChange={(v) => setOverlay("showProgress", v)} />
          <Toggle
            label="Connection indicator"
            checked={s.overlay.showConnection}
            onChange={(v) => setOverlay("showConnection", v)}
          />
        </fieldset>
      </section>

      <section className="card">
        <h3>Global shortcuts</h3>
        <p className="row-hint block">Work while games are focused. Click a shortcut, then press the new combination.</p>
        {SHORTCUT_ROWS.map((r) => (
          <div className="row" key={r.key}>
            <span className="row-label">{r.label}</span>
            <ShortcutInput
              value={s.shortcuts[r.key]}
              error={payload.shortcutErrors[r.key]}
              onChange={(v) => save({ ...s, shortcuts: { ...s.shortcuts, [r.key]: v } })}
            />
          </div>
        ))}
        <div className="btn-row">
          <button
            className="btn sm ghost"
            onClick={() =>
              save({
                ...s,
                shortcuts: {
                  playPause: "Ctrl+Alt+Space",
                  next: "Ctrl+Alt+Right",
                  previous: "Ctrl+Alt+Left",
                  toggleOverlay: "Ctrl+Alt+H",
                  volumeUp: "Ctrl+Alt+Up",
                  volumeDown: "Ctrl+Alt+Down",
                },
              })
            }
          >
            Reset to defaults
          </button>
        </div>
      </section>

      <section className="card">
        <div className="card-head">
          <h3>Discord status</h3>
          <input
            type="checkbox"
            className="switch"
            aria-label="Show on Discord"
            checked={s.discord.enabled}
            onChange={(e) => save({ ...s, discord: { ...s.discord, enabled: e.target.checked } })}
          />
        </div>
        <p className="row-hint block">
          Shows "Listening to VYBE" with the current song on your Discord profile while music plays. Needs the Discord desktop
          app running; hidden while paused or during ads.
        </p>
        <fieldset disabled={!s.discord.enabled} className="fieldset">
          <Toggle
            label="“Listen on YouTube Music” button"
            hint="Lets friends open the song you're playing"
            checked={s.discord.showButton}
            onChange={(v) => save({ ...s, discord: { ...s.discord, showButton: v } })}
          />
        </fieldset>
      </section>

      <section className="card">
        <h3>Gaming performance</h3>
        <p className="row-hint block">
          VYBE keeps the music player at full speed while a game is in the foreground (no background throttling), so audio
          doesn't stutter under load.
        </p>
        <Toggle
          label="Hardware acceleration"
          hint="Turn off if music still stutters in GPU-heavy games. Applies after restart."
          checked={s.hardwareAcceleration}
          onChange={(v) => set("hardwareAcceleration", v)}
        />
        {s.hardwareAcceleration !== initialHw.current && (
          <div className="btn-row">
            <button className="btn sm primary" onClick={() => api.restart()}>
              Restart VYBE now
            </button>
          </div>
        )}
      </section>

      <section className="card">
        <h3>Windows</h3>
        <Toggle label="Start with Windows" checked={s.startWithWindows} onChange={(v) => set("startWithWindows", v)} />
        <Toggle label="Start minimized" hint="Start in the tray without showing this window" checked={s.startMinimized} onChange={(v) => set("startMinimized", v)} />
        <Toggle label="Minimize to tray" hint="Closing or minimizing keeps VYBE running in the tray" checked={s.minimizeToTray} onChange={(v) => set("minimizeToTray", v)} />
        <Toggle label="Always on top" hint="Keep this window above others" checked={s.alwaysOnTop} onChange={(v) => set("alwaysOnTop", v)} />
      </section>

      <section className="card">
        <h3>Appearance</h3>
        <div className="row">
          <span className="row-label">Theme</span>
          <Segmented<Theme>
            ariaLabel="Theme"
            value={s.theme}
            onChange={(v) => set("theme", v)}
            options={[
              { value: "graphite", label: "Graphite" },
              { value: "oled", label: "OLED black" },
            ]}
          />
        </div>
        <div className="row">
          <span className="row-label">Accent</span>
          <div className="swatches" role="radiogroup" aria-label="Accent color">
            {ACCENTS.map((a) => (
              <button
                key={a}
                role="radio"
                aria-checked={s.accent === a}
                aria-label={a}
                className={`swatch sw-${a}${s.accent === a ? " is-active" : ""}`}
                onClick={() => set("accent", a)}
              />
            ))}
          </div>
        </div>
      </section>

      <UpdatesCard autoUpdate={s.autoUpdate} onAutoUpdate={(v) => set("autoUpdate", v)} />

      <section className="card about">
        <div className="about-line">
          <span className="brand-mark sm">VYBE</span>
          <span className="muted small">Version {payload.version}</span>
        </div>
        <p className="row-hint block">
          Music is streamed by YouTube Music itself. VYBE stores only settings, favorites, playlists and history locally in your
          Windows profile — never audio.
        </p>
        <button className="btn sm ghost danger" onClick={() => api.quit()}>
          Exit VYBE
        </button>
      </section>
    </div>
  );
}
