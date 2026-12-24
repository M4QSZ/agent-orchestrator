package com.cockpit.mobile

import android.content.Context
import android.security.keystore.KeyGenParameterSpec
import android.security.keystore.KeyProperties
import android.util.Base64
import javax.crypto.Cipher
import javax.crypto.KeyGenerator
import javax.crypto.SecretKey
import javax.crypto.spec.GCMParameterSpec
import java.security.KeyStore

internal class PrivateStore(context: Context) {
    private val prefs = context.getSharedPreferences("cockpit", Context.MODE_PRIVATE)
    private val alias = "cockpit-device-v1"
    private val cache = HashMap<String, String?>()
    @Volatile private var cachedKey: SecretKey? = null

    private fun key(): SecretKey {
        cachedKey?.let { return it }
        val keys = KeyStore.getInstance("AndroidKeyStore").apply { load(null) }
        val existing = keys.getKey(alias, null) as? SecretKey
        val resolved = existing ?: KeyGenerator.getInstance(KeyProperties.KEY_ALGORITHM_AES, "AndroidKeyStore").apply {
            init(KeyGenParameterSpec.Builder(alias, KeyProperties.PURPOSE_ENCRYPT or KeyProperties.PURPOSE_DECRYPT)
                .setBlockModes(KeyProperties.BLOCK_MODE_GCM)
                .setEncryptionPaddings(KeyProperties.ENCRYPTION_PADDING_NONE)
                .setKeySize(256).build())
        }.generateKey()
        cachedKey = resolved
        return resolved
    }

    @Synchronized fun get(name: String): String? {
        if (cache.containsKey(name)) return cache[name]
        val value = prefs.getString(name, null)
        if (value == null) {
            cache[name] = null
            return null
        }
        val decrypted = runCatching {
            val bytes = Base64.decode(value, Base64.NO_WRAP)
            if (bytes.size <= 12) return@runCatching null
            val cipher = Cipher.getInstance("AES/GCM/NoPadding")
            cipher.init(Cipher.DECRYPT_MODE, key(), GCMParameterSpec(128, bytes.copyOfRange(0, 12)))
            cipher.updateAAD(name.toByteArray())
            cipher.doFinal(bytes, 12, bytes.size - 12).toString(Charsets.UTF_8)
        }.onFailure {
            prefs.edit().remove(name).apply()
        }.getOrNull()
        cache[name] = decrypted
        return decrypted
    }

    @Synchronized fun put(name: String, value: String) {
        if (cache.containsKey(name) && cache[name] == value) return
        val cipher = Cipher.getInstance("AES/GCM/NoPadding")
        cipher.init(Cipher.ENCRYPT_MODE, key())
        cipher.updateAAD(name.toByteArray())
        val bytes = cipher.iv + cipher.doFinal(value.toByteArray())
        check(prefs.edit().putString(name, Base64.encodeToString(bytes, Base64.NO_WRAP)).commit())
        cache[name] = value
    }

    @Synchronized fun remove(name: String) {
        cache[name] = null
        prefs.edit().remove(name).apply()
    }
}
