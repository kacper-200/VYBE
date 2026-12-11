//! Listening statistics: measures how long each track is actually heard
//! (wall-clock time while playing, pauses and ads excluded) and stores it in
//! the `plays` table.

use tauri::{AppHandle, Manager};

use crate::db::{now_ms, Db, Track};
use crate::error::LockExt;
use crate::AppState;

use super::PlayerState;

/// Time is written to the database at least this often while playing, so a
/// crash loses little.
const FLUSH_MS: i64 = 15_000;
/// The heartbeat re-checks the player this often, so gaps between reports
/// stay short even when the source is silent for a whole long mix.
const HEARTBEAT: std::time::Duration = std::time::Duration::from_secs(30);
/// Longer gaps between two reports (sleep, hibernate) are not trusted.
const MAX_GAP_MS: i64 = 2 * 60_000;

#[derive(Debug, Default)]
pub struct ListenTracker {
    play_id: Option<i64>,
    track_id: Option<String>,
    last_tick: i64,
    pending_ms: i64,
}

fn audible(p: &PlayerState) -> bool {
    p.playing && !p.ad && p.track.is_some()
}

impl ListenTracker {
    /// Account for the time since the previous report, then follow the
    /// change from `before` to `after`.
    pub fn tick(&mut self, db: &Db, before: &PlayerState, after: &PlayerState) {
        self.tick_at(db, before, after, now_ms());
    }

    fn tick_at(&mut self, db: &Db, before: &PlayerState, after: &PlayerState, now: i64) {
        let before_id = before.track.as_ref().map(|t| t.id.as_str());
        if audible(before) && self.play_id.is_some() && before_id == self.track_id.as_deref() {
            let gap = now - self.last_tick;
            if (0..=MAX_GAP_MS).contains(&gap) {
                self.pending_ms += gap;
            }
        }
        self.last_tick = now;

        let after_id = after.track.as_ref().map(|t| t.id.as_str());
        if after_id != self.track_id.as_deref() {
            self.finish(db);
            if let Some(t) = &after.track {
                self.begin(db, t, now);
            }
        } else if self.pending_ms >= FLUSH_MS || (self.pending_ms > 0 && !audible(after)) {
            self.flush(db);
        }
    }

    fn begin(&mut self, db: &Db, t: &Track, now: i64) {
        self.track_id = Some(t.id.clone());
        match db.start_play(t, now) {
            Ok(id) => self.play_id = Some(id),
            Err(e) => eprintln!("[vybe] stats: {e}"),
        }
    }

    /// Write the pending time to the current play.
    pub fn flush(&mut self, db: &Db) {
        if let Some(id) = self.play_id
            && let Err(e) = db.add_listened(id, self.pending_ms)
        {
            eprintln!("[vybe] stats: {e}");
        }
        self.pending_ms = 0;
    }

    /// The current play ended: write it and drop it if it was a skip.
    pub fn finish(&mut self, db: &Db) {
        self.flush(db);
        if let Some(id) = self.play_id.take()
            && let Err(e) = db.finish_play(id)
        {
            eprintln!("[vybe] stats: {e}");
        }
        self.track_id = None;
    }
}

/// Keep time flowing into the statistics while nothing else reports.
pub fn start_heartbeat(app: AppHandle) {
    let _ = std::thread::Builder::new()
        .name("vybe-stats".into())
        .spawn(move || loop {
            std::thread::sleep(HEARTBEAT);
            super::update(&app, |_| {});
        });
}

/// Write the time heard so far (before reading stats, or on exit).
pub fn flush(app: &AppHandle) {
    let state = app.state::<AppState>();
    let p = state.player.lock_safe().clone();
    let mut tr = state.listen.lock_safe();
    let db = state.db.lock_safe();
    tr.tick(&db, &p, &p);
    tr.flush(&db);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::Source;

    fn state(id: Option<&str>, playing: bool) -> PlayerState {
        let mut p = PlayerState::new(Source::Embedded);
        p.playing = playing;
        p.track = id.map(|id| Track {
            id: id.into(),
            video_id: Some(id.into()),
            title: id.into(),
            artist: Some("Artist".into()),
            album: None,
            artwork: None,
            duration: Some(200.0),
        });
        p
    }

    #[test]
    fn measures_only_audible_time() {
        let db = Db::open_in_memory().unwrap();
        let mut tr = ListenTracker::default();
        let idle = state(None, false);
        let a = state(Some("a"), true);
        let a_paused = state(Some("a"), false);
        let b = state(Some("b"), true);

        tr.tick_at(&db, &idle, &a, 0);
        tr.tick_at(&db, &a, &a, 20_000); // 20 s heard, flushed
        tr.tick_at(&db, &a, &a_paused, 40_000); // +20 s, then paused
        tr.tick_at(&db, &a_paused, &a, 100_000); // pause not counted
        tr.tick_at(&db, &a, &b, 105_000); // +5 s, a ends with 45 s
        tr.tick_at(&db, &b, &b, 110_000); // b: 5 s so far
        tr.tick_at(&db, &b, &idle, 112_000); // b ends at 7 s: a skip

        let s = db.stats(None, 0).unwrap();
        assert_eq!(s.plays, 1);
        assert_eq!(s.listened_ms, 45_000);
        assert_eq!(s.top_tracks[0].track.id, "a");
    }

    #[test]
    fn ignores_ads_and_long_gaps() {
        let db = Db::open_in_memory().unwrap();
        let mut tr = ListenTracker::default();
        let idle = state(None, false);
        let a = state(Some("a"), true);
        let mut ad = state(Some("a"), true);
        ad.ad = true;

        tr.tick_at(&db, &idle, &a, 0);
        tr.tick_at(&db, &a, &ad, 40_000); // 40 s heard
        tr.tick_at(&db, &ad, &a, 70_000); // ad time not counted
        tr.tick_at(&db, &a, &a, 70_000 + MAX_GAP_MS + 1); // suspended PC
        tr.finish(&db);

        assert_eq!(db.stats(None, 0).unwrap().listened_ms, 40_000);
    }
}
