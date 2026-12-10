import { useCallback, useEffect, useState, type ReactNode } from "react";
import { plural, t, tMsg } from "../lib/i18n";
import {
  api,
  EVT,
  type FavoriteEntry,
  type ImportStatus,
  type HistoryEntry,
  type PlayerState,
  type Playlist,
  type PlaylistEntry,
  type Track,
} from "../lib/api";
import { useEvent } from "../lib/hooks";
import { AddToPlaylist, Artwork, ConfirmButton, Segmented, useAction, useToast } from "../components/ui";
import {
  IconBack,
  IconDown,
  IconEdit,
  IconHeart,
  IconPlay,
  IconPlus,
  IconSearch,
  IconTrash,
  IconUp,
} from "../components/Icons";

type Tab = "favorites" | "playlists" | "history";

const tracks = (n: number) => plural(n, "utwór", "utwory", "utworów", "track", "tracks");

function useLibrary<T>(load: () => Promise<T>, initial: T, deps: unknown[] = []) {
  const [data, setData] = useState<T>(initial);
  const [loading, setLoading] = useState(true);
  const reload = useCallback(() => {
    load()
      .then(setData)
      .catch(() => {})
      .finally(() => setLoading(false));
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, deps);
  useEffect(reload, [reload]);
  useEvent<string>(EVT.library, reload);
  return { data, loading, reload };
}

function TrackRow({
  track,
  active,
  onPlay,
  right,
  sub,
}: {
  track: Track;
  active?: boolean;
  onPlay: () => void;
  right?: ReactNode;
  sub?: string;
}) {
  return (
    <li className={`track-row${active ? " is-active" : ""}`}>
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

function SearchBar({ source }: { source: PlayerState["source"] }) {
  const [q, setQ] = useState("");
  const run = useAction();
  if (source === "system") return null;
  return (
    <form
      className="search"
      onSubmit={(e) => {
        e.preventDefault();
        if (q.trim()) run(() => (source === "spotify" ? api.openSpotify(q) : api.ytmSearch(q)));
      }}
    >
      <IconSearch size={16} />
      <input
        value={q}
        onChange={(e) => setQ(e.target.value)}
        placeholder={source === "spotify" ? t("Search Spotify…") : t("Search YouTube Music…")}
        aria-label={t("Search")}
        maxLength={200}
      />
    </form>
  );
}

function Favorites({ p }: { p: PlayerState }) {
  const { data, loading } = useLibrary<FavoriteEntry[]>(api.listFavorites, []);
  const run = useAction();
  if (loading) return <div className="empty">{t("Loading…")}</div>;
  if (!data.length)
    return (
      <div className="empty">
        <IconHeart size={28} />
        <p>{t("No favorites yet.")}</p>
        <p className="muted small">{t("Tap the heart on the player or overlay to save a track.")}</p>
      </div>
    );
  return (
    <>
      <div className="list-head">
        <span className="muted small">{tracks(data.length)}</span>
        <button className="btn sm primary" onClick={() => run(() => api.playFavorites(0))}>
          <IconPlay size={14} /> {t("Play all")}
        </button>
      </div>
      <ul className="track-list">
        {data.map((f, i) => (
          <TrackRow
            key={f.track.id}
            track={f.track}
            active={p.track?.id === f.track.id}
            onPlay={() => run(() => api.playFavorites(i))}
            right={
              <>
                <AddToPlaylist track={f.track} compact />
                <button
                  className="icon-btn sm fav is-on"
                  aria-label={t("Remove from favorites")}
                  title={t("Remove from favorites")}
                  onClick={() => run(() => api.removeFavorite(f.track.id))}
                >
                  <IconHeart filled size={16} />
                </button>
              </>
            }
          />
        ))}
      </ul>
    </>
  );
}

function PlaylistDetail({ pl, p, onBack }: { pl: Playlist; p: PlayerState; onBack: () => void }) {
  const { data } = useLibrary<PlaylistEntry[]>(() => api.playlistTracks(pl.id), [], [pl.id]);
  const [renaming, setRenaming] = useState(false);
  const [name, setName] = useState(pl.name);
  const run = useAction();

  return (
    <div className="pl-detail">
      <div className="pl-header">
        <button className="icon-btn" aria-label={t("Back to playlists")} onClick={onBack}>
          <IconBack size={20} />
        </button>
        {renaming ? (
          <form
            className="rename"
            onSubmit={async (e) => {
              e.preventDefault();
              const ok = await run(() => api.renamePlaylist(pl.id, name));
              if (ok !== undefined) setRenaming(false);
            }}
          >
            <input autoFocus value={name} maxLength={80} onChange={(e) => setName(e.target.value)} aria-label={t("Playlist name")} />
            <button className="btn sm primary" type="submit">
              {t("Save")}
            </button>
          </form>
        ) : (
          <h2 className="ellipsis">{name}</h2>
        )}
        {!renaming && (
          <button className="icon-btn sm" aria-label={t("Rename playlist")} title={t("Rename")} onClick={() => setRenaming(true)}>
            <IconEdit size={16} />
          </button>
        )}
        <ConfirmButton
          className="icon-btn sm danger"
          title={t("Delete playlist")}
          confirmText={t("Delete?")}
          onConfirm={() => run(() => api.deletePlaylist(pl.id), t("Playlist deleted")).then(onBack)}
        >
          <IconTrash size={16} />
        </ConfirmButton>
      </div>
      <div className="list-head">
        <span className="muted small">{tracks(data.length)}</span>
        <button className="btn sm primary" disabled={!data.length} onClick={() => run(() => api.playPlaylist(pl.id, 0))}>
          <IconPlay size={14} /> {t("Play")}
        </button>
      </div>
      {data.length === 0 ? (
        <div className="empty">
          <p>{t("This playlist is empty.")}</p>
          <p className="muted small">{t("Use the + list button on the player, favorites or history to add tracks.")}</p>
        </div>
      ) : (
        <ul className="track-list">
          {data.map((e, i) => (
            <TrackRow
              key={e.entryId}
              track={e.track}
              active={p.track?.id === e.track.id}
              onPlay={() => run(() => api.playPlaylist(pl.id, i))}
              right={
                <>
                  <button
                    className="icon-btn sm"
                    aria-label={t("Move up")}
                    disabled={i === 0}
                    onClick={() => run(() => api.movePlaylistEntry(pl.id, e.entryId, -1))}
                  >
                    <IconUp size={16} />
                  </button>
                  <button
                    className="icon-btn sm"
                    aria-label={t("Move down")}
                    disabled={i === data.length - 1}
                    onClick={() => run(() => api.movePlaylistEntry(pl.id, e.entryId, 1))}
                  >
                    <IconDown size={16} />
                  </button>
                  <button
                    className="icon-btn sm"
                    aria-label={t("Remove from playlist")}
                    onClick={() => run(() => api.removeFromPlaylist(pl.id, e.entryId))}
                  >
                    <IconTrash size={16} />
                  </button>
                </>
              }
            />
          ))}
        </ul>
      )}
    </div>
  );
}

function ImportForm({ onDone }: { onDone: (playlistId: number) => void }) {
  const [open, setOpen] = useState(false);
  const [url, setUrl] = useState("");
  const [running, setRunning] = useState(false);
  const toast = useToast();
  const run = useAction();
  useEvent<ImportStatus>(EVT.import, (s) => {
    if (s.state === "running") setRunning(true);
    else {
      setRunning(false);
      if (s.state === "done") {
        toast(t("Imported {n} into “{name}”", { n: tracks(s.count), name: s.name }));
        setUrl("");
        setOpen(false);
        onDone(s.playlistId);
      } else toast(tMsg(s.error), "error");
    }
  });
  if (!open)
    return (
      <button className="btn sm ghost import-btn" onClick={() => setOpen(true)}>
        {t("Import from YouTube Music")}
      </button>
    );
  return (
    <form
      className="import-form"
      onSubmit={(e) => {
        e.preventDefault();
        if (url.trim()) run(() => api.importPlaylist(url));
      }}
    >
      <p className="row-hint">{t("Paste a YouTube Music playlist link. Private playlists need you signed in to YouTube Music in VYBE.")}</p>
      <div className="new-pl">
        <input
          autoFocus
          value={url}
          onChange={(e) => setUrl(e.target.value)}
          placeholder="https://music.youtube.com/playlist?list=…"
          aria-label={t("Playlist link")}
          disabled={running}
        />
        <button className="btn sm primary" type="submit" disabled={!url.trim() || running}>
          {running ? t("Importing…") : t("Import")}
        </button>
      </div>
      {running && <p className="muted small">{t("Reading the playlist — long playlists can take a minute. Your music keeps playing.")}</p>}
      {!running && (
        <button type="button" className="btn sm ghost" onClick={() => setOpen(false)}>
          {t("Cancel")}
        </button>
      )}
    </form>
  );
}

function Playlists({ p }: { p: PlayerState }) {
  const { data, loading } = useLibrary<Playlist[]>(api.listPlaylists, []);
  const [openId, setOpenId] = useState<number | null>(null);
  const [name, setName] = useState("");
  const run = useAction();
  const open = data.find((x) => x.id === openId);

  if (open) return <PlaylistDetail pl={open} p={p} onBack={() => setOpenId(null)} />;

  return (
    <>
      <form
        className="new-pl"
        onSubmit={async (e) => {
          e.preventDefault();
          const id = await run(() => api.createPlaylist(name));
          if (id !== undefined) setName("");
        }}
      >
        <input value={name} onChange={(e) => setName(e.target.value)} placeholder={t("New playlist name")} maxLength={80} aria-label={t("New playlist name")} />
        <button className="btn sm primary" type="submit" disabled={!name.trim()}>
          <IconPlus size={14} /> {t("Create")}
        </button>
      </form>
      <ImportForm onDone={(id) => setOpenId(id)} />
      {loading ? (
        <div className="empty">{t("Loading…")}</div>
      ) : data.length === 0 ? (
        <div className="empty">
          <p>{t("No playlists yet.")}</p>
          <p className="muted small">{t("Create one above, then add tracks from the player.")}</p>
        </div>
      ) : (
        <ul className="pl-grid">
          {data.map((pl) => (
            <li key={pl.id}>
              <button className="pl-card" onClick={() => setOpenId(pl.id)}>
                <Artwork src={pl.artwork} className="pl-art" />
                <span className="pl-name ellipsis">{pl.name}</span>
                <span className="muted small">
                  {tracks(pl.trackCount)}
                </span>
              </button>
            </li>
          ))}
        </ul>
      )}
    </>
  );
}

function timeAgo(ms: number) {
  const s = Math.max(0, (Date.now() - ms) / 1000);
  if (s < 60) return t("just now");
  if (s < 3600) return t("{n} min ago", { n: Math.floor(s / 60) });
  if (s < 86400) return t("{n} h ago", { n: Math.floor(s / 3600) });
  return new Date(ms).toLocaleDateString();
}

function History({ p }: { p: PlayerState }) {
  const { data, loading } = useLibrary<HistoryEntry[]>(() => api.listHistory(150), []);
  const run = useAction();
  if (loading) return <div className="empty">{t("Loading…")}</div>;
  if (!data.length)
    return (
      <div className="empty">
        <p>{t("No playback history yet.")}</p>
      </div>
    );
  return (
    <>
      <div className="list-head">
        <span className="muted small">{t("Recently played")}</span>
        <ConfirmButton className="btn sm ghost" confirmText={t("Clear all?")} onConfirm={() => run(() => api.clearHistory())}>
          {t("Clear")}
        </ConfirmButton>
      </div>
      <ul className="track-list">
        {data.map((h) => (
          <TrackRow
            key={h.id}
            track={h.track}
            active={p.track?.id === h.track.id}
            sub={`${h.track.artist ?? t("Unknown artist")} · ${timeAgo(h.playedAt)}`}
            onPlay={() => run(() => api.playTrack(h.track))}
            right={<AddToPlaylist track={h.track} compact />}
          />
        ))}
      </ul>
    </>
  );
}

export function LibraryPage({ p }: { p: PlayerState }) {
  const [tab, setTab] = useState<Tab>("favorites");
  return (
    <div className="page library-page">
      <SearchBar source={p.source} />
      <Segmented<Tab>
        ariaLabel={t("Library section")}
        value={tab}
        onChange={setTab}
        options={[
          { value: "favorites", label: t("Favorites") },
          { value: "playlists", label: t("Playlists") },
          { value: "history", label: t("History") },
        ]}
      />
      <div className="library-body">
        {tab === "favorites" && <Favorites p={p} />}
        {tab === "playlists" && <Playlists p={p} />}
        {tab === "history" && <History p={p} />}
      </div>
    </div>
  );
}
