package app.tandem.android.core

import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.net.Uri
import android.util.LruCache
import android.util.Size
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.asImageBitmap
import java.io.ByteArrayOutputStream
import uniffi.tandem_ffi.ThumbInput

/**
 * Small image previews. The node asks for one once per image (clipboard image,
 * received or sent photo) and stores it with the history item; screens then
 * show them from a small memory cache.
 */
object Thumbs {
    /** Longest side of a stored preview. Rows show them at 44 to 56 dp. */
    private const val SIZE = 160

    /** Called by the node on a background thread. */
    fun make(src: ThumbInput): ByteArray? = runCatching {
        val bmp = when (src) {
            is ThumbInput.Image -> decodeBytes(src.data)
            is ThumbInput.Location -> fromLocation(src.location)
        } ?: return null
        jpeg(bmp)
    }.getOrNull()

    private fun decodeBytes(data: ByteArray): Bitmap? {
        val bounds = BitmapFactory.Options().apply { inJustDecodeBounds = true }
        BitmapFactory.decodeByteArray(data, 0, data.size, bounds)
        if (bounds.outWidth <= 0) return null
        val opts = BitmapFactory.Options().apply { inSampleSize = sample(bounds.outWidth, bounds.outHeight) }
        return BitmapFactory.decodeByteArray(data, 0, data.size, opts)
    }

    private fun fromLocation(location: String): Bitmap? {
        if (location.startsWith("content://")) {
            // The system's own thumbnailer: fast, and cached by the media store.
            return Core.ctx.contentResolver.loadThumbnail(Uri.parse(location), Size(SIZE * 2, SIZE * 2), null)
        }
        val bounds = BitmapFactory.Options().apply { inJustDecodeBounds = true }
        BitmapFactory.decodeFile(location, bounds)
        if (bounds.outWidth <= 0) return null
        return BitmapFactory.decodeFile(location, BitmapFactory.Options().apply { inSampleSize = sample(bounds.outWidth, bounds.outHeight) })
    }

    /** Largest power of two that keeps the image at least SIZE on its long side. */
    private fun sample(w: Int, h: Int): Int {
        var s = 1
        while (maxOf(w, h) / (s * 2) >= SIZE) s *= 2
        return s
    }

    private fun jpeg(src: Bitmap): ByteArray {
        val scale = SIZE.toFloat() / maxOf(src.width, src.height)
        val bmp = if (scale < 1f) {
            Bitmap.createScaledBitmap(src, (src.width * scale).toInt().coerceAtLeast(1), (src.height * scale).toInt().coerceAtLeast(1), true)
        } else {
            src
        }
        return ByteArrayOutputStream().use { out ->
            bmp.compress(Bitmap.CompressFormat.JPEG, 78, out)
            out.toByteArray()
        }
    }

    // ---- for screens --------------------------------------------------------------

    /** About 4 MB of decoded previews (a 160 px preview is ~100 KB). */
    private val cache = object : LruCache<String, ImageBitmap>(4 * 1024 * 1024) {
        override fun sizeOf(key: String, value: ImageBitmap) = value.width * value.height * 4
    }

    /** A history item's stored preview. Call off the main thread. */
    fun history(id: Long): ImageBitmap? {
        val key = "h$id"
        cache.get(key)?.let { return it }
        val bytes = Core.node.value?.historyThumb(id) ?: return null
        return BitmapFactory.decodeByteArray(bytes, 0, bytes.size)?.asImageBitmap()?.also { cache.put(key, it) }
    }

    /** A preview of a received or sent file (content URI). Call off the main thread. */
    fun file(location: String): ImageBitmap? {
        val key = "f$location"
        cache.get(key)?.let { return it }
        val bmp = runCatching { fromLocation(location) }.getOrNull() ?: return null
        val small = jpeg(bmp).let { BitmapFactory.decodeByteArray(it, 0, it.size) } ?: return null
        return small.asImageBitmap().also { cache.put(key, it) }
    }

    fun isImage(name: String): Boolean =
        name.substringAfterLast('.', "").lowercase() in setOf("jpg", "jpeg", "png", "webp", "gif", "bmp", "heic", "heif", "avif")
}
