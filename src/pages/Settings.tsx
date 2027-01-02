import { useEffect, useRef, useState } from "react";
import { t, tMsg } from "../lib/i18n";
import {
  api,
  errorText,
  type Accent,
  type OverlayDisplay,
  type OverlayMode,
  type OverlayPosition,
  type OverlaySize,
  type Settings,
  type SettingsPayload,
  type ShortcutKey,
  type Source,
  type Layout,
  type Theme,
} from "../lib/api";
import { Segmented, Toggle, useAction, useToast } from "../components/ui";
import { IconReload } from "../components/Icons";
import { UpdatesCard } from "../components/Updates";
import { ObsCard } from "../components/Obs";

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
        setLocal(tMsg(errorText(err)));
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
        aria-label={t("Shortcut {value}. Click to change", { value: value || t("disabled") })}
      >
        {recording ? local ?? t("Press keys… (Esc cancel, ⌫ disable)") : value ? value.split("+").join(" + ") : t("Disabled")}
      </button>
      {error && <div className="field-error">{tMsg(error)}</div>}
    </div>
  );
}

/** Backup, and moving the library to or from VYBE on a phone. */
function LibraryFileCard() {
  const run = useAction();
  const toast = useToast();
  const [busy, setBusy] = useState(false);
  const during = (work: () => Promise<void>) => async () => {
    setBusy(true);
    await run(work);
    setBusy(false);
  };
  return (
    <section className="card">
      <h3>{t("Library file")}</h3>
      <p className="row-hint block">
        {t("Save your favorites, playlists and listening stats to a file: as a backup, or to import them into VYBE on your phone. Importing only adds, it never deletes.")}
      </p>
      <div className="btn-row">
        <button
          className="btn sm"
          disabled={busy}
          onClick={during(async () => {
            const path = await api.exportLibrary();
            if (path) toast(t("Library saved"));
          })}
        >
          {t("Export")}
        </button>
        <button
          className="btn sm"
          disabled={busy}
          onClick={during(async () => {
            const r = await api.importLibrary();
            if (r) toast(t("Added: {f} favorites, {p} playlists, {n} plays", { f: r.favorites, p: r.playlists, n: r.plays }));
          })}
        >
          {t("Import")}
        </button>
      </div>
    </section>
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

const LAYOUTS: { value: Layout; label: string; hint: string }[] = [
  { value: "standard", label: "Standard", hint: "Compact window, tabs at the bottom" },
  { value: "wide", label: "Wide", hint: "Side menu and a now-playing bar" },
  { value: "split", label: "Two columns", hint: "Player left, library right" },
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
  const [popupSec, setPopupSec] = useState(s.overlay.popupSeconds);
  useEffect(() => setPopupSec(s.overlay.popupSeconds), [s.overlay.popupSeconds]);
  const popupTimer = useRef(0);
  const opacityTimer = useRef<number>(0);
  const initialHw = useRef(s.hardwareAcceleration);

  const save = async (next: Settings) => {
    onPayload({ ...payload, settings: next }); // optimistic
    try {
      const res = await api.updateSettings(next);
      onPayload(res);
      res.warnings.forEach((w) => toast(tMsg(w), "error"));
    } catch (e) {
      toast(tMsg(errorText(e)), "error");
      api.bootstrap().then((b) => onPayload(b.settings));
    }
  };
  const set = <K extends keyof Settings>(k: K, v: Settings[K]) => save({ ...s, [k]: v });
  const setOverlay = <K extends keyof Settings["overlay"]>(k: K, v: Settings["overlay"][K]) =>
    save({ ...s, overlay: { ...s.overlay, [k]: v } });

  return (
    <div className="page settings-page">
      <section className="card">
        <h3>{t("Music source")}</h3>
        <Segmented<Source>
          ariaLabel={t("Music source")}
          value={s.source}
          onChange={(v) => set("source", v)}
          options={[
            { value: "embedded", label: t("YouTube Music") },
            { value: "spotify", label: t("Spotify") },
            { value: "system", label: t("Any app") },
          ]}
        />
        <p className="row-hint block">
          {s.source === "embedded"
            ? t("The official YouTube Music web player runs in its own VYBE window. Sign in there once to use your account and Premium.")
            : s.source === "spotify"
              ? t("Controls the Spotify desktop app (Free or Premium) through Windows media controls; volume uses the Windows mixer. Keep Spotify running — it can stay minimized.")
              : t("Controls whatever Windows reports as now playing (e.g. YouTube Music in your browser or its installed app) via Windows media controls.")}
        </p>
        <Toggle
          label={t("Show lyrics")}
          hint={t("Lyrics from YouTube Music's Lyrics tab, under the player. YouTube Music source only.")}
          checked={s.lyrics}
          onChange={(v) => set("lyrics", v)}
        />
        {s.source === "spotify" && (
          <div className="btn-row">
            <button className="btn sm" onClick={() => run(() => api.openSpotify())}>
              {t("Open Spotify")}
            </button>
          </div>
        )}
        {s.source === "embedded" && (
          <div className="btn-row">
            <button className="btn sm" onClick={() => run(() => api.ytmShow())}>
              {t("Open YouTube Music window")}
            </button>
            <button className="btn sm ghost" onClick={() => run(() => api.ytmReload(), t("Reloading YouTube Music"))}>
              <IconReload size={14} /> {t("Reload")}
            </button>
          </div>
        )}
      </section>

      <section className="card">
        <div className="card-head">
          <h3>{t("Gaming overlay")}</h3>
          <input
            type="checkbox"
            className="switch"
            aria-label={t("Enable overlay")}
            checked={s.overlay.enabled}
            onChange={(e) => setOverlay("enabled", e.target.checked)}
          />
        </div>
        <p className="row-hint block">{t("A small always-on-top window. Works over windowed and borderless-fullscreen games; exclusive fullscreen games may draw over it. No game hooking or injection.")}        </p>
        <fieldset disabled={!s.overlay.enabled} className="fieldset">
          <div className="row">
            <span className="row-text">
              <span className="row-label">{t("Show")}</span>
              <span className="row-hint">
                {s.overlay.display === "popup"
                  ? t("Pops up for a moment when the track changes")
                  : t("Stays on screen until you hide it")}
              </span>
            </span>
            <Segmented<OverlayDisplay>
              ariaLabel={t("When to show the overlay")}
              value={s.overlay.display}
              onChange={(v) =>
                // Pop-up mode starts unpinned; "always" starts visible.
                save({ ...s, overlay: { ...s.overlay, display: v, visible: v === "always" } })
              }
              options={[
                { value: "always", label: t("Always") },
                { value: "popup", label: t("On track change") },
              ]}
            />
          </div>
          {s.overlay.display === "popup" && (
            <div className="row">
              <span className="row-label">{t("Pop-up time")}</span>
              <span className="slider-wrap">
                <input
                  type="range"
                  min={2}
                  max={15}
                  step={1}
                  value={popupSec}
                  aria-label={t("Pop-up time")}
                  onChange={(e) => {
                    const v = Number(e.target.value);
                    setPopupSec(v);
                    window.clearTimeout(popupTimer.current);
                    popupTimer.current = window.setTimeout(() => setOverlay("popupSeconds", v), 180);
                  }}
                />
                <span className="slider-val">{t("{n} s", { n: popupSec })}</span>
              </span>
            </div>
          )}
          <Toggle
            label={s.overlay.display === "popup" ? t("Pinned on screen") : t("Visible now")}
            hint={
              s.overlay.display === "popup"
                ? t("Shortcut {key} keeps it on screen until pressed again", { key: s.shortcuts.toggleOverlay || t("none") })
                : t("Shortcut: {key}", { key: s.shortcuts.toggleOverlay || t("none") })
            }
            checked={s.overlay.enabled && overlayVisible}
            onChange={(v) => run(() => api.overlaySetVisible(v))}
          />
          <div className="row">
            <span className="row-text">
              <span className="row-label">{t("Interaction")}</span>
              <span className="row-hint">
                {s.overlay.mode === "passive" ? t("Click-through, display only") : t("Buttons clickable, drag to move")}
              </span>
            </span>
            <Segmented<OverlayMode>
              ariaLabel={t("Overlay interaction mode")}
              value={s.overlay.mode}
              onChange={(v) => setOverlay("mode", v)}
              options={[
                { value: "interactive", label: t("Interactive") },
                { value: "passive", label: t("Passive") },
              ]}
            />
          </div>
          <div className="row">
            <span className="row-label">{t("Size")}</span>
            <Segmented<OverlaySize>
              ariaLabel={t("Overlay size")}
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
            <span className="row-label">{t("Opacity")}</span>
            <span className="slider-wrap">
              <input
                type="range"
                min={20}
                max={100}
                step={1}
                value={Math.round(opacity * 100)}
                aria-label={t("Overlay opacity")}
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
              <span className="row-label">{t("Position")}</span>
              <span className="row-hint">
                {s.overlay.position === "custom" ? t("Custom (dragged)") : t("Snap to a corner, or drag the overlay")}
              </span>
            </span>
            <div className="pos-grid" role="radiogroup" aria-label={t("Overlay position")}>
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
          <Toggle label={t("Progress bar")} checked={s.overlay.showProgress} onChange={(v) => setOverlay("showProgress", v)} />
          <Toggle
            label={t("Connection indicator")}
            checked={s.overlay.showConnection}
            onChange={(v) => setOverlay("showConnection", v)}
          />
        </fieldset>
      </section>

      <ObsCard payload={payload} onPayload={onPayload} />

      <section className="card">
        <h3>{t("Global shortcuts")}</h3>
        <p className="row-hint block">{t("Work while games are focused. Click a shortcut, then press the new combination.")}</p>
        {SHORTCUT_ROWS.map((r) => (
          <div className="row" key={r.key}>
            <span className="row-label">{t(r.label)}</span>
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
            {t("Reset to defaults")}
          </button>
        </div>
      </section>

      <section className="card">
        <div className="card-head">
          <h3>{t("Discord status")}</h3>
          <input
            type="checkbox"
            className="switch"
            aria-label={t("Show on Discord")}
            checked={s.discord.enabled}
            onChange={(e) => save({ ...s, discord: { ...s.discord, enabled: e.target.checked } })}
          />
        </div>
        <p className="row-hint block">{t("Shows \"Listening to VYBE\" with the current song on your Discord profile while music plays. Needs the Discord desktop app running; hidden while paused or during ads.")}        </p>
        <fieldset disabled={!s.discord.enabled} className="fieldset">
          <Toggle
            label={t("“Listen on YouTube Music” button")}
            hint={t("Lets friends open the song you're playing")}
            checked={s.discord.showButton}
            onChange={(v) => save({ ...s, discord: { ...s.discord, showButton: v } })}
          />
        </fieldset>
      </section>

      <section className="card">
        <h3>{t("Gaming performance")}</h3>
        <p className="row-hint block">{t("VYBE keeps the music player at full speed while a game is in the foreground (no background throttling), so audio doesn't stutter under load.")}        </p>
        <Toggle
          label={t("Hardware acceleration")}
          hint={t("Turn off if music still stutters in GPU-heavy games. Applies after restart.")}
          checked={s.hardwareAcceleration}
          onChange={(v) => set("hardwareAcceleration", v)}
        />
        {s.hardwareAcceleration !== initialHw.current && (
          <div className="btn-row">
            <button className="btn sm primary" onClick={() => api.restart()}>
              {t("Restart VYBE now")}
            </button>
          </div>
        )}
      </section>

      <section className="card">
        <h3>{t("Windows")}</h3>
        <Toggle label={t("Start with Windows")} checked={s.startWithWindows} onChange={(v) => set("startWithWindows", v)} />
        <Toggle label={t("Start minimized")} hint={t("Start in the tray without showing this window")} checked={s.startMinimized} onChange={(v) => set("startMinimized", v)} />
        <Toggle label={t("Minimize to tray")} hint={t("Closing or minimizing keeps VYBE running in the tray")} checked={s.minimizeToTray} onChange={(v) => set("minimizeToTray", v)} />
        <Toggle label={t("Always on top")} hint={t("Keep this window above others")} checked={s.alwaysOnTop} onChange={(v) => set("alwaysOnTop", v)} />
      </section>

      <LibraryFileCard />

      <section className="card">
        <h3>{t("Appearance")}</h3>
        <div className="layout-pick" role="radiogroup" aria-label={t("Layout")}>
          {LAYOUTS.map((l) => (
            <button
              key={l.value}
              role="radio"
              aria-checked={s.layout === l.value}
              className={`layout-opt${s.layout === l.value ? " is-active" : ""}`}
              onClick={() => set("layout", l.value)}
            >
              <span className={`layout-thumb thumb-${l.value}`} aria-hidden>
                <i />
                <i />
                <i />
              </span>
              <span className="layout-name">{t(l.label)}</span>
              <span className="layout-hint">{t(l.hint)}</span>
            </button>
          ))}
        </div>
        <div className="row">
          <span className="row-label">{t("Theme")}</span>
          <Segmented<Theme>
            ariaLabel={t("Theme")}
            value={s.theme}
            onChange={(v) => set("theme", v)}
            options={[
              { value: "graphite", label: t("Graphite") },
              { value: "oled", label: t("OLED black") },
            ]}
          />
        </div>
        <div className="row">
          <span className="row-label">{t("Language")}</span>
          <Segmented<Settings["language"]>
            ariaLabel={t("Language")}
            value={s.language}
            onChange={(v) => set("language", v)}
            options={[
              { value: "auto", label: t("Auto") },
              { value: "pl", label: "Polski" },
              { value: "en", label: "English" },
            ]}
          />
        </div>
        <div className="row">
          <span className="row-label">{t("Accent")}</span>
          <div className="swatches" role="radiogroup" aria-label={t("Accent color")}>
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
          <span className="muted small">{t("Version {v}", { v: payload.version })}</span>
        </div>
        <p className="row-hint block">{t("Music is streamed by YouTube Music itself. VYBE stores only settings, favorites, playlists and history locally in your Windows profile — never audio.")}        </p>
        <button className="btn sm ghost danger" onClick={() => api.quit()}>
          {t("Exit VYBE")}
        </button>
      </section>
    </div>
  );
}
