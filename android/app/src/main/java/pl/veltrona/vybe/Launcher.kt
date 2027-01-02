package pl.veltrona.vybe

import android.app.SearchManager
import android.content.ActivityNotFoundException
import android.content.ComponentName
import android.content.Context
import android.content.Intent
import android.net.Uri
import android.os.Build
import android.os.Bundle
import android.provider.MediaStore
import android.provider.Settings as SystemSettings
import android.view.KeyEvent
import androidx.core.net.toUri

/** Opens the music app, a track in it, or the system screens VYBE needs. */
object Launcher {
    fun installed(context: Context, pkg: String) =
        context.packageManager.getLaunchIntentForPackage(pkg) != null

    private fun start(context: Context, intent: Intent): Boolean = try {
        context.startActivity(intent.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK))
        true
    } catch (_: ActivityNotFoundException) {
        false
    } catch (_: SecurityException) {
        false
    }

    fun ownerOf(uri: String) = if (uri.startsWith("spotify:")) Source.SPOTIFY.pkg else Source.YOUTUBE_MUSIC.pkg

    fun query(t: Track) = listOfNotNull(t.title, t.artist).joinToString(" ")

    fun searchExtras(t: Track) = Bundle().apply {
        putString(MediaStore.EXTRA_MEDIA_FOCUS, MediaStore.Audio.Media.ENTRY_CONTENT_TYPE)
        putString(MediaStore.EXTRA_MEDIA_TITLE, t.title)
        putString(MediaStore.EXTRA_MEDIA_ARTIST, t.artist)
        putString(SearchManager.QUERY, query(t))
    }

    /**
     * Start a closed music app without showing it, the way a headset button
     * does; it goes on with what it played last. Needs VYBE on screen.
     */
    fun wake(context: Context, pkg: String): Boolean {
        val service = context.packageManager.queryIntentServices(Intent(Intent.ACTION_MEDIA_BUTTON).setPackage(pkg), 0)
            .firstOrNull()?.serviceInfo ?: return false
        return runCatching {
            for (action in listOf(KeyEvent.ACTION_DOWN, KeyEvent.ACTION_UP)) {
                context.startForegroundService(
                    Intent(Intent.ACTION_MEDIA_BUTTON).setComponent(ComponentName(service.packageName, service.name))
                        .putExtra(Intent.EXTRA_KEY_EVENT, KeyEvent(action, KeyEvent.KEYCODE_MEDIA_PLAY)),
                )
            }
        }.isSuccess
    }

    fun openTrack(context: Context, t: Track): Boolean =
        t.uri != null && start(context, Intent(Intent.ACTION_VIEW, t.uri.toUri()).setPackage(ownerOf(t.uri)))

    /** No link known: show the track in the music app's own search. */
    fun openSearch(context: Context, t: Track, pkg: String?): Boolean {
        val q = Uri.encode(query(t))
        val page = when (pkg) {
            Source.YOUTUBE_MUSIC.pkg -> "https://music.youtube.com/search?q=$q"
            Source.SPOTIFY.pkg -> "spotify:search:$q"
            else -> null
        }
        if (page != null && start(context, Intent(Intent.ACTION_VIEW, page.toUri()).setPackage(pkg))) return true
        return start(context, Intent(MediaStore.INTENT_ACTION_MEDIA_PLAY_FROM_SEARCH).putExtras(searchExtras(t)).setPackage(pkg))
    }

    fun openApp(context: Context, pkg: String): Boolean {
        val i = context.packageManager.getLaunchIntentForPackage(pkg)
            ?: return start(context, Intent(Intent.ACTION_VIEW, "market://details?id=$pkg".toUri()))
        return start(context, i)
    }

    fun openUrl(context: Context, url: String) = start(context, Intent(Intent.ACTION_VIEW, url.toUri()))

    fun listenerSettings(context: Context) {
        if (Build.VERSION.SDK_INT >= 30) {
            val detail = Intent(SystemSettings.ACTION_NOTIFICATION_LISTENER_DETAIL_SETTINGS).putExtra(
                SystemSettings.EXTRA_NOTIFICATION_LISTENER_COMPONENT_NAME,
                ComponentName(context, MediaListener::class.java).flattenToString(),
            )
            if (start(context, detail)) return
        }
        start(context, Intent(SystemSettings.ACTION_NOTIFICATION_LISTENER_SETTINGS))
    }

    /** "App info", where Android 13+ hides "Allow restricted settings". */
    fun appInfo(context: Context) = start(
        context,
        Intent(SystemSettings.ACTION_APPLICATION_DETAILS_SETTINGS, Uri.fromParts("package", context.packageName, null)),
    )
}
