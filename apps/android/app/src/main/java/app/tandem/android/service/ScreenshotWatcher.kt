package app.tandem.android.service

import android.Manifest
import android.content.ContentUris
import android.content.Context
import android.content.pm.PackageManager
import android.database.ContentObserver
import android.net.Uri
import android.os.Handler
import android.os.Looper
import android.provider.MediaStore
import android.util.Log
import androidx.core.content.ContextCompat
import app.tandem.android.core.Core
import kotlinx.coroutines.launch
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock

/**
 * Sends new screenshots to the PC's clipboard. Event-driven: Android calls us
 * when the media store changes (no polling, no wake locks). We then look only
 * at images added in the last few seconds under a Screenshots folder.
 */
class ScreenshotWatcher(private val ctx: Context) {
    private var registered = false
    private val lock = Mutex()
    private val sent = ArrayDeque<Long>()

    private val observer = object : ContentObserver(Handler(Looper.getMainLooper())) {
        override fun onChange(selfChange: Boolean, uris: Collection<Uri>, flags: Int) = check()
        override fun onChange(selfChange: Boolean, uri: Uri?) = check()
    }

    /** Start or stop to match the setting and the permission. */
    fun sync() {
        val want = Core.prefs.v.sendScreenshots && allowed(ctx)
        if (want && !registered) {
            ctx.contentResolver.registerContentObserver(MediaStore.Images.Media.EXTERNAL_CONTENT_URI, true, observer)
            registered = true
        } else if (!want && registered) {
            stop()
        }
    }

    fun stop() {
        if (registered) runCatching { ctx.contentResolver.unregisterContentObserver(observer) }
        registered = false
    }

    private fun check() {
        Core.scope.launch {
            lock.withLock {
                if (!Core.prefs.v.sendScreenshots || !Core.paired) return@withLock
                for ((id, mime) in newScreenshots()) {
                    if (id in sent) continue
                    sent.addLast(id)
                    if (sent.size > 20) sent.removeFirst()
                    send(id, mime)
                }
            }
        }
    }

    private fun newScreenshots(): List<Pair<Long, String>> {
        val since = System.currentTimeMillis() / 1000 - 20
        val out = mutableListOf<Pair<Long, String>>()
        ctx.contentResolver.query(
            MediaStore.Images.Media.EXTERNAL_CONTENT_URI,
            arrayOf(MediaStore.Images.Media._ID, MediaStore.Images.Media.MIME_TYPE, MediaStore.Images.Media.SIZE),
            "${MediaStore.Images.Media.DATE_ADDED} >= ? AND ${MediaStore.Images.Media.IS_PENDING} = 0 AND " +
                "(${MediaStore.Images.Media.RELATIVE_PATH} LIKE ? OR ${MediaStore.Images.Media.DISPLAY_NAME} LIKE ?)",
            arrayOf(since.toString(), "%Screenshot%", "Screenshot%"),
            "${MediaStore.Images.Media.DATE_ADDED} DESC",
        )?.use { c ->
            while (c.moveToNext() && out.size < 3) {
                val size = c.getLong(2)
                if (size in 1..MAX_BYTES) out += c.getLong(0) to (c.getString(1) ?: "image/png")
            }
        }
        return out
    }

    private suspend fun send(id: Long, mime: String) {
        val uri = ContentUris.withAppendedId(MediaStore.Images.Media.EXTERNAL_CONTENT_URI, id)
        val bytes = runCatching { ctx.contentResolver.openInputStream(uri)?.use { it.readBytes() } }.getOrNull() ?: return
        val result = Core.sendClipboardImage(mime, bytes)
        Log.i("Tandem", "screenshot $id: $result")
    }

    companion object {
        private const val MAX_BYTES = 12L * 1024 * 1024

        val permission = Manifest.permission.READ_MEDIA_IMAGES

        fun allowed(ctx: Context) = ContextCompat.checkSelfPermission(ctx, permission) == PackageManager.PERMISSION_GRANTED
    }
}
