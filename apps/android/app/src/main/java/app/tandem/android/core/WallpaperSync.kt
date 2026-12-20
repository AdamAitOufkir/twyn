package app.tandem.android.core

import android.app.WallpaperManager
import android.content.Context
import android.content.Intent
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.graphics.drawable.BitmapDrawable
import android.graphics.drawable.Drawable
import android.net.Uri
import android.os.Build
import android.os.Environment
import android.os.Handler
import android.os.Looper
import android.provider.Settings
import android.util.Log
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.asImageBitmap
import app.tandem.android.ui.AppTheme
import app.tandem.android.ui.Wall
import java.io.ByteArrayOutputStream
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import java.security.MessageDigest
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import uniffi.tandem_ffi.WallpaperSlot

/**
 * Sends a small copy of the phone's home and lock screen wallpapers to the PC,
 * which blurs one of them behind its window. Only while the user has it on.
 *
 * Android 13+ hands the real wallpaper only to apps with "All files access"
 * (MANAGE_EXTERNAL_STORAGE); everyone else gets the system default. So this
 * stays off until the user turns it on and grants that access.
 *
 * The same access lets this app use the wallpaper for its own "Wallpaper" theme.
 */
object WallpaperSync {
    private const val TAG = "TwynWallpaper"
    private const val MAX_SIDE = 720
    private var job: Job? = null
    private var listening = false
    private val _wall = MutableStateFlow<Wall?>(null)

    /** The home screen wallpaper for the app's own background; null until it can be read. */
    val wall: StateFlow<Wall?> = _wall
    private var own: Job? = null

    fun allowed(): Boolean = Environment.isExternalStorageManager()

    fun accessIntent(ctx: Context) = Intent(
        Settings.ACTION_MANAGE_APP_ALL_FILES_ACCESS_PERMISSION,
        Uri.parse("package:${ctx.packageName}"),
    )

    /** The PC greeted us on a new link: protocol 2 and up understands wallpapers. */
    fun onHello(protocol: Int) {
        if (protocol >= 2) sendSoon(force = false)
    }

    /** The setting changed: send now (or clear the PC's copy). */
    fun settingChanged() = sendSoon(force = true)

    /** Send only what the PC doesn't have yet (after access was granted, say). */
    fun refresh() = sendSoon(force = false)

    /** Listen for wallpaper changes while the link service runs. */
    fun watch(ctx: Context) {
        if (listening) return
        listening = true
        val wm = WallpaperManager.getInstance(ctx)
        wm.addOnColorsChangedListener({ _, _ -> sendSoon(force = false); loadOwn() }, Handler(Looper.getMainLooper()))
    }

    /** (Re)read the wallpaper for the app's own theme, if that theme is on. */
    fun loadOwn() {
        if (AppTheme.of(Core.prefs.v.theme) != AppTheme.Wallpaper || !allowed()) return
        own?.cancel()
        own = Core.scope.launch {
            val bmp = picture(WallpaperManager.FLAG_SYSTEM) ?: return@launch
            // Colors can't be read from a bitmap that lives in graphics memory.
            val small = scale(bmp).let { if (it.config == Bitmap.Config.HARDWARE) it.copy(Bitmap.Config.ARGB_8888, false) else it }
            val (bright, accent) = WallColors.analyze(small)
            _wall.value = Wall(small.asImageBitmap(), bright, Color(accent))
        }
    }

    private fun sendSoon(force: Boolean) {
        job?.cancel()
        job = Core.scope.launch {
            delay(600) // a wallpaper change fires once per screen
            runCatching { send(force) }.onFailure { Log.w(TAG, "wallpaper not sent", it) }
        }
    }

    private suspend fun send(force: Boolean) {
        val node = Core.node()
        val pc = Core.pc ?: return
        if (!pc.link.connected) return
        val on = Core.prefs.v.sendWallpaper && allowed()
        val home = if (on) read(WallpaperManager.FLAG_SYSTEM) else null
        val lock = if (on) read(WallpaperManager.FLAG_LOCK) ?: home else null
        for ((slot, bytes) in listOf(WallpaperSlot.HOME to home, WallpaperSlot.LOCK to lock)) {
            val data = bytes ?: ByteArray(0)
            val key = "wall_${pc.id}_${slot.name}"
            val hash = sha(data)
            if (!force && Core.prefs.string(key) == hash) continue
            if (node.sendWallpaper(slot, "image/jpeg", data)) Core.prefs.setString(key, hash)
        }
    }

    /** A JPEG at most 720 px on the long side, or null (live wallpaper, no access). */
    private fun read(which: Int): ByteArray? {
        val scaled = scale(picture(which) ?: return null)
        return ByteArrayOutputStream().use { out ->
            scaled.compress(Bitmap.CompressFormat.JPEG, 80, out)
            out.toByteArray()
        }
    }

    private fun picture(which: Int): Bitmap? {
        val wm = WallpaperManager.getInstance(Core.ctx)
        return try {
            wm.getWallpaperFile(which)?.use { pfd ->
                val bytes = java.io.FileInputStream(pfd.fileDescriptor).readBytes()
                val bounds = BitmapFactory.Options().apply { inJustDecodeBounds = true }
                BitmapFactory.decodeByteArray(bytes, 0, bytes.size, bounds)
                var sample = 1
                while (maxOf(bounds.outWidth, bounds.outHeight) / (sample * 2) >= MAX_SIDE) sample *= 2
                BitmapFactory.decodeByteArray(bytes, 0, bytes.size, BitmapFactory.Options().apply { inSampleSize = sample })
            } ?: if (which == WallpaperManager.FLAG_SYSTEM) drawable(wm) else null
        } catch (e: Exception) {
            Log.w(TAG, "can't read wallpaper $which", e)
            null
        }
    }

    private fun drawable(wm: WallpaperManager): Bitmap? {
        val d: Drawable = (if (Build.VERSION.SDK_INT >= 34) wm.getDrawable(WallpaperManager.FLAG_SYSTEM) else wm.drawable) ?: return null
        return (d as? BitmapDrawable)?.bitmap
    }

    private fun scale(b: Bitmap): Bitmap {
        val side = maxOf(b.width, b.height)
        if (side <= MAX_SIDE) return b
        val f = MAX_SIDE.toFloat() / side
        return Bitmap.createScaledBitmap(b, (b.width * f).toInt().coerceAtLeast(1), (b.height * f).toInt().coerceAtLeast(1), true)
    }

    private fun sha(b: ByteArray) = MessageDigest.getInstance("SHA-256").digest(b).joinToString("") { "%02x".format(it) }
}
