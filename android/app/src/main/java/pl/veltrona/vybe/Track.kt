package pl.veltrona.vybe

import java.security.MessageDigest

/** A reference to a track: metadata only, never audio. */
data class Track(
    val id: String,
    val title: String,
    val artist: String?,
    val album: String? = null,
    val durationMs: Long? = null,
    /** Direct link into the music app, when the app publishes one. */
    val uri: String? = null,
) {
    companion object {
        /**
         * Music apps publish no common id, so a track is its title and main
         * artist. Only the main one: the list of guests is written differently
         * per app and language ("A, B i C", "A, B oraz C").
         */
        fun idOf(title: String, artist: String?): String {
            val main = artist.orEmpty().trim().split(GUESTS).first()
            val key = "${title.trim().lowercase()}|${main.trim().lowercase()}"
            return MessageDigest.getInstance("SHA-1").digest(key.toByteArray())
                .take(10).joinToString("") { "%02x".format(it) }
        }

        private val GUESTS = Regex("\\s*[,&]\\s*|\\s+(i|oraz|and|feat\\.?|ft\\.?|x)\\s+", RegexOption.IGNORE_CASE)

        fun of(title: String?, artist: String?, album: String?, durationMs: Long, mediaId: String?): Track? {
            val t = title?.trim()?.take(300)?.ifEmpty { null } ?: return null
            val a = artist?.trim()?.take(300)?.ifEmpty { null }
            return Track(
                id = idOf(t, a),
                title = t,
                artist = a,
                album = album?.trim()?.take(300)?.ifEmpty { null },
                durationMs = durationMs.takeIf { it > 0 },
                uri = linkOf(mediaId),
            )
        }

        private val YT_ID = Regex("[A-Za-z0-9_-]{11}")
        private val SPOTIFY = Regex("spotify:track:[A-Za-z0-9]{10,40}")

        /** Links from a file may only point at a track in a music app. */
        fun isLink(uri: String) = SPOTIFY.matches(uri) ||
            YT_ID.matches(uri.removePrefix("https://music.youtube.com/watch?v=")) && uri.startsWith("https://music.youtube.com/")

        /** Only ids we recognise become links; anything else is ignored. */
        fun linkOf(mediaId: String?): String? = when {
            mediaId == null -> null
            SPOTIFY.matches(mediaId) -> mediaId
            YT_ID.matches(mediaId) -> "https://music.youtube.com/watch?v=$mediaId"
            else -> null
        }
    }
}
