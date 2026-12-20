package app.tandem.android.core

import android.content.Context
import android.content.SharedPreferences
import androidx.core.content.edit
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow

/** User settings. Exposed as a StateFlow so screens recompose on change. */
class Prefs(ctx: Context) {
    private val sp: SharedPreferences = ctx.getSharedPreferences("tandem", Context.MODE_PRIVATE)

    data class Values(
        val mirrorNotifications: Boolean,
        val applyClipboard: Boolean,
        val sendScreenshots: Boolean,
        val historyDays: Int,
        val saveTreeUri: String?,
        val mutedApps: Set<String>,
        val onboarded: Boolean,
        val sendWallpaper: Boolean,
        val theme: String,
    )

    private fun read() = Values(
        mirrorNotifications = sp.getBoolean("mirror", true),
        applyClipboard = sp.getBoolean("apply_clip", true),
        sendScreenshots = sp.getBoolean("send_shots", false),
        historyDays = sp.getInt("history_days", 30),
        saveTreeUri = sp.getString("save_tree", null),
        mutedApps = sp.getStringSet("muted", emptySet()) ?: emptySet(),
        onboarded = sp.getBoolean("onboarded", false),
        sendWallpaper = sp.getBoolean("send_wallpaper", false),
        theme = sp.getString("theme", null) ?: "dark",
    )

    private val _v = MutableStateFlow(read())
    val values: StateFlow<Values> = _v
    val v get() = _v.value

    fun update(f: SharedPreferences.Editor.() -> Unit) {
        sp.edit(commit = true) { f() }
        _v.value = read()
    }

    fun setMirror(on: Boolean) = update { putBoolean("mirror", on) }
    fun setApplyClipboard(on: Boolean) = update { putBoolean("apply_clip", on) }
    fun setSendScreenshots(on: Boolean) = update { putBoolean("send_shots", on) }
    fun setHistoryDays(d: Int) = update { putInt("history_days", d) }
    fun setSaveTree(uri: String?) = update { if (uri == null) remove("save_tree") else putString("save_tree", uri) }
    fun setOnboarded(on: Boolean) = update { putBoolean("onboarded", on) }
    fun setTheme(id: String) = update { putString("theme", id) }
    fun setSendWallpaper(on: Boolean) = update { putBoolean("send_wallpaper", on) }

    /** Small bookkeeping values that screens don't show. */
    fun string(key: String): String? = sp.getString(key, null)
    fun setString(key: String, value: String) = sp.edit { putString(key, value) }
    fun setMuted(pkg: String, muted: Boolean) = update {
        val s = (sp.getStringSet("muted", emptySet()) ?: emptySet()).toMutableSet()
        if (muted) s.add(pkg) else s.remove(pkg)
        putStringSet("muted", s)
    }
}
