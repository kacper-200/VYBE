package pl.veltrona.vybe

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotEquals
import org.junit.Assert.assertNull
import org.junit.Test

class ListenTrackerTest {
    private class Fake : ListenTracker.Sink {
        val plays = linkedMapOf<Long, Pair<String, Long>>()
        val finished = mutableListOf<Long>()
        override fun start(track: Track, wall: Long): Long {
            val id = plays.size + 1L
            plays[id] = track.title to 0L
            return id
        }
        override fun addListened(playId: Long, ms: Long) {
            plays[playId] = plays.getValue(playId).let { it.first to it.second + ms }
        }
        override fun finish(playId: Long) { finished += playId }
    }

    private val sink = Fake()
    private val tracker = ListenTracker(sink)
    private fun track(name: String, duration: Long = 200_000) = Track.of(name, "Artist", null, duration, null)!!
    private fun at(s: Int, t: Track?, playing: Boolean, pos: Int = 0) =
        tracker.tick(s * 1000L, s * 1000L, t, playing, pos * 1000L)

    @Test fun pausesDoNotCount() {
        val a = track("a")
        at(0, a, true)
        at(20, a, true, 20)
        at(40, a, false, 40)
        at(100, a, true, 40)
        at(105, track("b"), true)
        assertEquals("a" to 45_000L, sink.plays[1])
        assertEquals(listOf(1L), sink.finished)
    }

    @Test fun adsAndStoppedPlayersDoNotCount() {
        val a = track("a")
        at(0, a, true)
        at(40, null, false)
        at(90, null, false)
        assertEquals("a" to 40_000L, sink.plays[1])
        assertEquals(1, sink.plays.size)
    }

    @Test fun repeatingOneTrackIsANewPlay() {
        val a = track("a")
        at(0, a, true)
        at(100, a, true, 100)
        at(200, a, true, 1)
        at(260, a, true, 61)
        assertEquals("a" to 200_000L, sink.plays[1])
        assertEquals("a" to 60_000L, sink.plays[2])
    }

    @Test fun seekingBackIsTheSamePlay() {
        val a = track("a")
        at(0, a, true)
        at(50, a, true, 0)
        at(90, a, true, 40)
        tracker.flush()
        assertEquals(1, sink.plays.size)
        assertEquals(90_000L, sink.plays[1]!!.second)
    }

    @Test fun impossibleGapsAreIgnored() {
        val a = track("a")
        at(0, a, true)
        at(5000, a, true, 10)
        tracker.flush()
        assertEquals(0L, sink.plays[1]!!.second)
    }

    @Test fun trackIdentityAndLinks() {
        assertEquals(Track.idOf("Song ", "ARTIST"), Track.idOf("song", "artist"))
        assertNotEquals(Track.idOf("song", "artist"), Track.idOf("song", "other"))
        assertEquals(Track.idOf("JB", "Young Multi oraz bambi"), Track.idOf("JB", "Young Multi i bambi"))
        assertEquals(Track.idOf("X", "A, B, C i D"), Track.idOf("X", "A & B"))
        assertEquals(true, Track.isLink("https://music.youtube.com/watch?v=8hVwZup2k6M"))
        assertEquals(false, Track.isLink("https://evil.example/watch?v=8hVwZup2k6M"))
        assertEquals(false, Track.isLink("8hVwZup2k6M"))
        assertNull(Track.of("  ", "x", null, 1, null))
        assertEquals("spotify:track:4uLU6hMCjMI75M1A2tKUQC", Track.linkOf("spotify:track:4uLU6hMCjMI75M1A2tKUQC"))
        assertEquals("https://music.youtube.com/watch?v=8hVwZup2k6M", Track.linkOf("8hVwZup2k6M"))
        assertNull(Track.linkOf("spotify:ad:123"))
        assertNull(Track.linkOf("javascript:alert(1)"))
    }
}
