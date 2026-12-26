package com.cockpit.mobile

import android.content.ContentProvider
import android.content.ContentValues
import android.content.Context
import android.database.Cursor
import android.database.MatrixCursor
import android.net.Uri
import android.os.ParcelFileDescriptor
import android.provider.OpenableColumns
import android.webkit.MimeTypeMap
import java.io.File
import java.io.FileNotFoundException

/**
 * Pure Android SDK ContentProvider (zero androidx dependencies) for safely sharing
 * downloaded chat images and remote PC files from `cacheDir/shared/`.
 */
class CockpitShareProvider : ContentProvider() {
    override fun onCreate(): Boolean = true

    private fun resolveSharedFile(uri: Uri): File? {
        val ctx = context ?: return null
        val name = uri.lastPathSegment?.trim().orEmpty()
        if (name.isEmpty() || name.contains('/') || name.contains('\\') || name == "." || name == "..") {
            return null
        }
        val dir = File(ctx.cacheDir, SHARED_DIR).canonicalFile
        val file = File(dir, name).canonicalFile
        if (!file.path.startsWith(dir.path + File.separator)) return null
        return file.takeIf { it.isFile }
    }

    override fun query(
        uri: Uri,
        projection: Array<out String>?,
        selection: String?,
        selectionArgs: Array<out String>?,
        sortOrder: String?,
    ): Cursor? {
        val file = resolveSharedFile(uri) ?: return null
        val cols = projection ?: arrayOf(OpenableColumns.DISPLAY_NAME, OpenableColumns.SIZE)
        val outCols = ArrayList<String>(cols.size)
        val outVals = ArrayList<Any?>(cols.size)
        for (col in cols) {
            when (col) {
                OpenableColumns.DISPLAY_NAME -> {
                    outCols.add(OpenableColumns.DISPLAY_NAME)
                    outVals.add(file.name)
                }
                OpenableColumns.SIZE -> {
                    outCols.add(OpenableColumns.SIZE)
                    outVals.add(file.length())
                }
            }
        }
        return MatrixCursor(outCols.toTypedArray(), 1).apply { addRow(outVals) }
    }

    override fun getType(uri: Uri): String {
        val file = resolveSharedFile(uri) ?: return "application/octet-stream"
        val ext = file.extension.lowercase()
        return mimeForExtension(ext)
    }

    override fun openFile(uri: Uri, mode: String): ParcelFileDescriptor {
        if (mode != "r") throw SecurityException("Read-only provider")
        val file = resolveSharedFile(uri) ?: throw FileNotFoundException(uri.toString())
        return ParcelFileDescriptor.open(file, ParcelFileDescriptor.MODE_READ_ONLY)
    }

    override fun insert(uri: Uri, values: ContentValues?): Uri? = null
    override fun delete(uri: Uri, selection: String?, selectionArgs: Array<out String>?): Int = 0
    override fun update(uri: Uri, values: ContentValues?, selection: String?, selectionArgs: Array<out String>?): Int = 0

    companion object {
        private const val SHARED_DIR = "shared"

        fun authority(context: Context): String = "${context.packageName}.shareprovider"

        fun mimeForExtension(ext: String): String = when (ext.lowercase()) {
            "png" -> "image/png"
            "jpg", "jpeg" -> "image/jpeg"
            "webp" -> "image/webp"
            "gif" -> "image/gif"
            "bmp" -> "image/bmp"
            "svg" -> "image/svg+xml"
            "pdf" -> "application/pdf"
            "md", "markdown" -> "text/markdown"
            "txt", "log", "rs", "kt", "swift", "ts", "tsx", "js", "jsx", "py", "json", "yaml", "yml", "toml" -> "text/plain"
            "csv" -> "text/csv"
            "html", "htm" -> "text/html"
            "docx" -> "application/vnd.openxmlformats-officedocument.wordprocessingml.document"
            "xlsx" -> "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet"
            "pptx" -> "application/vnd.openxmlformats-officedocument.presentationml.presentation"
            "zip" -> "application/zip"
            "apk" -> "application/vnd.android.package-archive"
            else -> MimeTypeMap.getSingleton().getMimeTypeFromExtension(ext.lowercase()) ?: "application/octet-stream"
        }

        fun stageSharedFile(context: Context, suggestedName: String, bytes: ByteArray): Pair<File, Uri> {
            val dir = File(context.cacheDir, SHARED_DIR).apply { mkdirs() }
            // Prune oldest cached files beyond 24 entries to keep cache bounded.
            val existing = dir.listFiles()?.sortedByDescending { it.lastModified() }.orEmpty()
            if (existing.size >= 24) {
                existing.drop(20).forEach { runCatching { it.delete() } }
            }
            val safeName = suggestedName
                .substringAfterLast('/')
                .substringAfterLast('\\')
                .replace(Regex("[^A-Za-z0-9._-]"), "_")
                .trim('_')
                .take(80)
                .ifBlank { "cockpit_file_${System.currentTimeMillis()}" }
            val outFile = File(dir, safeName)
            outFile.writeBytes(bytes)
            val uri = Uri.Builder()
                .scheme("content")
                .authority(authority(context))
                .appendPath(outFile.name)
                .build()
            return outFile to uri
        }

        fun prepareApkFile(context: Context, suggestedName: String): File {
            val dir = File(context.cacheDir, SHARED_DIR).apply { mkdirs() }
            dir.listFiles()?.filter { it.name.endsWith(".apk") || it.name.endsWith(".apk.part") }
                ?.forEach { runCatching { it.delete() } }
            val safeName = suggestedName
                .replace(Regex("[^A-Za-z0-9._-]"), "_")
                .trim('_')
                .ifBlank { "Cockpit-android.apk" }
            return File(dir, safeName)
        }

        fun contentUriForFile(context: Context, file: File): Uri = Uri.Builder()
            .scheme("content")
            .authority(authority(context))
            .appendPath(file.name)
            .build()
    }
}
