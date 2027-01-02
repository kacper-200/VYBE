package pl.veltrona.vybe

import android.content.Context
import androidx.core.content.edit
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow

enum class Source(val pkg: String?) {
    YOUTUBE_MUSIC("com.google.android.apps.youtube.music"),
    SPOTIFY("com.spotify.music"),
    /** Whatever app is playing. */
    ANY(null),
}

enum class Accent { VIOLET, BLUE, ROSE, EMERALD, AMBER }

data class Settings(val source: Source = Source.YOUTUBE_MUSIC, val accent: Accent = Accent.VIOLET, val oled: Boolean = false)

class Prefs(context: Context) {
    private val sp = context.getSharedPreferences("settings", Context.MODE_PRIVATE)
    private val _settings = MutableStateFlow(
        Settings(
            source = Source.entries.firstOrNull { it.name == sp.getString("source", null) } ?: Source.YOUTUBE_MUSIC,
            accent = Accent.entries.firstOrNull { it.name == sp.getString("accent", null) } ?: Accent.VIOLET,
            oled = sp.getBoolean("oled", false),
        ),
    )
    val settings: StateFlow<Settings> = _settings

    fun save(s: Settings) {
        _settings.value = s
        sp.edit {
            putString("source", s.source.name)
            putString("accent", s.accent.name)
            putBoolean("oled", s.oled)
        }
    }
}
