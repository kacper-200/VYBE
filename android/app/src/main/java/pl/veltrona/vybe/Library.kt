package pl.veltrona.vybe

import android.content.ContentValues
import android.content.Context
import android.database.Cursor
import android.database.sqlite.SQLiteDatabase
import android.database.sqlite.SQLiteOpenHelper
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.update

data class Playlist(val id: Long, val name: String, val count: Int, val coverTrackId: String?)
data class Play(val id: Long, val track: Track, val at: Long)
data class Entry(val id: Long, val track: Track)
data class TopTrack(val track: Track, val plays: Int, val listenedMs: Long)
data class TopArtist(val name: String, val plays: Int, val listenedMs: Long, val coverTrackId: String?)
data class Stats(
    val listenedMs: Long,
    val plays: Int,
    val tracks: Int,
    val artists: Int,
    val topTracks: List<TopTrack>,
    val topArtists: List<TopArtist>,
    /** Local date (YYYY-MM-DD) to listened ms. */
    val days: Map<String, Long>,
    val firstPlay: Long?,
)

/** Favorites, playlists, history and statistics. Call off the main thread. */
class Library(context: Context) : SQLiteOpenHelper(context, "vybe.db", null, 1), ListenTracker.Sink {
    private val _version = MutableStateFlow(0)

    /** Bumped after every change, so screens know when to reload. */
    val version: StateFlow<Int> = _version
    private fun changed() = _version.update { it + 1 }

    override fun onConfigure(db: SQLiteDatabase) {
        db.setForeignKeyConstraintsEnabled(true)
        db.enableWriteAheadLogging()
    }

    override fun onCreate(db: SQLiteDatabase) {
        listOf(
            """CREATE TABLE tracks (id TEXT PRIMARY KEY, title TEXT NOT NULL, artist TEXT, album TEXT,
               duration INTEGER, uri TEXT)""",
            "CREATE TABLE favorites (track_id TEXT PRIMARY KEY REFERENCES tracks(id), added_at INTEGER NOT NULL)",
            "CREATE TABLE playlists (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL, created_at INTEGER NOT NULL)",
            """CREATE TABLE playlist_tracks (id INTEGER PRIMARY KEY AUTOINCREMENT,
               playlist_id INTEGER NOT NULL REFERENCES playlists(id) ON DELETE CASCADE,
               track_id TEXT NOT NULL REFERENCES tracks(id), position INTEGER NOT NULL)""",
            "CREATE INDEX idx_pt ON playlist_tracks(playlist_id, position)",
            """CREATE TABLE plays (id INTEGER PRIMARY KEY AUTOINCREMENT,
               track_id TEXT NOT NULL REFERENCES tracks(id), started_at INTEGER NOT NULL,
               listened_ms INTEGER NOT NULL DEFAULT 0)""",
            "CREATE INDEX idx_plays ON plays(started_at)",
        ).forEach(db::execSQL)
    }

    override fun onUpgrade(db: SQLiteDatabase, oldVersion: Int, newVersion: Int) = Unit

    // ---------- tracks ----------

    fun saveTrack(t: Track) {
        val db = writableDatabase
        // Insert-then-update: SQLite's upsert needs Android 11.
        db.execSQL("INSERT OR IGNORE INTO tracks(id, title) VALUES (?,?)", arrayOf<Any>(t.id, t.title))
        db.execSQL(
            """UPDATE tracks SET title = ?, artist = ?, album = COALESCE(?, album),
               duration = COALESCE(?, duration), uri = COALESCE(?, uri) WHERE id = ?""",
            arrayOf<Any?>(t.title, t.artist, t.album, t.durationMs, t.uri, t.id),
        )
    }

    /** The stored version, which may know a link the music app doesn't tell. */
    fun track(id: String): Track? = query("SELECT $COLS FROM tracks t WHERE t.id = ?", id) { it.track(0) }.firstOrNull()

    private fun Cursor.track(o: Int) = Track(
        id = getString(o),
        title = getString(o + 1),
        artist = getString(o + 2),
        album = getString(o + 3),
        durationMs = if (isNull(o + 4)) null else getLong(o + 4),
        uri = getString(o + 5),
    )

    private fun <T> query(sql: String, vararg args: Any, map: (Cursor) -> T): List<T> =
        readableDatabase.rawQuery(sql, args.map { it.toString() }.toTypedArray()).use { c ->
            buildList { while (c.moveToNext()) add(map(c)) }
        }

    // ---------- favorites ----------

    fun isFavorite(id: String) = query("SELECT 1 FROM favorites WHERE track_id = ?", id) { true }.isNotEmpty()

    fun setFavorite(t: Track, on: Boolean) {
        if (on) {
            saveTrack(t)
            writableDatabase.execSQL(
                "INSERT OR IGNORE INTO favorites VALUES (?,?)", arrayOf<Any>(t.id, System.currentTimeMillis()),
            )
        } else {
            writableDatabase.delete("favorites", "track_id = ?", arrayOf(t.id))
        }
        changed()
    }

    fun favorites() = query(
        "SELECT $COLS FROM favorites f JOIN tracks t ON t.id = f.track_id ORDER BY f.added_at DESC",
    ) { it.track(0) }

    // ---------- playlists ----------

    fun playlists() = query(
        """SELECT p.id, p.name, (SELECT COUNT(*) FROM playlist_tracks x WHERE x.playlist_id = p.id),
           (SELECT x.track_id FROM playlist_tracks x WHERE x.playlist_id = p.id ORDER BY x.position LIMIT 1)
           FROM playlists p ORDER BY p.name COLLATE NOCASE""",
    ) { Playlist(it.getLong(0), it.getString(1), it.getInt(2), it.getString(3)) }

    fun playlistEntries(id: Long) = query(
        "SELECT e.id, $COLS FROM playlist_tracks e JOIN tracks t ON t.id = e.track_id WHERE e.playlist_id = ? ORDER BY e.position",
        id,
    ) { Entry(it.getLong(0), it.track(1)) }

    fun createPlaylist(name: String): Long? {
        val n = name.trim().take(80).ifEmpty { return null }
        val id = writableDatabase.insertOrThrow("playlists", null, ContentValues().apply {
            put("name", n)
            put("created_at", System.currentTimeMillis())
        })
        changed()
        return id
    }

    fun renamePlaylist(id: Long, name: String) {
        val n = name.trim().take(80).ifEmpty { return }
        writableDatabase.update("playlists", ContentValues().apply { put("name", n) }, "id = ?", arrayOf("$id"))
        changed()
    }

    fun deletePlaylist(id: Long) {
        writableDatabase.delete("playlists", "id = ?", arrayOf("$id"))
        changed()
    }

    fun addToPlaylist(id: Long, t: Track) {
        saveTrack(t)
        writableDatabase.execSQL(
            """INSERT INTO playlist_tracks(playlist_id, track_id, position)
               VALUES (?, ?, (SELECT COALESCE(MAX(position), -1) + 1 FROM playlist_tracks WHERE playlist_id = ?))""",
            arrayOf<Any>(id, t.id, id),
        )
        changed()
    }

    fun removeEntry(entryId: Long) {
        writableDatabase.delete("playlist_tracks", "id = ?", arrayOf("$entryId"))
        changed()
    }

    // ---------- plays: history + statistics ----------

    override fun start(track: Track, wall: Long): Long {
        saveTrack(track)
        return writableDatabase.insertOrThrow("plays", null, ContentValues().apply {
            put("track_id", track.id)
            put("started_at", wall)
        })
    }

    override fun addListened(playId: Long, ms: Long) {
        writableDatabase.execSQL(
            "UPDATE plays SET listened_ms = listened_ms + ? WHERE id = ?", arrayOf<Any>(ms, playId),
        )
        changed()
    }

    override fun finish(playId: Long) {
        writableDatabase.execSQL(
            "DELETE FROM plays WHERE id = ? AND listened_ms < $MIN_HISTORY_MS", arrayOf<Any>(playId),
        )
        changed()
    }

    fun history() = query(
        """SELECT p.id, p.started_at, $COLS FROM plays p JOIN tracks t ON t.id = p.track_id
           WHERE p.listened_ms >= $MIN_HISTORY_MS ORDER BY p.started_at DESC LIMIT 300""",
    ) { Play(it.getLong(0), it.track(2), it.getLong(1)) }

    fun stats(since: Long, chartFrom: Long): Stats {
        val where = "p.started_at >= ? AND p.listened_ms >= ${ListenTracker.MIN_PLAY_MS}"
        val join = "FROM plays p JOIN tracks t ON t.id = p.track_id WHERE $where"
        val topTracks = query(
            "SELECT COUNT(*) AS n, SUM(p.listened_ms) AS ms, $COLS $join GROUP BY t.id ORDER BY n DESC, ms DESC LIMIT 10", since,
        ) { TopTrack(it.track(2), it.getInt(0), it.getLong(1)) }
        val topArtists = query(
            """SELECT t.artist, COUNT(*) AS n, SUM(p.listened_ms) AS ms, MAX(t.id) $join AND t.artist IS NOT NULL
               GROUP BY LOWER(t.artist) ORDER BY ms DESC LIMIT 10""", since,
        ) { TopArtist(it.getString(0), it.getInt(1), it.getLong(2), it.getString(3)) }
        val days = query(
            """SELECT date(p.started_at / 1000, 'unixepoch', 'localtime') AS d, SUM(p.listened_ms)
               FROM plays p WHERE $where GROUP BY d""", chartFrom,
        ) { it.getString(0) to it.getLong(1) }.toMap()
        val first = query("SELECT MIN(started_at) FROM plays") { if (it.isNull(0)) null else it.getLong(0) }.first()
        return query(
            "SELECT COALESCE(SUM(p.listened_ms), 0), COUNT(*), COUNT(DISTINCT t.id), COUNT(DISTINCT LOWER(t.artist)) $join", since,
        ) {
            Stats(it.getLong(0), it.getInt(1), it.getInt(2), it.getInt(3), topTracks, topArtists, days, first)
        }.first()
    }

    // ---------- backup file, shared with VYBE on Windows ----------

    data class Imported(val tracks: Int, val favorites: Int, val playlists: Int, val plays: Int)

    /** Adds what is missing; never removes or overwrites anything. */
    fun merge(b: Backup): Imported {
        val db = writableDatabase
        var favorites = 0
        var playlists = 0
        var plays = 0
        db.beginTransaction()
        try {
            b.tracks.forEach(::saveTrack)
            b.favorites.forEach { (t, at) ->
                if (!isFavorite(t.id)) favorites++
                db.execSQL("INSERT OR IGNORE INTO favorites VALUES (?,?)", arrayOf<Any>(t.id, at))
            }
            b.playlists.forEach { (name, tracks) ->
                val id = query("SELECT id FROM playlists WHERE name = ?", name) { it.getLong(0) }.firstOrNull()
                    ?: (createPlaylist(name) ?: return@forEach).also { playlists++ }
                val present = playlistEntries(id).map { it.track.id }.toMutableSet()
                tracks.forEach { if (present.add(it.id)) addToPlaylist(id, it) }
            }
            b.plays.forEach { (t, at, ms) ->
                // The start time identifies a play; a song may be stored twice.
                val known = query("SELECT 1 FROM plays WHERE started_at BETWEEN ? AND ?", at - 2000, at + 2000) { true }
                if (known.isEmpty()) {
                    plays++
                    db.execSQL("INSERT INTO plays(track_id, started_at, listened_ms) VALUES (?,?,?)", arrayOf<Any>(t.id, at, ms))
                }
            }
            db.setTransactionSuccessful()
        } finally {
            db.endTransaction()
        }
        changed()
        return Imported(b.tracks.size, favorites, playlists, plays)
    }

    fun backup() = Backup(
        tracks = query("SELECT $COLS FROM tracks t") { it.track(0) },
        favorites = query("SELECT f.added_at, $COLS FROM favorites f JOIN tracks t ON t.id = f.track_id ORDER BY f.added_at") {
            it.track(1) to it.getLong(0)
        },
        playlists = playlists().map { p -> p.name to playlistEntries(p.id).map { it.track } },
        plays = query("SELECT p.started_at, p.listened_ms, $COLS FROM plays p JOIN tracks t ON t.id = p.track_id ORDER BY p.started_at") {
            Triple(it.track(2), it.getLong(0), it.getLong(1))
        },
    )

    fun clearPlays() {
        writableDatabase.delete("plays", null, null)
        changed()
    }

    private companion object {
        const val COLS = "t.id, t.title, t.artist, t.album, t.duration, t.uri"
        const val MIN_HISTORY_MS = 10_000
    }
}
