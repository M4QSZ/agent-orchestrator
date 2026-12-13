package com.cockpit.mobile

import android.Manifest
import android.app.Activity
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.graphics.Canvas
import android.graphics.Color
import android.graphics.ImageFormat
import android.graphics.Matrix
import android.graphics.Paint
import android.graphics.RectF
import android.graphics.SurfaceTexture
import android.graphics.Typeface
import android.graphics.drawable.GradientDrawable
import android.hardware.camera2.CameraCaptureSession
import android.hardware.camera2.CameraCharacteristics
import android.hardware.camera2.CameraDevice
import android.hardware.camera2.CameraManager
import android.hardware.camera2.CaptureRequest
import android.media.ImageReader
import android.os.Build
import android.os.Bundle
import android.os.Handler
import android.os.HandlerThread
import android.util.Size
import android.view.Gravity
import android.view.Surface
import android.view.TextureView
import android.view.View
import android.view.ViewGroup
import android.view.WindowInsets
import android.widget.FrameLayout
import android.widget.ImageView
import android.widget.LinearLayout
import android.widget.TextView
import com.google.zxing.BarcodeFormat
import com.google.zxing.BinaryBitmap
import com.google.zxing.DecodeHintType
import com.google.zxing.PlanarYUVLuminanceSource
import com.google.zxing.common.HybridBinarizer
import com.google.zxing.qrcode.QRCodeReader
import java.util.concurrent.atomic.AtomicBoolean

/**
 * Escáner QR nativo con Camera2 + ZXing (0 dependencia de Google Play Services / ML Kit).
 * Funciona 100% en APKs sideloaded y teléfonos Honor/MagicOS con interfaz minimalista B/N.
 */
class QrScannerActivity : Activity() {
    companion object {
        const val EXTRA_QR_TEXT = "qr_text"
        private const val REQ_CAMERA = 9101
    }

    private lateinit var textureView: TextureView
    private lateinit var statusLabel: TextView
    private lateinit var torchBtn: TextView

    private var cameraThread: HandlerThread? = null
    private var cameraHandler: Handler? = null
    private var cameraDevice: CameraDevice? = null
    private var captureSession: CameraCaptureSession? = null
    private var imageReader: ImageReader? = null
    private var previewRequestBuilder: CaptureRequest.Builder? = null
    private var previewSize: Size = Size(1280, 720)
    private var cameraId: String? = null
    private var torchEnabled = false
    private var hasFlash = false
    private val delivered = AtomicBoolean(false)
    private var lastDecodeMs = 0L

    private val qrReader = QRCodeReader()
    private val decodeHints = mapOf(
        DecodeHintType.POSSIBLE_FORMATS to listOf(BarcodeFormat.QR_CODE),
        DecodeHintType.TRY_HARDER to true,
        DecodeHintType.CHARACTER_SET to "UTF-8",
    )

    private fun dp(v: Int): Int = (v * resources.displayMetrics.density).toInt()

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        restoreUiLanguage(PrivateStore(this))

        val root = FrameLayout(this).apply {
            setBackgroundColor(Color.BLACK)
        }

        textureView = TextureView(this)
        root.addView(textureView, FrameLayout.LayoutParams(-1, -1))

        val reticle = ReticleOverlayView(this)
        root.addView(reticle, FrameLayout.LayoutParams(-1, -1))

        val topBar = LinearLayout(this).apply {
            orientation = LinearLayout.HORIZONTAL
            gravity = Gravity.CENTER_VERTICAL
            setPadding(dp(16), dp(14), dp(16), dp(12))
        }
        val closeBtn = ImageView(this).apply {
            setImageDrawable(CockpitIcons.drawable(CockpitIcon.CLOSE, dp(18), Color.WHITE))
            scaleType = ImageView.ScaleType.CENTER
            background = GradientDrawable().apply {
                shape = GradientDrawable.OVAL
                setColor(0x99141418.toInt())
                setStroke(maxOf(1, dp(1)), 0x33FFFFFF)
            }
            setOnClickListener {
                setResult(RESULT_CANCELED)
                finish()
            }
        }
        topBar.addView(closeBtn, LinearLayout.LayoutParams(dp(40), dp(40)))

        val title = TextView(this).apply {
            text = uiText("Scan QR", "Escanear QR")
            textSize = 16f
            setTextColor(Color.WHITE)
            typeface = Typeface.DEFAULT_BOLD
            gravity = Gravity.CENTER
        }
        topBar.addView(title, LinearLayout.LayoutParams(0, -2, 1f))

        torchBtn = TextView(this).apply {
            text = uiText("Flash", "Luz")
            textSize = 12f
            setTextColor(Color.WHITE)
            typeface = Typeface.DEFAULT_BOLD
            gravity = Gravity.CENTER
            background = GradientDrawable().apply {
                setColor(0x99141418.toInt())
                cornerRadius = dp(18).toFloat()
                setStroke(maxOf(1, dp(1)), 0x33FFFFFF)
            }
            setPadding(dp(12), dp(8), dp(12), dp(8))
            visibility = View.INVISIBLE
            setOnClickListener { toggleTorch() }
        }
        topBar.addView(torchBtn, LinearLayout.LayoutParams(-2, -2))

        root.addView(topBar, FrameLayout.LayoutParams(-1, -2, Gravity.TOP))

        statusLabel = TextView(this).apply {
            text = uiText("Point the camera at the QR code in Cockpit Desktop", "Apunta al código QR en Cockpit Desktop")
            textSize = 13f
            setTextColor(0xE6FFFFFF.toInt())
            gravity = Gravity.CENTER
            background = GradientDrawable().apply {
                setColor(0xB3101014.toInt())
                cornerRadius = dp(14).toFloat()
                setStroke(maxOf(1, dp(1)), 0x26FFFFFF)
            }
            setPadding(dp(16), dp(10), dp(16), dp(10))
        }
        val bottomParams = FrameLayout.LayoutParams(-2, -2, Gravity.BOTTOM or Gravity.CENTER_HORIZONTAL).apply {
            bottomMargin = dp(48)
            leftMargin = dp(24)
            rightMargin = dp(24)
        }
        root.addView(statusLabel, bottomParams)

        setContentView(root)
        runCatching {
            window.statusBarColor = Color.BLACK
            window.navigationBarColor = Color.BLACK
            root.setOnApplyWindowInsetsListener { _, insets ->
                if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) {
                    val bars = insets.getInsets(WindowInsets.Type.systemBars() or WindowInsets.Type.displayCutout())
                    topBar.setPadding(dp(16), dp(12) + bars.top, dp(16), dp(12))
                    bottomParams.bottomMargin = dp(36) + bars.bottom
                    statusLabel.layoutParams = bottomParams
                }
                insets
            }
        }

        textureView.surfaceTextureListener = object : TextureView.SurfaceTextureListener {
            override fun onSurfaceTextureAvailable(surface: SurfaceTexture, width: Int, height: Int) {
                configureTransform(width, height)
                ensurePermissionAndOpen()
            }
            override fun onSurfaceTextureSizeChanged(surface: SurfaceTexture, width: Int, height: Int) {
                configureTransform(width, height)
            }
            override fun onSurfaceTextureDestroyed(surface: SurfaceTexture): Boolean = true
            override fun onSurfaceTextureUpdated(surface: SurfaceTexture) {}
        }
    }

    override fun onResume() {
        super.onResume()
        startBackgroundThread()
        if (textureView.isAvailable) {
            ensurePermissionAndOpen()
        }
    }

    override fun onPause() {
        closeCamera()
        stopBackgroundThread()
        super.onPause()
    }

    private fun startBackgroundThread() {
        if (cameraThread != null) return
        cameraThread = HandlerThread("CockpitQrCam").also { it.start() }
        cameraHandler = Handler(cameraThread!!.looper)
    }

    private fun stopBackgroundThread() {
        cameraThread?.quitSafely()
        runCatching { cameraThread?.join(500) }
        cameraThread = null
        cameraHandler = null
    }

    private fun ensurePermissionAndOpen() {
        if (checkSelfPermission(Manifest.permission.CAMERA) != PackageManager.PERMISSION_GRANTED) {
            requestPermissions(arrayOf(Manifest.permission.CAMERA), REQ_CAMERA)
            return
        }
        openCamera()
    }

    override fun onRequestPermissionsResult(requestCode: Int, permissions: Array<out String>, grantResults: IntArray) {
        super.onRequestPermissionsResult(requestCode, permissions, grantResults)
        if (requestCode == REQ_CAMERA) {
            if (grantResults.firstOrNull() == PackageManager.PERMISSION_GRANTED) {
                openCamera()
            } else {
                statusLabel.text = uiText("Allow camera access to scan QR codes", "Permiso de cámara requerido para escanear QR")
            }
        }
    }

    private fun openCamera() {
        if (cameraDevice != null) return
        val mgr = getSystemService(Context.CAMERA_SERVICE) as? CameraManager ?: return
        runCatching {
            val selectedId = mgr.cameraIdList.firstOrNull { id ->
                mgr.getCameraCharacteristics(id).get(CameraCharacteristics.LENS_FACING) == CameraCharacteristics.LENS_FACING_BACK
            } ?: mgr.cameraIdList.firstOrNull() ?: return
            cameraId = selectedId
            val chars = mgr.getCameraCharacteristics(selectedId)
            hasFlash = chars.get(CameraCharacteristics.FLASH_INFO_AVAILABLE) == true
            runOnUiThread { torchBtn.visibility = if (hasFlash) View.VISIBLE else View.INVISIBLE }

            val map = chars.get(CameraCharacteristics.SCALER_STREAM_CONFIGURATION_MAP)
            val yuvSizes = map?.getOutputSizes(ImageFormat.YUV_420_888)?.toList().orEmpty()
            val chosen = yuvSizes
                .filter { it.width in 640..1280 && it.height in 480..960 }
                .minByOrNull { kotlin.math.abs(it.width - 960) + kotlin.math.abs(it.height - 720) }
                ?: yuvSizes.firstOrNull()
                ?: Size(640, 480)
            previewSize = chosen
            runOnUiThread {
                if (textureView.width > 0 && textureView.height > 0) {
                    configureTransform(textureView.width, textureView.height)
                }
            }

            imageReader?.close()
            imageReader = ImageReader.newInstance(chosen.width, chosen.height, ImageFormat.YUV_420_888, 2).apply {
                setOnImageAvailableListener({ reader ->
                    val img = reader.acquireLatestImage() ?: return@setOnImageAvailableListener
                    try {
                        if (delivered.get()) return@setOnImageAvailableListener
                        val now = System.currentTimeMillis()
                        if (now - lastDecodeMs < 110L) return@setOnImageAvailableListener
                        lastDecodeMs = now
                        decodeYPlane(img)
                    } finally {
                        img.close()
                    }
                }, cameraHandler)
            }

            mgr.openCamera(selectedId, object : CameraDevice.StateCallback() {
                override fun onOpened(camera: CameraDevice) {
                    cameraDevice = camera
                    createPreviewSession(camera)
                }
                override fun onDisconnected(camera: CameraDevice) {
                    camera.close()
                    cameraDevice = null
                }
                override fun onError(camera: CameraDevice, error: Int) {
                    camera.close()
                    cameraDevice = null
                    runOnUiThread { statusLabel.text = (if (MobileLanguage.english) "Couldn’t open the camera (error $error)" else "No se pudo abrir la cámara (error $error)") }
                }
            }, cameraHandler)
        }.onFailure { err ->
            runOnUiThread { statusLabel.text = err.message ?: uiText("Error opening camera", "Error abriendo cámara") }
        }
    }

    private fun createPreviewSession(camera: CameraDevice) {
        val st = textureView.surfaceTexture ?: return
        st.setDefaultBufferSize(previewSize.width, previewSize.height)
        val previewSurface = Surface(st)
        val readerSurface = imageReader?.surface ?: return
        runCatching {
            val builder = camera.createCaptureRequest(CameraDevice.TEMPLATE_PREVIEW).apply {
                addTarget(previewSurface)
                addTarget(readerSurface)
                set(CaptureRequest.CONTROL_AF_MODE, CaptureRequest.CONTROL_AF_MODE_CONTINUOUS_PICTURE)
                set(CaptureRequest.CONTROL_AE_MODE, CaptureRequest.CONTROL_AE_MODE_ON)
            }
            previewRequestBuilder = builder
            @Suppress("DEPRECATION")
            camera.createCaptureSession(
                listOf(previewSurface, readerSurface),
                object : CameraCaptureSession.StateCallback() {
                    override fun onConfigured(session: CameraCaptureSession) {
                        if (cameraDevice == null) return
                        captureSession = session
                        runCatching { session.setRepeatingRequest(builder.build(), null, cameraHandler) }
                    }
                    override fun onConfigureFailed(session: CameraCaptureSession) {
                        runOnUiThread { statusLabel.text = uiText("Couldn’t start the camera preview", "No se pudo iniciar la vista de cámara") }
                    }
                },
                cameraHandler,
            )
        }
    }

    private fun toggleTorch() {
        val session = captureSession ?: return
        val builder = previewRequestBuilder ?: return
        if (!hasFlash) return
        torchEnabled = !torchEnabled
        builder.set(
            CaptureRequest.FLASH_MODE,
            if (torchEnabled) CaptureRequest.FLASH_MODE_TORCH else CaptureRequest.FLASH_MODE_OFF,
        )
        runCatching { session.setRepeatingRequest(builder.build(), null, cameraHandler) }
        torchBtn.text = if (torchEnabled) uiText("Flash on", "Luz ON") else uiText("Flash", "Luz")
    }

    private fun decodeYPlane(image: android.media.Image) {
        val plane = image.planes[0]
        val w = image.width
        val h = image.height
        val rowStride = plane.rowStride
        val pixelStride = plane.pixelStride
        val buf = plane.buffer
        val data = ByteArray(w * h)
        if (pixelStride == 1 && rowStride == w) {
            buf.get(data)
        } else {
            val rowBytes = ByteArray(rowStride)
            for (y in 0 until h) {
                val len = minOf(rowStride, buf.remaining())
                if (len <= 0) break
                buf.get(rowBytes, 0, len)
                if (pixelStride == 1) {
                    System.arraycopy(rowBytes, 0, data, y * w, minOf(w, len))
                } else {
                    var x = 0
                    while (x < w && x * pixelStride < len) {
                        data[y * w + x] = rowBytes[x * pixelStride]
                        x++
                    }
                }
            }
        }

        val source = PlanarYUVLuminanceSource(data, w, h, 0, 0, w, h, false)
        val text = runCatching {
            qrReader.reset()
            qrReader.decode(BinaryBitmap(HybridBinarizer(source)), decodeHints).text
        }.getOrNull() ?: runCatching {
            qrReader.reset()
            qrReader.decode(BinaryBitmap(HybridBinarizer(source.invert())), decodeHints).text
        }.getOrNull()

        if (!text.isNullOrBlank() && delivered.compareAndSet(false, true)) {
            runOnUiThread {
                setResult(RESULT_OK, Intent().putExtra(EXTRA_QR_TEXT, text))
                finish()
            }
        }
    }

    private fun configureTransform(viewWidth: Int, viewHeight: Int) {
        if (viewWidth <= 0 || viewHeight <= 0) return
        val matrix = Matrix()
        val bufW = previewSize.height.toFloat() // sensor portrait swap
        val bufH = previewSize.width.toFloat()
        val scale = maxOf(viewWidth / bufW, viewHeight / bufH)
        val scaledW = bufW * scale
        val scaledH = bufH * scale
        val dx = (viewWidth - scaledW) / 2f
        val dy = (viewHeight - scaledH) / 2f
        matrix.setScale(scaledW / viewWidth, scaledH / viewHeight)
        matrix.postTranslate(dx, dy)
        textureView.setTransform(matrix)
    }

    private fun closeCamera() {
        runCatching { captureSession?.close() }
        captureSession = null
        runCatching { cameraDevice?.close() }
        cameraDevice = null
        runCatching { imageReader?.close() }
        imageReader = null
    }

    private class ReticleOverlayView(ctx: Context) : View(ctx) {
        private val dimPaint = Paint().apply { color = 0x7A000000 }
        private val cornerPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
            color = Color.WHITE
            style = Paint.Style.STROKE
            strokeWidth = 3f * ctx.resources.displayMetrics.density
            strokeCap = Paint.Cap.ROUND
        }
        private val borderPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
            color = 0x33FFFFFF
            style = Paint.Style.STROKE
            strokeWidth = 1f * ctx.resources.displayMetrics.density
        }

        override fun onDraw(canvas: Canvas) {
            super.onDraw(canvas)
            val w = width.toFloat()
            val h = height.toFloat()
            val boxSize = minOf(w, h) * 0.68f
            val left = (w - boxSize) / 2f
            val top = (h - boxSize) / 2f
            val right = left + boxSize
            val bottom = top + boxSize
            val cornerLen = boxSize * 0.13f

            canvas.drawRect(0f, 0f, w, top, dimPaint)
            canvas.drawRect(0f, bottom, w, h, dimPaint)
            canvas.drawRect(0f, top, left, bottom, dimPaint)
            canvas.drawRect(right, top, w, bottom, dimPaint)

            canvas.drawRoundRect(RectF(left, top, right, bottom), 16f, 16f, borderPaint)

            // 4 crisp white corner brackets
            canvas.drawLine(left, top + cornerLen, left, top, cornerPaint)
            canvas.drawLine(left, top, left + cornerLen, top, cornerPaint)

            canvas.drawLine(right - cornerLen, top, right, top, cornerPaint)
            canvas.drawLine(right, top, right, top + cornerLen, cornerPaint)

            canvas.drawLine(left, bottom - cornerLen, left, bottom, cornerPaint)
            canvas.drawLine(left, bottom, left + cornerLen, bottom, cornerPaint)

            canvas.drawLine(right - cornerLen, bottom, right, bottom, cornerPaint)
            canvas.drawLine(right, bottom, right, bottom - cornerLen, cornerPaint)
        }
    }
}
