//! The library as one JSON file: a backup, and the way to move favorites,
//! playlists and listening stats between VYBE on Windows and on Android.
//! Same format as `Backup.kt` in the Android app.
//!
//! Tracks are listed once and referred to by index. Importing only adds; it
//! never removes or overwrites anything.

use std::collections::{HashMap, HashSet};

use rusqlite::{params, OptionalExtension};
use serde::{Deserialize, Serialize};

use crate::db::{now_ms, Db, Track, MIN_PLAY_MS};
use crate::error::AppResult;
use crate::player::ytm::valid_video_id;

pub const MAX_BYTES: u64 = 30 * 1024 * 1024;
const FORMAT: &str = "vybe-library";
const NOT_A_LIBRARY: &str = "This isn't a VYBE library file";
const LINK: &str = "https://music.youtube.com/watch?v=";
const DAY_MS: i64 = 86_400_000;

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct FileTrack {
    title: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    artist: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    album: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    duration_ms: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    link: Option<String>,
}

#[derive(Debug, Serialize, Deserialize)]
struct FilePlaylist {
    name: String,
    tracks: Vec<usize>,
}

#[derive(Debug, Serialize, Deserialize)]
struct LibraryFile {
    format: String,
    version: u32,
    tracks: Vec<FileTrack>,
    /// [track, added at (ms)]
    #[serde(default)]
    favorites: Vec<(usize, i64)>,
    #[serde(default)]
    playlists: Vec<FilePlaylist>,
    /// [track, started at (ms), listened (ms)]
    #[serde(default)]
    plays: Vec<(usize, i64, i64)>,
}

#[derive(Debug, Default, Clone, PartialEq, Eq, Serialize)]
pub struct Imported {
    pub favorites: usize,
    pub playlists: usize,
    pub plays: usize,
}

/// Title + main artist. Guests are written differently per app and language
/// ("A, B i C", "A, B oraz C"), so they don't take part.
fn song_key(title: &str, artist: Option<&str>) -> String {
    let artist = artist.unwrap_or("").trim().to_lowercase();
    let main = [",", "&", " i ", " oraz ", " and ", " feat ", " feat. ", " ft ", " ft. ", " x "]
        .iter()
        .filter_map(|s| artist.find(s))
        .min()
        .map_or(artist.as_str(), |end| &artist[..end]);
    format!("{}|{}", title.trim().to_lowercase(), main.trim())
}

fn clip(s: Option<String>) -> Option<String> {
    s.map(|s| s.trim().chars().take(300).collect::<String>()).filter(|s| !s.is_empty())
}

pub fn export(db: &Db) -> AppResult<String> {
    let mut index = HashMap::new();
    let mut tracks = Vec::new();
    let mut st = db.conn.prepare("SELECT id, video_id, title, artist, album, duration FROM tracks")?;
    let mut rows = st.query([])?;
    while let Some(r) = rows.next()? {
        index.insert(r.get::<_, String>(0)?, tracks.len());
        tracks.push(FileTrack {
            title: r.get(2)?,
            artist: r.get(3)?,
            album: r.get(4)?,
            duration_ms: r.get::<_, Option<f64>>(5)?.filter(|d| *d > 0.0).map(|d| (d * 1000.0) as i64),
            link: r.get::<_, Option<String>>(1)?.filter(|v| valid_video_id(v)).map(|v| format!("{LINK}{v}")),
        });
    }
    let refs = |sql: &str, id: i64| -> AppResult<Vec<(usize, i64, i64)>> {
        let mut st = db.conn.prepare(sql)?;
        let rows = st.query_map(params![id], |r| Ok((r.get::<_, String>(0)?, r.get(1)?, r.get(2)?)))?;
        Ok(rows
            .collect::<Result<Vec<_>, _>>()?
            .into_iter()
            .filter_map(|(t, a, b)| index.get(&t).map(|i| (*i, a, b)))
            .collect())
    };
    let playlists = db
        .list_playlists()?
        .into_iter()
        .map(|p| {
            let t = refs("SELECT track_id, 0, 0 FROM playlist_tracks WHERE playlist_id = ?1 ORDER BY position", p.id)?;
            Ok(FilePlaylist { name: p.name, tracks: t.into_iter().map(|t| t.0).collect() })
        })
        .collect::<AppResult<_>>()?;
    let file = LibraryFile {
        format: FORMAT.into(),
        version: 1,
        favorites: refs("SELECT track_id, added_at, 0 FROM favorites WHERE ?1 = 0 ORDER BY added_at", 0)?
            .into_iter()
            .map(|(t, at, _)| (t, at))
            .collect(),
        playlists,
        plays: refs("SELECT track_id, started_at, listened_ms FROM plays WHERE listened_ms >= ?1 ORDER BY started_at", MIN_PLAY_MS)?,
        tracks,
    };
    Ok(serde_json::to_string(&file)?)
}

pub fn import(db: &mut Db, text: &str) -> AppResult<Imported> {
    let file: LibraryFile = serde_json::from_str(text.trim_start_matches('\u{feff}')).map_err(|_| NOT_A_LIBRARY)?;
    if file.format != FORMAT || file.version != 1 {
        return Err(NOT_A_LIBRARY.into());
    }

    // Tracks without a link (saved on the phone) are matched by name.
    let mut by_name = HashMap::new();
    let mut known = HashSet::new();
    {
        let mut st = db.conn.prepare("SELECT id, title, artist, video_id IS NOT NULL AS v FROM tracks ORDER BY v")?;
        let mut rows = st.query([])?;
        while let Some(r) = rows.next()? {
            let id: String = r.get(0)?;
            let artist: Option<String> = r.get(2)?;
            by_name.insert(song_key(&r.get::<_, String>(1)?, artist.as_deref()), id.clone());
            known.insert(id);
        }
    }

    db.conn.execute_batch("BEGIN IMMEDIATE")?;
    let result = merge(db, file, by_name, known);
    db.conn.execute_batch(if result.is_ok() { "COMMIT" } else { "ROLLBACK" })?;
    result
}

fn merge(db: &Db, file: LibraryFile, by_name: HashMap<String, String>, known: HashSet<String>) -> AppResult<Imported> {
    let now = now_ms();
    let mut done = Imported::default();
    let mut ids: Vec<Option<String>> = Vec::with_capacity(file.tracks.len());
    for t in file.tracks {
        let Some(title) = clip(Some(t.title)) else {
            ids.push(None);
            continue;
        };
        let artist = clip(t.artist);
        let video_id = t.link.as_deref().and_then(|l| l.strip_prefix(LINK)).filter(|v| valid_video_id(v)).map(String::from);
        let id = video_id
            .clone()
            .or_else(|| by_name.get(&song_key(&title, artist.as_deref())).cloned())
            .unwrap_or_else(|| crate::player::system_track_id(&title, artist.as_deref()));
        if !known.contains(&id) {
            db.upsert_track(&Track {
                artwork: video_id.as_ref().map(|v| format!("https://i.ytimg.com/vi/{v}/hqdefault.jpg")),
                id: id.clone(),
                video_id,
                title,
                artist,
                album: clip(t.album),
                duration: t.duration_ms.filter(|d| (1..DAY_MS).contains(d)).map(|d| d as f64 / 1000.0),
            })?;
        }
        ids.push(Some(id));
    }
    let id = |i: usize| ids.get(i).and_then(Option::as_deref);

    for (i, at) in file.favorites {
        if let Some(t) = id(i) {
            done.favorites += db
                .conn
                .execute("INSERT OR IGNORE INTO favorites(track_id, added_at) VALUES (?1, ?2)", params![t, at.clamp(0, now)])?;
        }
    }
    for p in file.playlists {
        let Some(name) = clip(Some(p.name)).map(|n| n.chars().take(80).collect::<String>()) else { continue };
        let existing: Option<i64> = db
            .conn
            .query_row("SELECT id FROM playlists WHERE name = ?1", params![name], |r| r.get(0))
            .optional()?;
        let list = match existing {
            Some(l) => l,
            None => {
                done.playlists += 1;
                db.create_playlist(&name)?
            }
        };
        for t in p.tracks.into_iter().filter_map(id) {
            db.conn.execute(
                "INSERT INTO playlist_tracks(playlist_id, track_id, position, added_at)
                 SELECT ?1, ?2, (SELECT COALESCE(MAX(position) + 1, 0) FROM playlist_tracks WHERE playlist_id = ?1), ?3
                 WHERE NOT EXISTS (SELECT 1 FROM playlist_tracks WHERE playlist_id = ?1 AND track_id = ?2)",
                params![list, t, now],
            )?;
        }
    }
    // The start time identifies a play: two can't begin at the same moment,
    // while one song may be stored twice (with and without a link).
    for (i, at, ms) in file.plays {
        if let Some(t) = id(i).filter(|_| (MIN_PLAY_MS..=DAY_MS).contains(&ms) && (1..=now).contains(&at)) {
            done.plays += db.conn.execute(
                "INSERT INTO plays(track_id, started_at, listened_ms) SELECT ?1, ?2, ?3
                 WHERE NOT EXISTS (SELECT 1 FROM plays WHERE started_at BETWEEN ?2 - 2000 AND ?2 + 2000)",
                params![t, at, ms],
            )?;
        }
    }
    Ok(done)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn track(id: &str, title: &str, artist: &str) -> Track {
        Track {
            id: id.into(),
            video_id: (!id.starts_with("sys:")).then(|| id.into()),
            title: title.into(),
            artist: Some(artist.into()),
            album: None,
            artwork: None,
            duration: Some(180.5),
        }
    }

    fn library() -> Db {
        let db = Db::open_in_memory().unwrap();
        let a = track("8hVwZup2k6M", "CHROME BABY", "Young Multi i F1LTHY");
        let b = track("sys:0000000000000001", "Phone", "Someone");
        db.set_favorite(&a, true).unwrap();
        let l = db.create_playlist("multi").unwrap();
        db.add_to_playlist(l, &b).unwrap();
        db.add_to_playlist(l, &a).unwrap();
        for (t, at) in [(&a, 1_000_000), (&b, 2_000_000)] {
            let p = db.start_play(t, at).unwrap();
            db.add_listened(p, 60_000).unwrap();
        }
        db
    }

    #[test]
    fn moves_to_an_empty_library_and_back_without_duplicates() {
        let text = export(&library()).unwrap();
        let mut new = Db::open_in_memory().unwrap();
        assert_eq!(import(&mut new, &text).unwrap(), Imported { favorites: 1, playlists: 1, plays: 2 });
        assert_eq!(new.stats(None, 0).unwrap().listened_ms, 120_000);
        let l = &new.list_playlists().unwrap()[0];
        let names: Vec<_> = new.playlist_tracks(l.id).unwrap().into_iter().map(|e| e.track.title).collect();
        assert_eq!(names, ["Phone", "CHROME BABY"]);
        // Again, and into the original: nothing is added twice.
        assert_eq!(import(&mut new, &text).unwrap(), Imported::default());
        let back = export(&new).unwrap();
        let mut old = library();
        assert_eq!(import(&mut old, &back).unwrap(), Imported::default());
        assert_eq!(old.playlist_tracks(old.list_playlists().unwrap()[0].id).unwrap().len(), 2);
    }

    #[test]
    fn phone_tracks_without_links_find_their_song() {
        let mut db = library();
        let text = r#"{"format":"vybe-library","version":1,
            "tracks":[{"title":"chrome baby","artist":"Young Multi oraz F1LTHY"},{"title":"New","artist":"X","link":"javascript:x"}],
            "favorites":[[0,5],[1,6],[7,6]],"plays":[[0,3000000,40000],[0,1,10],[1,-5,40000]]}"#;
        assert_eq!(import(&mut db, text).unwrap(), Imported { favorites: 1, playlists: 0, plays: 1 });
        assert!(db.is_favorite("8hVwZup2k6M").unwrap());
        let new = db.list_favorites().unwrap().into_iter().find(|f| f.track.title == "New").unwrap();
        assert_eq!(new.track.video_id, None);
        assert!(new.track.id.starts_with("sys:"));
    }

    #[test]
    fn a_song_stored_twice_keeps_its_plays_single() {
        let mut db = library();
        let twin = track("sys:0000000000000002", "CHROME BABY", "Young Multi");
        let p = db.start_play(&twin, 9_000_000).unwrap();
        db.add_listened(p, 50_000).unwrap();
        let text = export(&db).unwrap();
        assert_eq!(import(&mut db, &text).unwrap(), Imported::default());
    }

    #[test]
    fn refuses_other_files_and_changes_nothing() {
        let mut db = library();
        for bad in ["", "hello", "{}", r#"{"format":"other","version":1,"tracks":[]}"#, r#"{"format":"vybe-library","version":2,"tracks":[]}"#] {
            assert!(import(&mut db, bad).unwrap_err().to_string().contains("VYBE library"));
        }
        assert_eq!(db.list_favorites().unwrap().len(), 1);
    }
}
