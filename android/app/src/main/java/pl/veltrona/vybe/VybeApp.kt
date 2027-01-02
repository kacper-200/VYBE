package pl.veltrona.vybe

import android.app.Application
import android.content.Context

class VybeApp : Application() {
    val prefs by lazy { Prefs(this) }
    val library by lazy { Library(this) }
    val covers by lazy { Covers(this) }
    val hub by lazy { Hub(this, library, covers, prefs) }
}

val Context.vybe get() = applicationContext as VybeApp
