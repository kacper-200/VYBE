import { useCallback, useEffect, useState } from "react";
import { getLang, plural, t, tMsg } from "../lib/i18n";
import { api, errorText, EVT, type PlayerState, type Stats, type StatsPeriod } from "../lib/api";
import { useEvent } from "../lib/hooks";
import { TrackRow } from "../components/TrackRow";
import { AddToPlaylist, Artwork, ConfirmButton, Segmented, useAction } from "../components/ui";
import { IconChart } from "../components/Icons";

const plays = (n: number) => plural(n, "odtworzenie", "odtworzenia", "odtworzeń", "play", "plays");

/** "45 min", "3 h 05 min". */
export function formatListened(ms: number): string {
  const min = Math.floor(ms / 60_000);
  if (min < 60) return t("{m} min", { m: min });
  const h = Math.floor(min / 60);
  return t("{h} h {m} min", { h, m: String(min % 60).padStart(2, "0") });
}

function localDay(d: Date) {
  const p = (n: number) => String(n).padStart(2, "0");
  return `${d.getFullYear()}-${p(d.getMonth() + 1)}-${p(d.getDate())}`;
}

/** One bar per day, oldest first, with days without music as zero. */
function DayChart({ days, count }: { days: Stats["days"]; count: number }) {
  const byDay = new Map(days.map((d) => [d.day, d.listenedMs]));
  const today = new Date();
  const bars = Array.from({ length: count }, (_, i) => {
    const d = new Date(today.getFullYear(), today.getMonth(), today.getDate() - (count - 1 - i));
    return { date: d, ms: byDay.get(localDay(d)) ?? 0 };
  });
  const max = Math.max(...bars.map((b) => b.ms), 1);
  const locale = getLang() === "pl" ? "pl-PL" : "en-US";
  const label = (d: Date) =>
    count <= 7
      ? d.toLocaleDateString(locale, { weekday: "short" })
      : d.toLocaleDateString(locale, { day: "numeric", month: "short" });
  return (
    <figure className="day-chart">
      <figcaption className="muted small">
        {count <= 7 ? t("Listening per day, last 7 days") : t("Listening per day, last 30 days")}
      </figcaption>
      <div className={`day-bars${count > 7 ? " dense" : ""}`} role="list">
        {bars.map((b) => {
          const tip = `${b.date.toLocaleDateString(locale, { weekday: "long", day: "numeric", month: "long" })}: ${formatListened(b.ms)}`;
          return (
            <div key={b.date.getTime()} className="day-col" role="listitem" title={tip} aria-label={tip}>
              <div className="day-track">
                {b.ms > 0 && <div className="day-bar" style={{ height: `${Math.max(4, (b.ms / max) * 100)}%` }} />}
              </div>
              {count <= 7 && <span className="day-label">{label(b.date)}</span>}
            </div>
          );
        })}
      </div>
      {count > 7 && (
        <div className="day-range muted small">
          <span>{label(bars[0].date)}</span>
          <span>{label(bars[bars.length - 1].date)}</span>
        </div>
      )}
    </figure>
  );
}

export function StatsView({ p }: { p: PlayerState }) {
  const [period, setPeriod] = useState<StatsPeriod>("week");
  const [data, setData] = useState<Stats | null>(null);
  const [error, setError] = useState<string | null>(null);
  const run = useAction();
  const reload = useCallback(() => {
    api
      .stats(period)
      .then((s) => {
        setData(s);
        setError(null);
      })
      .catch((e) => setError(tMsg(errorText(e))));
  }, [period]);
  useEffect(reload, [reload]);
  useEvent<string>(EVT.library, reload);
  // Time keeps adding up while music plays.
  useEffect(() => {
    if (!p.playing) return;
    const id = window.setInterval(reload, 60_000);
    return () => window.clearInterval(id);
  }, [p.playing, reload]);

  if (!data)
    return (
      <div className="empty">
        <p>{error ? t("Couldn't load stats: {error}", { error }) : t("Loading…")}</p>
      </div>
    );

  const empty = data.plays === 0;
  return (
    <div className="stats">
      <Segmented<StatsPeriod>
        ariaLabel={t("Period")}
        value={period}
        onChange={setPeriod}
        options={[
          { value: "week", label: t("7 days") },
          { value: "month", label: t("30 days") },
          { value: "all", label: t("All time") },
        ]}
      />

      {empty ? (
        <div className="empty">
          <IconChart size={28} />
          <p>{t("No listening stats for this period yet.")}</p>
          <p className="muted small">{t("A track counts after 30 seconds of listening. Pauses and ads don't count.")}</p>
        </div>
      ) : (
        <>
          <div className="stat-tiles">
            <div className="stat-tile wide">
              <span className="stat-value">{formatListened(data.listenedMs)}</span>
              <span className="stat-label">{t("Listening time")}</span>
            </div>
            <div className="stat-tile">
              <span className="stat-value">{data.plays}</span>
              <span className="stat-label">{t("Plays")}</span>
            </div>
            <div className="stat-tile">
              <span className="stat-value">{data.tracks}</span>
              <span className="stat-label">{t("Tracks")}</span>
            </div>
            <div className="stat-tile">
              <span className="stat-value">{data.artists}</span>
              <span className="stat-label">{t("Artists")}</span>
            </div>
          </div>

          <DayChart days={data.days} count={period === "week" ? 7 : 30} />

          <section>
            <h3 className="stats-h">{t("Top tracks")}</h3>
            <ol className="track-list ranked">
              {data.topTracks.map((x, i) => (
                <TrackRow
                  key={x.track.id}
                  rank={i + 1}
                  track={x.track}
                  active={p.track?.id === x.track.id}
                  sub={`${x.track.artist ?? t("Unknown artist")} · ${plays(x.plays)}`}
                  onPlay={() => run(() => api.playTrack(x.track))}
                  right={<AddToPlaylist track={x.track} compact />}
                />
              ))}
            </ol>
          </section>

          {data.topArtists.length > 0 && (
            <section>
              <h3 className="stats-h">{t("Top artists")}</h3>
              <ol className="artist-list">
                {data.topArtists.map((a, i) => (
                  <li key={a.name} className="artist-row">
                    <span className="rank">{i + 1}</span>
                    <Artwork src={a.artwork} size={36} className="artist-art" />
                    <span className="track-text">
                      <span className="track-title ellipsis">{a.name}</span>
                      <span className="track-sub ellipsis">
                        {formatListened(a.listenedMs)} · {plays(a.plays)}
                      </span>
                    </span>
                  </li>
                ))}
              </ol>
            </section>
          )}
        </>
      )}

      <div className="list-head stats-foot">
        <span className="muted small">
          {data.firstPlay
            ? t("Counting since {date}", { date: new Date(data.firstPlay).toLocaleDateString() })
            : t("Stats are stored only on this PC.")}
        </span>
        {data.firstPlay && (
          <ConfirmButton className="btn sm ghost" confirmText={t("Reset all?")} onConfirm={() => run(() => api.clearStats())}>
            {t("Reset")}
          </ConfirmButton>
        )}
      </div>
    </div>
  );
}
