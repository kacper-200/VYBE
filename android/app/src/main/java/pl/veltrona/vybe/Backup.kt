package pl.veltrona.vybe

import org.json.JSONArray
import org.json.JSONObject

/**
 * A library in one JSON file. Tracks are listed once and referred to by
 * index; `plays` are [track, started at (ms), listened (ms)].
 */
data class Backup(
    val tracks: List<Track>,
    val favorites: List<Pair<Track, Long>>,
    val playlists: List<Pair<String, List<Track>>>,
    val plays: List<Triple<Track, Long, Long>>,
) {
    fun toJson(): String {
        val index = tracks.withIndex().associate { (i, t) -> t.id to i }
        fun refs(list: List<Track>) = JSONArray(list.mapNotNull { index[it.id] })
        return JSONObject()
            .put("format", FORMAT).put("version", 1)
            .put("tracks", JSONArray(tracks.map {
                JSONObject().put("title", it.title).putOpt("artist", it.artist).putOpt("album", it.album)
                    .putOpt("durationMs", it.durationMs).putOpt("link", it.uri)
            }))
            .put("favorites", JSONArray(favorites.mapNotNull { (t, at) -> index[t.id]?.let { JSONArray(listOf(it, at)) } }))
            .put("playlists", JSONArray(playlists.map { (n, l) -> JSONObject().put("name", n).put("tracks", refs(l)) }))
            .put("plays", JSONArray(plays.mapNotNull { (t, at, ms) -> index[t.id]?.let { JSONArray(listOf(it, at, ms)) } }))
            .toString()
    }

    companion object {
        const val FORMAT = "vybe-library"
        const val MAX_BYTES = 30 * 1024 * 1024

        /** Throws on anything that isn't a VYBE library file. */
        fun parse(text: String): Backup {
            val o = JSONObject(text)
            require(o.getString("format") == FORMAT && o.getInt("version") == 1) { "not a VYBE library" }
            val tracks = o.getJSONArray("tracks").objects().map {
                Track.of(it.optText("title"), it.optText("artist"), it.optText("album"), it.optLong("durationMs"), null)
                    ?.copy(uri = it.optText("link")?.takeIf(Track::isLink))
            }
            fun at(i: Int) = tracks.getOrNull(i)
            val now = System.currentTimeMillis()
            return Backup(
                tracks = tracks.filterNotNull(),
                favorites = o.rows("favorites").mapNotNull { r -> at(r.getInt(0))?.to(r.getLong(1)) },
                playlists = o.optJSONArray("playlists")?.objects().orEmpty().mapNotNull { p ->
                    val refs = p.getJSONArray("tracks")
                    p.optText("name")?.trim()?.take(80)?.ifEmpty { null }
                        ?.to((0 until refs.length()).mapNotNull { at(refs.getInt(it)) })
                },
                plays = o.rows("plays").mapNotNull { r ->
                    val ms = r.getLong(2)
                    at(r.getInt(0))?.takeIf { ms in 1..DAY_MS && r.getLong(1) in 1..now }?.let { Triple(it, r.getLong(1), ms) }
                },
            )
        }

        private const val DAY_MS = 86_400_000L
        private fun JSONArray.objects() = (0 until length()).map { getJSONObject(it) }
        private fun JSONObject.rows(key: String) =
            optJSONArray(key)?.let { a -> (0 until a.length()).map { a.getJSONArray(it) } }.orEmpty()
        private fun JSONObject.optText(key: String): String? = if (isNull(key)) null else optString(key).ifEmpty { null }
    }
}
