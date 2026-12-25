package com.cockpit.mobile

import android.animation.ValueAnimator
import android.content.Context
import android.graphics.Canvas
import android.graphics.Color
import android.graphics.ColorFilter
import android.graphics.LinearGradient
import android.graphics.Paint
import android.graphics.Path
import android.graphics.PixelFormat
import android.graphics.RadialGradient
import android.graphics.RectF
import android.graphics.Shader
import android.graphics.drawable.Drawable
import android.os.SystemClock
import android.view.View
import android.view.animation.LinearInterpolator
import kotlin.math.PI
import kotlin.math.abs
import kotlin.math.atan2
import kotlin.math.ceil
import kotlin.math.cos
import kotlin.math.max
import kotlin.math.sin
import kotlin.math.sqrt
import kotlin.math.tan
import org.json.JSONArray

/**
 * Logos vectoriales oficiales de marcas IA, acentos de proveedor y micro-animaciones
 * nativas de Cockpit (arco orbital, ondas de pensamiento y ecualizador de 3 barras)
 * en paridad visual 1:1 con Cockpit Desktop y Cockpit iOS.
 */
enum class CockpitAiBrand {
    AUTO,
    CLAUDE,
    OPENAI,
    GEMINI,
    ANTIGRAVITY,
    COPILOT,
    OPENCODE,
    DEEPSEEK,
    QWEN,
    NVIDIA,
    META,
    MISTRAL,
    XAI,
    OPENROUTER,
}

object CockpitBrandIcons {
    private val svgPathCache = HashMap<String, Path>()

    private const val OPENAI_PATH = "M9.205 8.658v-2.26c0-.19.072-.333.238-.428l4.543-2.616c.619-.357 1.356-.523 2.117-.523 2.854 0 4.662 2.212 4.662 4.566 0 .167 0 .357-.024.547l-4.71-2.759a.797.797 0 00-.856 0l-5.97 3.473zm10.609 8.8V12.06c0-.333-.143-.57-.429-.737l-5.97-3.473 1.95-1.118a.433.433 0 01.476 0l4.543 2.617c1.309.76 2.189 2.378 2.189 3.948 0 1.808-1.07 3.473-2.76 4.163zM7.802 12.703l-1.95-1.142c-.167-.095-.239-.238-.239-.428V5.899c0-2.545 1.95-4.472 4.591-4.472 1 0 1.927.333 2.712.928L8.23 5.067c-.285.166-.428.404-.428.737v6.898zM12 15.128l-2.795-1.57v-3.33L12 8.658l2.795 1.57v3.33L12 15.128zm1.796 7.23c-1 0-1.927-.332-2.712-.927l4.686-2.712c.285-.166.428-.404.428-.737v-6.898l1.974 1.142c.167.095.238.238.238.428v5.233c0 2.545-1.974 4.472-4.614 4.472zm-5.637-5.303l-4.544-2.617c-1.308-.761-2.188-2.378-2.188-3.948A4.482 4.482 0 014.21 6.327v5.423c0 .333.143.571.428.738l5.947 3.449-1.95 1.118a.432.432 0 01-.476 0zm-.262 3.9c-2.688 0-4.662-2.021-4.662-4.519 0-.19.024-.38.047-.57l4.686 2.71c.286.167.571.167.856 0l5.97-3.448v2.26c0 .19-.07.333-.237.428l-4.543 2.616c-.619.357-1.356.523-2.117.523zm5.899 2.83a5.947 5.947 0 005.827-4.756C22.287 18.339 24 15.84 24 13.296c0-1.665-.713-3.282-1.998-4.448.119-.5.19-.999.19-1.498 0-3.401-2.759-5.947-5.946-5.947-.642 0-1.26.095-1.88.31A5.962 5.962 0 0010.205 0a5.947 5.947 0 00-5.827 4.757C1.713 5.447 0 7.945 0 10.49c0 1.666.713 3.283 1.998 4.448-.119.5-.19 1-.19 1.499 0 3.401 2.759 5.946 5.946 5.946.642 0 1.26-.095 1.88-.309a5.96 5.96 0 004.162 1.713z"
    private const val CLAUDE_PATH = "M4.709 15.955l4.72-2.647.08-.23-.08-.128H9.2l-.79-.048-2.698-.073-2.339-.097-2.266-.122-.571-.121L0 11.784l.055-.352.48-.321.686.06 1.52.103 2.278.158 1.652.097 2.449.255h.389l.055-.157-.134-.098-.103-.097-2.358-1.596-2.552-1.688-1.336-.972-.724-.491-.364-.462-.158-1.008.656-.722.881.06.225.061.893.686 1.908 1.476 2.491 1.833.365.304.145-.103.019-.073-.164-.274-1.355-2.446-1.446-2.49-.644-1.032-.17-.619a2.97 2.97 0 01-.104-.729L6.283.134 6.696 0l.996.134.42.364.62 1.414 1.002 2.229 1.555 3.03.456.898.243.832.091.255h.158V9.01l.128-1.706.237-2.095.23-2.695.08-.76.376-.91.747-.492.584.28.48.685-.067.444-.286 1.851-.559 2.903-.364 1.942h.212l.243-.242.985-1.306 1.652-2.064.73-.82.85-.904.547-.431h1.033l.76 1.129-.34 1.166-1.064 1.347-.881 1.142-1.264 1.7-.79 1.36.073.11.188-.02 2.856-.606 1.543-.28 1.841-.315.833.388.091.395-.328.807-1.969.486-2.309.462-3.439.813-.042.03.049.061 1.549.146.662.036h1.622l3.02.225.79.522.474.638-.079.485-1.215.62-1.64-.389-3.829-.91-1.312-.329h-.182v.11l1.093 1.068 2.006 1.81 2.509 2.33.127.578-.322.455-.34-.049-2.205-1.657-.851-.747-1.926-1.62h-.128v.17l.444.649 2.345 3.521.122 1.08-.17.353-.608.213-.668-.122-1.374-1.925-1.415-2.167-1.143-1.943-.14.08-.674 7.254-.316.37-.729.28-.607-.461-.322-.747.322-1.476.389-1.924.315-1.53.286-1.9.17-.632-.012-.042-.14.018-1.434 1.967-2.18 2.945-1.726 1.845-.414.164-.717-.37.067-.662.401-.589 2.388-3.036 1.44-1.882.93-1.086-.006-.158h-.055L4.132 18.56l-1.13.146-.487-.456.061-.746.231-.243 1.908-1.312-.006.006z"
    private const val GEMINI_PATH = "M20.616 10.835a14.147 14.147 0 01-4.45-3.001 14.111 14.111 0 01-3.678-6.452.503.503 0 00-.975 0 14.134 14.134 0 01-3.679 6.452 14.155 14.155 0 01-4.45 3.001c-.65.28-1.318.505-2.002.678a.502.502 0 000 .975c.684.172 1.35.397 2.002.677a14.147 14.147 0 014.45 3.001 14.112 14.112 0 013.679 6.453.502.502 0 00.975 0c.172-.685.397-1.351.677-2.003a14.145 14.145 0 013.001-4.45 14.113 14.113 0 016.453-3.678.503.503 0 000-.975 13.245 13.245 0 01-2.003-.678z"
    private const val GEMINI_COLOR_MASK_65 = "M32.447 0c.68 0 1.273.465 1.439 1.125a38.904 38.904 0 001.999 5.905c2.152 5 5.105 9.376 8.854 13.125 3.751 3.75 8.126 6.703 13.125 8.855a38.98 38.98 0 005.906 1.999c.66.166 1.124.758 1.124 1.438 0 .68-.464 1.273-1.125 1.439a38.902 38.902 0 00-5.905 1.999c-5 2.152-9.375 5.105-13.125 8.854-3.749 3.751-6.702 8.126-8.854 13.125a38.973 38.973 0 00-2 5.906 1.485 1.485 0 01-1.438 1.124c-.68 0-1.272-.464-1.438-1.125a38.913 38.913 0 00-2-5.905c-2.151-5-5.103-9.375-8.854-13.125-3.75-3.749-8.125-6.702-13.125-8.854a38.973 38.973 0 00-5.905-2A1.485 1.485 0 010 32.448c0-.68.465-1.272 1.125-1.438a38.903 38.903 0 005.905-2c5-2.151 9.376-5.104 13.125-8.854 3.75-3.749 6.703-8.125 8.855-13.125a38.972 38.972 0 001.999-5.905A1.485 1.485 0 0132.447 0z"
    private const val ANTIGRAVITY_PATH = "M21.751 22.607c1.34 1.005 3.35.335 1.508-1.508C17.73 15.74 18.904 1 12.037 1 5.17 1 6.342 15.74.815 21.1c-2.01 2.009.167 2.511 1.507 1.506 5.192-3.517 4.857-9.714 9.715-9.714 4.857 0 4.522 6.197 9.714 9.715z"
    private const val COPILOT_PATH = "M19.245 5.364c1.322 1.36 1.877 3.216 2.11 5.817.622 0 1.2.135 1.592.654l.73.964c.21.278.323.61.323.955v2.62c0 .339-.173.669-.453.868C20.239 19.602 16.157 21.5 12 21.5c-4.6 0-9.205-2.583-11.547-4.258-.28-.2-.452-.53-.453-.868v-2.62c0-.345.113-.679.321-.956l.73-.963c.392-.517.974-.654 1.593-.654l.029-.297c.25-2.446.81-4.213 2.082-5.52 2.461-2.54 5.71-2.851 7.146-2.864h.198c1.436.013 4.685.323 7.146 2.864zm-7.244 4.328c-.284 0-.613.016-.962.05-.123.447-.305.85-.57 1.108-1.05 1.023-2.316 1.18-2.994 1.18-.638 0-1.306-.13-1.851-.464-.516.165-1.012.403-1.044.996a65.882 65.882 0 00-.063 2.884l-.002.48c-.002.563-.005 1.126-.013 1.69.002.326.204.63.51.765 2.482 1.102 4.83 1.657 6.99 1.657 2.156 0 4.504-.555 6.985-1.657a.854.854 0 00.51-.766c.03-1.682.006-3.372-.076-5.053-.031-.596-.528-.83-1.046-.996-.546.333-1.212.464-1.85.464-.677 0-1.942-.157-2.993-1.18-.266-.258-.447-.661-.57-1.108-.32-.032-.64-.049-.96-.05zm-2.525 4.013c.539 0 .976.426.976.95v1.753c0 .525-.437.95-.976.95a.964.964 0 01-.976-.95v-1.752c0-.525.437-.951.976-.951zm5 0c.539 0 .976.426.976.95v1.753c0 .525-.437.95-.976.95a.964.964 0 01-.976-.95v-1.752c0-.525.437-.951.976-.951zM7.635 5.087c-1.05.102-1.935.438-2.385.906-.975 1.037-.765 3.668-.21 4.224.405.394 1.17.657 1.995.657h.09c.649-.013 1.785-.176 2.73-1.11.435-.41.705-1.433.675-2.47-.03-.834-.27-1.52-.63-1.813-.39-.336-1.275-.482-2.265-.394zm6.465.394c-.36.292-.6.98-.63 1.813-.03 1.037.24 2.06.675 2.47.968.957 2.136 1.104 2.776 1.11h.044c.825 0 1.59-.263 1.995-.657.555-.556.765-3.187-.21-4.224-.45-.468-1.335-.804-2.385-.906-.99-.088-1.875.058-2.265.394zM12 7.615c-.24 0-.525.015-.84.044.03.16.045.336.06.526l-.001.159a2.94 2.94 0 01-.014.25c.225-.022.425-.027.612-.028h.366c.187 0 .387.006.612.028-.015-.146-.015-.277-.015-.409.015-.19.03-.365.06-.526a9.29 9.29 0 00-.84-.044z"
    private const val OPENCODE_PATH = "M16 6H8v12h8V6zm4 16H4V2h16v20z"
    private const val DEEPSEEK_PATH = "M23.748 4.482c-.254-.124-.364.113-.512.234-.051.039-.094.09-.137.136-.372.397-.806.657-1.373.626-.829-.046-1.537.214-2.163.848-.133-.782-.575-1.248-1.247-1.548-.352-.156-.708-.311-.955-.65-.172-.241-.219-.51-.305-.774-.055-.16-.11-.323-.293-.35-.2-.031-.278.136-.356.276-.313.572-.434 1.202-.422 1.84.027 1.436.633 2.58 1.838 3.393.137.093.172.187.129.323-.082.28-.18.552-.266.833-.055.179-.137.217-.329.14a5.526 5.526 0 01-1.736-1.18c-.857-.828-1.631-1.742-2.597-2.458a11.365 11.365 0 00-.689-.471c-.985-.957.13-1.743.388-1.836.27-.098.093-.432-.779-.428-.872.004-1.67.295-2.687.684a3.055 3.055 0 01-.465.137 9.597 9.597 0 00-2.883-.102c-1.885.21-3.39 1.102-4.497 2.623C.082 8.606-.231 10.684.152 12.85c.403 2.284 1.569 4.175 3.36 5.653 1.858 1.533 3.997 2.284 6.438 2.14 1.482-.085 3.133-.284 4.994-1.86.47.234.962.327 1.78.397.63.059 1.236-.03 1.705-.128.735-.156.684-.837.419-.961-2.155-1.004-1.682-.595-2.113-.926 1.096-1.296 2.746-2.642 3.392-7.003.05-.347.007-.565 0-.845-.004-.17.035-.237.23-.256a4.173 4.173 0 001.545-.475c1.396-.763 1.96-2.015 2.093-3.517.02-.23-.004-.467-.247-.588zM11.581 18c-2.089-1.642-3.102-2.183-3.52-2.16-.392.024-.321.471-.235.763.09.288.207.486.371.739.114.167.192.416-.113.603-.673.416-1.842-.14-1.897-.167-1.361-.802-2.5-1.86-3.301-3.307-.774-1.393-1.224-2.887-1.298-4.482-.02-.386.093-.522.477-.592a4.696 4.696 0 011.529-.039c2.132.312 3.946 1.265 5.468 2.774.868.86 1.525 1.887 2.202 2.891.72 1.066 1.494 2.082 2.48 2.914.348.292.625.514.891.677-.802.09-2.14.11-3.054-.614zm1-6.44a.306.306 0 01.415-.287.302.302 0 01.2.288.306.306 0 01-.31.307.303.303 0 01-.304-.308zm3.11 1.596c-.2.081-.399.151-.59.16a1.245 1.245 0 01-.798-.254c-.274-.23-.47-.358-.552-.758a1.73 1.73 0 01.016-.588c.07-.327-.008-.537-.239-.727-.187-.156-.426-.199-.688-.199a.559.559 0 01-.254-.078c-.11-.054-.2-.19-.114-.358.028-.054.16-.186.192-.21.356-.202.767-.136 1.146.016.352.144.618.408 1.001.782.391.451.462.576.685.914.176.265.336.537.445.848.067.195-.019.354-.25.452z"
    private const val QWEN_PATH = "M19.713 2.825h-5.907c0-.251-.066-.503-.196-.728L12.819.728A1.46 1.46 0 0 0 11.559 0h-1.58c-.52 0-1 .275-1.26.728l-2.42 4.19a1.45 1.45 0 0 0 0 1.453l.791 1.37c.26.448.74.727 1.26.727h11.36c.52 0 1-.275 1.26-.728l.79-1.37a1.45 1.45 0 0 0 0-1.451l-.79-1.37a1.46 1.46 0 0 0-1.26-.728zM.195 9.905l2.951 5.115a1.46 1.46 0 0 0-.531.531l-.791 1.37a1.45 1.45 0 0 0 0 1.452l.79 1.37c.26.448.74.727 1.26.727h4.84c.52 0 1-.275 1.26-.728l.79-1.37a1.45 1.45 0 0 0 0-1.451L5.086 7.083a1.46 1.46 0 0 0-1.26-.728h-1.58c-.52 0-1 .276-1.26.728l-.79 1.37a1.45 1.45 0 0 0 0 1.452m15.888 13.367 2.951-5.115c.217.125.469.196.728.196h1.582c.52 0 1-.275 1.26-.728l.79-1.37a1.45 1.45 0 0 0 0-1.451l-2.42-4.191a1.46 1.46 0 0 0-1.259-.728h-1.582c-.52 0-1 .276-1.259.728l-5.678 9.838a1.45 1.45 0 0 0 0 1.452l.79 1.37c.26.448.74.727 1.26.727h1.582c.52 0 1-.275 1.26-.728z"
    private const val NVIDIA_PATH = "M10.212 8.976V7.62c.127-.01.256-.017.388-.021 3.596-.117 5.957 3.184 5.957 3.184s-2.548 3.647-5.282 3.647a3.227 3.227 0 01-1.063-.175v-4.109c1.4.174 1.681.812 2.523 2.258l1.873-1.627a4.905 4.905 0 00-3.67-1.846 6.594 6.594 0 00-.729.044m0-4.476v2.025c.13-.01.259-.019.388-.024 5.002-.174 8.261 4.226 8.261 4.226s-3.743 4.69-7.643 4.69c-.338 0-.675-.031-1.007-.092v1.25c.278.038.558.057.838.057 3.629 0 6.253-1.91 8.794-4.169.421.347 2.146 1.193 2.501 1.564-2.416 2.083-8.048 3.763-11.24 3.763-.308 0-.603-.02-.894-.048V19.5H24v-15H10.21zm0 9.756v1.068c-3.356-.616-4.287-4.21-4.287-4.21a7.173 7.173 0 014.287-2.138v1.172h-.005a3.182 3.182 0 00-2.502 1.178s.615 2.276 2.507 2.931m-5.961-3.3c1.436-1.935 3.604-3.148 5.961-3.336V6.523C5.81 6.887 2 10.723 2 10.723s2.158 6.427 8.21 7.015v-1.166C5.77 16 4.25 10.958 4.25 10.958h-.002z"
    private const val META_PATH = "M6.897 4c1.915 0 3.516.932 5.43 3.376l.282-.373c.19-.246.383-.484.58-.71l.313-.35C14.588 4.788 15.792 4 17.225 4c1.273 0 2.469.557 3.491 1.516l.218.213c1.73 1.765 2.917 4.71 3.053 8.026l.011.392.002.25c0 1.501-.28 2.759-.818 3.7l-.14.23-.108.153c-.301.42-.664.758-1.086 1.009l-.265.142-.087.04a3.493 3.493 0 01-.302.118 4.117 4.117 0 01-1.33.208c-.524 0-.996-.067-1.438-.215-.614-.204-1.163-.56-1.726-1.116l-.227-.235c-.753-.812-1.534-1.976-2.493-3.586l-1.43-2.41-.544-.895-1.766 3.13-.343.592C7.597 19.156 6.227 20 4.356 20c-1.21 0-2.205-.42-2.936-1.182l-.168-.184c-.484-.573-.837-1.311-1.043-2.189l-.067-.32a8.69 8.69 0 01-.136-1.288L0 14.468c.002-.745.06-1.49.174-2.23l.1-.573c.298-1.53.828-2.958 1.536-4.157l.209-.34c1.177-1.83 2.789-3.053 4.615-3.16L6.897 4zm-.033 2.615l-.201.01c-.83.083-1.606.673-2.252 1.577l-.138.199-.01.018c-.67 1.017-1.185 2.378-1.456 3.845l-.004.022a12.591 12.591 0 00-.207 2.254l.002.188c.004.18.017.36.04.54l.043.291c.092.503.257.908.486 1.208l.117.137c.303.323.698.492 1.17.492 1.1 0 1.796-.676 3.696-3.641l2.175-3.4.454-.701-.139-.198C9.11 7.3 8.084 6.616 6.864 6.616zm10.196-.552l-.176.007c-.635.048-1.223.359-1.82.933l-.196.198c-.439.462-.887 1.064-1.367 1.807l.266.398c.18.274.362.56.55.858l.293.475 1.396 2.335.695 1.114c.583.926 1.03 1.6 1.408 2.082l.213.262c.282.326.529.54.777.673l.102.05c.227.1.457.138.718.138.176.002.35-.023.518-.073.338-.104.61-.32.813-.637l.095-.163.077-.162c.194-.459.29-1.06.29-1.785l-.006-.449c-.08-2.871-.938-5.372-2.2-6.798l-.176-.189c-.67-.683-1.444-1.074-2.27-1.074z"
    private const val MISTRAL_PATH = "M3.428 3.4h3.429v3.428h3.429v3.429h-.002 3.431V6.828h3.427V3.4h3.43v13.714H24v3.429H13.714v-3.428h-3.428v-3.429h-3.43v3.428h3.43v3.429H0v-3.429h3.428V3.4zm10.286 13.715h3.428v-3.429h-3.427v3.429z"
    private const val XAI_PATH = "M2.6 20L13.5 4h3.2L5.8 20H2.6zm15.2-16H21v16h-3.2V4zM3.8 4h3.6l3.9 5.6-1.9 2.7L3.8 4zm9.6 8.3l1.9-2.7 2.5 3.6V20h-1.6l-2.8-7.7z"
    private const val OPENROUTER_PATH = "M18.654 3.87a5.087 5.087 0 110 10.174L23.7 19.09c.64.641.187 1.737-.72 1.737H8.48a8.479 8.479 0 010-16.958h10.175zM8.479 7.26a5.087 5.087 0 100 10.176 5.087 5.087 0 000-10.175z"

    private fun cachedPath(d: String): Path {
        synchronized(svgPathCache) {
            return svgPathCache.getOrPut(d) { parseSvgPath(d) }
        }
    }

    /** Exact SVG 1.1 path data parser (`M/L/H/V/C/S/Q/T/A/Z`, compacted arc flags & even-odd fill). */
    private fun parseSvgPath(d: String): Path {
        val path = Path().apply { fillType = Path.FillType.EVEN_ODD }
        val len = d.length
        var i = 0
        fun skipWs() {
            while (i < len && (d[i] == ' ' || d[i] == ',' || d[i] == '\n' || d[i] == '\r' || d[i] == '\t')) i++
        }
        fun hasNum(): Boolean {
            skipWs()
            if (i >= len) return false
            val c = d[i]
            return c in '0'..'9' || c == '-' || c == '+' || c == '.'
        }
        fun readNum(): Float {
            skipWs()
            val start = i
            if (i < len && (d[i] == '-' || d[i] == '+')) i++
            var dot = false
            while (i < len && ((d[i] in '0'..'9') || (d[i] == '.' && !dot))) {
                if (d[i] == '.') dot = true
                i++
            }
            if (i < len && (d[i] == 'e' || d[i] == 'E')) {
                i++
                if (i < len && (d[i] == '-' || d[i] == '+')) i++
                while (i < len && d[i] in '0'..'9') i++
            }
            return if (i > start) d.substring(start, i).toFloatOrNull() ?: 0f else 0f
        }
        fun readFlag(): Boolean {
            skipWs()
            if (i >= len) return false
            val c = d[i++]
            return c == '1'
        }
        fun appendArc(
            x1: Double, y1: Double, rxIn: Double, ryIn: Double,
            phiDeg: Double, largeArc: Boolean, sweep: Boolean, x2: Double, y2: Double,
        ) {
            if (x1 == x2 && y1 == y2) return
            var rx = abs(rxIn)
            var ry = abs(ryIn)
            if (rx < 1e-6 || ry < 1e-6) {
                path.lineTo(x2.toFloat(), y2.toFloat())
                return
            }
            val phi = phiDeg * PI / 180.0
            val cosPhi = cos(phi)
            val sinPhi = sin(phi)
            val dx2 = (x1 - x2) / 2.0
            val dy2 = (y1 - y2) / 2.0
            val x1p = cosPhi * dx2 + sinPhi * dy2
            val y1p = -sinPhi * dx2 + cosPhi * dy2
            val rxSq = rx * rx
            val rySq = ry * ry
            val x1pSq = x1p * x1p
            val y1pSq = y1p * y1p
            val lambda = x1pSq / rxSq + y1pSq / rySq
            if (lambda > 1.0) {
                val scale = sqrt(lambda)
                rx *= scale
                ry *= scale
            }
            val rx2 = rx * rx
            val ry2 = ry * ry
            val num = max(0.0, rx2 * ry2 - rx2 * y1pSq - ry2 * x1pSq)
            val den = rx2 * y1pSq + ry2 * x1pSq
            val coef = (if (den > 1e-12) sqrt(num / den) else 0.0) * if (largeArc == sweep) -1.0 else 1.0
            val cxp = coef * (rx * y1p / ry)
            val cyp = coef * (-ry * x1p / rx)
            val cx = cosPhi * cxp - sinPhi * cyp + (x1 + x2) / 2.0
            val cy = sinPhi * cxp + cosPhi * cyp + (y1 + y2) / 2.0
            fun angle(ux: Double, uy: Double, vx: Double, vy: Double): Double =
                atan2(ux * vy - uy * vx, ux * vx + uy * vy)
            val ux = (x1p - cxp) / rx
            val uy = (y1p - cyp) / ry
            val vx = (-x1p - cxp) / rx
            val vy = (-y1p - cyp) / ry
            val theta1 = angle(1.0, 0.0, ux, uy)
            var dtheta = angle(ux, uy, vx, vy)
            if (!sweep && dtheta > 0) dtheta -= 2.0 * PI
            else if (sweep && dtheta < 0) dtheta += 2.0 * PI
            val segs = max(1, ceil(abs(dtheta) / (PI / 2.0)).toInt())
            val delta = dtheta / segs
            val alpha = (4.0 / 3.0) * tan(delta / 4.0)
            fun mapX(px: Double, py: Double) = (cx + cosPhi * rx * px - sinPhi * ry * py).toFloat()
            fun mapY(px: Double, py: Double) = (cy + sinPhi * rx * px + cosPhi * ry * py).toFloat()
            for (seg in 0 until segs) {
                val t1 = theta1 + seg * delta
                val t2 = t1 + delta
                val cos1 = cos(t1); val sin1 = sin(t1)
                val cos2 = cos(t2); val sin2 = sin(t2)
                val c1x = cos1 - alpha * sin1; val c1y = sin1 + alpha * cos1
                val c2x = cos2 + alpha * sin2; val c2y = sin2 - alpha * cos2
                path.cubicTo(
                    mapX(c1x, c1y), mapY(c1x, c1y),
                    mapX(c2x, c2y), mapY(c2x, c2y),
                    mapX(cos2, sin2), mapY(cos2, sin2),
                )
            }
        }

        var cx = 0f; var cy = 0f
        var sx = 0f; var sy = 0f
        var lastCtrlX = 0f; var lastCtrlY = 0f
        var cmd = ' '
        var prevCmd = ' '
        while (true) {
            skipWs()
            if (i >= len) break
            val ch = d[i]
            if (ch in 'A'..'Z' || ch in 'a'..'z') {
                cmd = ch
                i++
            } else if (cmd == ' ') {
                break
            }
            when (cmd) {
                'M', 'm' -> {
                    var first = true
                    while (hasNum()) {
                        val nx = readNum(); val ny = readNum()
                        val ax = if (cmd == 'm') cx + nx else nx
                        val ay = if (cmd == 'm') cy + ny else ny
                        if (first) {
                            path.moveTo(ax, ay)
                            sx = ax; sy = ay
                            first = false
                        } else {
                            path.lineTo(ax, ay)
                        }
                        cx = ax; cy = ay
                        lastCtrlX = cx; lastCtrlY = cy
                    }
                    prevCmd = cmd
                    cmd = if (cmd == 'm') 'l' else 'L'
                }
                'L', 'l' -> {
                    while (hasNum()) {
                        val nx = readNum(); val ny = readNum()
                        cx = if (cmd == 'l') cx + nx else nx
                        cy = if (cmd == 'l') cy + ny else ny
                        path.lineTo(cx, cy)
                        lastCtrlX = cx; lastCtrlY = cy
                    }
                    prevCmd = cmd
                }
                'H', 'h' -> {
                    while (hasNum()) {
                        val nx = readNum()
                        cx = if (cmd == 'h') cx + nx else nx
                        path.lineTo(cx, cy)
                        lastCtrlX = cx; lastCtrlY = cy
                    }
                    prevCmd = cmd
                }
                'V', 'v' -> {
                    while (hasNum()) {
                        val ny = readNum()
                        cy = if (cmd == 'v') cy + ny else ny
                        path.lineTo(cx, cy)
                        lastCtrlX = cx; lastCtrlY = cy
                    }
                    prevCmd = cmd
                }
                'C', 'c' -> {
                    while (hasNum()) {
                        val x1 = readNum(); val y1 = readNum()
                        val x2 = readNum(); val y2 = readNum()
                        val x = readNum(); val y = readNum()
                        val rel = cmd == 'c'
                        val ax1 = if (rel) cx + x1 else x1; val ay1 = if (rel) cy + y1 else y1
                        val ax2 = if (rel) cx + x2 else x2; val ay2 = if (rel) cy + y2 else y2
                        val ax = if (rel) cx + x else x; val ay = if (rel) cy + y else y
                        path.cubicTo(ax1, ay1, ax2, ay2, ax, ay)
                        lastCtrlX = ax2; lastCtrlY = ay2
                        cx = ax; cy = ay
                    }
                    prevCmd = cmd
                }
                'S', 's' -> {
                    while (hasNum()) {
                        val x2 = readNum(); val y2 = readNum()
                        val x = readNum(); val y = readNum()
                        val rel = cmd == 's'
                        val ax1 = if (prevCmd in charArrayOf('C', 'c', 'S', 's')) 2f * cx - lastCtrlX else cx
                        val ay1 = if (prevCmd in charArrayOf('C', 'c', 'S', 's')) 2f * cy - lastCtrlY else cy
                        val ax2 = if (rel) cx + x2 else x2; val ay2 = if (rel) cy + y2 else y2
                        val ax = if (rel) cx + x else x; val ay = if (rel) cy + y else y
                        path.cubicTo(ax1, ay1, ax2, ay2, ax, ay)
                        lastCtrlX = ax2; lastCtrlY = ay2
                        cx = ax; cy = ay
                        prevCmd = cmd
                    }
                }
                'Q', 'q' -> {
                    while (hasNum()) {
                        val x1 = readNum(); val y1 = readNum()
                        val x = readNum(); val y = readNum()
                        val rel = cmd == 'q'
                        val ax1 = if (rel) cx + x1 else x1; val ay1 = if (rel) cy + y1 else y1
                        val ax = if (rel) cx + x else x; val ay = if (rel) cy + y else y
                        path.quadTo(ax1, ay1, ax, ay)
                        lastCtrlX = ax1; lastCtrlY = ay1
                        cx = ax; cy = ay
                    }
                    prevCmd = cmd
                }
                'T', 't' -> {
                    while (hasNum()) {
                        val x = readNum(); val y = readNum()
                        val rel = cmd == 't'
                        val ax1 = if (prevCmd in charArrayOf('Q', 'q', 'T', 't')) 2f * cx - lastCtrlX else cx
                        val ay1 = if (prevCmd in charArrayOf('Q', 'q', 'T', 't')) 2f * cy - lastCtrlY else cy
                        val ax = if (rel) cx + x else x; val ay = if (rel) cy + y else y
                        path.quadTo(ax1, ay1, ax, ay)
                        lastCtrlX = ax1; lastCtrlY = ay1
                        cx = ax; cy = ay
                        prevCmd = cmd
                    }
                }
                'A', 'a' -> {
                    while (hasNum()) {
                        val rx = readNum(); val ry = readNum()
                        val rot = readNum()
                        val largeArc = readFlag(); val sweep = readFlag()
                        val x = readNum(); val y = readNum()
                        val rel = cmd == 'a'
                        val ax = if (rel) cx + x else x; val ay = if (rel) cy + y else y
                        appendArc(cx.toDouble(), cy.toDouble(), rx.toDouble(), ry.toDouble(), rot.toDouble(), largeArc, sweep, ax.toDouble(), ay.toDouble())
                        cx = ax; cy = ay
                        lastCtrlX = cx; lastCtrlY = cy
                    }
                    prevCmd = cmd
                }
                'Z', 'z' -> {
                    path.close()
                    cx = sx; cy = sy
                    lastCtrlX = cx; lastCtrlY = cy
                    prevCmd = cmd
                }
                else -> break
            }
        }
        return path
    }
    fun resolve(providerHint: String?, modelHint: String? = null): CockpitAiBrand {
        val raw = "${providerHint.orEmpty()} ${modelHint.orEmpty()}".trim().lowercase()
        if (raw.isBlank() || raw == "auto" || raw == "automático" || raw == "automatic") {
            return CockpitAiBrand.AUTO
        }
        return when {
            // Model-first resolution matching Desktop `usage_ring/branding.rs::provider_brand_key`:
            // Gemini models hosted on Antigravity resolve to GEMINI, not ANTIGRAVITY.
            "gemini" in raw || "gemma" in raw || "google" in raw ||
                "neon" in raw || "hydrogen" in raw || "argon" in raw ||
                "carbon" in raw || "helium" in raw || "3.8 flash" in raw ||
                "3.8-flash" in raw -> CockpitAiBrand.GEMINI
            "claude" in raw || "anthropic" in raw || "opus" in raw ||
                "sonnet" in raw || "haiku" in raw || "fable" in raw -> CockpitAiBrand.CLAUDE
            "copilot" in raw || "github-copilot" in raw -> CockpitAiBrand.COPILOT
            "deepseek" in raw -> CockpitAiBrand.DEEPSEEK
            "qwen" in raw || "qwq" in raw -> CockpitAiBrand.QWEN
            "nvidia" in raw || "nemotron" in raw -> CockpitAiBrand.NVIDIA
            "meta" in raw || "llama" in raw -> CockpitAiBrand.META
            "mistral" in raw || "codestral" in raw || "devstral" in raw || "mixtral" in raw -> CockpitAiBrand.MISTRAL
            "grok" in raw || "xai" in raw || "x-ai" in raw -> CockpitAiBrand.XAI
            "openrouter" in raw -> CockpitAiBrand.OPENROUTER
            "openai" in raw || "chatgpt" in raw || "codex" in raw ||
                "gpt" in raw || "sol" in raw || "luna" in raw ||
                "astra" in raw || "terra" in raw ||
                raw.startsWith("o1") || raw.startsWith("o3") || raw.startsWith("o4") -> CockpitAiBrand.OPENAI
            "antigravity" in raw -> CockpitAiBrand.ANTIGRAVITY
            "opencode" in raw || "zen" in raw || "big-pickle" in raw ||
                "beam" in raw || "tidepool" in raw -> CockpitAiBrand.OPENCODE
            else -> CockpitAiBrand.AUTO
        }
    }

    fun accentColor(brand: CockpitAiBrand): Int {
        if (CockpitTheme.monochromeAccent) return CockpitTheme.ink
        val dark = CockpitTheme.isDark
        return when (brand) {
            CockpitAiBrand.CLAUDE -> Color.parseColor(if (dark) "#D97757" else "#C6613F")
            CockpitAiBrand.OPENAI -> CockpitTheme.ink
            CockpitAiBrand.GEMINI -> Color.parseColor(if (dark) "#5B95FF" else "#1A73E8")
            CockpitAiBrand.ANTIGRAVITY -> Color.parseColor(if (dark) "#5B95FF" else "#1A73E8")
            CockpitAiBrand.COPILOT -> CockpitTheme.ink
            CockpitAiBrand.OPENCODE -> CockpitTheme.ink
            CockpitAiBrand.DEEPSEEK -> Color.parseColor(if (dark) "#4D6BFE" else "#3B5BDB")
            CockpitAiBrand.QWEN -> Color.parseColor(if (dark) "#615CED" else "#4F46E5")
            CockpitAiBrand.NVIDIA -> Color.parseColor(if (dark) "#76B900" else "#5A8F00")
            CockpitAiBrand.META -> Color.parseColor(if (dark) "#1877F2" else "#0668E1")
            CockpitAiBrand.MISTRAL -> Color.parseColor(if (dark) "#FA520F" else "#D94308")
            CockpitAiBrand.XAI -> CockpitTheme.ink
            CockpitAiBrand.OPENROUTER -> CockpitTheme.muted
            CockpitAiBrand.AUTO -> CockpitTheme.accent
        }
    }

    fun drawable(brand: CockpitAiBrand, sizePx: Int, tintOverride: Int? = null): Drawable =
        object : Drawable() {
            private val mono = CockpitTheme.monochromeAccent || tintOverride != null
            private val mainColor = tintOverride ?: accentColor(brand)
            private val fill = Paint(Paint.ANTI_ALIAS_FLAG).apply {
                color = mainColor
                style = Paint.Style.FILL
            }
            private val stroke = Paint(Paint.ANTI_ALIAS_FLAG).apply {
                color = mainColor
                style = Paint.Style.STROKE
                strokeCap = Paint.Cap.ROUND
                strokeJoin = Paint.Join.ROUND
                strokeWidth = 2.0f
            }

            override fun getIntrinsicWidth(): Int = sizePx
            override fun getIntrinsicHeight(): Int = sizePx

            override fun draw(canvas: Canvas) {
                val b = bounds
                val w = if (b.width() > 0) b.width().toFloat() else sizePx.toFloat()
                val h = if (b.height() > 0) b.height().toFloat() else sizePx.toFloat()
                val s = minOf(w, h) / 24f
                val dx = b.left + (w - 24f * s) / 2f
                val dy = b.top + (h - 24f * s) / 2f
                canvas.save()
                canvas.translate(dx, dy)
                canvas.scale(s, s)

                when (brand) {
                    CockpitAiBrand.CLAUDE -> drawClaude(canvas)
                    CockpitAiBrand.OPENAI -> drawOpenAi(canvas)
                    CockpitAiBrand.GEMINI -> drawGemini(canvas, mono)
                    CockpitAiBrand.ANTIGRAVITY -> drawAntigravity(canvas, mono)
                    CockpitAiBrand.COPILOT -> drawCopilot(canvas)
                    CockpitAiBrand.OPENCODE -> drawOpenCode(canvas)
                    CockpitAiBrand.DEEPSEEK -> drawDeepSeek(canvas)
                    CockpitAiBrand.QWEN -> drawQwen(canvas)
                    CockpitAiBrand.NVIDIA -> drawNvidia(canvas)
                    CockpitAiBrand.META -> drawMeta(canvas)
                    CockpitAiBrand.MISTRAL -> drawMistral(canvas)
                    CockpitAiBrand.XAI -> drawXai(canvas)
                    CockpitAiBrand.OPENROUTER -> drawOpenRouter(canvas)
                    CockpitAiBrand.AUTO -> drawAuto(canvas)
                }
                canvas.restore()
            }

            private fun drawClaude(canvas: Canvas) {
                canvas.drawPath(cachedPath(CLAUDE_PATH), fill)
            }

            private fun drawOpenAi(canvas: Canvas) {
                canvas.drawPath(cachedPath(OPENAI_PATH), fill)
            }

            private fun drawSoftLobe(
                canvas: Canvas,
                cx: Float,
                cy: Float,
                radius: Float,
                rgb: Int,
                midAlpha: Int = 0xB8,
                midStop: Float = 0.45f,
            ) {
                val p = Paint(Paint.ANTI_ALIAS_FLAG).apply {
                    style = Paint.Style.FILL
                    shader = RadialGradient(
                        cx, cy, radius,
                        intArrayOf(
                            Color.argb(0xFF, Color.red(rgb), Color.green(rgb), Color.blue(rgb)),
                            Color.argb(midAlpha, Color.red(rgb), Color.green(rgb), Color.blue(rgb)),
                            Color.argb(0x00, Color.red(rgb), Color.green(rgb), Color.blue(rgb)),
                        ),
                        floatArrayOf(0f, midStop, 1f),
                        Shader.TileMode.CLAMP,
                    )
                }
                canvas.drawCircle(cx, cy, radius, p)
            }

            /** Official 4-color Google Gemini star (`crates/ui/assets/providers/gemini-color.svg`). */
            private fun drawGemini(canvas: Canvas, monochrome: Boolean) {
                val star65 = cachedPath(GEMINI_COLOR_MASK_65)
                canvas.save()
                canvas.scale(24f / 65f, 24f / 65f)
                if (monochrome) {
                    canvas.drawPath(star65, fill)
                } else {
                    canvas.clipPath(star65)
                    // Base Google Blue anchors right point and center-right cleanly; Red top, Green bottom, Yellow left paint over it.
                    val basePaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
                        style = Paint.Style.FILL
                        color = 0xFF3186FF.toInt()
                    }
                    canvas.drawRect(0f, 0f, 65f, 65f, basePaint)
                    drawSoftLobe(canvas, 46f, 13f, 15f, 0xFF749BFF.toInt(), midAlpha = 0x7A, midStop = 0.42f)
                    // Bottom Green
                    drawSoftLobe(canvas, 25f, 60f, 30f, 0xFF00B95C.toInt(), midAlpha = 0xE6, midStop = 0.48f)
                    drawSoftLobe(canvas, 33f, 60f, 20f, 0xFF00B95C.toInt(), midAlpha = 0xD8, midStop = 0.44f)
                    // Top Red
                    drawSoftLobe(canvas, 26f, 5f, 29f, 0xFFFC413D.toInt(), midAlpha = 0xE6, midStop = 0.48f)
                    drawSoftLobe(canvas, 33f, 6f, 19f, 0xFFFC413D.toInt(), midAlpha = 0xD8, midStop = 0.44f)
                    // Left Yellow
                    drawSoftLobe(canvas, 3f, 32f, 27f, 0xFFFBBC04.toInt(), midAlpha = 0xE2, midStop = 0.48f)
                    drawSoftLobe(canvas, 8f, 36f, 17f, 0xFFFFE432.toInt(), midAlpha = 0xCC, midStop = 0.45f)
                }
                canvas.restore()
            }

            /** Official 4-color Google Antigravity ribbon (`crates/ui/assets/providers/antigravity-color.svg`). */
            private fun drawAntigravity(canvas: Canvas, monochrome: Boolean) {
                val ribbon = cachedPath(ANTIGRAVITY_PATH)
                if (monochrome) {
                    canvas.drawPath(ribbon, fill)
                } else {
                    canvas.save()
                    canvas.clipPath(ribbon)
                    val basePaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
                        style = Paint.Style.FILL
                        color = 0xFF3186FF.toInt()
                    }
                    canvas.drawRect(0f, 0f, 24f, 24f, basePaint)
                    drawSoftLobe(canvas, 5f, 18f, 14f, 0xFF3186FF.toInt())
                    drawSoftLobe(canvas, 17f, 19f, 12f, 0xFF3186FF.toInt())
                    drawSoftLobe(canvas, 4f, 9f, 11f, 0xFF00B95C.toInt())
                    drawSoftLobe(canvas, 10f, 2f, 11f, 0xFFFBBC04.toInt())
                    drawSoftLobe(canvas, 18f, 7f, 12f, 0xFFFC413D.toInt())
                    canvas.restore()
                }
            }

            private fun drawCopilot(canvas: Canvas) {
                canvas.drawPath(cachedPath(COPILOT_PATH), fill)
            }

            private fun drawOpenCode(canvas: Canvas) {
                canvas.drawPath(cachedPath(OPENCODE_PATH), fill)
            }

            private fun drawDeepSeek(canvas: Canvas) {
                canvas.drawPath(cachedPath(DEEPSEEK_PATH), fill)
            }

            private fun drawQwen(canvas: Canvas) {
                canvas.drawPath(cachedPath(QWEN_PATH), fill)
            }

            private fun drawNvidia(canvas: Canvas) {
                canvas.drawPath(cachedPath(NVIDIA_PATH), fill)
            }

            private fun drawMeta(canvas: Canvas) {
                canvas.drawPath(cachedPath(META_PATH), fill)
            }

            private fun drawMistral(canvas: Canvas) {
                canvas.drawPath(cachedPath(MISTRAL_PATH), fill)
            }

            private fun drawXai(canvas: Canvas) {
                canvas.drawPath(cachedPath(XAI_PATH), fill)
            }

            private fun drawOpenRouter(canvas: Canvas) {
                canvas.drawPath(cachedPath(OPENROUTER_PATH), fill)
            }

            private fun drawAuto(canvas: Canvas) {
                val big = Path().apply {
                    moveTo(10.2f, 3.2f)
                    quadTo(11.1f, 10.1f, 17.2f, 11.0f)
                    quadTo(11.1f, 11.9f, 10.2f, 18.8f)
                    quadTo(9.3f, 11.9f, 3.2f, 11.0f)
                    quadTo(9.3f, 10.1f, 10.2f, 3.2f)
                    close()
                }
                val small = Path().apply {
                    moveTo(18.0f, 14.2f)
                    quadTo(18.4f, 17.0f, 20.8f, 17.4f)
                    quadTo(18.4f, 17.8f, 18.0f, 20.6f)
                    quadTo(17.6f, 17.8f, 15.2f, 17.4f)
                    quadTo(17.6f, 17.0f, 18.0f, 14.2f)
                    close()
                }
                canvas.drawPath(big, fill)
                canvas.drawPath(small, fill)
            }

            override fun setAlpha(alpha: Int) {
                fill.alpha = alpha
                stroke.alpha = alpha
            }

            override fun setColorFilter(cf: ColorFilter?) {
                fill.colorFilter = cf
                stroke.colorFilter = cf
            }

            @Deprecated("Deprecated in Java")
            override fun getOpacity(): Int = PixelFormat.TRANSLUCENT
        }
}

/** Arco orbital fino de Cockpit (paridad con `usage_ring::orbital_arc`). */
class CockpitOrbitalSpinnerView(
    context: Context,
    private var accentColor: Int = CockpitTheme.accent,
) : View(context) {
    private var phase = 0f
    private var animator: ValueAnimator? = null
    private val trackPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        style = Paint.Style.STROKE
        strokeCap = Paint.Cap.ROUND
    }
    private val arcPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        style = Paint.Style.STROKE
        strokeCap = Paint.Cap.ROUND
    }
    private val rect = RectF()

    fun setAccentColor(color: Int) {
        accentColor = color
        invalidate()
    }

    override fun onAttachedToWindow() {
        super.onAttachedToWindow()
        startAnimIfNeeded()
    }

    override fun onDetachedFromWindow() {
        stopAnim()
        super.onDetachedFromWindow()
    }

    override fun onVisibilityChanged(changedView: View, visibility: Int) {
        super.onVisibilityChanged(changedView, visibility)
        if (visibility == VISIBLE && isAttachedToWindow) startAnimIfNeeded() else stopAnim()
    }

    private fun startAnimIfNeeded() {
        if (animator != null || visibility != VISIBLE) return
        animator = ValueAnimator.ofFloat(0f, 1f).apply {
            duration = 1150L
            repeatCount = ValueAnimator.INFINITE
            interpolator = LinearInterpolator()
            addUpdateListener { invalidate() }
            start()
        }
    }

    private fun stopAnim() {
        animator?.cancel()
        animator = null
    }

    override fun onDraw(canvas: Canvas) {
        val side = minOf(width, height).toFloat()
        if (side <= 2f) return
        phase = (SystemClock.uptimeMillis() % 1150L) / 1150f
        val sw = (side * 0.125f).coerceIn(1.8f, 3.2f)
        val pad = sw * 0.65f
        rect.set(
            (width - side) / 2f + pad,
            (height - side) / 2f + pad,
            (width + side) / 2f - pad,
            (height + side) / 2f - pad,
        )
        trackPaint.color = Color.argb(44, Color.red(accentColor), Color.green(accentColor), Color.blue(accentColor))
        trackPaint.strokeWidth = sw
        arcPaint.color = accentColor
        arcPaint.strokeWidth = sw

        canvas.drawOval(rect, trackPaint)
        val startAngle = phase * 360f - 90f
        val sweep = 105f + 35f * sin(phase * 2.0 * PI).toFloat()
        canvas.drawArc(rect, startAngle, sweep, false, arcPaint)
    }
}

/** Ondas concéntricas suaves para "Pensando…" / streaming activo (paridad con `thinking_ripple`). */
class CockpitThinkingRippleView(
    context: Context,
    private var accentColor: Int = CockpitTheme.accent,
) : View(context) {
    private var phase = 0f
    private var animator: ValueAnimator? = null
    private val ringPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply { style = Paint.Style.STROKE }
    private val corePaint = Paint(Paint.ANTI_ALIAS_FLAG).apply { style = Paint.Style.FILL }

    fun setAccentColor(color: Int) {
        accentColor = color
        invalidate()
    }

    override fun onAttachedToWindow() {
        super.onAttachedToWindow()
        startAnimIfNeeded()
    }

    override fun onDetachedFromWindow() {
        stopAnim()
        super.onDetachedFromWindow()
    }

    override fun onVisibilityChanged(changedView: View, visibility: Int) {
        super.onVisibilityChanged(changedView, visibility)
        if (visibility == VISIBLE && isAttachedToWindow) startAnimIfNeeded() else stopAnim()
    }

    private fun startAnimIfNeeded() {
        if (animator != null || visibility != VISIBLE) return
        animator = ValueAnimator.ofFloat(0f, 1f).apply {
            duration = 1600L
            repeatCount = ValueAnimator.INFINITE
            interpolator = LinearInterpolator()
            addUpdateListener { invalidate() }
            start()
        }
    }

    private fun stopAnim() {
        animator?.cancel()
        animator = null
    }

    override fun onDraw(canvas: Canvas) {
        val side = minOf(width, height).toFloat()
        if (side <= 2f) return
        phase = (SystemClock.uptimeMillis() % 1600L) / 1600f
        val cx = width / 2f
        val cy = height / 2f
        val maxR = side * 0.46f
        val r = Color.red(accentColor)
        val g = Color.green(accentColor)
        val b = Color.blue(accentColor)

        ringPaint.strokeWidth = (side * 0.09f).coerceIn(1.2f, 2.2f)
        for (i in 0..1) {
            val t = (phase + i * 0.5f) % 1f
            val radius = maxR * (0.28f + 0.72f * t)
            val alpha = ((1f - t) * 180f).toInt().coerceIn(0, 255)
            ringPaint.color = Color.argb(alpha, r, g, b)
            canvas.drawCircle(cx, cy, radius, ringPaint)
        }
        val pulse = 0.78f + 0.22f * sin(phase * 2.0 * PI).toFloat()
        corePaint.color = Color.argb((215 * pulse).toInt().coerceIn(80, 255), r, g, b)
        canvas.drawCircle(cx, cy, maxR * 0.30f, corePaint)
    }
}

/** Ecualizador de 3 barras animado de Cockpit (paridad con `sidebar_eq_bars`). */
class CockpitEqBarsView(
    context: Context,
    private var accentColor: Int = CockpitTheme.accent,
) : View(context) {
    private var phase = 0f
    private var animator: ValueAnimator? = null
    private val barPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply { style = Paint.Style.FILL }
    private val barRect = RectF()

    fun setAccentColor(color: Int) {
        accentColor = color
        invalidate()
    }

    override fun onAttachedToWindow() {
        super.onAttachedToWindow()
        startAnimIfNeeded()
    }

    override fun onDetachedFromWindow() {
        stopAnim()
        super.onDetachedFromWindow()
    }

    override fun onVisibilityChanged(changedView: View, visibility: Int) {
        super.onVisibilityChanged(changedView, visibility)
        if (visibility == VISIBLE && isAttachedToWindow) startAnimIfNeeded() else stopAnim()
    }

    private fun startAnimIfNeeded() {
        if (animator != null || visibility != VISIBLE) return
        animator = ValueAnimator.ofFloat(0f, 1f).apply {
            duration = 1100L
            repeatCount = ValueAnimator.INFINITE
            interpolator = LinearInterpolator()
            addUpdateListener { invalidate() }
            start()
        }
    }

    private fun stopAnim() {
        animator?.cancel()
        animator = null
    }

    override fun onDraw(canvas: Canvas) {
        val w = width.toFloat()
        val h = height.toFloat()
        if (w <= 2f || h <= 2f) return
        phase = (SystemClock.uptimeMillis() % 1100L) / 1100f
        val barW = (w / 5.2f).coerceIn(2f, 4f)
        val gap = (w - barW * 3f) / 2f
        val r = Color.red(accentColor)
        val g = Color.green(accentColor)
        val b = Color.blue(accentColor)
        val cy = h / 2f
        for (i in 0 until 3) {
            val wave = (0.5 + 0.5 * sin((phase + i * 0.33) * 2.0 * PI)).toFloat()
            val barH = h * (0.30f + 0.65f * wave)
            val left = i * (barW + gap)
            barRect.set(left, cy - barH / 2f, left + barW, cy + barH / 2f)
            barPaint.color = Color.argb(((0.45f + 0.55f * wave) * 255f).toInt().coerceIn(80, 255), r, g, b)
            canvas.drawRoundRect(barRect, barW / 2f, barW / 2f, barPaint)
        }
    }
}

private val REMOTE_HEADER_TAG_REGEX = Regex(
    """^\[(?:Android|iOS|iPhone|M[óo]vil|Mobile|Cockpit\s+remoto)(?:\s*[·•-]\s*[^\]]+)?\]\s*""",
    RegexOption.IGNORE_CASE,
)

/** Limpia prefijos técnicos legacy (`[Android · 2aba2b83-...]`) para mostrar títulos convencionales. */
internal fun cleanMobileThreadTitle(rawTitle: String?, turns: JSONArray? = null): String {
    val cleaned = rawTitle.orEmpty().trim().replace(REMOTE_HEADER_TAG_REGEX, "").trim()
    if (cleaned.isNotBlank()) return cleaned
    if (turns != null) {
        for (i in 0 until turns.length()) {
            val t = turns.optJSONObject(i) ?: continue
            if (!t.optBoolean("user")) continue
            val candidate = t.optString("text").trim()
                .replace(REMOTE_HEADER_TAG_REGEX, "")
                .lineSequence()
                .map { it.trim() }
                .firstOrNull { it.isNotEmpty() }
                .orEmpty()
            if (candidate.isNotBlank()) {
                return if (candidate.length > 48) candidate.take(48) + "…" else candidate
            }
        }
    }
    return uiText("New chat", "Nuevo chat")
}

/** Acorta nombres de host/dispositivo largos o con UUID a un nombre convencional legible. */
internal fun cleanMobileDeviceName(raw: String?): String {
    val base = raw.orEmpty()
        .removePrefix("Cockpit · ")
        .removePrefix("cockpit · ")
        .trim()
    if (base.isBlank()) return uiText("My PC", "Mi PC")
    val withoutUuid = base.replace(
        Regex("""\s*[·•(-]?\s*[0-9a-fA-F]{8}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{12}\)?"""),
        "",
    ).trim()
    val clean = withoutUuid.ifBlank { uiText("My PC", "Mi PC") }
    return if (clean.length > 22) clean.take(21) + "…" else clean
}
