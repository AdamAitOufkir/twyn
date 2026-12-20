package app.tandem.android.ui

import android.content.Intent
import android.graphics.Color
import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.SystemBarStyle
import androidx.activity.compose.BackHandler
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.isImeVisible
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.selection.selectableGroup
import androidx.compose.material3.SnackbarHost
import androidx.compose.material3.SnackbarHostState
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.compose.LifecycleEventEffect
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import app.tandem.android.core.Core
import app.tandem.android.core.Updates
import app.tandem.android.core.WallpaperSync
import kotlinx.coroutines.launch

class MainActivity : ComponentActivity() {
    private var requested by mutableStateOf<String?>(null)

    override fun onCreate(savedInstanceState: Bundle?) {
        // Always a dark window, so always light status and navigation icons.
        enableEdgeToEdge(SystemBarStyle.dark(Color.TRANSPARENT), SystemBarStyle.dark(Color.TRANSPARENT))
        super.onCreate(savedInstanceState)
        requested = intent?.getStringExtra(EXTRA_SCREEN)
        setContent {
            val prefs by Core.prefs.values.collectAsStateWithLifecycle()
            val wall by WallpaperSync.wall.collectAsStateWithLifecycle()
            TandemTheme(AppTheme.of(prefs.theme), wall) { AppRoot(requested) { requested = null } }
        }
    }

    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        requested = intent.getStringExtra(EXTRA_SCREEN)
    }

    override fun onResume() {
        super.onResume()
        // Opening the app is a good moment to (re)connect: event-driven, not polling.
        Core.setForeground(true)
        Core.connectSoon()
        // Also picks up a wallpaper that changed while the app was closed.
        WallpaperSync.loadOwn()
        Core.scope.launch { Updates.checkIfDue() }
    }

    override fun onPause() {
        Core.setForeground(false)
        super.onPause()
    }

    companion object {
        const val EXTRA_SCREEN = "screen"
    }
}

enum class Tab(val label: String, val icon: Glyph) {
    Home("Home", Ico.Home),
    History("History", Ico.History),
    Touchpad("Touchpad", Ico.Touchpad),
    Settings("Settings", Ico.Settings),
}

@OptIn(ExperimentalLayoutApi::class)
@Composable
fun AppRoot(requested: String?, consumed: () -> Unit) {
    val peers by Core.peers.collectAsStateWithLifecycle()
    val prefs by Core.prefs.values.collectAsStateWithLifecycle()
    val node by Core.node.collectAsStateWithLifecycle()
    val startError by Core.startError.collectAsStateWithLifecycle()
    var tab by remember { mutableStateOf(Tab.Home) }
    val snack = remember { SnackbarHostState() }

    LaunchedEffect(requested) {
        if (requested == "touchpad") tab = Tab.Touchpad
        if (requested != null) consumed()
    }
    LaunchedEffect(Unit) { Core.messages.collect { snack.showSnackbar(it) } }

    // Already paired (for example after updating from 0.2.0) but without local network
    // access: Android would block every connection to the PC, so ask once at start.
    // Asked each time the app comes to the screen, so a prompt that was dismissed (for
    // example by the screen turning off) is shown again. After a "Don't allow" it stops
    // asking; Home then explains what is missing.
    val ctx = LocalContext.current
    var asking by remember { mutableStateOf(false) }
    var declined by remember { mutableStateOf(false) }
    val localNet = rememberLauncherForActivityResult(ActivityResultContracts.RequestPermission()) { ok ->
        asking = false
        if (ok) Core.connectSoon() else declined = true
    }
    fun askLocalNetwork() {
        if (peers.isNotEmpty() && needsLocalNetwork(ctx) && !asking && !declined) {
            asking = true
            localNet.launch(LOCAL_NETWORK)
        }
    }
    LifecycleEventEffect(Lifecycle.Event.ON_RESUME) { askLocalNetwork() }
    LaunchedEffect(peers.isNotEmpty()) { askLocalNetwork() }

    // So that the rings slide apart after unpairing, but not on a first start.
    var wasLinked by remember { mutableStateOf(false) }
    LaunchedEffect(peers.isNotEmpty()) { if (peers.isNotEmpty()) wasLinked = true }

    when {
        startError != null -> Centered("Couldn't start: $startError")
        node == null -> Centered("Starting…")
        peers.isEmpty() -> PairScreen(wasLinked)
        !prefs.onboarded -> PermissionsScreen(onDone = { Core.prefs.setOnboarded(true) })
        else -> {
            BackHandler(enabled = tab != Tab.Home) { tab = Tab.Home }
            Column(Modifier.fillMaxSize().imePadding()) {
                Box(Modifier.weight(1f)) {
                    when (tab) {
                        Tab.Home -> HomeScreen()
                        Tab.History -> HistoryScreen()
                        Tab.Touchpad -> TouchpadScreen()
                        Tab.Settings -> SettingsScreen()
                    }
                    SnackbarHost(snack, Modifier.align(Alignment.BottomCenter))
                }
                // The keyboard needs the room.
                if (!WindowInsets.isImeVisible) TabBar(tab) { tab = it }
            }
        }
    }
}

/** The selected tab has its icon filled in; nothing is drawn behind it. */
@Composable
fun TabBar(tab: Tab, onTab: (Tab) -> Unit) {
    val skin = LocalSkin.current
    Column(Modifier.background(skin.bar)) {
        Line()
        Row(Modifier.fillMaxWidth().selectableGroup().padding(start = 8.dp, end = 8.dp, top = 7.dp).navigationBarsPadding()) {
            Tab.entries.forEach { t ->
                val on = t == tab
                Column(
                    Modifier.weight(1f).heightIn(min = 60.dp)
                        .selectable(on, interactionSource = null, indication = null, role = Role.Tab) { onTab(t) },
                    horizontalAlignment = Alignment.CenterHorizontally,
                    verticalArrangement = Arrangement.spacedBy(3.dp, Alignment.CenterVertically),
                ) {
                    Ic(t.icon, 26.dp, if (on) skin.accent else Ink, look = if (on) Look.Solid else Look.Line)
                    Text(t.label, fontSize = 12.sp, lineHeight = 16.sp, fontWeight = if (on) FontWeight.SemiBold else FontWeight.Medium)
                }
            }
        }
    }
}
