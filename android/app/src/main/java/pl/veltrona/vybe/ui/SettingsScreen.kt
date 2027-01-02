package pl.veltrona.vybe.ui

import android.util.Log
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.selection.toggleable
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.RadioButton
import androidx.compose.material3.Switch
import androidx.compose.material3.Text
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import kotlinx.coroutines.asCoroutineDispatcher
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import pl.veltrona.vybe.Accent
import pl.veltrona.vybe.Backup
import pl.veltrona.vybe.BuildConfig
import pl.veltrona.vybe.Launcher
import pl.veltrona.vybe.R
import pl.veltrona.vybe.Settings
import pl.veltrona.vybe.Source
import pl.veltrona.vybe.vybe
import java.io.ByteArrayOutputStream
import java.io.InputStream

@Composable
fun SettingsScreen(s: Settings, allowed: Boolean, onChange: (Settings) -> Unit) {
    val c = colors
    val context = LocalContext.current
    Column(
        Modifier.fillMaxSize().verticalScroll(rememberScrollState()).padding(start = 16.dp, end = 16.dp, bottom = 20.dp),
        verticalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        Card(stringResource(R.string.music_source)) {
            Column {
                Source.entries.forEach { src ->
                    val missing = src.pkg != null && !Launcher.installed(context, src.pkg)
                    Row(
                        Modifier.fillMaxWidth().heightIn(min = 52.dp)
                            .selectable(s.source == src, role = Role.RadioButton) { onChange(s.copy(source = src)) },
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        RadioButton(s.source == src, null, Modifier.padding(end = 14.dp))
                        Column {
                            Text(sourceName(src))
                            if (missing) Text(stringResource(R.string.not_installed), color = c.warn, fontSize = 12.sp)
                            else if (src == Source.ANY) Text(stringResource(R.string.any_app_hint), color = c.muted, fontSize = 12.sp)
                        }
                    }
                }
            }
        }
        Card(stringResource(R.string.appearance)) {
            Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.SpaceBetween, verticalAlignment = Alignment.CenterVertically) {
                Text(stringResource(R.string.accent))
                Row {
                    Accent.entries.forEach { a ->
                        val on = s.accent == a
                        Box(
                            Modifier.size(44.dp).selectable(on, role = Role.RadioButton) { onChange(s.copy(accent = a)) }
                                .semantics { contentDescription = a.name.lowercase() }.padding(9.dp)
                                .border(2.dp, if (on) c.text else Color.Transparent, CircleShape).padding(4.dp)
                                .clip(CircleShape).background(accentPair(a).first),
                        )
                    }
                }
            }
            Row(
                Modifier.fillMaxWidth().heightIn(min = 48.dp).toggleable(s.oled, role = Role.Switch) { onChange(s.copy(oled = it)) },
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Text(stringResource(R.string.oled), Modifier.weight(1f))
                Switch(s.oled, null)
            }
        }
        LibraryFileCard()
        Card(stringResource(R.string.access)) {
            Text(stringResource(if (allowed) R.string.access_on else R.string.access_off), color = if (allowed) c.ok else c.warn)
            Text(stringResource(R.string.privacy), color = c.muted, fontSize = 12.5.sp)
            OutlinedButton({ Launcher.listenerSettings(context) }) { Text(stringResource(R.string.access_button)) }
        }
        Card(stringResource(R.string.about)) {
            Text(stringResource(R.string.version, BuildConfig.VERSION_NAME), color = c.text2)
            OutlinedButton({ Launcher.openUrl(context, "https://github.com/kacper-200/VYBE/releases") }) { Text(stringResource(R.string.releases)) }
        }
    }
}

/** Import a library from VYBE on Windows, or back this one up to a file. */
@Composable
private fun LibraryFileCard() {
    val context = LocalContext.current
    val app = context.vybe
    val scope = rememberCoroutineScope()
    var message by remember { mutableStateOf<String?>(null) }
    var failed by remember { mutableStateOf(false) }
    val io = remember { app.hub.io.asCoroutineDispatcher() }
    fun run(error: Int, work: suspend () -> String) = scope.launch {
        val r = runCatching { withContext(io) { work() } }.onFailure { Log.w("vybe", "library file", it) }
        failed = r.isFailure
        message = r.getOrElse { context.getString(error) }
    }
    val open = rememberLauncherForActivityResult(ActivityResultContracts.OpenDocument()) { uri ->
        if (uri != null) run(R.string.import_failed) {
            val text = context.contentResolver.openInputStream(uri)!!.use { s ->
                val bytes = s.readNBytesCompat(Backup.MAX_BYTES + 1)
                require(bytes.size <= Backup.MAX_BYTES) { "too big" }
                bytes.decodeToString()
            }
            val r = app.library.merge(Backup.parse(text))
            context.getString(R.string.import_done, r.favorites, r.playlists, r.plays)
        }
    }
    val create = rememberLauncherForActivityResult(ActivityResultContracts.CreateDocument("application/json")) { uri ->
        if (uri != null) run(R.string.export_failed) {
            val json = app.library.backup().toJson()
            context.contentResolver.openOutputStream(uri, "wt")!!.use { it.write(json.encodeToByteArray()) }
            context.getString(R.string.export_done)
        }
    }
    Card(stringResource(R.string.library_file)) {
        Text(stringResource(R.string.library_file_hint), color = colors.muted, fontSize = 12.5.sp)
        Row(horizontalArrangement = Arrangement.spacedBy(10.dp)) {
            OutlinedButton({ open.launch(arrayOf("application/json", "application/octet-stream", "text/plain")) }) {
                Text(stringResource(R.string.import_file))
            }
            OutlinedButton({ create.launch("vybe-library.json") }) { Text(stringResource(R.string.export_file)) }
        }
        message?.let { Text(it, color = if (failed) colors.danger else colors.ok) }
    }
}

private fun InputStream.readNBytesCompat(limit: Int): ByteArray {
    val out = ByteArrayOutputStream()
    val buffer = ByteArray(64 * 1024)
    while (out.size() < limit) {
        val n = read(buffer, 0, minOf(buffer.size, limit - out.size()))
        if (n < 0) break
        out.write(buffer, 0, n)
    }
    return out.toByteArray()
}
