package app.tandem.android.core

import android.content.ContentValues
import android.content.Context
import android.net.Uri
import android.os.ParcelFileDescriptor
import android.provider.MediaStore
import android.provider.OpenableColumns
import android.webkit.MimeTypeMap
import androidx.documentfile.provider.DocumentFile
import java.io.File
import java.io.FileInputStream
import java.io.RandomAccessFile
import java.nio.ByteBuffer
import uniffi.tandem_ffi.OutgoingFile
import uniffi.tandem_ffi.ReceivedFiles
import uniffi.tandem_ffi.TandemException

private fun fail(msg: String): Nothing = throw TandemException.Failed(msg)

fun guessMime(name: String, given: String?): String {
    if (!given.isNullOrBlank() && given != "application/octet-stream") return given
    val ext = name.substringAfterLast('.', "").lowercase()
    return MimeTypeMap.getSingleton().getMimeTypeFromExtension(ext) ?: "application/octet-stream"
}

/**
 * Incoming files are written to app cache as `<id>.part` (so an interrupted
 * transfer resumes where it stopped), then moved to the folder the user chose
 * (SAF) or into MediaStore so photos and videos show up in Gallery.
 */
class ReceivedFilesImpl(private val ctx: Context, private val prefs: Prefs) : ReceivedFiles {
    private val dir = File(ctx.cacheDir, "incoming").apply { mkdirs() }
    private val meta = HashMap<String, Pair<String, String>>() // id -> (name, mime)

    private fun part(id: String) = File(dir, "$id.part")

    override fun begin(id: String, name: String, size: ULong, mime: String?): ULong {
        synchronized(meta) { meta[id] = name to guessMime(name, mime) }
        val p = part(id)
        if (!p.exists()) p.createNewFile()
        return p.length().toULong()
    }

    override fun writeAt(id: String, offset: ULong, data: ByteArray) {
        RandomAccessFile(part(id), "rw").use { f ->
            f.setLength(offset.toLong())
            f.seek(offset.toLong())
            f.write(data)
        }
    }

    override fun readPartial(id: String, offset: ULong, len: UInt): ByteArray =
        RandomAccessFile(part(id), "r").use { f ->
            f.seek(offset.toLong())
            val n = minOf(len.toLong(), f.length() - offset.toLong()).coerceAtLeast(0).toInt()
            ByteArray(n).also { f.readFully(it) }
        }

    override fun finish(id: String, ok: Boolean): String? {
        val p = part(id)
        val (name, mime) = synchronized(meta) { meta.remove(id) } ?: ("file" to "application/octet-stream")
        if (!ok) {
            p.delete()
            return null
        }
        val uri = try {
            prefs.v.saveTreeUri?.let { saveToTree(Uri.parse(it), name, mime, p) } ?: saveToMediaStore(name, mime, p)
        } catch (e: Exception) {
            fail("Couldn't save $name: ${e.message}")
        }
        p.delete()
        return uri.toString()
    }

    private fun saveToTree(tree: Uri, name: String, mime: String, src: File): Uri {
        val dirDoc = DocumentFile.fromTreeUri(ctx, tree) ?: fail("The chosen folder is no longer available")
        val doc = dirDoc.createFile(mime, name) ?: fail("Can't create a file in the chosen folder")
        ctx.contentResolver.openOutputStream(doc.uri)!!.use { out -> src.inputStream().use { it.copyTo(out, 1 shl 16) } }
        return doc.uri
    }

    private fun saveToMediaStore(name: String, mime: String, src: File): Uri {
        val (collection, folder) = when {
            mime.startsWith("image/") -> MediaStore.Images.Media.getContentUri(MediaStore.VOLUME_EXTERNAL_PRIMARY) to "Pictures/$APP_FOLDER"
            mime.startsWith("video/") -> MediaStore.Video.Media.getContentUri(MediaStore.VOLUME_EXTERNAL_PRIMARY) to "Movies/$APP_FOLDER"
            mime.startsWith("audio/") -> MediaStore.Audio.Media.getContentUri(MediaStore.VOLUME_EXTERNAL_PRIMARY) to "Music/$APP_FOLDER"
            else -> MediaStore.Downloads.getContentUri(MediaStore.VOLUME_EXTERNAL_PRIMARY) to "Download/$APP_FOLDER"
        }
        val values = ContentValues().apply {
            put(MediaStore.MediaColumns.DISPLAY_NAME, name)
            put(MediaStore.MediaColumns.MIME_TYPE, mime)
            put(MediaStore.MediaColumns.RELATIVE_PATH, folder)
            put(MediaStore.MediaColumns.IS_PENDING, 1)
        }
        val cr = ctx.contentResolver
        val uri = cr.insert(collection, values) ?: fail("Storage refused the file")
        try {
            cr.openOutputStream(uri)!!.use { out -> src.inputStream().use { it.copyTo(out, 1 shl 16) } }
            cr.update(uri, ContentValues().apply { put(MediaStore.MediaColumns.IS_PENDING, 0) }, null, null)
        } catch (e: Exception) {
            cr.delete(uri, null, null)
            throw e
        }
        return uri
    }

    companion object {
        /** Sub-folder name in Pictures/Movies/Download. */
        const val APP_FOLDER = "Twyn"
    }
}

/** A file picked or shared on the phone (content:// URI), read in chunks. */
class UriFile(private val ctx: Context, private val uri: Uri) : OutgoingFile {
    private val name: String
    private val size: Long
    private val mime: String?
    private var pfd: ParcelFileDescriptor? = null
    private var stream: FileInputStream? = null

    init {
        var n: String? = null
        var s = -1L
        ctx.contentResolver.query(uri, arrayOf(OpenableColumns.DISPLAY_NAME, OpenableColumns.SIZE), null, null, null)?.use { c ->
            if (c.moveToFirst()) {
                n = c.getString(0)
                if (!c.isNull(1)) s = c.getLong(1)
            }
        }
        if (s < 0) s = ctx.contentResolver.openFileDescriptor(uri, "r")?.use { it.statSize } ?: 0
        name = n ?: uri.lastPathSegment?.substringAfterLast('/') ?: "file"
        size = s
        mime = ctx.contentResolver.getType(uri)
    }

    override fun name() = name
    override fun size() = size.toULong()
    override fun mime() = mime
    override fun location() = uri.toString()

    @Synchronized
    override fun readAt(offset: ULong, len: UInt): ByteArray {
        try {
            val s = stream ?: run {
                val p = ctx.contentResolver.openFileDescriptor(uri, "r") ?: fail("File is gone")
                pfd = p
                FileInputStream(p.fileDescriptor).also { stream = it }
            }
            val ch = s.channel
            ch.position(offset.toLong())
            val buf = ByteBuffer.allocate(len.toInt())
            while (buf.hasRemaining() && ch.read(buf) > 0) { /* fill */ }
            if (offset.toLong() + buf.position() >= size) close()
            return buf.array().copyOf(buf.position())
        } catch (e: TandemException) {
            throw e
        } catch (e: Exception) {
            close()
            fail("Can't read $name: ${e.message}")
        }
    }

    private fun close() {
        runCatching { stream?.close() }
        runCatching { pfd?.close() }
        stream = null
        pfd = null
    }
}
