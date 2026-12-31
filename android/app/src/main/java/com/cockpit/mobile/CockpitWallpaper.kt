package com.cockpit.mobile

import android.content.Context
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.graphics.Matrix
import android.graphics.SurfaceTexture
import android.graphics.drawable.AnimatedImageDrawable
import android.graphics.drawable.BitmapDrawable
import android.graphics.drawable.Drawable
import android.media.MediaMetadataRetriever
import android.media.MediaPlayer
import android.net.Uri
import android.os.Build
import android.view.Surface
import android.view.TextureView
import android.view.View
import java.io.File
import java.io.FileInputStream
import java.nio.ByteBuffer

internal enum class WallpaperMediaKind { IMAGE, GIF, VIDEO }

private val WALLPAPER_EXTS = listOf("mp4", "webm", "mov", "mkv", "m4v", "gif", "jpg", "png", "webp")
private const val MAX_VIDEO_WALLPAPER_BYTES = 64L * 1024L * 1024L

internal fun detectWallpaperKindFromBytes(header: ByteArray): WallpaperMediaKind {
    if (header.size >= 6 &&
        header[0] == 'G'.code.toByte() && header[1] == 'I'.code.toByte() && header[2] == 'F'.code.toByte()
    ) {
        return WallpaperMediaKind.GIF
    }
    if (header.size >= 12 &&
        header[4] == 'f'.code.toByte() && header[5] == 't'.code.toByte() &&
        header[6] == 'y'.code.toByte() && header[7] == 'p'.code.toByte()
    ) {
        return WallpaperMediaKind.VIDEO
    }
    if (header.size >= 4 &&
        header[0] == 0x1A.toByte() && header[1] == 0x45.toByte() &&
        header[2] == 0xDF.toByte() && header[3] == 0xA3.toByte()
    ) {
        return WallpaperMediaKind.VIDEO
    }
    return WallpaperMediaKind.IMAGE
}

internal fun detectWallpaperExtFromBytes(header: ByteArray): String {
    if (header.size >= 6 &&
        header[0] == 'G'.code.toByte() && header[1] == 'I'.code.toByte() && header[2] == 'F'.code.toByte()
    ) return "gif"
    if (header.size >= 12 &&
        header[4] == 'f'.code.toByte() && header[5] == 't'.code.toByte() &&
        header[6] == 'y'.code.toByte() && header[7] == 'p'.code.toByte()
    ) return "mp4"
    if (header.size >= 4 &&
        header[0] == 0x1A.toByte() && header[1] == 0x45.toByte() &&
        header[2] == 0xDF.toByte() && header[3] == 0xA3.toByte()
    ) return "webm"
    return "jpg"
}

internal fun detectWallpaperKind(file: File): WallpaperMediaKind {
    return when (file.extension.lowercase()) {
        "gif" -> WallpaperMediaKind.GIF
        "mp4", "webm", "mov", "mkv", "m4v", "avi" -> WallpaperMediaKind.VIDEO
        else -> {
            val head = ByteArray(16)
            val n = runCatching { FileInputStream(file).use { it.read(head) } }.getOrDefault(0)
            if (n >= 4) detectWallpaperKindFromBytes(head) else WallpaperMediaKind.IMAGE
        }
    }
}

internal fun findWallpaperFile(dir: File, prefix: String): File? {
    for (ext in WALLPAPER_EXTS) {
        val f = File(dir, "$prefix.$ext")
        if (f.isFile && f.length() > 0L) return f
    }
    return null
}

internal fun deleteWallpaperFiles(dir: File, prefix: String) {
    for (ext in WALLPAPER_EXTS) {
        runCatching { File(dir, "$prefix.$ext").delete() }
    }
}

internal fun loadWallpaperPreviewBitmap(file: File, maxDim: Int = 256): Bitmap? {
    if (detectWallpaperKind(file) == WallpaperMediaKind.VIDEO) {
        return runCatching {
            val mmr = MediaMetadataRetriever()
            try {
                mmr.setDataSource(file.absolutePath)
                val frame = mmr.getFrameAtTime(0, MediaMetadataRetriever.OPTION_CLOSEST_SYNC) ?: return null
                val w = frame.width.coerceAtLeast(1)
                val h = frame.height.coerceAtLeast(1)
                if (w > maxDim || h > maxDim) {
                    val scale = maxDim.toFloat() / maxOf(w, h).toFloat()
                    val scaled = Bitmap.createScaledBitmap(
                        frame,
                        (w * scale).toInt().coerceAtLeast(1),
                        (h * scale).toInt().coerceAtLeast(1),
                        true,
                    )
                    if (scaled !== frame) frame.recycle()
                    scaled
                } else {
                    frame
                }
            } finally {
                runCatching { mmr.release() }
            }
        }.getOrNull()
    }
    return runCatching {
        val bounds = BitmapFactory.Options().apply { inJustDecodeBounds = true }
        BitmapFactory.decodeFile(file.absolutePath, bounds)
        val w = bounds.outWidth.coerceAtLeast(1)
        val h = bounds.outHeight.coerceAtLeast(1)
        var sample = 1
        while ((w / sample) > maxDim || (h / sample) > maxDim) sample *= 2
        BitmapFactory.decodeFile(file.absolutePath, BitmapFactory.Options().apply { inSampleSize = sample })
    }.getOrNull()
}

internal fun loadWallpaperDrawable(context: Context, file: File, maxDim: Int = 1600): Drawable? {
    val kind = detectWallpaperKind(file)
    if (kind == WallpaperMediaKind.GIF && Build.VERSION.SDK_INT >= Build.VERSION_CODES.P) {
        val animated = runCatching {
            val src = android.graphics.ImageDecoder.createSource(file)
            val d = android.graphics.ImageDecoder.decodeDrawable(src)
            if (d is AnimatedImageDrawable) d.start()
            d
        }.getOrNull()
        if (animated != null) return animated
    }
    val bmp = loadWallpaperPreviewBitmap(file, maxDim) ?: return null
    return BitmapDrawable(context.resources, bmp)
}

internal class WallpaperVideoController(private val textureView: TextureView) :
    TextureView.SurfaceTextureListener {

    private var mediaPlayer: MediaPlayer? = null
    private var surface: Surface? = null
    private var activeFile: File? = null
    private var videoW: Int = 0
    private var videoH: Int = 0
    private var pausedByLifecycle: Boolean = false

    init {
        textureView.surfaceTextureListener = this
    }

    fun start(file: File) {
        if (activeFile?.absolutePath == file.absolutePath && mediaPlayer != null) {
            textureView.visibility = View.VISIBLE
            resume()
            return
        }
        stop()
        activeFile = file
        pausedByLifecycle = false
        textureView.visibility = View.VISIBLE
        if (textureView.isAvailable) {
            textureView.surfaceTexture?.let { openPlayer(it, file) }
        }
    }

    fun pause() {
        pausedByLifecycle = true
        runCatching { if (mediaPlayer?.isPlaying == true) mediaPlayer?.pause() }
    }

    fun resume() {
        pausedByLifecycle = false
        runCatching {
            val mp = mediaPlayer
            if (mp != null && !mp.isPlaying) mp.start()
        }
    }

    fun stop() {
        activeFile = null
        videoW = 0
        videoH = 0
        runCatching { mediaPlayer?.stop() }
        runCatching { mediaPlayer?.release() }
        mediaPlayer = null
        runCatching { surface?.release() }
        surface = null
        textureView.visibility = View.GONE
    }

    override fun onSurfaceTextureAvailable(st: SurfaceTexture, width: Int, height: Int) {
        val f = activeFile ?: return
        openPlayer(st, f)
    }

    override fun onSurfaceTextureSizeChanged(st: SurfaceTexture, width: Int, height: Int) {
        applyCenterCropMatrix(width, height)
    }

    override fun onSurfaceTextureDestroyed(st: SurfaceTexture): Boolean {
        runCatching { mediaPlayer?.release() }
        mediaPlayer = null
        runCatching { surface?.release() }
        surface = null
        return true
    }

    override fun onSurfaceTextureUpdated(st: SurfaceTexture) = Unit

    private fun openPlayer(st: SurfaceTexture, file: File) {
        runCatching { mediaPlayer?.release() }
        runCatching { surface?.release() }
        val surf = Surface(st)
        surface = surf
        val mp = MediaPlayer()
        mediaPlayer = mp
        runCatching {
            mp.setDataSource(file.absolutePath)
            mp.setSurface(surf)
            mp.isLooping = true
            mp.setVolume(0f, 0f)
            mp.setOnVideoSizeChangedListener { _, w, h ->
                videoW = w
                videoH = h
                applyCenterCropMatrix(textureView.width, textureView.height)
            }
            mp.setOnPreparedListener { player ->
                videoW = player.videoWidth
                videoH = player.videoHeight
                applyCenterCropMatrix(textureView.width, textureView.height)
                if (!pausedByLifecycle) player.start()
            }
            mp.setOnErrorListener { _, _, _ -> true }
            mp.prepareAsync()
        }.onFailure {
            stop()
        }
    }

    private fun applyCenterCropMatrix(viewW: Int, viewH: Int) {
        if (viewW <= 0 || viewH <= 0 || videoW <= 0 || videoH <= 0) return
        val scaleX = videoW.toFloat() / viewW.toFloat()
        val scaleY = videoH.toFloat() / viewH.toFloat()
        val maxScale = maxOf(1f / scaleX, 1f / scaleY)
        val sx = scaleX * maxScale
        val sy = scaleY * maxScale
        val matrix = Matrix()
        matrix.setScale(sx, sy, viewW / 2f, viewH / 2f)
        textureView.setTransform(matrix)
    }
}

internal fun CockpitActivity.saveWallpaperMediaFromUri(uri: Uri): Pair<Boolean, String?> {
    val mime = runCatching { contentResolver.getType(uri) }.getOrNull().orEmpty().lowercase()
    val head = ByteArray(16)
    val headRead = runCatching { contentResolver.openInputStream(uri)?.use { it.read(head) } ?: 0 }.getOrDefault(0)
    val detected = if (headRead >= 4) detectWallpaperKindFromBytes(head) else WallpaperMediaKind.IMAGE

    val isVideo = mime.startsWith("video/") || detected == WallpaperMediaKind.VIDEO
    val isGif = mime == "image/gif" || detected == WallpaperMediaKind.GIF

    if (isVideo || isGif) {
        val ext = when {
            isGif -> "gif"
            mime.contains("webm") -> "webm"
            mime.contains("quicktime") -> "mov"
            mime.contains("matroska") -> "mkv"
            else -> detectWallpaperExtFromBytes(head).takeIf { it != "jpg" } ?: "mp4"
        }
        val tmp = File(filesDir, "mobile_wallpaper.tmp")
        return try {
            var total = 0L
            contentResolver.openInputStream(uri)?.use { input ->
                tmp.outputStream().use { out ->
                    val buf = ByteArray(32 * 1024)
                    while (true) {
                        val n = input.read(buf)
                        if (n <= 0) break
                        total += n
                        if (total > MAX_VIDEO_WALLPAPER_BYTES) {
                            return Pair(false, "too_large")
                        }
                        out.write(buf, 0, n)
                    }
                }
            } ?: return Pair(false, "read")
            if (total <= 0L) return Pair(false, "empty")
            deleteWallpaperFiles(filesDir, "mobile_wallpaper")
            val dest = File(filesDir, "mobile_wallpaper.$ext")
            val moved = tmp.renameTo(dest) || runCatching { tmp.copyTo(dest, overwrite = true); true }.getOrDefault(false)
            Pair(moved && dest.isFile && dest.length() > 0L, if (moved) null else "save")
        } catch (_: Throwable) {
            Pair(false, "io")
        } finally {
            if (tmp.exists()) runCatching { tmp.delete() }
        }
    }

    // Static image path: decode & normalize to JPEG/PNG
    val maxDim = 1920
    val rawBytes = runCatching {
        contentResolver.openInputStream(uri)?.use { it.readBytes() }
    }.getOrNull()?.takeIf { it.isNotEmpty() } ?: return Pair(false, "read")

    var decoded: Bitmap? = null
    if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.P) {
        val onHeader = android.graphics.ImageDecoder.OnHeaderDecodedListener { decoder, info, _ ->
            decoder.allocator = android.graphics.ImageDecoder.ALLOCATOR_SOFTWARE
            val w = info.size.width.coerceAtLeast(1)
            val h = info.size.height.coerceAtLeast(1)
            if (w > maxDim || h > maxDim) {
                val scale = maxDim.toFloat() / maxOf(w, h).toFloat()
                decoder.setTargetSize(
                    (w * scale).toInt().coerceAtLeast(1),
                    (h * scale).toInt().coerceAtLeast(1),
                )
            }
        }
        decoded = runCatching {
            android.graphics.ImageDecoder.decodeBitmap(
                android.graphics.ImageDecoder.createSource(ByteBuffer.wrap(rawBytes)),
                onHeader,
            )
        }.getOrNull()
    }
    if (decoded == null) {
        decoded = runCatching {
            val bounds = BitmapFactory.Options().apply { inJustDecodeBounds = true }
            BitmapFactory.decodeByteArray(rawBytes, 0, rawBytes.size, bounds)
            val w = bounds.outWidth.coerceAtLeast(1)
            val h = bounds.outHeight.coerceAtLeast(1)
            var sample = 1
            while ((w / sample) > maxDim || (h / sample) > maxDim) sample *= 2
            BitmapFactory.decodeByteArray(
                rawBytes,
                0,
                rawBytes.size,
                BitmapFactory.Options().apply {
                    inSampleSize = sample
                    inPreferredConfig = Bitmap.Config.ARGB_8888
                },
            )
        }.getOrNull()
    }
    val bmp = decoded ?: return Pair(false, "decode")
    val tmp = File(filesDir, "mobile_wallpaper.tmp")
    return try {
        val ok = tmp.outputStream().use { bmp.compress(Bitmap.CompressFormat.JPEG, 90, it) }
        bmp.recycle()
        if (!ok || tmp.length() <= 0L) return Pair(false, "compress")
        deleteWallpaperFiles(filesDir, "mobile_wallpaper")
        val dest = File(filesDir, "mobile_wallpaper.jpg")
        val moved = tmp.renameTo(dest) || runCatching { tmp.copyTo(dest, overwrite = true); true }.getOrDefault(false)
        Pair(moved && dest.isFile && dest.length() > 0L, if (moved) null else "save")
    } catch (_: Throwable) {
        runCatching { bmp.recycle() }
        Pair(false, "io")
    } finally {
        if (tmp.exists()) runCatching { tmp.delete() }
    }
}
