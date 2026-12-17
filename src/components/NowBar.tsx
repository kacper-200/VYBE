import type { ReactNode } from "react";
import type { PlayerState } from "../lib/api";
import { t } from "../lib/i18n";
import { Artwork } from "./ui";
import { FavButton, PlayerFoot, Progress, Transport, Volume } from "../pages/Player";

/** Wide layout: always-visible "now playing" bar with every control. */
export function NowBar({ p, onOpenPlayer, extra }: { p: PlayerState; onOpenPlayer: () => void; extra?: ReactNode }) {
  const trk = p.track;
  return (
    <footer className="nowbar" aria-label={t("Now playing")}>
      <div className="nowbar-track">
        <button className="nowbar-art" onClick={onOpenPlayer} title={t("Player")} aria-label={t("Player")}>
          <Artwork src={trk?.artwork} size={52} />
        </button>
        <div className="nowbar-text">
          <span className="track-title ellipsis" title={trk?.title}>
            {trk?.title ?? (p.ad ? t("Advertisement") : t("Nothing playing"))}
          </span>
          <span className="track-sub ellipsis">{trk ? trk.artist ?? t("Unknown artist") : ""}</span>
        </div>
        <FavButton p={p} size={18} />
      </div>
      <div className="nowbar-center">
        <Transport p={p} compact />
        <Progress p={p} />
      </div>
      <div className="nowbar-side">
        <Volume p={p} />
        {extra}
        <PlayerFoot p={p} />
      </div>
    </footer>
  );
}
