//! Local SQLite storage: settings, favourites, playlists and history.
//! Only *references* to tracks are stored (ids + metadata) — never audio.

use std::path::Path;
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
pub struct FavoriteEntry {
    pub added_at: i64,
    pub track: Track,
}

pub struct Db {
    conn: Connection,
}

const SCHEMA_VERSION: i64 = 1;

impl Db {
    pub fn open(path: &Path) -> AppResult<Self> {
        let conn = Connection::open(path)?;
        Self::init(conn)
    }

    #[cfg(test)]
    pub fn open_in_memory() -> AppResult<Self> {
        Self::init(Connection::open_in_memory()?)
    }

    fn init(conn: Connection) -> AppResult<Self> {
        conn.execute_batch(
            "PRAGMA journal_mode = WAL;
             PRAGMA synchronous = NORMAL;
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
        s.overlay.position = crate::settings::OverlayPosition::Custom;
        let s = s.sanitize();
        assert_eq!(s.overlay.opacity, 1.0);
        assert_eq!(s.theme, "graphite");
        assert_eq!(s.overlay.position, crate::settings::OverlayPosition::TopRight);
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
}
