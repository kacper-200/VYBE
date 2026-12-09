import { useState, type ReactNode } from "react";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { api, EVT } from "./lib/api";
import { useAppState, useEvent, useThemeAttrs } from "./lib/hooks";
import { PlayerPage } from "./pages/Player";
import { LibraryPage } from "./pages/Library";
import { SettingsPage } from "./pages/Settings";
import { IconClose, IconDisc, IconLayers, IconLibrary, IconMinus, IconSettings } from "./components/Icons";
import { ToastProvider, useAction } from "./components/ui";
import { hasPendingUpdate, useUpdateState } from "./components/Updates";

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
          title={overlayEnabled ? (overlayOn ? "Hide overlay" : "Show overlay") : "Enable overlay"}
          aria-label="Toggle overlay"
          aria-pressed={overlayOn}
          onClick={() => run(() => api.overlayToggle())}
        >
          <IconLayers size={16} />
        </button>
        <button className="tb-btn" aria-label="Minimize" title="Minimize" onClick={() => run(() => api.minimize())}>
          <IconMinus size={16} />
        </button>
        <button className="tb-btn close" aria-label="Close" title="Close" onClick={() => getCurrentWindow().close()}>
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
  const update = useUpdateState();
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
    { id: "player", label: "Player", icon: <IconDisc size={20} /> },
    { id: "library", label: "Library", icon: <IconLibrary size={20} /> },
    { id: "settings", label: "Settings", icon: <IconSettings size={20} /> },
  ];

  return (
    <div className="app">
      <TitleBar overlayOn={overlayVisible} overlayEnabled={settings.settings.overlay.enabled} />
      <main className="content">
        {page === "player" && <PlayerPage p={player} />}
        {page === "library" && <LibraryPage p={player} />}
        {page === "settings" && (
          <SettingsPage payload={settings} onPayload={setSettings} overlayVisible={overlayVisible} />
        )}
      </main>
      <nav className="tabbar" aria-label="Main">
        {nav.map((n) => (
          <button
            key={n.id}
            className={`tab${page === n.id ? " is-active" : ""}`}
            aria-current={page === n.id ? "page" : undefined}
            onClick={() => setPage(n.id)}
          >
            {n.icon}
            <span>{n.label}</span>
            {n.id === "settings" && hasPendingUpdate(update) && <i className="tab-dot" aria-label="Update available" />}
          </button>
        ))}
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
