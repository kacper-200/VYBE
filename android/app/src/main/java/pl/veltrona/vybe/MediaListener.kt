package pl.veltrona.vybe

import android.content.ComponentName
import android.content.Context
import android.service.notification.NotificationListenerService
import androidx.core.app.NotificationManagerCompat

/**
 * Exists only because Android ties access to other apps' media sessions to
 * a notification listener. It never looks at a notification.
 */
class MediaListener : NotificationListenerService() {
    override fun onListenerConnected() = vybe.hub.attach()
    override fun onListenerDisconnected() = vybe.hub.detach()

    companion object {
        fun allowed(context: Context) =
            context.packageName in NotificationManagerCompat.getEnabledListenerPackages(context)

        /** Ask the system to start the listener again if it isn't running. */
        fun wake(context: Context) {
            if (allowed(context)) requestRebind(ComponentName(context, MediaListener::class.java))
        }
    }
}
