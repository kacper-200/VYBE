import React, { useEffect, useRef, useState } from "react";
import { t, tMsg } from "../lib/i18n";
import { api, EVT, type ObsInput, type ObsStatus, type Settings, type SettingsPayload } from "../lib/api";
import { useEvent } from "../lib/hooks";
import { useAction } from "./ui";
import { IconReload } from "./Icons";

export function useObsStatus(): ObsStatus {
  const [st, setSt] = useState<ObsStatus>({ state: "off", detail: null, version: null });
  useEffect(() => {
    api.obsStatus().then(setSt).catch(() => {});
  }, []);
  useEvent<ObsStatus>(EVT.obs, setSt);
  return st;
}

export function obsStatusText(st: ObsStatus, source: string): string {
  switch (st.state) {
    case "connected":
      return st.version ? t("Connected to OBS {v}", { v: st.version }) : t("Connected to OBS");
    case "connecting":
      return t("Connecting to OBS…");
    case "auth-failed":
      return t("Wrong OBS WebSocket password");
    case "unreachable":
      return t("OBS not found. Is OBS running with the WebSocket server enabled?");
    case "source-missing":
      return t("No source named “{name}” in OBS. Pick one or create it below.", { name: source });
    case "error":
      return tMsg(st.detail) || t("OBS error");
    default:
      return t("Off");
  }
}

const dotClass = (st: ObsStatus) =>
  st.state === "connected" ? "conn-ready" : st.state === "connecting" ? "conn-loading" : st.state === "off" ? "" : "conn-error";

/** "On stream" slider; saves through the settings (throttled). */
export function StreamVolumeSlider({
  settings,
  onPayload,
  compact,
}: {
  settings: Settings;
  onPayload: (p: SettingsPayload) => void;
  compact?: boolean;
}) {
  const [v, setV] = useState(settings.obs.streamVolume);
  useEffect(() => setV(settings.obs.streamVolume), [settings.obs.streamVolume]);
  const timer = useRef(0);
  const latest = useRef(settings);
  latest.current = settings;
  const run = useAction();
  const change = (n: number) => {
    setV(n);
    window.clearTimeout(timer.current);
    timer.current = window.setTimeout(() => {
      const s = latest.current;
      run(() => api.updateSettings({ ...s, obs: { ...s.obs, streamVolume: n } }).then(onPayload));
    }, 150);
  };
  return (
    <div className={`volume stream-volume${compact ? " compact" : ""}`} title={t("Music volume on stream (OBS)")}>
      <span className="stream-tag">{t("Stream")}</span>
      <input
        type="range"
        min={0}
        max={100}
        step={1}
        value={v}
        aria-label={t("Music volume on stream (OBS)")}
        onChange={(e) => change(Number(e.target.value))}
        onWheel={(e) => change(Math.max(0, Math.min(100, v + (e.deltaY < 0 ? 5 : -5))))}
        style={{ "--fill": `${v}%` } as React.CSSProperties}
      />
      <span className="slider-val">{v}</span>
    </div>
  );
}

/** Settings card: connection to OBS and the stream volume. */
export function ObsCard({ payload, onPayload }: { payload: SettingsPayload; onPayload: (p: SettingsPayload) => void }) {
  const s = payload.settings;
  const o = s.obs;
  const st = useObsStatus();
  const run = useAction();
  const [host, setHost] = useState(o.host);
  const [port, setPort] = useState(String(o.port));
  const [password, setPassword] = useState(o.password);
  const [inputs, setInputs] = useState<ObsInput[] | null>(null);
  const [busy, setBusy] = useState(false);
  useEffect(() => setHost(o.host), [o.host]);
  useEffect(() => setPort(String(o.port)), [o.port]);
  useEffect(() => setPassword(o.password), [o.password]);

  const save = (next: Partial<Settings["obs"]>) =>
    run(() => api.updateSettings({ ...s, obs: { ...o, ...next } }).then(onPayload));

  const loadInputs = () =>
    run(() =>
      api.obsListInputs().then((list) => {
        // Audio-capable sources first.
        const audio = (k: string) => /wasapi|audio|pulse|coreaudio|ffmpeg|vlc|browser/i.test(k);
        setInputs([...list].sort((a, b) => Number(audio(b.kind)) - Number(audio(a.kind)) || a.name.localeCompare(b.name)));
      }),
    );
  useEffect(() => {
    if (st.state === "connected" || st.state === "source-missing") loadInputs();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [st.state]);

  const names = inputs?.map((i) => i.name) ?? [];
  const options = o.source && !names.includes(o.source) ? [o.source, ...names] : names;
  const connected = st.state === "connected" || st.state === "source-missing";

  return (
    <section className="card">
      <div className="card-head">
        <h3>{t("Stream volume (OBS)")}</h3>
        <input
          type="checkbox"
          className="switch"
          aria-label={t("Control the stream volume in OBS")}
          checked={o.enabled}
          onChange={(e) => save({ enabled: e.target.checked })}
        />
      </div>
      <p className="row-hint block">
        {t("Set how loud the music is on stream, separately from what you hear. VYBE adjusts its audio source in OBS through OBS's WebSocket server (OBS 28+: Tools → WebSocket Server Settings → Enable WebSocket server).")}
      </p>
      <fieldset disabled={!o.enabled} className="fieldset">
        <div className="row">
          <span className="obs-status">
            <span className={`dot ${dotClass(st)}`} />
            <span>{obsStatusText(st, o.source)}</span>
          </span>
        </div>
        <div className="row">
          <span className="row-label">{t("Address")}</span>
          <span className="obs-addr">
            <input
              className="text-input"
              value={host}
              aria-label={t("OBS address")}
              onChange={(e) => setHost(e.target.value)}
              onBlur={() => host !== o.host && save({ host })}
              onKeyDown={(e) => e.key === "Enter" && (e.target as HTMLInputElement).blur()}
            />
            <span className="muted">:</span>
            <input
              className="text-input port"
              value={port}
              inputMode="numeric"
              aria-label={t("OBS port")}
              onChange={(e) => setPort(e.target.value.replace(/\D/g, "").slice(0, 5))}
              onBlur={() => Number(port) !== o.port && Number(port) > 0 && save({ port: Number(port) })}
              onKeyDown={(e) => e.key === "Enter" && (e.target as HTMLInputElement).blur()}
            />
          </span>
        </div>
        <div className="row">
          <span className="row-text">
            <span className="row-label">{t("Password")}</span>
            <span className="row-hint">{t("From OBS: Tools → WebSocket Server Settings → Show Connect Info")}</span>
          </span>
          <input
            className="text-input"
            type="password"
            value={password}
            autoComplete="off"
            aria-label={t("OBS WebSocket password")}
            onChange={(e) => setPassword(e.target.value)}
            onBlur={() => password !== o.password && save({ password })}
            onKeyDown={(e) => e.key === "Enter" && (e.target as HTMLInputElement).blur()}
          />
        </div>
        <div className="row align-start">
          <span className="row-text">
            <span className="row-label">{t("Music source in OBS")}</span>
            <span className="row-hint">{t("The OBS source that captures VYBE")}</span>
          </span>
          <span className="obs-source">
            <span className="obs-source-pick">
              <select
                className="text-input"
                value={o.source}
                disabled={!connected || options.length === 0}
                aria-label={t("Music source in OBS")}
                onChange={(e) => save({ source: e.target.value })}
              >
                {options.length === 0 && <option value={o.source}>{o.source || "—"}</option>}
                {options.map((n) => (
                  <option key={n} value={n}>
                    {n}
                  </option>
                ))}
              </select>
              <button className="icon-btn sm" aria-label={t("Refresh")} title={t("Refresh")} disabled={!connected} onClick={loadInputs}>
                <IconReload size={15} />
              </button>
            </span>
            <button
              className="btn sm"
              disabled={!connected || busy}
              onClick={async () => {
                setBusy(true);
                await run(
                  () => api.obsCreateSource().then((name) => loadInputs().then(() => name)),
                  t("Added the VYBE source to your current OBS scene"),
                );
                setBusy(false);
              }}
            >
              {t("Create VYBE source in OBS")}
            </button>
          </span>
        </div>
        <div className="row">
          <span className="row-text">
            <span className="row-label">{t("On stream")}</span>
            <span className="row-hint">{t("Stays the same when you change your own volume")}</span>
          </span>
          <StreamVolumeSlider settings={s} onPayload={onPayload} />
        </div>
        <p className="row-hint block">
          {t("Tip: if OBS also records “Desktop Audio”, the music gets there too at your own volume. Capture your game with “Application Audio Capture” instead, or mute Desktop Audio.")}
        </p>
      </fieldset>
    </section>
  );
}
