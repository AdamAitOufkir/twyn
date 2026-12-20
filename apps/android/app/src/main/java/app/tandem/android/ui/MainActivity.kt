package app.tandem.android.ui

import android.content.Intent
import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.compose.BackHandler
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.NavigationBar
import androidx.compose.material3.NavigationBarItem
import androidx.compose.material3.Scaffold
import androidx.compose.material3.SnackbarHost
import androidx.compose.material3.SnackbarHostState
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.compose.LifecycleEventEffect
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import app.tandem.android.core.Core
import app.tandem.android.core.Updates
import kotlinx.coroutines.launch

class MainActivity : ComponentActivity() {
    private var requested by mutableStateOf<String?>(null)

    override fun onCreate(savedInstanceState: Bundle?) {
        enableEdgeToEdge()
        super.onCreate(savedInstanceState)
        requested = intent?.getStringExtra(EXTRA_SCREEN)
        setContent { TandemTheme { AppRoot(requested) { requested = null } } }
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

enum class Tab(val label: String) { Home("Home"), History("History"), Touchpad("Touchpad"), Settings("Settings") }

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

    when {
        startError != null -> Centered("Couldn't start: $startError")
        node == null -> Centered("Starting…")
        peers.isEmpty() -> PairScreen()
        !prefs.onboarded -> PermissionsScreen(onDone = { Core.prefs.setOnboarded(true) })
        else -> {
            BackHandler(enabled = tab != Tab.Home) { tab = Tab.Home }
            Scaffold(
                snackbarHost = { SnackbarHost(snack) },
                bottomBar = {
                    NavigationBar {
                        Tab.entries.forEach { t ->
                            NavigationBarItem(
                                selected = tab == t,
                                onClick = { tab = t },
                                icon = {
                                    Ic(
                                        when (t) {
                                            Tab.Home -> Ico.Home
                                            Tab.History -> Ico.History
                                            Tab.Touchpad -> Ico.Touchpad
                                            Tab.Settings -> Ico.Settings
                                        },
                                    )
                                },
                                label = { Text(t.label) },
                            )
                        }
                    }
                },
            ) { pad ->
                Box(Modifier.fillMaxSize().padding(pad)) {
                    when (tab) {
                        Tab.Home -> HomeScreen(openTouchpad = { tab = Tab.Touchpad })
                        Tab.History -> HistoryScreen()
                        Tab.Touchpad -> TouchpadScreen()
                        Tab.Settings -> SettingsScreen()
                    }
                }
            }
        }
    }
}
