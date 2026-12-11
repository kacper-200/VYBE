import type { ReactNode } from "react";
import { t } from "../lib/i18n";
import type { Track } from "../lib/api";
import { Artwork } from "./ui";
import { IconPlay } from "./Icons";

export function TrackRow({
  track,
  active,
  onPlay,
  right,
  sub,
  rank,
}: {
  track: Track;
  active?: boolean;
  onPlay: () => void;
  right?: ReactNode;
  sub?: string;
  /** Position in a ranking (stats). */
  rank?: number;
}) {
  return (
    <li className={`track-row${active ? " is-active" : ""}`}>
      {rank != null && <span className="rank">{rank}</span>}
      <button className="track-main" onClick={onPlay} title={t("Play {title}", { title: track.title })}>
        <span className="track-art">
          <Artwork src={track.artwork} size={40} />
          <span className="track-play">
            <IconPlay size={16} />
          </span>
        </span>
        <span className="track-text">
          <span className="track-title ellipsis">{track.title}</span>
          <span className="track-sub ellipsis">{sub ?? track.artist ?? t("Unknown artist")}</span>
        </span>
      </button>
      <span className="track-actions">{right}</span>
    </li>
  );
}
