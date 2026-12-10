import { useEffect, useState } from "react";
import { t, tMsg } from "../lib/i18n";
import { api, errorText, EVT, type UpdateState } from "../lib/api";
import { useEvent } from "../lib/hooks";
import { Toggle, useToast } from "./ui";
import { IconReload } from "./Icons";

/** Live update state pushed from Rust (no polling). */
export function useUpdateState() {
  const [u, setU] = useState<UpdateState | null>(null);
  useEffect(() => {
    api.updateState().then((s) => setU((x) => x ?? s)).catch(() => {});
  }, []);
  useEvent<UpdateState>(EVT.update, setU);
  return u;
}

export function hasPendingUpdate(u: UpdateState | null) {
  return !!u && (u.status === "available" || u.status === "ready");
}

function statusLine(u: UpdateState): { text: string; tone: "ok" | "new" | "muted" | "error" } {
  switch (u.status) {
    case "checking":
      return { text: t("Checking for updates…"), tone: "muted" };
    case "up-to-date":
      return { text: t("You're on the latest version ({v}).", { v: u.current }), tone: "ok" };
    case "available":
      return { text: t("Update available: {latest} (you have {current}).", { latest: u.latest ?? "", current: u.current }), tone: "new" };
    case "downloading":
      return { text: t("Downloading {v}… {pct}%", { v: u.latest ?? "", pct: Math.round((u.progress ?? 0) * 100) }), tone: "new" };
    case "ready":
      return { text: t("Version {v} is ready. It installs when you quit VYBE, or restart now.", { v: u.latest ?? "" }), tone: "new" };
    case "installing":
      return { text: t("Installing update…"), tone: "new" };
    case "error":
      return { text: u.error ? tMsg(u.error) : t("Update check failed."), tone: "error" };
    default:
      return { text: t("Not checked yet."), tone: "muted" };
  }
}

export function UpdatesCard({ autoUpdate, onAutoUpdate }: { autoUpdate: boolean; onAutoUpdate: (v: boolean) => void }) {
  const u = useUpdateState();
  const toast = useToast();
  const [working, setWorking] = useState(false);
  if (!u) return null;
  const line = statusLine(u);
  const busy = working || u.status === "checking" || u.status === "downloading" || u.status === "installing";
  const canInstall = u.status === "available" || u.status === "ready";

  const check = async () => {
    setWorking(true);
    try {
      await api.updateCheck();
    } catch (e) {
      toast(tMsg(errorText(e)), "error");
    } finally {
      setWorking(false);
    }
  };
  const install = async () => {
    setWorking(true);
    try {
      await api.updateInstallNow(); // VYBE closes and restarts on success
    } catch (e) {
      toast(tMsg(errorText(e)), "error");
      setWorking(false);
    }
  };

  return (
    <section className="card">
      <div className="card-head">
        <h3>{t("Updates")}</h3>
        <span className={`version-pill${canInstall ? " is-new" : ""}`}>v{u.current}</span>
      </div>
      <p className={`update-line tone-${line.tone}`}>{line.text}</p>
      {u.status === "downloading" && (
        <div className="update-bar">
          <div style={{ width: `${Math.round((u.progress ?? 0) * 100)}%` }} />
        </div>
      )}
      <div className="btn-row">
        <button className="btn sm" disabled={busy} onClick={check}>
          <IconReload size={14} /> {t("Check now")}
        </button>
        {canInstall && (
          <button className="btn sm primary" disabled={busy} onClick={install}>
            {u.status === "ready" ? t("Restart to update") : t("Update to {v}", { v: u.latest ?? "" })}
          </button>
        )}
      </div>
      <Toggle
        label={t("Automatic updates")}
        hint={t("Checks new GitHub releases, downloads in the background and installs when you quit VYBE, never mid-game.")}
        checked={autoUpdate}
        onChange={onAutoUpdate}
      />
    </section>
  );
}
