import { useEffect, useState, type ReactNode } from "react";
import { resolveLang, setLang, t, tMsg } from "./lib/i18n";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { api, EVT } from "./lib/api";
import { useAppState, useEvent, useThemeAttrs } from "./lib/hooks";
import { PlayerPage } from "./pages/Player";
import { LibraryPage } from "./pages/Library";
import { SettingsPage } from "./pages/Settings";
import { IconClose, IconDisc, IconLayers, IconLibrary, IconMinus, IconSettings } from "./components/Icons";
import { ToastProvider, useAction, useToast } from "./components/ui";
import { hasPendingUpdate, useUpdateState } from "./components/Updates";
import { NowBar } from "./components/NowBar";
import { StreamVolumeSlider } from "./components/Obs";

type Page = "player" | "library" | "settings";

function TitleBar({ overlayOn, overlayEnabled }: { overlayOn: boolean; overlayEnabled: boolean }) {
  const run = useAction();
  return (
    <header className="titlebar" data-tauri-drag-region>
      <div className="brand" data-tauri-drag-region>
        <span className="brand-mark">VYBE</span>
      </div>
      <div className="titlebar-actions">
        <button
          className={`tb-btn${overlayOn ? " is-on" : ""}`}
          title={overlayEnabled ? (overlayOn ? t("Hide overlay") : t("Show overlay")) : t("Enable overlay")}
          aria-label={t("Toggle overlay")}
          aria-pressed={overlayOn}
          onClick={() => run(() => api.overlayToggle())}
        >
          <IconLayers size={16} />
        </button>
        <button className="tb-btn" aria-label={t("Minimize")} title={t("Minimize")} onClick={() => run(() => api.minimize())}>
          <IconMinus size={16} />
        </button>
        <button className="tb-btn close" aria-label={t("Close")} title={t("Close")} onClick={() => getCurrentWindow().close()}>
          <IconClose size={16} />
        </button>
      </div>
    </header>
  );
}

function Shell() {
  const { ready, player, settings, setSettings, overlayVisible } = useAppState();
  const [page, setPage] = useState<Page>("player");
  useThemeAttrs(settings);
  setLang(resolveLang(settings?.settings.language));
  const update = useUpdateState();
  const toast = useToast();
  // Start-up notices (e.g. the library was recovered), shown once.
  const startNotices = ready ? settings?.warnings.join("\n") : "";
  useEffect(() => {
    if (startNotices) startNotices.split("\n").forEach((w) => toast(tMsg(w), "error"));
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [startNotices]);
  useEvent<string>(EVT.navigate, (p) => {
    if (p === "player" || p === "library" || p === "settings") setPage(p);
  });

  if (!ready || !player || !settings) {
    return (
      <div className="app">
        <TitleBar overlayOn={false} overlayEnabled={false} />
        <div className="splash">
          <span className="brand-mark lg">VYBE</span>
        </div>
      </div>
    );
  }

  const nav: { id: Page; label: string; icon: ReactNode }[] = [
    { id: "player", label: t("Player"), icon: <IconDisc size={20} /> },
    { id: "library", label: t("Library"), icon: <IconLibrary size={20} /> },
    { id: "settings", label: t("Settings"), icon: <IconSettings size={20} /> },
  ];
  const navButton = (n: (typeof nav)[number], cls: string) => (
    <button
      key={n.id}
      className={`${cls}${page === n.id ? " is-active" : ""}`}
      aria-current={page === n.id ? "page" : undefined}
      onClick={() => setPage(n.id)}
    >
      {n.icon}
      <span>{n.label}</span>
      {n.id === "settings" && hasPendingUpdate(update) && <i className="tab-dot" aria-label={t("Update available")} />}
    </button>
  );
  const s = settings.settings;
  const titleBar = <TitleBar overlayOn={overlayVisible} overlayEnabled={s.overlay.enabled} />;
  const library = <LibraryPage p={player} />;
  const streamVol = s.obs.enabled ? <StreamVolumeSlider settings={s} onPayload={setSettings} compact /> : undefined;
  const settingsPage = <SettingsPage payload={settings} onPayload={setSettings} overlayVisible={overlayVisible} />;

  if (s.layout === "wide") {
    return (
      <div className="app layout-wide">
        {titleBar}
        <div className="wide-body">
          <aside className="sidebar">
            <nav className="side-nav" aria-label={t("Main")}>
              {nav.map((n) => navButton(n, "side-tab"))}
            </nav>
          </aside>
          <main className="content" key={page}>
            <div className="wide-page">
              {page === "player" && <PlayerPage p={player} showLyrics={s.lyrics} variant="showcase" />}
              {page === "library" && library}
              {page === "settings" && settingsPage}
            </div>
          </main>
        </div>
        <NowBar p={player} onOpenPlayer={() => setPage("player")} extra={streamVol} />
      </div>
    );
  }

  if (s.layout === "split") {
    // The player is always on the left; the right side switches.
    const right: Page = page === "settings" ? "settings" : "library";
    return (
      <div className="app layout-split">
        {titleBar}
        <div className="split-body">
          <section className="split-left content" aria-label={t("Player")}>
            <PlayerPage p={player} showLyrics={s.lyrics} extra={streamVol} />
          </section>
          <section className="split-right">
            <nav className="split-tabs" aria-label={t("Main")}>
              {nav
                .filter((n) => n.id !== "player")
                .map((n) => navButton(n, `split-tab${page === "player" && n.id === "library" ? " is-active" : ""}`))}
            </nav>
            <main className="content" key={right}>
              {right === "library" ? library : settingsPage}
            </main>
          </section>
        </div>
      </div>
    );
  }

  return (
    <div className="app">
      {titleBar}
      <main className="content">
        {page === "player" && <PlayerPage p={player} showLyrics={s.lyrics} extra={streamVol} />}
        {page === "library" && library}
        {page === "settings" && settingsPage}
      </main>
      <nav className="tabbar" aria-label={t("Main")}>
        {nav.map((n) => navButton(n, "tab"))}
      </nav>
    </div>
  );
}

export default function App() {
  return (
    <ToastProvider>
      <Shell />
    </ToastProvider>
  );
}
