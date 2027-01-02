package pl.veltrona.vybe

import android.content.Context
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.util.LruCache
import androidx.core.graphics.scale
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.update
import java.io.File
import kotlin.math.max

/** Small cover images, kept so lists look right without any network. */
class Covers(context: Context) {
    private val dir = File(context.filesDir, "covers").apply { mkdirs() }
    private val memory = object : LruCache<String, Bitmap>(12 * 1024 * 1024) {
        override fun sizeOf(key: String, value: Bitmap) = value.byteCount
    }
    private val _version = MutableStateFlow(0)

    /** Bumped when a cover is saved, so lists already on screen pick it up. */
    val version: StateFlow<Int> = _version
    private val savedSize = HashMap<String, Int>()

    private fun file(trackId: String) = File(dir, "$trackId.jpg")

    /** Apps often publish a tiny cover first and the real one later. */
    @Synchronized
    fun save(trackId: String, art: Bitmap) {
        val size = max(art.width, art.height)
        val known = savedSize[trackId] ?: if (file(trackId).exists()) SIZE else 0
        if (size <= 0 || known >= minOf(size, SIZE)) return
        val scale = minOf(1f, SIZE.toFloat() / size)
        val small = art.scale(max(1, (art.width * scale).toInt()), max(1, (art.height * scale).toInt()))
        val tmp = File(dir, "$trackId.tmp")
        tmp.outputStream().use { small.compress(Bitmap.CompressFormat.JPEG, 85, it) }
        if (tmp.renameTo(file(trackId))) {
            savedSize[trackId] = size
            memory.remove(trackId)
            _version.update { it + 1 }
        }
    }

    fun cached(trackId: String): Bitmap? = memory.get(trackId)

    fun load(trackId: String): Bitmap? = memory.get(trackId)
        ?: BitmapFactory.decodeFile(file(trackId).path)?.also { memory.put(trackId, it) }

    private companion object {
        const val SIZE = 256
    }
}
