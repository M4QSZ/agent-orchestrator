package com.cockpit.mobile

import android.content.Intent
import android.graphics.Typeface
import android.net.Uri
import android.text.InputType
import android.text.TextUtils
import android.util.Base64
import android.view.Gravity
import android.view.View
import android.widget.LinearLayout
import android.widget.TextView
import java.io.IOException
import java.net.HttpURLConnection
import java.net.URI
import java.security.MessageDigest
import java.security.SecureRandom
import java.time.OffsetDateTime
import org.json.JSONArray
import org.json.JSONObject

/**
 * Sesión Cockpit opcional con Supabase Auth (Google, GitHub, Discord, Apple, Código OTP al correo
 * y contraseña) + descubrimiento y conexión en 1 toque a tus PCs (`user_devices` con RLS).
 *
 * 100% opcional: sin cuenta la app sigue funcionando igual con Wi-Fi, QR o código manual.
 */

internal data class CloudDeviceItem(
    val nodeId: String,
    val deviceName: String,
    val platform: String,
    val lanOrigin: String,
    val relayOrigin: String,
    val autoOtp: String,
    val otpExpiresEpoch: Long,
    val online: Boolean,
)

private const val CLOUD_REDIRECT_URI = "cockpit://auth/callback"
private const val DEFAULT_SUPABASE_URL = "https://xgmpxbelimekyftgshgf.supabase.co"
private const val DEFAULT_SUPABASE_KEY = "sb_publishable_YfjW5Sao6_FfVE-As2E1-g_A1SIlHDh"

internal fun CockpitActivity.cacheCloudConfigFromDesktop(state: JSONObject) {
    val obj = state.optJSONObject("cloud_auth") ?: return
    val url = obj.optString("supabase_url").trim().trimEnd('/')
    val key = obj.optString("supabase_key").trim()
    if (url.startsWith("https://") && key.length >= 20 && !key.startsWith("sb_secret_") && !key.contains("service_role")) {
        store.put("cloud_sb_url", url)
        store.put("cloud_sb_key", key)
    }
}

internal fun CockpitActivity.cloudSupabaseConfig(): Pair<String, String>? {
    val url = store.get("cloud_sb_url")?.trim()?.trimEnd('/').orEmpty().ifBlank { DEFAULT_SUPABASE_URL }
    val key = store.get("cloud_sb_key")?.trim().orEmpty().ifBlank { DEFAULT_SUPABASE_KEY }
    if (!url.startsWith("https://") || key.length < 20) return null
    if (key.startsWith("sb_secret_") || key.contains("service_role")) return null
    return url to key
}

internal fun CockpitActivity.cloudSessionEmail(): String? =
    store.get("cloud_email")?.takeIf { it.isNotBlank() && !store.get("cloud_access_token").isNullOrBlank() }
        ?.let { if (it == "Sesión Cockpit") uiText("Cockpit account", "Sesión Cockpit") else it }

internal fun CockpitActivity.handleCloudAuthIntent(intent: Intent?) {
    val data = intent?.data ?: return
    if (!data.scheme.equals("cockpit", ignoreCase = true) || !data.host.equals("auth", ignoreCase = true)) {
        return
    }
    val err = data.getQueryParameter("error_description") ?: data.getQueryParameter("error")
    if (!err.isNullOrBlank()) {
        this.showNotice((if (MobileLanguage.english) "Sign-in canceled: $err" else "Inicio de sesión cancelado: $err"))
        return
    }
    val code = data.getQueryParameter("code")?.takeIf { it.isNotBlank() }
    val fragParams = parseQueryFragment(data.fragment.orEmpty())
    val implicitToken = data.getQueryParameter("access_token") ?: fragParams["access_token"]
    val implicitRefresh = data.getQueryParameter("refresh_token") ?: fragParams["refresh_token"].orEmpty()
    val implicitExp = (data.getQueryParameter("expires_in") ?: fragParams["expires_in"])?.toLongOrNull() ?: 3600L

    val cfg = cloudSupabaseConfig() ?: run {
        this.showNotice(uiText("Set up your Supabase project first.", "Configura tu proyecto Supabase primero."))
        return
    }

    worker.execute {
        val result = runCatching {
            if (code != null) {
                val verifier = store.get("cloud_pkce_verifier").orEmpty()
                if (verifier.isBlank()) throw IOException(uiText("OAuth session expired. Try again.", "Sesión OAuth expirada; intenta de nuevo."))
                store.remove("cloud_pkce_verifier")
                val resp = supabaseJson(
                    cfg.first, cfg.second, "POST", "/auth/v1/token?grant_type=pkce", null,
                    JSONObject().put("auth_code", code).put("code_verifier", verifier),
                )
                persistCloudAuthJson(resp, "oauth")
            } else if (!implicitToken.isNullOrBlank()) {
                val userObj = supabaseJson(cfg.first, cfg.second, "GET", "/auth/v1/user", implicitToken, null)
                val email = userObj.optString("email", "Sesión Cockpit")
                val provider = userObj.optJSONObject("app_metadata")?.optString("provider", "oauth") ?: "oauth"
                store.put("cloud_access_token", implicitToken)
                if (implicitRefresh.isNotBlank()) store.put("cloud_refresh_token", implicitRefresh)
                store.put("cloud_email", email)
                store.put("cloud_provider", provider)
                store.put("cloud_expires_at", ((System.currentTimeMillis() / 1000L) + implicitExp).toString())
                email
            } else {
                throw IOException(uiText("OAuth callback had no code or token.", "Callback OAuth sin código ni token."))
            }
        }
        ui.post {
            if (isDestroyed) return@post
            result.onSuccess { email ->
                this.showNotice((if (MobileLanguage.english) "Signed in as $email" else "Sesión iniciada: $email"))
                showCloudAccountSheet()
            }.onFailure { e ->
                showErrorDialog(uiText("Couldn’t sign in", "No se pudo iniciar sesión"), e.message ?: uiText("OAuth error", "Error OAuth"), IncidentReports.Code.auth)
            }
        }
    }
}

internal fun CockpitActivity.showCloudAccountSheet() {
    val activeEmail = cloudSessionEmail()
    if (activeEmail != null) {
        showCloudDevicesSheet(activeEmail)
        return
    }
    var useOtpMode = true
    var otpSent = false
    var showServerCfg = cloudSupabaseConfig() == null

    showSheet(
        uiText("Cockpit account", "Sesión Cockpit"),
        uiText("Connect your PCs without scanning a QR code", "Conecta tus PCs sin escanear QR"),
        hasInput = true,
    ) { dialog, body ->
        body.addView(IncidentReports.toggle(this@showCloudAccountSheet))
        // Contenedor dinámico de proveedores OAuth (solo muestra los habilitados en Supabase)
        val oauthBox = column().apply { visibility = View.GONE }
        val oauthNote = text(uiText("Loading sign-in options…", "Cargando métodos de acceso…"), 11, CockpitTheme.dim).apply {
            setPadding(dp(2), 0, dp(2), dp(10))
        }
        body.addView(oauthBox, LinearLayout.LayoutParams(-1, -2))
        body.addView(oauthNote, LinearLayout.LayoutParams(-1, -2))

        fun renderEnabledProviders(enabled: Set<String>) {
            oauthBox.removeAllViews()
            val ordered = listOf(
                "google" to uiText("Continue with Google", "Continuar con Google"),
                "github" to uiText("Continue with GitHub", "Continuar con GitHub"),
                "discord" to uiText("Continue with Discord", "Continuar con Discord"),
                "apple" to uiText("Continue with Apple", "Continuar con Apple"),
            ).filter { enabled.contains(it.first) }
            if (ordered.isEmpty()) {
                oauthBox.visibility = View.GONE
                oauthNote.text = uiText("Sign in by email with a 6-digit code and no password.", "Acceso por correo activo (sin contraseña con código de 6 dígitos).")
                oauthNote.visibility = View.VISIBLE
                return
            }
            oauthNote.visibility = View.GONE
            oauthBox.visibility = View.VISIBLE
            for ((idx, pair) in ordered.withIndex()) {
                val (prov, lbl) = pair
                val isFirst = idx == 0
                val btn = pillButton(
                    lbl,
                    if (isFirst) CockpitTheme.primaryFg else CockpitTheme.ink,
                    if (isFirst) CockpitTheme.primaryBg else CockpitTheme.card,
                    if (isFirst) CockpitTheme.primaryBg else CockpitTheme.border,
                    14,
                    bold = isFirst,
                ) {
                    startAndroidOAuth(prov) { errMsg ->
                        this@showCloudAccountSheet.showNotice(errMsg)
                    }
                }.apply {
                    minHeight = dp(46)
                    background = cardDrawable(
                        if (isFirst) CockpitTheme.primaryBg else CockpitTheme.card,
                        if (isFirst) CockpitTheme.primaryBg else CockpitTheme.border,
                        12,
                    )
                }
                oauthBox.addView(btn, LinearLayout.LayoutParams(-1, -2).apply { bottomMargin = dp(8) })
            }
            oauthBox.addView(divider(), LinearLayout.LayoutParams(-1, maxOf(1, dp(1))).apply {
                topMargin = dp(4)
                bottomMargin = dp(12)
            })
        }

        cloudSupabaseConfig()?.let { cfg ->
            worker.execute {
                val enabled = runCatching { fetchEnabledOAuthProviders(cfg.first, cfg.second) }.getOrNull()
                ui.post {
                    if (!isDestroyed && dialog.isShowing) {
                        if (enabled != null) {
                            renderEnabledProviders(enabled)
                        } else {
                            oauthNote.text = uiText("Sign in with your email address.", "Accede con tu correo electrónico.")
                            oauthNote.visibility = View.VISIBLE
                        }
                    }
                }
            }
        } ?: run {
            oauthNote.visibility = View.GONE
        }

        val emailField = field(uiText("you@example.com", "tu-correo@ejemplo.com"), InputType.TYPE_CLASS_TEXT or InputType.TYPE_TEXT_VARIATION_EMAIL_ADDRESS)
        body.addView(emailField, LinearLayout.LayoutParams(-1, -2).apply { bottomMargin = dp(8) })

        val codeField = field(uiText("6-digit code", "Código de 6 dígitos"), InputType.TYPE_CLASS_NUMBER).apply {
            typeface = Typeface.MONOSPACE
            visibility = View.GONE
        }
        val passField = field(uiText("Password (at least 8 characters)", "Contraseña (mín. 8 caracteres)"), InputType.TYPE_CLASS_TEXT or InputType.TYPE_TEXT_VARIATION_PASSWORD).apply {
            visibility = View.GONE
        }
        body.addView(codeField, LinearLayout.LayoutParams(-1, -2).apply { bottomMargin = dp(8) })
        body.addView(passField, LinearLayout.LayoutParams(-1, -2).apply { bottomMargin = dp(8) })

        val errView = text("", 12, CockpitTheme.dangerRed).apply {
            background = cardDrawable(CockpitTheme.dangerTint, CockpitTheme.dangerRed, 10)
            setPadding(dp(12), dp(9), dp(12), dp(9))
            visibility = View.GONE
        }
        body.addView(errView, LinearLayout.LayoutParams(-1, -2).apply { bottomMargin = dp(8) })

        val primaryEmailBtn = pillButton(uiText("Email me a code", "Enviar código al correo"), CockpitTheme.primaryFg, CockpitTheme.primaryBg, CockpitTheme.primaryBg, 14, bold = true) {}.apply {
            minHeight = dp(48)
            background = cardDrawable(CockpitTheme.primaryBg, CockpitTheme.primaryBg, 12)
        }
        val secondaryBtn = pillButton(uiText("Use password", "Usar contraseña"), CockpitTheme.ink, CockpitTheme.card, CockpitTheme.border, 13, bold = false) {}.apply {
            minHeight = dp(44)
            background = cardDrawable(CockpitTheme.card, CockpitTheme.border, 12)
        }
        val signUpBtn = pillButton(uiText("Create a new account", "Crear cuenta nueva"), CockpitTheme.muted, CockpitTheme.elevated, CockpitTheme.border, 13, bold = false) {}.apply {
            minHeight = dp(44)
            visibility = View.GONE
        }

        fun syncFormLabels() {
            if (useOtpMode) {
                passField.visibility = View.GONE
                signUpBtn.visibility = View.GONE
                codeField.visibility = if (otpSent) View.VISIBLE else View.GONE
                primaryEmailBtn.text = if (otpSent) uiText("Verify code", "Verificar código") else uiText("Email me a code", "Enviar código al correo")
                secondaryBtn.text = uiText("Use password", "Usar contraseña")
            } else {
                codeField.visibility = View.GONE
                passField.visibility = View.VISIBLE
                signUpBtn.visibility = View.VISIBLE
                primaryEmailBtn.text = uiText("Sign in", "Iniciar sesión")
                secondaryBtn.text = uiText("Use an email code", "Usar código al correo")
            }
        }

        secondaryBtn.setOnClickListener {
            useOtpMode = !useOtpMode
            errView.visibility = View.GONE
            syncFormLabels()
        }

        primaryEmailBtn.setOnClickListener {
            val cfg = cloudSupabaseConfig()
            if (cfg == null) {
                errView.text = uiText("Set up your Supabase URL and publishable key below first.", "Primero configura la URL y Publishable Key de Supabase abajo.")
                errView.visibility = View.VISIBLE
                return@setOnClickListener
            }
            val email = emailField.text.toString().trim().lowercase()
            if (!email.contains("@") || email.length < 5) {
                errView.text = uiText("Enter a valid email address.", "Introduce un correo válido.")
                errView.visibility = View.VISIBLE
                return@setOnClickListener
            }
            errView.visibility = View.GONE
            primaryEmailBtn.isEnabled = false
            primaryEmailBtn.alpha = 0.5f

            worker.execute {
                val res = runCatching {
                    if (useOtpMode && !otpSent) {
                        supabaseJson(cfg.first, cfg.second, "POST", "/auth/v1/otp", null,
                            JSONObject().put("email", email).put("create_user", true))
                        "OTP_SENT"
                    } else if (useOtpMode) {
                        val code = codeField.text.toString().filter { it.isLetterOrDigit() }
                        if (code.length < 6) throw IOException(uiText("Enter the 6-digit code.", "Introduce el código de 6 dígitos."))
                        val resp = supabaseJson(cfg.first, cfg.second, "POST", "/auth/v1/verify", null,
                            JSONObject().put("email", email).put("token", code).put("type", "email"))
                        persistCloudAuthJson(resp, "email")
                        "SIGNED_IN"
                    } else {
                        val pass = passField.text.toString()
                        if (pass.length < 6) throw IOException(uiText("Enter your password (at least 6 characters).", "Introduce tu contraseña (mín. 6 caracteres)."))
                        val resp = supabaseJson(cfg.first, cfg.second, "POST", "/auth/v1/token?grant_type=password", null,
                            JSONObject().put("email", email).put("password", pass))
                        persistCloudAuthJson(resp, "email")
                        "SIGNED_IN"
                    }
                }
                ui.post {
                    primaryEmailBtn.isEnabled = true
                    primaryEmailBtn.alpha = 1f
                    res.onSuccess { status ->
                        if (status == "OTP_SENT") {
                            otpSent = true
                            syncFormLabels()
                            this@showCloudAccountSheet.showNotice((if (MobileLanguage.english) "Code sent to $email" else "Código enviado a $email"))
                        } else {
                            dialog.dismiss()
                            showCloudAccountSheet()
                        }
                    }.onFailure { e ->
                        errView.text = e.message ?: uiText("Authentication error", "Error de autenticación")
                        errView.visibility = View.VISIBLE
                    }
                }
            }
        }

        signUpBtn.setOnClickListener {
            val cfg = cloudSupabaseConfig()
            if (cfg == null) {
                errView.text = uiText("Set up your Supabase URL and publishable key below first.", "Primero configura la URL y Publishable Key de Supabase abajo.")
                errView.visibility = View.VISIBLE
                return@setOnClickListener
            }
            val email = emailField.text.toString().trim().lowercase()
            val pass = passField.text.toString()
            if (!email.contains("@") || pass.length < 8) {
                errView.text = uiText("Enter a valid email address and a password of at least 8 characters.", "Correo válido y contraseña de al menos 8 caracteres.")
                errView.visibility = View.VISIBLE
                return@setOnClickListener
            }
            errView.visibility = View.GONE
            signUpBtn.isEnabled = false
            worker.execute {
                val res = runCatching {
                    val resp = supabaseJson(cfg.first, cfg.second, "POST", "/auth/v1/signup", null,
                        JSONObject().put("email", email).put("password", pass))
                    if (resp.optString("access_token").isNotBlank()) {
                        persistCloudAuthJson(resp, "email")
                        true
                    } else {
                        false
                    }
                }
                ui.post {
                    signUpBtn.isEnabled = true
                    res.onSuccess { signedIn ->
                        if (signedIn) {
                            dialog.dismiss()
                            showCloudAccountSheet()
                        } else {
                            this@showCloudAccountSheet.showNotice(uiText("Account created. Check your email to confirm.", "Cuenta creada. Revisa tu correo y confirma."))
                        }
                    }.onFailure { e ->
                        errView.text = e.message ?: uiText("Couldn’t create account", "No se pudo crear la cuenta")
                        errView.visibility = View.VISIBLE
                    }
                }
            }
        }

        body.addView(primaryEmailBtn, LinearLayout.LayoutParams(-1, -2).apply { bottomMargin = dp(8) })
        body.addView(secondaryBtn, LinearLayout.LayoutParams(-1, -2).apply { bottomMargin = dp(6) })
        body.addView(signUpBtn, LinearLayout.LayoutParams(-1, -2).apply { bottomMargin = dp(8) })

        // Configuración del servidor Supabase (URL + Publishable Key)
        val sbWrap = column().apply {
            background = cardDrawable(CockpitTheme.card, CockpitTheme.border, 12)
            setPadding(dp(12), dp(10), dp(12), dp(10))
            visibility = if (showServerCfg) View.VISIBLE else View.GONE
        }
        sbWrap.addView(text(uiText("Custom Supabase server", "Servidor Supabase personalizado"), 11, CockpitTheme.muted).apply {
            setPadding(0, 0, 0, dp(6))
        })
        val sbUrlField = field(uiText("https://your-project.supabase.co", "https://tu-proyecto.supabase.co"), InputType.TYPE_CLASS_TEXT or InputType.TYPE_TEXT_VARIATION_URI).apply {
            setText(store.get("cloud_sb_url").orEmpty())
        }
        val sbKeyField = field(uiText("Publishable Key (sb_publishable_...)", "Clave pública (sb_publishable_...)"), InputType.TYPE_CLASS_TEXT).apply {
            setText(store.get("cloud_sb_key").orEmpty())
        }
        sbWrap.addView(sbUrlField, LinearLayout.LayoutParams(-1, -2).apply { bottomMargin = dp(6) })
        sbWrap.addView(sbKeyField, LinearLayout.LayoutParams(-1, -2).apply { bottomMargin = dp(8) })
        sbWrap.addView(pillButton(uiText("Save server", "Guardar servidor"), CockpitTheme.ink, CockpitTheme.elevated, CockpitTheme.border, 13, bold = true) {
            val u = sbUrlField.text.toString().trim().trimEnd('/')
            val k = sbKeyField.text.toString().trim()
            if (!u.startsWith("https://") || k.length < 20 || k.startsWith("sb_secret_") || k.contains("service_role")) {
                errView.text = uiText("Use an HTTPS URL and your public publishable key. Never use service_role.", "Usa una URL HTTPS y tu Publishable Key pública (nunca service_role).")
                errView.visibility = View.VISIBLE
                return@pillButton
            }
            store.put("cloud_sb_url", u)
            store.put("cloud_sb_key", k)
            errView.visibility = View.GONE
            sbWrap.visibility = View.GONE
            this@showCloudAccountSheet.showNotice(uiText("Supabase server saved", "Servidor Supabase guardado"))
        }, LinearLayout.LayoutParams(-1, -2))

        val cfgToggle = text(
            if (showServerCfg) uiText("Hide custom server", "Ocultar servidor personalizado") else uiText("Custom server", "Servidor personalizado"),
            12, CockpitTheme.dim,
        ).apply {
            gravity = Gravity.CENTER
            setPadding(dp(4), dp(8), dp(4), dp(6))
            setOnClickListener {
                showServerCfg = !showServerCfg
                sbWrap.visibility = if (showServerCfg) View.VISIBLE else View.GONE
                text = if (showServerCfg) uiText("Hide custom server", "Ocultar servidor personalizado") else uiText("Custom server", "Servidor personalizado")
            }
        }
        body.addView(cfgToggle, LinearLayout.LayoutParams(-1, -2))
        body.addView(sbWrap, LinearLayout.LayoutParams(-1, -2))
    }
}

private fun CockpitActivity.showCloudDevicesSheet(email: String) {
    showSheet(uiText("My Cockpit account", "Mi sesión Cockpit"), email) { dialog, body ->
        body.addView(IncidentReports.toggle(this@showCloudDevicesSheet))
        val listBox = column()
        val statusMsg = text(uiText("Looking for your connected PCs…", "Buscando tus PCs conectadas…"), 13, CockpitTheme.muted).apply {
            setPadding(dp(2), dp(6), dp(2), dp(10))
        }
        body.addView(statusMsg)
        body.addView(listBox)

        fun loadDevices() {
            statusMsg.text = uiText("Syncing devices…", "Sincronizando equipos…")
            statusMsg.visibility = View.VISIBLE
            listBox.removeAllViews()
            worker.execute {
                val res = runCatching { fetchCloudDevicesBlocking() }
                ui.post {
                    if (isDestroyed) return@post
                    res.onSuccess { devices ->
                        listBox.removeAllViews()
                        if (devices.isEmpty()) {
                            statusMsg.text = uiText("No PCs are available on this account yet. Sign in to Cockpit Desktop with the same account.", "Aún no hay PCs anunciadas en esta cuenta. Inicia sesión con la misma cuenta en Cockpit Desktop.")
                            statusMsg.visibility = View.VISIBLE
                        } else {
                            statusMsg.visibility = View.GONE
                            val nowSec = System.currentTimeMillis() / 1000L
                            for (dev in devices) {
                                val canAutoPair = dev.autoOtp.length == 8 && dev.otpExpiresEpoch > nowSec + 5 &&
                                    (dev.lanOrigin.isNotBlank() || dev.relayOrigin.isNotBlank())
                                val targetUrl = dev.lanOrigin.ifBlank { dev.relayOrigin }
                                val rowCard = row().apply {
                                    gravity = Gravity.CENTER_VERTICAL
                                    background = cardDrawable(CockpitTheme.card, CockpitTheme.border, 12)
                                    setPadding(dp(12), dp(10), dp(10), dp(10))
                                }
                                rowCard.addView(
                                    View(this@showCloudDevicesSheet).apply {
                                        background = circle(if (dev.online) CockpitTheme.connectedGreen else CockpitTheme.dim)
                                    },
                                    LinearLayout.LayoutParams(dp(9), dp(9)).apply { rightMargin = dp(10) },
                                )
                                val info = column()
                                info.addView(text(dev.deviceName, 14, CockpitTheme.ink).apply {
                                    typeface = Typeface.DEFAULT_BOLD
                                    maxLines = 1
                                    ellipsize = TextUtils.TruncateAt.END
                                })
                                info.addView(text(
                                    "${dev.platform} · ${if (dev.online) uiText("Online", "En línea") else uiText("Offline", "Sin conexión")}",
                                    11, CockpitTheme.muted,
                                ))
                                rowCard.addView(info, LinearLayout.LayoutParams(0, -2, 1f).apply { rightMargin = dp(8) })

                                if (canAutoPair) {
                                    rowCard.addView(
                                        pillButton(uiText("Connect", "Conectar"), CockpitTheme.primaryFg, CockpitTheme.primaryBg, CockpitTheme.primaryBg, 12, bold = true) {
                                            dialog.dismiss()
                                            connectNode(
                                                address = targetUrl,
                                                otp = dev.autoOtp,
                                                expectedHost = dev.deviceName,
                                                relayUrl = dev.relayOrigin.ifBlank { null },
                                            ) { pairRes ->
                                                pairRes.onSuccess(::switchNode).onFailure { err ->
                                                    showErrorDialog(uiText("Couldn’t connect", "No se pudo conectar"), friendlyPairError(err))
                                                }
                                            }
                                        },
                                        LinearLayout.LayoutParams(-2, dp(34)),
                                    )
                                } else {
                                    rowCard.addView(badgePill(uiText("Offline", "Sin conexión"), CockpitTheme.muted, CockpitTheme.elevated))
                                }
                                listBox.addView(rowCard, LinearLayout.LayoutParams(-1, -2).apply { bottomMargin = dp(8) })
                            }
                        }
                    }.onFailure { e ->
                        statusMsg.text = e.message ?: uiText("Couldn’t load devices", "Error cargando equipos")
                        statusMsg.visibility = View.VISIBLE
                    }
                }
            }
        }

        loadDevices()

        val actionRow = row().apply { gravity = Gravity.CENTER_VERTICAL }
        val refreshBtn = pillButton(uiText("Refresh", "Actualizar"), CockpitTheme.ink, CockpitTheme.elevated, CockpitTheme.border, 13, bold = false) {
            loadDevices()
        }.apply {
            minHeight = dp(42)
            background = cardDrawable(CockpitTheme.elevated, CockpitTheme.border, 12)
        }
        val logoutBtn = pillButton(uiText("Sign out", "Cerrar sesión"), CockpitTheme.dangerRed, CockpitTheme.dangerTint, CockpitTheme.dangerRed, 13, bold = false) {
            store.remove("cloud_access_token")
            store.remove("cloud_refresh_token")
            store.remove("cloud_email")
            store.remove("cloud_provider")
            store.remove("cloud_expires_at")
            dialog.dismiss()
            this@showCloudDevicesSheet.showNotice(uiText("Signed out", "Sesión cerrada"))
        }.apply {
            minHeight = dp(42)
            background = cardDrawable(CockpitTheme.dangerTint, CockpitTheme.dangerRed, 12)
        }
        actionRow.addView(refreshBtn, LinearLayout.LayoutParams(0, -2, 1f).apply { rightMargin = dp(8) })
        actionRow.addView(logoutBtn, LinearLayout.LayoutParams(0, -2, 1f))
        body.addView(actionRow, LinearLayout.LayoutParams(-1, -2).apply { topMargin = dp(8) })
    }
}

private fun fetchEnabledOAuthProviders(baseUrl: String, pubKey: String): Set<String> {
    val raw = supabaseRaw(baseUrl, pubKey, "GET", "/auth/v1/settings", null, null)
    val ext = JSONObject(raw).optJSONObject("external") ?: return emptySet()
    val out = linkedSetOf<String>()
    for (p in listOf("google", "github", "discord", "apple")) {
        if (ext.optBoolean(p, false)) out.add(p)
    }
    return out
}

private fun CockpitActivity.startAndroidOAuth(provider: String, onError: (String) -> Unit) {
    val cfg = cloudSupabaseConfig()
    if (cfg == null) {
        onError(uiText("Set up your Supabase project below first.", "Primero configura tu proyecto Supabase abajo."))
        return
    }
    val raw = ByteArray(32).also { SecureRandom().nextBytes(it) }
    val verifier = Base64.encodeToString(raw, Base64.URL_SAFE or Base64.NO_WRAP or Base64.NO_PADDING)
    val digest = MessageDigest.getInstance("SHA-256").digest(verifier.toByteArray(Charsets.UTF_8))
    val challenge = Base64.encodeToString(digest, Base64.URL_SAFE or Base64.NO_WRAP or Base64.NO_PADDING)
    store.put("cloud_pkce_verifier", verifier)

    val authUri = Uri.parse("${cfg.first}/auth/v1/authorize").buildUpon()
        .appendQueryParameter("provider", provider)
        .appendQueryParameter("redirect_to", CLOUD_REDIRECT_URI)
        .appendQueryParameter("code_challenge", challenge)
        .appendQueryParameter("code_challenge_method", "s256")
        .build()
    runCatching {
        val intent = Intent(Intent.ACTION_VIEW, authUri).apply {
            addCategory(Intent.CATEGORY_BROWSABLE)
            addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
        }
        startActivity(intent)
    }.onFailure {
        onError((if (MobileLanguage.english) "No browser found to open $provider." else "No se encontró navegador para abrir $provider."))
    }
}

private fun CockpitActivity.persistCloudAuthJson(resp: JSONObject, fallbackProvider: String): String {
    val token = resp.optString("access_token").trim()
    if (token.isBlank()) throw IOException(uiText("No access token in the response", "Respuesta sin access_token"))
    val refresh = resp.optString("refresh_token").trim()
    val now = System.currentTimeMillis() / 1000L
    val exp = resp.optLong("expires_at", 0L).takeIf { it > 0L }
        ?: (now + resp.optLong("expires_in", 3600L))
    val user = resp.optJSONObject("user")
    val email = user?.optString("email")?.takeIf { it.isNotBlank() } ?: "Sesión Cockpit"
    val provider = user?.optJSONObject("app_metadata")?.optString("provider")?.takeIf { it.isNotBlank() } ?: fallbackProvider
    store.put("cloud_access_token", token)
    if (refresh.isNotBlank()) store.put("cloud_refresh_token", refresh)
    store.put("cloud_email", email)
    store.put("cloud_provider", provider)
    store.put("cloud_expires_at", exp.toString())
    return email
}

private fun CockpitActivity.ensureFreshCloudToken(baseUrl: String, pubKey: String): String {
    val token = store.get("cloud_access_token").orEmpty()
    val exp = store.get("cloud_expires_at")?.toLongOrNull() ?: 0L
    val now = System.currentTimeMillis() / 1000L
    if (token.isNotBlank() && exp > now + 90) return token
    val refresh = store.get("cloud_refresh_token").orEmpty()
    if (refresh.isBlank()) throw IOException(uiText("Your session expired. Sign in again.", "Sesión expirada. Vuelve a iniciar sesión."))
    val resp = supabaseJson(baseUrl, pubKey, "POST", "/auth/v1/token?grant_type=refresh_token", null,
        JSONObject().put("refresh_token", refresh))
    persistCloudAuthJson(resp, store.get("cloud_provider") ?: "email")
    return store.get("cloud_access_token").orEmpty()
}

internal fun CockpitActivity.fetchCloudDevicesBlocking(): List<CloudDeviceItem> {
    val cfg = cloudSupabaseConfig() ?: throw IOException(uiText("Supabase is not configured.", "Supabase no configurado."))
    val token = ensureFreshCloudToken(cfg.first, cfg.second)
    val raw = supabaseRaw(
        cfg.first, cfg.second, "GET",
        "/rest/v1/user_devices?select=node_id,device_name,platform,lan_origin,relay_origin,auto_otp,otp_expires_at,last_seen_at&order=last_seen_at.desc&limit=16",
        token, null,
    )
    val arr = JSONArray(raw)
    val nowSec = System.currentTimeMillis() / 1000L
    val out = mutableListOf<CloudDeviceItem>()
    for (i in 0 until arr.length()) {
        val obj = arr.optJSONObject(i) ?: continue
        val nodeId = obj.optString("node_id")
        if (nodeId.isBlank()) continue
        val lastSeen = parseIsoEpoch(obj.optString("last_seen_at"))
        val otpExp = parseIsoEpoch(obj.optString("otp_expires_at"))
        val rawOtp = obj.optString("auto_otp")
        out.add(
            CloudDeviceItem(
                nodeId = nodeId,
                deviceName = obj.optString("device_name").ifBlank { nodeId },
                platform = obj.optString("platform", "desktop"),
                lanOrigin = obj.optString("lan_origin"),
                relayOrigin = obj.optString("relay_origin"),
                autoOtp = if (otpExp > nowSec) rawOtp else "",
                otpExpiresEpoch = if (otpExp > nowSec) otpExp else 0L,
                online = (nowSec - lastSeen) <= 180L,
            ),
        )
    }
    return out
}

private fun parseIsoEpoch(raw: String): Long =
    if (raw.isBlank()) 0L else runCatching { OffsetDateTime.parse(raw).toEpochSecond() }.getOrDefault(0L)

private fun parseQueryFragment(fragment: String): Map<String, String> =
    fragment.split('&').mapNotNull { part ->
        val idx = part.indexOf('=')
        if (idx <= 0) null else Uri.decode(part.substring(0, idx)) to Uri.decode(part.substring(idx + 1))
    }.toMap()

private fun supabaseJson(
    baseUrl: String,
    pubKey: String,
    method: String,
    path: String,
    bearer: String?,
    body: JSONObject?,
): JSONObject {
    val raw = supabaseRaw(baseUrl, pubKey, method, path, bearer, body)
    return if (raw.isBlank()) JSONObject().put("ok", true) else JSONObject(raw)
}

private fun supabaseRaw(
    baseUrl: String,
    pubKey: String,
    method: String,
    path: String,
    bearer: String?,
    body: JSONObject?,
): String {
    val conn = URI("${baseUrl.trimEnd('/')}$path").toURL().openConnection() as HttpURLConnection
    try {
        conn.connectTimeout = 8_000
        conn.readTimeout = 15_000
        conn.instanceFollowRedirects = false
        conn.requestMethod = method
        conn.setRequestProperty("apikey", pubKey)
        if (!bearer.isNullOrBlank()) {
            conn.setRequestProperty("Authorization", "Bearer $bearer")
        }
        if (body != null) {
            conn.doOutput = true
            conn.setRequestProperty("Content-Type", "application/json")
            conn.outputStream.use { it.write(body.toString().toByteArray(Charsets.UTF_8)) }
        }
        val code = conn.responseCode
        val stream = if (code in 200..299) conn.inputStream else conn.errorStream
        val text = stream?.bufferedReader()?.use { it.readText() }.orEmpty()
        if (code !in 200..299) {
            val msg = runCatching {
                val j = JSONObject(text)
                j.optString("msg").ifBlank { j.optString("error_description").ifBlank { j.optString("message").ifBlank { j.optString("error") } } }
            }.getOrNull().orEmpty()
            throw IOException(msg.ifBlank { (if (MobileLanguage.english) "Supabase HTTP error $code" else "Error Supabase HTTP $code") })
        }
        return text
    } finally {
        conn.disconnect()
    }
}
