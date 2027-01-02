package pl.veltrona.vybe

import android.os.Bundle
import android.widget.Toast
import androidx.activity.ComponentActivity
import androidx.activity.SystemBarStyle
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.material3.Icon
import androidx.compose.material3.NavigationBar
import androidx.compose.material3.NavigationBarItem
import androidx.compose.material3.NavigationBarItemDefaults
import androidx.compose.material3.Scaffold
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.em
import androidx.compose.ui.unit.sp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import pl.veltrona.vybe.ui.AddToPlaylistSheet
import pl.veltrona.vybe.ui.Icons
import pl.veltrona.vybe.ui.LibraryScreen
import pl.veltrona.vybe.ui.PlayList
import pl.veltrona.vybe.ui.PlayerScreen
import pl.veltrona.vybe.ui.SettingsScreen
import pl.veltrona.vybe.ui.StatsScreen
import pl.veltrona.vybe.ui.VybeTheme
import pl.veltrona.vybe.ui.colors

class MainActivity : ComponentActivity() {
    private var allowed by mutableStateOf(false)

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        val bars = SystemBarStyle.dark(android.graphics.Color.TRANSPARENT)
        enableEdgeToEdge(bars, bars)
        setContent {
            val settings by vybe.prefs.settings.collectAsStateWithLifecycle()
            VybeTheme(settings) { Root(settings, allowed) }
        }
    }

    override fun onResume() {
        super.onResume()
        allowed = MediaListener.allowed(this)
        if (allowed && !vybe.hub.state.value.connected) MediaListener.wake(this)
    }
}

private enum class Page { PLAYER, LIBRARY, STATS, SETTINGS }

@Composable
private fun Root(settings: Settings, allowed: Boolean) {
    val c = colors
    val context = LocalContext.current
    val app = context.vybe
    val player by app.hub.state.collectAsStateWithLifecycle()
    var page by rememberSaveable { mutableStateOf(Page.PLAYER) }
    var adding by remember { mutableStateOf<Track?>(null) }
    val play: PlayList = { name, tracks, index ->
        when (app.hub.play(name, tracks, index)) {
            Hub.Result.PLAYING -> Unit
            Hub.Result.SEARCH_OPENED -> Toast.makeText(context, R.string.search_opened, Toast.LENGTH_LONG).show()
            Hub.Result.FAILED -> Toast.makeText(context, R.string.cannot_play, Toast.LENGTH_LONG).show()
        }
    }
    Scaffold(
        containerColor = c.bg,
        contentColor = c.text,
        bottomBar = {
            NavigationBar(containerColor = c.bg1) {
                listOf(
                    Triple(Page.PLAYER, Icons.Disc, R.string.player),
                    Triple(Page.LIBRARY, Icons.Library, R.string.library),
                    Triple(Page.STATS, Icons.Chart, R.string.stats),
                    Triple(Page.SETTINGS, Icons.Settings, R.string.settings),
                ).forEach { (id, icon, label) ->
                    NavigationBarItem(
                        selected = page == id, onClick = { page = id },
                        icon = { Icon(icon, null, Modifier.size(23.dp)) },
                        label = { Text(stringResource(label), fontSize = 11.5.sp, maxLines = 1) },
                        colors = NavigationBarItemDefaults.colors(
                            selectedIconColor = c.accent2, selectedTextColor = c.accent2, indicatorColor = c.bg3,
                            unselectedIconColor = c.muted, unselectedTextColor = c.muted,
                        ),
                    )
                }
            }
        },
    ) { inner ->
        Column(Modifier.fillMaxSize().padding(inner)) {
            Text(
                "VYBE", Modifier.padding(horizontal = 22.dp, vertical = 12.dp),
                style = TextStyle(
                    brush = Brush.linearGradient(listOf(c.text, c.accent2)), fontWeight = FontWeight.ExtraBold,
                    letterSpacing = .24.em, fontSize = 15.sp,
                ),
            )
            Box(Modifier.weight(1f)) {
                when (page) {
                    Page.PLAYER -> PlayerScreen(player, settings, allowed) { adding = it }
                    Page.LIBRARY -> LibraryScreen(player, play) { adding = it }
                    Page.STATS -> StatsScreen(player, play) { adding = it }
                    Page.SETTINGS -> SettingsScreen(settings, allowed) {
                        val moved = it.source != settings.source
                        app.prefs.save(it)
                        if (moved) app.hub.rescan()
                    }
                }
            }
        }
    }
    adding?.let { t ->
        AddToPlaylistSheet(t, { adding = null }) { name ->
            Toast.makeText(context, context.getString(R.string.added_to, name), Toast.LENGTH_SHORT).show()
        }
    }
}
