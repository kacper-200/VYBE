import { useCallback, useEffect, useState, type ReactNode } from "react";
import {
  api,
  EVT,
  type FavoriteEntry,
  type HistoryEntry,
  type PlayerState,
  type Playlist,
  type PlaylistEntry,
  type Track,
} from "../lib/api";
import { useEvent } from "../lib/hooks";
import { AddToPlaylist, Artwork, ConfirmButton, Segmented, useAction } from "../components/ui";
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
      <button className="track-main" onClick={onPlay} title={`Play ${track.title}`}>
        <span className="track-art">
          <Artwork src={track.artwork} size={40} />
          <span className="track-play">
            <IconPlay size={16} />
          </span>
        </span>
        <span className="track-text">
          <span className="track-title ellipsis">{track.title}</span>
          <span className="track-sub ellipsis">{sub ?? track.artist ?? "Unknown artist"}</span>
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
        placeholder={source === "spotify" ? "Search Spotify…" : "Search YouTube Music…"}
        aria-label="Search"
        maxLength={200}
      />
    </form>
  );
}

function Favorites({ p }: { p: PlayerState }) {
  const { data, loading } = useLibrary<FavoriteEntry[]>(api.listFavorites, []);
  const run = useAction();
  if (loading) return <div className="empty">Loading…</div>;
  if (!data.length)
    return (
      <div className="empty">
        <IconHeart size={28} />
        <p>No favorites yet.</p>
        <p className="muted small">Tap the heart on the player or overlay to save a track.</p>
      </div>
    );
  return (
    <>
      <div className="list-head">
        <span className="muted small">{data.length} tracks</span>
        <button className="btn sm primary" onClick={() => run(() => api.playFavorites(0))}>
          <IconPlay size={14} /> Play all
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
                  aria-label="Remove from favorites"
                  title="Remove from favorites"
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
        <button className="icon-btn" aria-label="Back to playlists" onClick={onBack}>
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
            <input autoFocus value={name} maxLength={80} onChange={(e) => setName(e.target.value)} aria-label="Playlist name" />
            <button className="btn sm primary" type="submit">
              Save
            </button>
          </form>
        ) : (
          <h2 className="ellipsis">{name}</h2>
        )}
        {!renaming && (
          <button className="icon-btn sm" aria-label="Rename playlist" title="Rename" onClick={() => setRenaming(true)}>
            <IconEdit size={16} />
          </button>
        )}
        <ConfirmButton
          className="icon-btn sm danger"
          title="Delete playlist"
          confirmText="Delete?"
          onConfirm={() => run(() => api.deletePlaylist(pl.id), "Playlist deleted").then(onBack)}
        >
          <IconTrash size={16} />
        </ConfirmButton>
      </div>
      <div className="list-head">
        <span className="muted small">{data.length} tracks</span>
        <button className="btn sm primary" disabled={!data.length} onClick={() => run(() => api.playPlaylist(pl.id, 0))}>
          <IconPlay size={14} /> Play
        </button>
      </div>
      {data.length === 0 ? (
        <div className="empty">
          <p>This playlist is empty.</p>
          <p className="muted small">Use the + list button on the player, favorites or history to add tracks.</p>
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
                    aria-label="Move up"
                    disabled={i === 0}
                    onClick={() => run(() => api.movePlaylistEntry(pl.id, e.entryId, -1))}
                  >
                    <IconUp size={16} />
                  </button>
                  <button
                    className="icon-btn sm"
                    aria-label="Move down"
                    disabled={i === data.length - 1}
                    onClick={() => run(() => api.movePlaylistEntry(pl.id, e.entryId, 1))}
                  >
                    <IconDown size={16} />
                  </button>
                  <button
                    className="icon-btn sm"
                    aria-label="Remove from playlist"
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
        <input value={name} onChange={(e) => setName(e.target.value)} placeholder="New playlist name" maxLength={80} aria-label="New playlist name" />
        <button className="btn sm primary" type="submit" disabled={!name.trim()}>
          <IconPlus size={14} /> Create
        </button>
      </form>
      {loading ? (
        <div className="empty">Loading…</div>
      ) : data.length === 0 ? (
        <div className="empty">
          <p>No playlists yet.</p>
          <p className="muted small">Create one above, then add tracks from the player.</p>
        </div>
      ) : (
        <ul className="pl-grid">
          {data.map((pl) => (
            <li key={pl.id}>
              <button className="pl-card" onClick={() => setOpenId(pl.id)}>
                <Artwork src={pl.artwork} className="pl-art" />
                <span className="pl-name ellipsis">{pl.name}</span>
                <span className="muted small">
                  {pl.trackCount} {pl.trackCount === 1 ? "track" : "tracks"}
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
  if (s < 60) return "just now";
  if (s < 3600) return `${Math.floor(s / 60)} min ago`;
  if (s < 86400) return `${Math.floor(s / 3600)} h ago`;
  return new Date(ms).toLocaleDateString();
}

function History({ p }: { p: PlayerState }) {
  const { data, loading } = useLibrary<HistoryEntry[]>(() => api.listHistory(150), []);
  const run = useAction();
  if (loading) return <div className="empty">Loading…</div>;
  if (!data.length)
    return (
      <div className="empty">
        <p>No playback history yet.</p>
      </div>
    );
  return (
    <>
      <div className="list-head">
        <span className="muted small">Recently played</span>
        <ConfirmButton className="btn sm ghost" confirmText="Clear all?" onConfirm={() => run(() => api.clearHistory())}>
          Clear
        </ConfirmButton>
      </div>
      <ul className="track-list">
        {data.map((h) => (
          <TrackRow
            key={h.id}
            track={h.track}
            active={p.track?.id === h.track.id}
            sub={`${h.track.artist ?? "Unknown artist"} · ${timeAgo(h.playedAt)}`}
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
        ariaLabel="Library section"
        value={tab}
        onChange={setTab}
        options={[
          { value: "favorites", label: "Favorites" },
          { value: "playlists", label: "Playlists" },
          { value: "history", label: "History" },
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
