//! Local SQLite storage: settings, favourites, playlists and history.
//! Only *references* to tracks are stored (ids + metadata) — never audio.

use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};

use crate::error::AppResult;
use crate::settings::Settings;

pub fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

/// A reference to a track. `id` is the YouTube video id for YouTube Music
/// tracks, or `sys:<hash>` for tracks seen through the Windows media session.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Track {
    pub id: String,
    pub video_id: Option<String>,
    pub title: String,
    pub artist: Option<String>,
    pub album: Option<String>,
    pub artwork: Option<String>,
    pub duration: Option<f64>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Playlist {
    pub id: i64,
    pub name: String,
    pub track_count: i64,
    pub artwork: Option<String>,
    pub created_at: i64,
    pub updated_at: i64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PlaylistEntry {
    pub entry_id: i64,
    pub position: i64,
    pub track: Track,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HistoryEntry {
    pub id: i64,
    pub played_at: i64,
    pub track: Track,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TopTrack {
    pub track: Track,
    pub plays: i64,
    pub listened_ms: i64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TopArtist {
    pub name: String,
    pub plays: i64,
    pub listened_ms: i64,
    pub artwork: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DayTotal {
    /// Local date, `YYYY-MM-DD`.
    pub day: String,
    pub listened_ms: i64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Stats {
    pub since: Option<i64>,
    pub listened_ms: i64,
    pub plays: i64,
    pub tracks: i64,
    pub artists: i64,
    pub top_tracks: Vec<TopTrack>,
    pub top_artists: Vec<TopArtist>,
    pub days: Vec<DayTotal>,
    /// When the first play was recorded (stats start then).
    pub first_play: Option<i64>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FavoriteEntry {
    pub added_at: i64,
    pub track: Track,
}

pub struct Db {
    conn: Connection,
}

const SCHEMA_VERSION: i64 = 2;

/// A play shorter than this is a skip and doesn't count in the statistics.
pub const MIN_PLAY_MS: i64 = 30_000;

impl Db {
    pub fn open(path: &Path) -> AppResult<Self> {
        let conn = Connection::open(path)?;
        Self::init(conn)
    }

    /// Open the library, surviving a damaged file: the bad file is kept
    /// next to it as `vybe.db.corrupt-<time>` and the last good backup (made
    /// at every healthy start) takes its place, or an empty library if there
    /// is none. Returns a message for the user when that happened.
    pub fn open_or_recover(path: &Path) -> AppResult<(Self, Option<String>)> {
        let backup = path.with_extension("backup.db");
        match Self::open_checked(path) {
            Ok(db) => {
                if let Err(e) = db.backup_to(&backup) {
                    eprintln!("[vybe] db backup: {e}");
                }
                return Ok((db, None));
            }
            Err(e) => eprintln!("[vybe] library database is damaged: {e}"),
        }
        let stamp = now_ms();
        for suffix in ["", "-wal", "-shm"] {
            let f = PathBuf::from(format!("{}{suffix}", path.display()));
            if f.exists() {
                let to = PathBuf::from(format!("{}.corrupt-{stamp}{suffix}", path.display()));
                std::fs::rename(&f, &to).map_err(|e| format!("Could not move the damaged library aside: {e}"))?;
            }
        }
        if backup.exists() && std::fs::copy(&backup, path).is_ok() {
            match Self::open_checked(path) {
                Ok(db) => {
                    return Ok((db, Some("Your library file was damaged and was restored from the last backup. Recent changes may be missing.".into())));
                }
                Err(e) => {
                    eprintln!("[vybe] backup is damaged too: {e}");
                    let _ = std::fs::remove_file(path);
                }
            }
        }
        let db = Self::open(path)?;
        Ok((db, Some("Your library file was damaged and no backup was available, so VYBE started with an empty library. The damaged file was kept next to it.".into())))
    }

    fn open_checked(path: &Path) -> AppResult<Self> {
        let db = Self::open(path)?;
        let check: String = db.conn.query_row("PRAGMA quick_check", [], |r| r.get(0))?;
        if check != "ok" {
            return Err(format!("integrity check failed: {check}").into());
        }
        Ok(db)
    }

    /// Consistent copy of the whole database (safe while in use).
    fn backup_to(&self, dest: &Path) -> AppResult<()> {
        let tmp = dest.with_extension("tmp");
        let _ = std::fs::remove_file(&tmp);
        self.conn
            .execute("VACUUM INTO ?1", params![tmp.to_string_lossy()])?;
        std::fs::rename(&tmp, dest).map_err(|e| format!("backup: {e}"))?;
        Ok(())
    }

    #[cfg(test)]
    pub fn open_in_memory() -> AppResult<Self> {
        Self::init(Connection::open_in_memory()?)
    }

    fn init(conn: Connection) -> AppResult<Self> {
        conn.execute_batch(
            "PRAGMA journal_mode = WAL;
             PRAGMA synchronous = FULL;
             PRAGMA foreign_keys = ON;",
        )?;
        let version: i64 = conn.query_row("PRAGMA user_version", [], |r| r.get(0))?;
        if version < 1 {
            conn.execute_batch(
                "BEGIN;
                 CREATE TABLE IF NOT EXISTS kv (
                    key TEXT PRIMARY KEY,
                    value TEXT NOT NULL
                 );
                 CREATE TABLE IF NOT EXISTS tracks (
                    id TEXT PRIMARY KEY,
                    video_id TEXT,
                    title TEXT NOT NULL,
                    artist TEXT,
                    album TEXT,
                    artwork TEXT,
                    duration REAL,
                    updated_at INTEGER NOT NULL
                 );
                 CREATE TABLE IF NOT EXISTS favorites (
                    track_id TEXT PRIMARY KEY REFERENCES tracks(id) ON DELETE CASCADE,
                    added_at INTEGER NOT NULL
                 );
                 CREATE TABLE IF NOT EXISTS playlists (
                    id INTEGER PRIMARY KEY AUTOINCREMENT,
                    name TEXT NOT NULL,
                    created_at INTEGER NOT NULL,
                    updated_at INTEGER NOT NULL
                 );
                 CREATE TABLE IF NOT EXISTS playlist_tracks (
                    id INTEGER PRIMARY KEY AUTOINCREMENT,
                    playlist_id INTEGER NOT NULL REFERENCES playlists(id) ON DELETE CASCADE,
                    track_id TEXT NOT NULL REFERENCES tracks(id) ON DELETE CASCADE,
                    position INTEGER NOT NULL,
                    added_at INTEGER NOT NULL
                 );
                 CREATE INDEX IF NOT EXISTS idx_pt_playlist ON playlist_tracks(playlist_id, position);
                 CREATE TABLE IF NOT EXISTS history (
                    id INTEGER PRIMARY KEY AUTOINCREMENT,
                    track_id TEXT NOT NULL REFERENCES tracks(id) ON DELETE CASCADE,
                    played_at INTEGER NOT NULL
                 );
                 CREATE INDEX IF NOT EXISTS idx_history_played ON history(played_at DESC);
                 COMMIT;",
            )?;
        }
        if version < 2 {
            // Listening statistics: one row per play with the time actually
            // heard (pauses and ads excluded). Unbounded, unlike `history`.
            conn.execute_batch(
                "CREATE TABLE IF NOT EXISTS plays (
                    id INTEGER PRIMARY KEY AUTOINCREMENT,
                    track_id TEXT NOT NULL REFERENCES tracks(id) ON DELETE CASCADE,
                    started_at INTEGER NOT NULL,
                    listened_ms INTEGER NOT NULL DEFAULT 0
                 );
                 CREATE INDEX IF NOT EXISTS idx_plays_started ON plays(started_at);",
            )?;
        }
        if version < SCHEMA_VERSION {
            conn.execute_batch(&format!("PRAGMA user_version = {SCHEMA_VERSION};"))?;
        }
        Ok(Self { conn })
    }

    // ---------- settings ----------

    pub fn load_settings(&self) -> Settings {
        let raw: Option<String> = self
            .conn
            .query_row("SELECT value FROM kv WHERE key = 'settings'", [], |r| r.get(0))
            .optional()
            .ok()
            .flatten();
        raw.and_then(|s| serde_json::from_str::<Settings>(&s).ok())
            .unwrap_or_default()
            .sanitize()
    }

    pub fn save_settings(&self, settings: &Settings) -> AppResult<()> {
        let json = serde_json::to_string(settings)?;
        self.conn.execute(
            "INSERT INTO kv(key, value) VALUES('settings', ?1)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            params![json],
        )?;
        Ok(())
    }

    // ---------- tracks ----------

    pub fn upsert_track(&self, t: &Track) -> AppResult<()> {
        self.conn.execute(
            "INSERT INTO tracks(id, video_id, title, artist, album, artwork, duration, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)
             ON CONFLICT(id) DO UPDATE SET
               video_id = COALESCE(excluded.video_id, tracks.video_id),
               title = excluded.title,
               artist = COALESCE(excluded.artist, tracks.artist),
               album = COALESCE(excluded.album, tracks.album),
               artwork = COALESCE(excluded.artwork, tracks.artwork),
               duration = COALESCE(excluded.duration, tracks.duration),
               updated_at = excluded.updated_at",
            params![
                t.id,
                t.video_id,
                t.title,
                t.artist,
                t.album,
                // Web URLs, or small embedded thumbnails (Spotify / Windows media).
                t.artwork.as_ref().filter(|a| {
                    a.starts_with("https://") || (a.starts_with("data:image/") && a.len() <= 200_000)
                }),
                t.duration,
                now_ms()
            ],
        )?;
        Ok(())
    }

    fn row_track(r: &rusqlite::Row<'_>, o: usize) -> rusqlite::Result<Track> {
        Ok(Track {
            id: r.get(o)?,
            video_id: r.get(o + 1)?,
            title: r.get(o + 2)?,
            artist: r.get(o + 3)?,
            album: r.get(o + 4)?,
            artwork: r.get(o + 5)?,
            duration: r.get(o + 6)?,
        })
    }

    const TRACK_COLS: &'static str =
        "t.id, t.video_id, t.title, t.artist, t.album, t.artwork, t.duration";

    // ---------- favourites ----------

    pub fn is_favorite(&self, track_id: &str) -> AppResult<bool> {
        Ok(self
            .conn
            .query_row(
                "SELECT 1 FROM favorites WHERE track_id = ?1",
                params![track_id],
                |_| Ok(()),
            )
            .optional()?
            .is_some())
    }

    pub fn set_favorite(&self, t: &Track, fav: bool) -> AppResult<()> {
        if fav {
            self.upsert_track(t)?;
            self.conn.execute(
                "INSERT OR IGNORE INTO favorites(track_id, added_at) VALUES (?1, ?2)",
                params![t.id, now_ms()],
            )?;
        } else {
            self.conn
                .execute("DELETE FROM favorites WHERE track_id = ?1", params![t.id])?;
        }
        Ok(())
    }

    pub fn remove_favorite(&self, track_id: &str) -> AppResult<()> {
        self.conn
            .execute("DELETE FROM favorites WHERE track_id = ?1", params![track_id])?;
        Ok(())
    }

    pub fn list_favorites(&self) -> AppResult<Vec<FavoriteEntry>> {
        let mut st = self.conn.prepare(&format!(
            "SELECT f.added_at, {} FROM favorites f JOIN tracks t ON t.id = f.track_id
             ORDER BY f.added_at DESC",
            Self::TRACK_COLS
        ))?;
        let rows = st.query_map([], |r| {
            Ok(FavoriteEntry {
                added_at: r.get(0)?,
                track: Self::row_track(r, 1)?,
            })
        })?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    // ---------- playlists ----------

    pub fn list_playlists(&self) -> AppResult<Vec<Playlist>> {
        let mut st = self.conn.prepare(
            "SELECT p.id, p.name, p.created_at, p.updated_at,
                    (SELECT COUNT(*) FROM playlist_tracks pt WHERE pt.playlist_id = p.id),
                    (SELECT t.artwork FROM playlist_tracks pt JOIN tracks t ON t.id = pt.track_id
                      WHERE pt.playlist_id = p.id AND t.artwork IS NOT NULL
                      ORDER BY pt.position LIMIT 1)
             FROM playlists p ORDER BY p.updated_at DESC",
        )?;
        let rows = st.query_map([], |r| {
            Ok(Playlist {
                id: r.get(0)?,
                name: r.get(1)?,
                created_at: r.get(2)?,
                updated_at: r.get(3)?,
                track_count: r.get(4)?,
                artwork: r.get(5)?,
            })
        })?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    pub fn create_playlist(&self, name: &str) -> AppResult<i64> {
        let name = clean_name(name)?;
        let now = now_ms();
        self.conn.execute(
            "INSERT INTO playlists(name, created_at, updated_at) VALUES (?1, ?2, ?2)",
            params![name, now],
        )?;
        Ok(self.conn.last_insert_rowid())
    }

    pub fn rename_playlist(&self, id: i64, name: &str) -> AppResult<()> {
        let name = clean_name(name)?;
        let n = self.conn.execute(
            "UPDATE playlists SET name = ?1, updated_at = ?2 WHERE id = ?3",
            params![name, now_ms(), id],
        )?;
        if n == 0 {
            return Err("Playlist not found".into());
        }
        Ok(())
    }

    pub fn delete_playlist(&self, id: i64) -> AppResult<()> {
        self.conn
            .execute("DELETE FROM playlists WHERE id = ?1", params![id])?;
        Ok(())
    }

    fn touch_playlist(&self, id: i64) -> AppResult<()> {
        self.conn.execute(
            "UPDATE playlists SET updated_at = ?1 WHERE id = ?2",
            params![now_ms(), id],
        )?;
        Ok(())
    }

    pub fn playlist_tracks(&self, id: i64) -> AppResult<Vec<PlaylistEntry>> {
        let mut st = self.conn.prepare(&format!(
            "SELECT pt.id, pt.position, {} FROM playlist_tracks pt
             JOIN tracks t ON t.id = pt.track_id
             WHERE pt.playlist_id = ?1 ORDER BY pt.position, pt.id",
            Self::TRACK_COLS
        ))?;
        let rows = st.query_map(params![id], |r| {
            Ok(PlaylistEntry {
                entry_id: r.get(0)?,
                position: r.get(1)?,
                track: Self::row_track(r, 2)?,
            })
        })?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    pub fn add_to_playlist(&self, id: i64, t: &Track) -> AppResult<()> {
        let exists: bool = self
            .conn
            .query_row("SELECT 1 FROM playlists WHERE id = ?1", params![id], |_| Ok(()))
            .optional()?
            .is_some();
        if !exists {
            return Err("Playlist not found".into());
        }
        self.upsert_track(t)?;
        let next: i64 = self.conn.query_row(
            "SELECT COALESCE(MAX(position) + 1, 0) FROM playlist_tracks WHERE playlist_id = ?1",
            params![id],
            |r| r.get(0),
        )?;
        self.conn.execute(
            "INSERT INTO playlist_tracks(playlist_id, track_id, position, added_at)
             VALUES (?1, ?2, ?3, ?4)",
            params![id, t.id, next, now_ms()],
        )?;
        self.touch_playlist(id)
    }

    /// Append many tracks at once (playlist import), in one transaction.
    pub fn add_many_to_playlist(&mut self, id: i64, tracks: &[Track]) -> AppResult<()> {
        let tx = self.conn.transaction()?;
        let start: i64 = tx.query_row(
            "SELECT COALESCE(MAX(position) + 1, 0) FROM playlist_tracks WHERE playlist_id = ?1",
            params![id],
            |r| r.get(0),
        )?;
        let now = now_ms();
        for (i, t) in tracks.iter().enumerate() {
            tx.execute(
                "INSERT INTO tracks(id, video_id, title, artist, album, artwork, duration, updated_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)
                 ON CONFLICT(id) DO UPDATE SET
                   title = excluded.title,
                   artist = COALESCE(excluded.artist, tracks.artist),
                   album = COALESCE(excluded.album, tracks.album),
                   artwork = COALESCE(excluded.artwork, tracks.artwork),
                   duration = COALESCE(excluded.duration, tracks.duration),
                   updated_at = excluded.updated_at",
                params![t.id, t.video_id, t.title, t.artist, t.album, t.artwork, t.duration, now],
            )?;
            tx.execute(
                "INSERT INTO playlist_tracks(playlist_id, track_id, position, added_at) VALUES (?1, ?2, ?3, ?4)",
                params![id, t.id, start + i as i64, now],
            )?;
        }
        tx.execute("UPDATE playlists SET updated_at = ?1 WHERE id = ?2", params![now, id])?;
        tx.commit()?;
        Ok(())
    }

    pub fn remove_from_playlist(&self, id: i64, entry_id: i64) -> AppResult<()> {
        self.conn.execute(
            "DELETE FROM playlist_tracks WHERE id = ?1 AND playlist_id = ?2",
            params![entry_id, id],
        )?;
        self.renumber(id)?;
        self.touch_playlist(id)
    }

    /// Move an entry up (-1) or down (+1).
    pub fn move_entry(&mut self, id: i64, entry_id: i64, delta: i64) -> AppResult<()> {
        self.renumber(id)?;
        let tx = self.conn.transaction()?;
        let pos: Option<i64> = tx
            .query_row(
                "SELECT position FROM playlist_tracks WHERE id = ?1 AND playlist_id = ?2",
                params![entry_id, id],
                |r| r.get(0),
            )
            .optional()?;
        let Some(pos) = pos else {
            return Err("Entry not found".into());
        };
        let target = pos + delta.signum();
        let other: Option<i64> = tx
            .query_row(
                "SELECT id FROM playlist_tracks WHERE playlist_id = ?1 AND position = ?2",
                params![id, target],
                |r| r.get(0),
            )
            .optional()?;
        if let Some(other) = other {
            tx.execute(
                "UPDATE playlist_tracks SET position = ?1 WHERE id = ?2",
                params![pos, other],
            )?;
            tx.execute(
                "UPDATE playlist_tracks SET position = ?1 WHERE id = ?2",
                params![target, entry_id],
            )?;
        }
        tx.commit()?;
        self.touch_playlist(id)
    }

    fn renumber(&self, id: i64) -> AppResult<()> {
        let ids: Vec<i64> = {
            let mut st = self.conn.prepare(
                "SELECT id FROM playlist_tracks WHERE playlist_id = ?1 ORDER BY position, id",
            )?;
            st.query_map(params![id], |r| r.get(0))?
                .collect::<Result<_, _>>()?
        };
        for (i, eid) in ids.iter().enumerate() {
            self.conn.execute(
                "UPDATE playlist_tracks SET position = ?1 WHERE id = ?2",
                params![i as i64, eid],
            )?;
        }
        Ok(())
    }

    // ---------- history ----------

    pub fn add_history(&self, t: &Track) -> AppResult<()> {
        self.upsert_track(t)?;
        // Collapse immediate repeats (e.g. pause/resume reported as a new track).
        let last: Option<String> = self
            .conn
            .query_row(
                "SELECT track_id FROM history ORDER BY id DESC LIMIT 1",
                [],
                |r| r.get(0),
            )
            .optional()?;
        if last.as_deref() == Some(t.id.as_str()) {
            return Ok(());
        }
        self.conn.execute(
            "INSERT INTO history(track_id, played_at) VALUES (?1, ?2)",
            params![t.id, now_ms()],
        )?;
        // Keep the history bounded.
        self.conn.execute(
            "DELETE FROM history WHERE id NOT IN (SELECT id FROM history ORDER BY id DESC LIMIT 500)",
            [],
        )?;
        Ok(())
    }

    pub fn list_history(&self, limit: i64) -> AppResult<Vec<HistoryEntry>> {
        let mut st = self.conn.prepare(&format!(
            "SELECT h.id, h.played_at, {} FROM history h JOIN tracks t ON t.id = h.track_id
             ORDER BY h.id DESC LIMIT ?1",
            Self::TRACK_COLS
        ))?;
        let rows = st.query_map(params![limit.clamp(1, 500)], |r| {
            Ok(HistoryEntry {
                id: r.get(0)?,
                played_at: r.get(1)?,
                track: Self::row_track(r, 2)?,
            })
        })?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    pub fn clear_history(&self) -> AppResult<()> {
        self.conn.execute("DELETE FROM history", [])?;
        Ok(())
    }
    // ---------- statistics ----------

    /// Record the start of a play; returns its id for `add_listened`.
    pub fn start_play(&self, t: &Track, at: i64) -> AppResult<i64> {
        self.upsert_track(t)?;
        self.conn.execute(
            "INSERT INTO plays(track_id, started_at, listened_ms) VALUES (?1, ?2, 0)",
            params![t.id, at],
        )?;
        Ok(self.conn.last_insert_rowid())
    }

    pub fn add_listened(&self, play_id: i64, ms: i64) -> AppResult<()> {
        if ms > 0 {
            self.conn.execute(
                "UPDATE plays SET listened_ms = listened_ms + ?2 WHERE id = ?1",
                params![play_id, ms],
            )?;
        }
        Ok(())
    }

    /// Called when a play ends: skips don't count, so drop them.
    pub fn finish_play(&self, play_id: i64) -> AppResult<()> {
        self.conn.execute(
            "DELETE FROM plays WHERE id = ?1 AND listened_ms < ?2",
            params![play_id, MIN_PLAY_MS],
        )?;
        Ok(())
    }

    /// Listening statistics since `since` (ms), or for all time. `day_from`
    /// limits the per-day chart.
    pub fn stats(&self, since: Option<i64>, day_from: i64) -> AppResult<Stats> {
        let since_v = since.unwrap_or(0);
        let (listened_ms, plays, tracks, artists): (i64, i64, i64, i64) = self.conn.query_row(
            "SELECT COALESCE(SUM(p.listened_ms), 0), COUNT(*), COUNT(DISTINCT p.track_id),
                    COUNT(DISTINCT LOWER(NULLIF(TRIM(t.artist), '')))
             FROM plays p JOIN tracks t ON t.id = p.track_id
             WHERE p.started_at >= ?1 AND p.listened_ms >= ?2",
            params![since_v, MIN_PLAY_MS],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
        )?;

        let mut st = self.conn.prepare(&format!(
            "SELECT COUNT(*) AS n, SUM(p.listened_ms) AS ms, {}
             FROM plays p JOIN tracks t ON t.id = p.track_id
             WHERE p.started_at >= ?1 AND p.listened_ms >= ?2
             GROUP BY p.track_id ORDER BY n DESC, ms DESC LIMIT 10",
            Self::TRACK_COLS
        ))?;
        let top_tracks = st
            .query_map(params![since_v, MIN_PLAY_MS], |r| {
                Ok(TopTrack {
                    plays: r.get(0)?,
                    listened_ms: r.get(1)?,
                    track: Self::row_track(r, 2)?,
                })
            })?
            .collect::<Result<_, _>>()?;

        let mut st = self.conn.prepare(
            "SELECT MIN(TRIM(t.artist)), COUNT(*) AS n, SUM(p.listened_ms) AS ms,
                    MAX(t.artwork)
             FROM plays p JOIN tracks t ON t.id = p.track_id
             WHERE p.started_at >= ?1 AND p.listened_ms >= ?2
               AND t.artist IS NOT NULL AND TRIM(t.artist) <> ''
             GROUP BY LOWER(TRIM(t.artist)) ORDER BY ms DESC, n DESC LIMIT 10",
        )?;
        let top_artists = st
            .query_map(params![since_v, MIN_PLAY_MS], |r| {
                Ok(TopArtist {
                    name: r.get(0)?,
                    plays: r.get(1)?,
                    listened_ms: r.get(2)?,
                    artwork: r.get(3)?,
                })
            })?
            .collect::<Result<_, _>>()?;

        let mut st = self.conn.prepare(
            "SELECT date(started_at / 1000, 'unixepoch', 'localtime') AS d, SUM(listened_ms)
             FROM plays WHERE started_at >= ?1 AND listened_ms >= ?2
             GROUP BY d ORDER BY d",
        )?;
        let days = st
            .query_map(params![day_from, MIN_PLAY_MS], |r| {
                Ok(DayTotal {
                    day: r.get(0)?,
                    listened_ms: r.get(1)?,
                })
            })?
            .collect::<Result<_, _>>()?;

        let first_play = self
            .conn
            .query_row("SELECT MIN(started_at) FROM plays", [], |r| r.get(0))?;

        Ok(Stats {
            since,
            listened_ms,
            plays,
            tracks,
            artists,
            top_tracks,
            top_artists,
            days,
            first_play,
        })
    }

    pub fn clear_stats(&self) -> AppResult<()> {
        self.conn.execute("DELETE FROM plays", [])?;
        Ok(())
    }
}

fn clean_name(name: &str) -> AppResult<String> {
    let n: String = name.trim().chars().take(80).collect();
    if n.is_empty() {
        return Err("Playlist name cannot be empty".into());
    }
    Ok(n)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn track(id: &str) -> Track {
        Track {
            id: id.into(),
            video_id: Some(id.into()),
            title: format!("Song {id}"),
            artist: Some("Artist".into()),
            album: None,
            artwork: Some("https://example.com/a.jpg".into()),
            duration: Some(180.0),
        }
    }

    #[test]
    fn settings_roundtrip() {
        let db = Db::open_in_memory().unwrap();
        let mut s = db.load_settings();
        assert_eq!(s, Settings::default());
        s.overlay.enabled = true;
        s.overlay.opacity = 0.5;
        s.shortcuts.next = "Ctrl+Shift+N".into();
        db.save_settings(&s).unwrap();
        let loaded = db.load_settings();
        assert_eq!(loaded, s);
    }

    #[test]
    fn migrates_old_overlay_shortcut() {
        // A 1.0.0 settings file: no shortcutsVersion, old default Ctrl+Alt+O.
        let old = r#"{"shortcuts":{"toggleOverlay":"Ctrl+Alt+O"}}"#;
        let s: Settings = serde_json::from_str::<Settings>(old).unwrap().sanitize();
        assert_eq!(s.shortcuts.toggle_overlay, "Ctrl+Alt+H");
        assert_eq!(s.shortcuts_version, 1);
        // A deliberate choice made after migration is kept.
        let mut s2 = s.clone();
        s2.shortcuts.toggle_overlay = "Ctrl+Alt+O".into();
        assert_eq!(s2.sanitize().shortcuts.toggle_overlay, "Ctrl+Alt+O");
    }

    #[test]
    fn settings_sanitize() {
        let mut s = Settings::default();
        s.overlay.opacity = 5.0;
        s.theme = "nope".into();
        s.layout = "huge".into();
        s.overlay.position = crate::settings::OverlayPosition::Custom;
        let s = s.sanitize();
        assert_eq!(s.overlay.opacity, 1.0);
        assert_eq!(s.theme, "graphite");
        assert_eq!(s.layout, "standard");
        assert_eq!(s.overlay.position, crate::settings::OverlayPosition::TopRight);
    }

    #[test]
    fn overlay_popup_settings() {
        // Settings saved by 1.1.1 and older have no display mode.
        let old: Settings = serde_json::from_str(r#"{"overlay":{"enabled":true}}"#).unwrap();
        assert_eq!(old.overlay.display, crate::settings::OverlayDisplay::Always);
        assert_eq!(old.overlay.popup_seconds, 5);
        let mut s = Settings::default();
        s.overlay.popup_seconds = 999;
        assert_eq!(s.sanitize().overlay.popup_seconds, 15);
    }

    #[test]
    fn favorites() {
        let db = Db::open_in_memory().unwrap();
        let t = track("abc");
        assert!(!db.is_favorite("abc").unwrap());
        db.set_favorite(&t, true).unwrap();
        db.set_favorite(&t, true).unwrap();
        assert!(db.is_favorite("abc").unwrap());
        assert_eq!(db.list_favorites().unwrap().len(), 1);
        db.set_favorite(&t, false).unwrap();
        assert!(db.list_favorites().unwrap().is_empty());
    }

    #[test]
    fn playlists_crud_and_order() {
        let mut db = Db::open_in_memory().unwrap();
        let id = db.create_playlist("  Gaming  ").unwrap();
        assert!(db.create_playlist("   ").is_err());
        for i in ["a", "b", "c"] {
            db.add_to_playlist(id, &track(i)).unwrap();
        }
        let entries = db.playlist_tracks(id).unwrap();
        assert_eq!(
            entries.iter().map(|e| e.track.id.as_str()).collect::<Vec<_>>(),
            ["a", "b", "c"]
        );
        // move "c" up
        db.move_entry(id, entries[2].entry_id, -1).unwrap();
        let e = db.playlist_tracks(id).unwrap();
        assert_eq!(
            e.iter().map(|e| e.track.id.as_str()).collect::<Vec<_>>(),
            ["a", "c", "b"]
        );
        // remove "a"
        db.remove_from_playlist(id, e[0].entry_id).unwrap();
        let e = db.playlist_tracks(id).unwrap();
        assert_eq!(e.len(), 2);
        assert_eq!(e[0].position, 0);
        db.rename_playlist(id, "Chill").unwrap();
        let pls = db.list_playlists().unwrap();
        assert_eq!(pls[0].name, "Chill");
        assert_eq!(pls[0].track_count, 2);
        db.delete_playlist(id).unwrap();
        assert!(db.list_playlists().unwrap().is_empty());
        assert!(db.add_to_playlist(id, &track("z")).is_err());
    }

    #[test]
    fn bulk_import_keeps_order() {
        let mut db = Db::open_in_memory().unwrap();
        let id = db.create_playlist("Imported").unwrap();
        let ts: Vec<Track> = ["a", "b", "c"].iter().map(|i| track(i)).collect();
        db.add_many_to_playlist(id, &ts).unwrap();
        let e = db.playlist_tracks(id).unwrap();
        assert_eq!(e.iter().map(|e| e.track.id.as_str()).collect::<Vec<_>>(), ["a", "b", "c"]);
        assert_eq!(db.list_playlists().unwrap()[0].track_count, 3);
    }

    #[test]
    fn history_collapses_repeats() {
        let db = Db::open_in_memory().unwrap();
        db.add_history(&track("a")).unwrap();
        db.add_history(&track("a")).unwrap();
        db.add_history(&track("b")).unwrap();
        let h = db.list_history(50).unwrap();
        assert_eq!(h.len(), 2);
        assert_eq!(h[0].track.id, "b");
        db.clear_history().unwrap();
        assert!(db.list_history(50).unwrap().is_empty());
    }

    #[test]
    fn stats_count_only_real_plays() {
        let db = Db::open_in_memory().unwrap();
        let mut b = track("b");
        b.artist = Some("Other".into());
        let p1 = db.start_play(&track("a"), 1_000).unwrap();
        db.add_listened(p1, 200_000).unwrap();
        db.finish_play(p1).unwrap();
        let p2 = db.start_play(&track("a"), 2_000).unwrap();
        db.add_listened(p2, 40_000).unwrap();
        db.finish_play(p2).unwrap();
        // A skip: removed when finished.
        let p3 = db.start_play(&b, 3_000).unwrap();
        db.add_listened(p3, 5_000).unwrap();
        db.finish_play(p3).unwrap();
        let p4 = db.start_play(&b, 4_000).unwrap();
        db.add_listened(p4, 300_000).unwrap();

        let s = db.stats(None, 0).unwrap();
        assert_eq!(s.plays, 3);
        assert_eq!(s.listened_ms, 540_000);
        assert_eq!(s.tracks, 2);
        assert_eq!(s.artists, 2);
        assert_eq!(s.top_tracks[0].track.id, "a");
        assert_eq!(s.top_tracks[0].plays, 2);
        assert_eq!(s.top_artists[0].name, "Other");
        assert_eq!(s.first_play, Some(1_000));
        assert_eq!(s.days.iter().map(|d| d.listened_ms).sum::<i64>(), 540_000);

        let recent = db.stats(Some(3_500), 0).unwrap();
        assert_eq!(recent.plays, 1);
        assert_eq!(recent.top_tracks[0].track.id, "b");

        db.clear_stats().unwrap();
        assert_eq!(db.stats(None, 0).unwrap().plays, 0);
    }

    #[test]
    fn recovers_damaged_file_from_backup() {
        let dir = std::env::temp_dir().join(format!("vybe-test-{}", now_ms()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("vybe.db");
        {
            let (db, msg) = Db::open_or_recover(&path).unwrap();
            assert!(msg.is_none());
            db.set_favorite(&track("a"), true).unwrap();
        }
        // Next healthy start backs up the favourite.
        drop(Db::open_or_recover(&path).unwrap());
        assert!(path.with_extension("backup.db").exists());
        // Damage the file: keep the header, drop the rest.
        let bytes = std::fs::read(&path).unwrap();
        std::fs::write(&path, &bytes[..4096]).unwrap();
        let _ = std::fs::remove_file(format!("{}-wal", path.display()));
        let _ = std::fs::remove_file(format!("{}-shm", path.display()));

        let (db, msg) = Db::open_or_recover(&path).unwrap();
        assert!(msg.unwrap().contains("restored"));
        assert!(db.is_favorite("a").unwrap());
        let kept = std::fs::read_dir(&dir)
            .unwrap()
            .filter_map(|e| e.ok())
            .any(|e| e.file_name().to_string_lossy().contains(".corrupt-"));
        assert!(kept);
        drop(db);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
