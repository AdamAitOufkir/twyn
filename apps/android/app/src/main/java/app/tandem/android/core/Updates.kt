package app.tandem.android.core

import app.tandem.android.BuildConfig
import java.net.HttpURLConnection
import java.net.URL
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.withContext
import org.json.JSONObject

/**
 * "Update available" check against the GitHub releases of [BuildConfig.GITHUB_REPO].
 * Runs only when the app comes to the screen, at most every 6 hours. Never in
 * the background. Local builds (version ends in "-dev") don't check.
 */
object Updates {
    data class Available(val version: String, val apkUrl: String, val pageUrl: String)

    private const val MIN_INTERVAL_MS = 6 * 3600 * 1000L
    private val _available = MutableStateFlow<Available?>(null)
    val available: StateFlow<Available?> = _available.asStateFlow()

    @Volatile private var lastCheck = 0L
    @Volatile private var dismissed: String? = null

    val enabled: Boolean
        get() = BuildConfig.GITHUB_REPO.isNotBlank() && !BuildConfig.VERSION_NAME.contains("dev")

    /** Called when the app opens. Cheap: returns at once if checked recently. */
    suspend fun checkIfDue() {
        if (!enabled || System.currentTimeMillis() - lastCheck < MIN_INTERVAL_MS) return
        runCatching { check() }
    }

    /** "Check for updates" in Settings. Returns a sentence for the user. */
    suspend fun checkNow(): String {
        if (!enabled) return "This build doesn't check for updates."
        return runCatching { check() }.fold(
            onSuccess = { it?.let { u -> "Version ${u.version} is available." } ?: "You have the latest version." },
            onFailure = { "Couldn't check for updates. Try again later." },
        )
    }

    fun dismiss() {
        dismissed = _available.value?.version
        _available.value = null
    }

    private suspend fun check(): Available? = withContext(Dispatchers.IO) {
        lastCheck = System.currentTimeMillis()
        val c = URL("https://api.github.com/repos/${BuildConfig.GITHUB_REPO}/releases/latest").openConnection() as HttpURLConnection
        try {
            c.connectTimeout = 10_000
            c.readTimeout = 10_000
            c.setRequestProperty("Accept", "application/vnd.github+json")
            c.setRequestProperty("User-Agent", "Twyn-Android")
            if (c.responseCode == 404) return@withContext null // no release yet
            if (c.responseCode != 200) error("HTTP ${c.responseCode}")
            val json = JSONObject(c.inputStream.bufferedReader().use { it.readText() })
            val version = json.getString("tag_name").removePrefix("v")
            val page = json.getString("html_url")
            val assets = json.getJSONArray("assets")
            val apk = (0 until assets.length()).map { assets.getJSONObject(it) }
                .firstOrNull { it.getString("name").endsWith(".apk") }
                ?.getString("browser_download_url") ?: page
            val update = if (isNewer(version, BuildConfig.VERSION_NAME) && version != dismissed) Available(version, apk, page) else null
            _available.value = update
            update
        } finally {
            c.disconnect()
        }
    }

    /** Compares dotted versions numerically: 0.10.0 is newer than 0.9.3. */
    fun isNewer(candidate: String, current: String): Boolean {
        fun parts(v: String) = v.substringBefore('-').split('.').map { it.toIntOrNull() ?: 0 }
        val a = parts(candidate)
        val b = parts(current)
        for (i in 0 until maxOf(a.size, b.size)) {
            val x = a.getOrElse(i) { 0 }
            val y = b.getOrElse(i) { 0 }
            if (x != y) return x > y
        }
        return false
    }
}
