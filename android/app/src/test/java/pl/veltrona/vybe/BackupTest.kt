package pl.veltrona.vybe

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertThrows
import org.junit.Test

class BackupTest {
    private val a = Track.of("A", "X", "Album", 1000, "8hVwZup2k6M")!!
    private val b = Track.of("B", null, null, 0, null)!!

    @Test fun roundTrip() {
        val old = Backup(listOf(a, b), listOf(b to 5L), listOf("mix" to listOf(b, a)), listOf(Triple(a, 1_000L, 40_000L)))
        assertEquals(old, Backup.parse(old.toJson()))
    }

    @Test fun badEntriesAreSkipped() {
        val p = Backup.parse(
            """{"format":"vybe-library","version":1,"tracks":[{"title":"A","artist":"X","link":"intent://evil"},{"title":""}],
               "favorites":[[0,1],[1,1],[9,1]],"playlists":[{"name":" ","tracks":[0]},{"name":"p","tracks":[0,7]}],
               "plays":[[0,1,-5],[0,1,99999999999],[0,1,5]]}""",
        )
        assertNull(p.tracks.single().uri)
        assertEquals(1, p.favorites.size)
        assertEquals(listOf("p" to p.tracks), p.playlists)
        assertEquals(1, p.plays.size)
    }

    @Test fun otherFilesAreRefused() {
        assertThrows(Exception::class.java) { Backup.parse("""{"format":"x","version":1}""") }
        assertThrows(Exception::class.java) { Backup.parse("hello") }
    }
}
