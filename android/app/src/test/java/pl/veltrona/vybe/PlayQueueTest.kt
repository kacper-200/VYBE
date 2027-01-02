package pl.veltrona.vybe

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Test
import pl.veltrona.vybe.PlayQueue.Decision.ADVANCE
import pl.veltrona.vybe.PlayQueue.Decision.CLEAR
import pl.veltrona.vybe.PlayQueue.Decision.STAY

class PlayQueueTest {
    private val list = listOf("a", "b", "c").map { Track.of(it, null, null, 200_000, null)!! }
    private fun queue() = PlayQueue("mix", list, 0).apply { started(0, "old") }
    private fun PlayQueue.at(ms: Long, id: String, pos: Long = 30_000, end: Boolean = false, hidden: Boolean = false) =
        report(ms, id, pos, end, hidden)

    @Test fun oldTrackIsIgnoredWhileTheNewOneLoads() {
        val q = queue()
        assertEquals(STAY, q.at(500, "old"))
        assertEquals(STAY, q.at(9_000, "old"))
        assertEquals(STAY, q.at(10_000, "A (Remastered)", 0))
        assertEquals(STAY, q.at(60_000, "A (Remastered)"))
    }

    @Test fun endOfTrackAdvancesAndOwnChoiceClears() {
        val q = queue()
        q.at(1_000, "x", 0)
        assertEquals(ADVANCE, q.at(200_000, "radio", 0, end = true))
        assertEquals(CLEAR, q.at(100_000, "picked", 0))
        assertEquals(ADVANCE, q.at(100_000, "skipped", 0, hidden = true))
    }

    @Test fun restartingTheSameTrackWorks() {
        val q = PlayQueue("mix", list, 0).apply { started(0, "x") }
        assertEquals(STAY, q.at(800, "x", 200))
        assertEquals(STAY, q.at(30_000, "x", 29_000))
    }

    @Test fun givesUpWhenTheAppNeverStarts() {
        assertEquals(CLEAR, queue().at(26_000, "old"))
    }

    @Test fun lastTrackHasNoNext() {
        val q = queue()
        q.moveTo(9)
        assertEquals(2, q.index)
        assertFalse(q.hasNext)
    }
}
