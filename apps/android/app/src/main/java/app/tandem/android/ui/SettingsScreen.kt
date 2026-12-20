package app.tandem.android.ui

import android.content.Intent
import android.net.Uri
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.selection.selectableGroup
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.ColorFilter
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.compose.LifecycleEventEffect
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import app.tandem.android.R
import app.tandem.android.core.Core
import app.tandem.android.core.Prefs
import app.tandem.android.core.ReceivedFilesImpl
import app.tandem.android.core.Updates
import app.tandem.android.core.WallpaperSync
import app.tandem.android.core.statusText
import app.tandem.android.service.LinkService
import app.tandem.android.service.NotifListener
import app.tandem.android.service.ScreenshotWatcher
import kotlinx.coroutines.launch
import uniffi.tandem_ffi.PeerInfo

private val KEEP = listOf(7 to "1 week", 30 to "1 month", 365 to "1 year", 0 to "Forever")

@Composable
fun SettingsScreen() {
    val ctx = LocalContext.current
    val appName = stringResource(R.string.app_name)
    val scope = rememberCoroutineScope()
    val prefs by Core.prefs.values.collectAsStateWithLifecycle()
    val peers by Core.peers.collectAsStateWithLifecycle()
    val wall by WallpaperSync.wall.collectAsStateWithLifecycle()
    var tick by remember { mutableIntStateOf(0) }
    LifecycleEventEffect(Lifecycle.Event.ON_RESUME) { tick++ }
    var unpairing by remember { mutableStateOf<PeerInfo?>(null) }
    var choosingDays by remember { mutableStateOf(false) }
    var updateText by remember { mutableStateOf<String?>(null) }
    val shotsAllowed = remember(tick) { ScreenshotWatcher.allowed(ctx) }
    val wallAllowed = remember(tick) { WallpaperSync.allowed() }
    // Back from the "All files access" page: send (or clear) with the new access.
    LaunchedEffect(wallAllowed) { if (prefs.sendWallpaper) WallpaperSync.refresh() }

    val photoAccess = rememberLauncherForActivityResult(ActivityResultContracts.RequestPermission()) { ok ->
        tick++
        if (ok) {
            Core.prefs.setSendScreenshots(true)
            LinkService.start(ctx)
        } else {
            Core.say("Choose “Allow all” so $appName can see new screenshots")
        }
    }
    val tree = rememberLauncherForActivityResult(ActivityResultContracts.OpenDocumentTree()) { uri ->
        if (uri != null) {
            ctx.contentResolver.takePersistableUriPermission(uri, Intent.FLAG_GRANT_READ_URI_PERMISSION or Intent.FLAG_GRANT_WRITE_URI_PERMISSION)
            Core.prefs.setSaveTree(uri.toString())
        }
    }

    SettingsView(
        prefs = prefs,
        peers = peers,
        wall = wall?.image,
        wallAllowed = wallAllowed,
        listener = remember(tick) { NotifListener.hasAccess(ctx) },
        shotsAllowed = shotsAllowed,
        battery = remember(tick) { ignoringBattery(ctx) },
        updates = if (Updates.enabled) updateText ?: "Checked when you open $appName" else null,
        version = remember { ctx.packageManager.getPackageInfo(ctx.packageName, 0).versionName ?: "" },
        device = Core.deviceName,
        onTheme = { t ->
            Core.prefs.setTheme(t.id)
            WallpaperSync.loadOwn()
        },
        onWallAccess = { ctx.startActivity(WallpaperSync.accessIntent(ctx)) },
        onSendWallpaper = { on ->
            Core.prefs.setSendWallpaper(on)
            if (on && !wallAllowed) ctx.startActivity(WallpaperSync.accessIntent(ctx)) else WallpaperSync.settingChanged()
        },
        onMirror = { on ->
            Core.prefs.setMirror(on)
            if (on && !NotifListener.hasAccess(ctx)) ctx.startActivity(NotifListener.settingsIntent(ctx))
        },
        onShots = { on ->
            if (on && !shotsAllowed) {
                photoAccess.launch(ScreenshotWatcher.permission)
            } else {
                Core.prefs.setSendScreenshots(on)
                LinkService.start(ctx)
            }
        },
        onClip = { Core.prefs.setApplyClipboard(it) },
        onFolder = { tree.launch(null) },
        onFolderReset = { Core.prefs.setSaveTree(null) },
        onDays = { choosingDays = true },
        onUnpair = { unpairing = it },
        onBattery = { ctx.startActivity(requestBatteryIntent(ctx)) },
        onCheck = {
            updateText = "Checking…"
            scope.launch { updateText = Updates.checkNow() }
        },
    )

    unpairing?.let { p ->
        Ask("Unpair ${p.name}?", "You'll need to scan a new code to link again.", "Unpair", { unpairing = null }) {
            Core.scope.launch { runCatching { Core.unpair(p.id) } }
        }
    }
    if (choosingDays) {
        KeepDialog(prefs.historyDays, { choosingDays = false }) { d ->
            Core.prefs.setHistoryDays(d)
            Core.node.value?.historyPrune(d.toUInt())
        }
    }
}

@Composable
fun SettingsView(
    prefs: Prefs.Values,
    peers: List<PeerInfo>,
    wall: ImageBitmap?,
    wallAllowed: Boolean,
    listener: Boolean,
    shotsAllowed: Boolean,
    battery: Boolean,
    updates: String?,
    version: String,
    device: String,
    onTheme: (AppTheme) -> Unit,
    onWallAccess: () -> Unit,
    onSendWallpaper: (Boolean) -> Unit,
    onMirror: (Boolean) -> Unit,
    onShots: (Boolean) -> Unit,
    onClip: (Boolean) -> Unit,
    onFolder: () -> Unit,
    onFolderReset: () -> Unit,
    onDays: () -> Unit,
    onUnpair: (PeerInfo) -> Unit,
    onBattery: () -> Unit,
    onCheck: () -> Unit,
) {
    val skin = LocalSkin.current
    val appName = stringResource(R.string.app_name)
    val theme = AppTheme.of(prefs.theme)
    Column(Modifier.fillMaxSize().verticalScroll(rememberScrollState()).statusBarsPadding().padding(horizontal = 20.dp)) {
        Title("Settings", Modifier.padding(top = 24.dp))

        Heading("Appearance")
        Panel {
            Row(
                Modifier.fillMaxWidth().selectableGroup().padding(start = 12.dp, end = 12.dp, top = 18.dp, bottom = 14.dp),
                horizontalArrangement = Arrangement.SpaceBetween,
            ) { AppTheme.entries.forEach { t -> ThemeTile(t, t == theme, wall, Modifier.weight(1f)) { onTheme(t) } } }
            if (theme == AppTheme.Wallpaper && wall == null) {
                Line()
                if (wallAllowed) {
                    Setting(Ico.Image, "Your wallpaper can't be read", "Live wallpapers don't work here. This looks like Dark for now.")
                } else {
                    Setting(
                        Ico.Image, "Allow access to your wallpaper",
                        "Android only shows it to apps with “All files access”. $appName reads nothing else with it.",
                    ) { Btn("Allow", onWallAccess, primary = true, height = 48.dp, small = true) }
                }
            }
            Line()
            Setting(
                Ico.Pc, "Send wallpaper to the PC",
                if (prefs.sendWallpaper && !wallAllowed) "Needs “All files access”. Turn it on again to allow." else "For its Phone wallpaper theme",
            ) { Toggle(prefs.sendWallpaper && wallAllowed, "Send wallpaper to the PC", onSendWallpaper) }
        }

        Heading("Sync")
        Panel {
            Setting(
                Ico.Bell, "Notifications",
                if (prefs.mirrorNotifications && !listener) "Needs notification access. Turn it on again to allow." else "Show and answer them on the PC",
            ) { Toggle(prefs.mirrorNotifications && listener, "Notifications", onMirror) }
            Line()
            Setting(Ico.Shot, "Screenshots", "Ready to paste on the PC") { Toggle(prefs.sendScreenshots && shotsAllowed, "Screenshots", onShots) }
            Line()
            Setting(Ico.Clip, "Clipboard from the PC", "Copy there, paste here") { Toggle(prefs.applyClipboard, "Clipboard from the PC", onClip) }
        }
        Small(
            "Android lets only the app on screen read the clipboard. To send this phone's, use the button on Home, the widget, or the $appName tile in Quick Settings.",
            Modifier.padding(top = 10.dp),
        )

        Heading("Files and history")
        Panel {
            val folder = prefs.saveTreeUri?.let { Uri.parse(it).lastPathSegment?.substringAfter(':')?.ifEmpty { null } ?: "Chosen folder" }
            Setting(
                Ico.Folder, "Save files to",
                folder ?: "Photos in Gallery, the rest in Download/${ReceivedFilesImpl.APP_FOLDER}",
                onClick = onFolder,
            ) { if (folder != null) Btn("Reset", onFolderReset, height = 48.dp, small = true) else Ic(Ico.Chevron, 18.dp, skin.soft) }
            Line()
            Setting(Ico.History, "Keep history for", KEEP.firstOrNull { it.first == prefs.historyDays }?.second ?: "${prefs.historyDays} days", onClick = onDays) {
                Ic(Ico.Chevron, 18.dp, skin.soft)
            }
        }

        Heading("Connection")
        Panel {
            peers.forEach { p ->
                Setting(Ico.Pc, p.name, p.statusText()) { Btn("Unpair", { onUnpair(p) }, height = 48.dp, small = true) }
                Line()
            }
            Setting(Ico.Battery, "Stay connected in the background", if (battery) "Allowed" else "Android may put the link to sleep") {
                if (battery) Ic(Ico.Check, 22.dp, Good) else Btn("Allow", onBattery, height = 48.dp, small = true)
            }
            if (updates != null) {
                Line()
                Setting(Ico.Refresh, "Updates", updates) { Btn("Check", onCheck, height = 48.dp, small = true) }
            }
        }
        Text(
            "$appName $version · end-to-end encrypted · $device",
            Modifier.padding(top = 18.dp, bottom = 24.dp),
            color = skin.soft,
            fontSize = 13.sp,
            lineHeight = 18.sp,
        )
    }
}

@Composable
private fun Setting(icon: Glyph, title: String, sub: String, onClick: (() -> Unit)? = null, trail: @Composable (() -> Unit)? = null) {
    Item(
        title, sub,
        titleLines = 2,
        lead = { Ic(icon, 27.dp, Ink, LocalSkin.current.accent) },
        onClick = onClick,
        trail = trail?.let { t -> { t() } },
    )
}

@Composable
private fun ThemeTile(t: AppTheme, on: Boolean, wall: ImageBitmap?, modifier: Modifier, onClick: () -> Unit) {
    val skin = LocalSkin.current
    val shape = RoundedCornerShape(14.dp)
    Column(
        modifier.selectable(on, interactionSource = null, indication = null, role = Role.RadioButton, onClick = onClick),
        horizontalAlignment = Alignment.CenterHorizontally,
    ) {
        // The ring of the chosen one sits just outside the picture.
        Box(Modifier.border(2.dp, if (on) skin.accent else Color.Transparent, RoundedCornerShape(18.dp)).padding(4.dp)) {
            Box(
                Modifier.size(52.dp, 88.dp).clip(shape).background(Color(0xFF1A1A1D))
                    .border(1.dp, Color.White.copy(alpha = if (on) 0f else 0.2f), shape),
                contentAlignment = Alignment.Center,
            ) {
                when (t) {
                    AppTheme.Dark -> Pic(Art.dusk, remember { tone(0.7f, 0.45f) })
                    AppTheme.Dusk -> Pic(Art.dusk)
                    AppTheme.Coast -> Pic(Art.coast)
                    AppTheme.Wallpaper -> if (wall != null) Pic(wall) else Ic(Ico.Image, 26.dp, Ink, skin.accent)
                    AppTheme.Plain -> Column(Modifier.fillMaxSize().padding(horizontal = 7.dp), verticalArrangement = Arrangement.spacedBy(5.dp)) {
                        Spacer(Modifier.height(13.dp))
                        Box(Modifier.fillMaxWidth().height(18.dp).background(Color(0xFF33333A), RoundedCornerShape(5.dp)))
                        Box(Modifier.fillMaxWidth().height(28.dp).background(Color(0xFF2A2A2F), RoundedCornerShape(5.dp)))
                    }
                }
            }
        }
        Text(
            t.label,
            Modifier.padding(top = 4.dp),
            color = if (on) Ink else skin.soft,
            fontSize = 12.sp,
            lineHeight = 16.sp,
            maxLines = 1,
            fontWeight = if (on) FontWeight.SemiBold else FontWeight.Normal,
        )
    }
}

@Composable
private fun Pic(b: ImageBitmap, filter: ColorFilter? = null) =
    Image(b, null, Modifier.fillMaxSize(), alignment = Alignment.TopCenter, contentScale = ContentScale.Crop, colorFilter = filter)

@Composable
private fun KeepDialog(now: Int, close: () -> Unit, onPick: (Int) -> Unit) {
    AlertDialog(
        onDismissRequest = close,
        title = { Text("Keep history for") },
        text = {
            Column(Modifier.selectableGroup()) {
                KEEP.forEach { (d, label) ->
                    Row(
                        Modifier.fillMaxWidth().clip(RoundedCornerShape(12.dp))
                            .selectable(now == d, role = Role.RadioButton) {
                                onPick(d)
                                close()
                            }.heightIn(min = 52.dp).padding(horizontal = 8.dp),
                        horizontalArrangement = Arrangement.SpaceBetween,
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        Text(label, color = Ink)
                        if (now == d) Ic(Ico.Check, 22.dp, LocalSkin.current.accent)
                    }
                }
            }
        },
        confirmButton = { TextBtn("Cancel", close) },
    )
}
