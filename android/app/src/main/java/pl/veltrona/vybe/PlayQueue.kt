package pl.veltrona.vybe

/**
 * A VYBE list played through the music app one track at a time. The app
 * knows nothing about the list, so this decides from what it reports when to
 * start the next track. Pure logic; `now` is a monotonic clock in ms.
 */
class PlayQueue(val name: String, val tracks: List<Track>, start: Int) {
    enum class Decision { STAY, ADVANCE, CLEAR }

    var index = start
        private set
    private var startedAt = 0L
    private var previousId: String? = null
    private var playingId: String? = null

    val current get() = tracks[index]
    val hasNext get() = index + 1 < tracks.size

    fun moveTo(i: Int) { index = i.coerceIn(tracks.indices) }

    /** VYBE just asked the app to play [current]. */
    fun started(now: Long, playingBefore: String?) {
        startedAt = now
        previousId = playingBefore
        playingId = null
    }

    /**
     * The app reports [id]. [endReached]: the track before it had played to
     * its end. [hidden]: phone locked, so a skip came from headphones or the
     * lock screen and means "next", not "I picked something else".
     */
    fun report(now: Long, id: String, positionMs: Long, endReached: Boolean, hidden: Boolean): Decision {
        val since = now - startedAt
        if (since < SETTLE_MS || playingId == null) {
            // The app's title can differ from ours, so whatever it starts is ours.
            val fresh = id != previousId || positionMs < SETTLE_MS
            if (fresh) playingId = id
            return if (!fresh && since > GIVE_UP_MS) Decision.CLEAR else Decision.STAY
        }
        return when {
            id == playingId -> Decision.STAY
            endReached || hidden -> Decision.ADVANCE
            else -> Decision.CLEAR
        }
    }

    private companion object {
        const val SETTLE_MS = 5_000L
        const val GIVE_UP_MS = 25_000L
    }
}
