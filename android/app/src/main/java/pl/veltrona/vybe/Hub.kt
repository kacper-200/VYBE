package pl.veltrona.vybe

import android.app.KeyguardManager
import android.content.ComponentName
import android.content.Context
import android.graphics.Bitmap
import android.media.MediaMetadata
import android.media.session.MediaController
import android.media.session.MediaSessionManager
import android.media.session.PlaybackState
import android.os.Bundle
import android.os.Handler
import android.os.Looper
import android.os.PowerManager
import android.os.SystemClock
import android.util.Log
import androidx.core.graphics.drawable.toBitmap
import androidx.core.net.toUri
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import java.util.concurrent.Executors

/** A button the music app publishes itself (like, shuffle, repeat...). */
data class AppButton(val action: String, val label: String, val icon: Bitmap?)

data class QueueInfo(val name: String, val index: Int, val size: Int)

data class PlayerState(
    /** The listener is allowed and running. */
    val connected: Boolean = false,
    val pkg: String? = null,
    val track: Track? = null,
    val art: Bitmap? = null,
    val playing: Boolean = false,
    val ad: Boolean = false,
    val positionMs: Long = 0,
    /** elapsedRealtime at which `positionMs` was true. */
    val positionAt: Long = 0,
    val speed: Float = 1f,
    val actions: Long = 0,
    val favorite: Boolean = false,
    val buttons: List<AppButton> = emptyList(),
    val queue: QueueInfo? = null,
) {
    fun can(action: Long) = actions and action != 0L

    fun positionNow(): Long {
        val p = if (playing) positionMs + ((SystemClock.elapsedRealtime() - positionAt) * speed).toLong() else positionMs
        return p.coerceIn(0, track?.durationMs ?: Long.MAX_VALUE)
    }
}

/**
 * Follows and controls the music app through Android's media sessions, the
 * same public interface headphones and the lock screen use. Main thread only;
 * database work runs on [io].
 */
class Hub(private val context: Context, private val library: Library, private val covers: Covers, private val prefs: Prefs) {
    val io = Executors.newSingleThreadExecutor { Thread(it, "vybe-db") }
    private val main = Handler(Looper.getMainLooper())
    private val manager = context.getSystemService(MediaSessionManager::class.java)
    private val component = ComponentName(context, MediaListener::class.java)
    private val tracker = ListenTracker(library) // touched on `io` only

    private val _state = MutableStateFlow(PlayerState())
    val state: StateFlow<PlayerState> = _state

    private var controller: MediaController? = null
    private var attached = false
    private var queue: PlayQueue? = null
    private var bareTitle: String? = null

    /** Waiting for a closed music app to start; then this queue plays. */
    private var waking: PlayQueue? = null
    private val wakeFailed = Runnable {
        val q = waking ?: return@Runnable
        waking = null
        if (BuildConfig.DEBUG) Log.i(TAG, "wake failed, opening the app")
        if (!Launcher.openTrack(context, q.current)) setQueue(null)
    }
    private var bareSince = 0L
    private val icons = HashMap<Pair<String, Int>, Bitmap?>()
    private val power = context.getSystemService(PowerManager::class.java)
    private val keyguard = context.getSystemService(KeyguardManager::class.java)

    private val sessions = MediaSessionManager.OnActiveSessionsChangedListener { choose(it.orEmpty()) }

    private val callback = object : MediaController.Callback() {
        override fun onPlaybackStateChanged(state: PlaybackState?) {
            refresh()
            // In "any app" mode follow the app that is actually playing.
            if (prefs.settings.value.source == Source.ANY && state?.state == PlaybackState.STATE_PAUSED) rescan()
        }
        override fun onMetadataChanged(metadata: MediaMetadata?) = refresh()
        override fun onSessionDestroyed() = rescan()
    }

    private val heartbeat = object : Runnable {
        override fun run() {
            measure(_state.value)
            if (_state.value.playing) main.postDelayed(this, HEARTBEAT_MS)
        }
    }

    /** Just before a queued track ends: start the next one ourselves. */
    private val trackEnd = Runnable {
        val s = _state.value
        val left = (s.track?.durationMs ?: 0) - s.positionNow()
        if (queue?.hasNext == true && s.playing) if (left <= END_MS * 2) advance() else watchEnd(s)
    }

    // ---------- lifecycle (called by MediaListener) ----------

    fun attach() {
        if (attached) return
        try {
            manager.addOnActiveSessionsChangedListener(sessions, component, main)
            attached = true
            _state.value = _state.value.copy(connected = true)
            rescan()
        } catch (e: SecurityException) {
            Log.w(TAG, "media access not granted", e)
        }
    }

    fun detach() {
        setQueue(null)
        if (attached) manager.removeOnActiveSessionsChangedListener(sessions)
        attached = false
        follow(null)
        _state.value = PlayerState()
    }

    /** Look again for the app to follow (source changed, session ended). */
    fun rescan() {
        if (!attached) return
        try {
            choose(manager.getActiveSessions(component))
        } catch (e: SecurityException) {
            detach()
        }
    }

    private fun choose(all: List<MediaController>) {
        val wanted = prefs.settings.value.source.pkg
        val fitting = all.filter { if (wanted != null) it.packageName == wanted else it.packageName != context.packageName }
        val best = fitting.firstOrNull { it.playbackState?.state == PlaybackState.STATE_PLAYING }
            ?: fitting.firstOrNull { it.sessionToken == controller?.sessionToken }
            ?: fitting.firstOrNull { it.metadata != null }
            ?: fitting.firstOrNull()
        follow(best)
    }

    private fun follow(next: MediaController?) {
        if (next?.sessionToken == controller?.sessionToken && next != null) return
        controller?.unregisterCallback(callback)
        controller = next
        next?.registerCallback(callback, main)
        if (BuildConfig.DEBUG) Log.i(TAG, "following ${next?.packageName} actions=${next?.playbackState?.actions}")
        refresh()
    }

    // ---------- state ----------

    private fun refresh() {
        val c = controller
        val md = c?.metadata
        val pb = c?.playbackState
        val mediaId = md?.getString(MediaMetadata.METADATA_KEY_MEDIA_ID)
        val ad = md != null && (md.getLong("android.media.metadata.ADVERTISEMENT") != 0L || mediaId?.startsWith("spotify:ad") == true)
        val track = md?.takeIf { !ad }?.let {
            Track.of(
                it.getString(MediaMetadata.METADATA_KEY_TITLE) ?: it.getString(MediaMetadata.METADATA_KEY_DISPLAY_TITLE),
                it.getString(MediaMetadata.METADATA_KEY_ARTIST) ?: it.getString(MediaMetadata.METADATA_KEY_ALBUM_ARTIST)
                    ?: it.getString(MediaMetadata.METADATA_KEY_DISPLAY_SUBTITLE),
                it.getString(MediaMetadata.METADATA_KEY_ALBUM),
                it.getLong(MediaMetadata.METADATA_KEY_DURATION),
                mediaId,
            )
        }
        val art = md?.takeIf { !ad }?.let {
            it.getBitmap(MediaMetadata.METADATA_KEY_ALBUM_ART) ?: it.getBitmap(MediaMetadata.METADATA_KEY_ART)
                ?: it.getBitmap(MediaMetadata.METADATA_KEY_DISPLAY_ICON)
        }
        val before = _state.value
        // While switching, YouTube Music first publishes the title alone.
        if (track != null && track.artist == null && track.title != before.track?.title) {
            val now = SystemClock.elapsedRealtime()
            if (bareTitle != track.title) { bareTitle = track.title; bareSince = now }
            if (now - bareSince < BARE_TITLE_MS) {
                main.postDelayed(::refresh, BARE_TITLE_MS - (now - bareSince) + 20)
                return
            }
        }
        val sameTrack = track != null && track.id == before.track?.id
        val now = PlayerState(
            connected = attached,
            pkg = c?.packageName,
            track = track,
            art = art ?: before.art.takeIf { sameTrack },
            playing = pb?.state == PlaybackState.STATE_PLAYING,
            ad = ad,
            positionMs = pb?.position?.coerceAtLeast(0) ?: 0,
            positionAt = pb?.lastPositionUpdateTime?.takeIf { it > 0 } ?: SystemClock.elapsedRealtime(),
            speed = pb?.playbackSpeed?.takeIf { it > 0 } ?: 1f,
            actions = pb?.actions ?: 0,
            favorite = sameTrack && before.favorite,
            buttons = if (c != null && pb != null) pb.customActions.take(4).map { AppButton(it.action, it.name.toString(), icon(c.packageName, it.icon)) } else emptyList(),
            queue = queue?.info(),
        )
        val endReached = before.track?.durationMs?.let { before.positionNow() >= it - END_MS * 4 } == true
        _state.value = now
        if (BuildConfig.DEBUG && !sameTrack) {
            Log.i(TAG, "track=${track?.title} / ${track?.artist} mediaId=$mediaId dur=${track?.durationMs} art=${art?.width} actions=${now.actions} ad=$ad")
        }
        measure(now)
        if (track != null) {
            if (!sameTrack) loadFavorite(track)
            if (art != null && art !== before.art) io.execute { runCatching { covers.save(track.id, art) } }
        }
        main.removeCallbacks(heartbeat)
        if (now.playing) main.postDelayed(heartbeat, HEARTBEAT_MS)
        val woken = waking
        if (woken != null && now.can(PlaybackState.ACTION_PLAY_FROM_URI)) {
            waking = null
            main.removeCallbacks(wakeFailed)
            playCurrent(woken)
        } else {
            followQueue(now, endReached)
        }
    }

    private fun icon(pkg: String, id: Int): Bitmap? = icons.getOrPut(pkg to id) {
        runCatching {
            val other = context.createPackageContext(pkg, 0)
            other.getDrawable(id)?.toBitmap(96, 96)
        }.getOrNull()
    }

    private fun measure(s: PlayerState) {
        val now = SystemClock.elapsedRealtime()
        val wall = System.currentTimeMillis()
        val position = s.positionNow()
        io.execute {
            runCatching { tracker.tick(now, wall, s.track, s.playing && !s.ad, position) }
                .onFailure { Log.e(TAG, "stats", it) }
        }
    }

    private fun loadFavorite(t: Track) = io.execute {
        val fav = runCatching { library.isFavorite(t.id) }.getOrDefault(false)
        main.post { if (_state.value.track?.id == t.id) _state.value = _state.value.copy(favorite = fav) }
    }

    // ---------- commands ----------

    fun toggle() {
        val c = controller
        if (c == null) {
            val pkg = target() ?: return
            if (!Launcher.wake(context, pkg)) Launcher.openApp(context, pkg)
            return
        }
        if (_state.value.playing) c.transportControls.pause() else c.transportControls.play()
    }

    fun next() {
        if (queue?.hasNext == true) advance() else {
            setQueue(null)
            controller?.transportControls?.skipToNext()
        }
    }

    fun previous() {
        val q = queue
        when {
            q == null -> controller?.transportControls?.skipToPrevious()
            _state.value.positionNow() > 3_000 || q.index == 0 -> seek(0)
            else -> { q.moveTo(q.index - 1); playCurrent(q) }
        }
    }

    fun press(b: AppButton) { controller?.transportControls?.sendCustomAction(b.action, null) }

    // ---------- playing from the library ----------

    /**
     * Play [tracks] from [start], one after another. A single track has no
     * queue: afterwards the music app goes on as it likes. Tracks that can't
     * be started quietly are left out of a queue.
     */
    fun play(name: String, tracks: List<Track>, start: Int): Result {
        val picked = tracks.getOrNull(start) ?: return Result.FAILED
        val playable = tracks.filter { it === picked || hasLink(it) || searchable() }
        val q = PlayQueue(name, playable, playable.indexOfFirst { it === picked })
        setQueue(q.takeIf { playable.size > 1 && (hasLink(picked) || searchable()) })
        return playCurrent(q)
    }

    enum class Result { PLAYING, SEARCH_OPENED, FAILED }

    private fun target() = prefs.settings.value.source.pkg ?: _state.value.pkg

    private fun hasLink(t: Track) = t.uri != null && Launcher.ownerOf(t.uri) == target()

    /** YouTube Music claims to support searching but ignores other apps. */
    private fun searchable() = _state.value.let {
        it.pkg != null && it.pkg != Source.YOUTUBE_MUSIC.pkg && it.can(PlaybackState.ACTION_PLAY_FROM_SEARCH)
    }

    fun stopQueue() = setQueue(null)

    private fun setQueue(q: PlayQueue?) {
        queue = q
        main.removeCallbacks(trackEnd)
        _state.value = _state.value.copy(queue = q?.info())
    }

    private fun PlayQueue.info() = QueueInfo(name, index, tracks.size)

    private fun advance() {
        val q = queue ?: return
        if (!q.hasNext) return setQueue(null)
        q.moveTo(q.index + 1)
        playCurrent(q)
    }

    private fun playCurrent(q: PlayQueue): Result {
        val t = q.current
        val s = _state.value
        main.removeCallbacks(trackEnd)
        q.started(SystemClock.elapsedRealtime(), s.track?.id)
        if (q === queue) _state.value = s.copy(queue = q.info())
        val controls = controller?.transportControls
        val (how, result) = when {
            controls != null && t.uri != null && hasLink(t) && s.can(PlaybackState.ACTION_PLAY_FROM_URI) -> {
                controls.playFromUri(t.uri.toUri(), Bundle())
                "uri" to Result.PLAYING
            }
            controls != null && searchable() -> {
                controls.playFromSearch(Launcher.query(t), Launcher.searchExtras(t))
                "search" to Result.PLAYING
            }
            controls == null && hasLink(t) && Launcher.wake(context, target()!!) -> {
                waking = q
                main.removeCallbacks(wakeFailed)
                main.postDelayed(wakeFailed, WAKE_MS)
                "wake" to Result.PLAYING
            }
            hasLink(t) && Launcher.openTrack(context, t) -> "link" to Result.PLAYING
            Launcher.openSearch(context, t, target()) -> "search page" to Result.SEARCH_OPENED
            else -> "nothing" to Result.FAILED
        }
        if (BuildConfig.DEBUG) Log.i(TAG, "play '${t.title}' via $how")
        if (result != Result.PLAYING) setQueue(null)
        return result
    }

    private fun followQueue(now: PlayerState, endReached: Boolean) {
        val q = queue ?: return
        val t = now.track ?: return
        val hidden = !power.isInteractive || keyguard.isKeyguardLocked
        val decision = q.report(SystemClock.elapsedRealtime(), t.id, now.positionNow(), endReached, hidden)
        if (BuildConfig.DEBUG && decision != PlayQueue.Decision.STAY) Log.i(TAG, "queue $decision at ${q.index}")
        when (decision) {
            PlayQueue.Decision.STAY -> watchEnd(now)
            PlayQueue.Decision.ADVANCE -> advance()
            PlayQueue.Decision.CLEAR -> setQueue(null)
        }
    }

    private fun watchEnd(s: PlayerState) {
        main.removeCallbacks(trackEnd)
        val duration = s.track?.durationMs ?: return
        if (s.playing && queue?.hasNext == true) {
            main.postDelayed(trackEnd, (duration - s.positionNow() - END_MS).coerceAtLeast(200))
        }
    }

    fun seek(ms: Long) { controller?.transportControls?.seekTo(ms) }

    fun setFavorite(t: Track, on: Boolean) {
        if (_state.value.track?.id == t.id) _state.value = _state.value.copy(favorite = on)
        io.execute { runCatching { library.setFavorite(t, on) }.onFailure { Log.e(TAG, "favorite", it) } }
    }

    private companion object {
        const val TAG = "vybe"
        const val HEARTBEAT_MS = 15_000L
        const val END_MS = 900L
        const val WAKE_MS = 7_000L
        const val BARE_TITLE_MS = 1_500L
    }
}
