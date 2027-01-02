package pl.veltrona.vybe

/**
 * Measures how long each track is really heard (pauses and ads excluded).
 * Same rules as VYBE on Windows. Pure logic, so it can be unit-tested;
 * `now` is a monotonic clock in ms, `wall` the calendar time.
 */
class ListenTracker(private val sink: Sink) {
    interface Sink {
        fun start(track: Track, wall: Long): Long
        fun addListened(playId: Long, ms: Long)
        /** The play is over; very short ones may be dropped. */
        fun finish(playId: Long)
    }

    private var playId: Long? = null
    private var track: Track? = null
    private var audible = false
    private var last = 0L
    private var position = 0L
    private var pending = 0L

    /** Report the current situation: on every change and every few seconds. */
    fun tick(now: Long, wall: Long, track: Track?, audible: Boolean, positionMs: Long) {
        val current = this.track
        val gap = now - last
        val heard = if (this.audible && current != null) gap else 0L
        if (heard > 0 && heard <= (current?.durationMs ?: DEFAULT_MAX_GAP_MS) + SLACK_MS) pending += heard
        last = now

        val duration = current?.durationMs ?: 0
        val looped = track != null && track.id == current?.id && duration >= MIN_PLAY_MS &&
            position + heard >= duration - LOOP_EDGE_MS && positionMs < LOOP_EDGE_MS

        if (track?.id != current?.id || looped) {
            finish()
            if (track != null) playId = sink.start(track, wall)
        } else if (pending >= FLUSH_MS || (pending > 0 && !audible)) {
            flush()
        }
        this.track = track
        this.audible = audible && track != null
        position = positionMs
    }

    fun flush() {
        playId?.let { if (pending > 0) sink.addListened(it, pending) }
        pending = 0
    }

    private fun finish() {
        flush()
        playId?.let(sink::finish)
        playId = null
    }

    companion object {
        /** Shorter plays are skips and don't count in the statistics. */
        const val MIN_PLAY_MS = 30_000L
        const val FLUSH_MS = 15_000L
        private const val LOOP_EDGE_MS = 5_000L
        private const val SLACK_MS = 30_000L
        private const val DEFAULT_MAX_GAP_MS = 10 * 60_000L
    }
}
