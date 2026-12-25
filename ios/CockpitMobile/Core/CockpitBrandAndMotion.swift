import SwiftUI

/// Logos vectoriales de marcas IA, acentos por proveedor y micro-animaciones nativas de Cockpit
/// (arco orbital, ondas de pensamiento y ecualizador de 3 barras) en paridad 1:1 con Desktop y Android.
enum CockpitAiBrand: String, Equatable {
    case auto
    case claude
    case openai
    case gemini
    case antigravity
    case copilot
    case opencode
    case deepseek
    case qwen
    case nvidia
    case meta
    case mistral
    case xai
    case openrouter

    static func resolve(provider: String?, model: String? = nil) -> CockpitAiBrand {
        let raw = "\(provider ?? "") \(model ?? "")".trimmingCharacters(in: .whitespacesAndNewlines).lowercased()
        if raw.isEmpty || raw == "auto" || raw == "automático" || raw == "automatic" {
            return .auto
        }
        // Model-first resolution matching Desktop `usage_ring/branding.rs::provider_brand_key`:
        // Gemini models hosted on Antigravity resolve to `.gemini`, not `.antigravity`.
        if raw.contains("gemini") || raw.contains("gemma") || raw.contains("google")
            || raw.contains("neon") || raw.contains("hydrogen") || raw.contains("argon")
            || raw.contains("carbon") || raw.contains("helium") || raw.contains("3.8 flash")
            || raw.contains("3.8-flash") {
            return .gemini
        }
        if raw.contains("claude") || raw.contains("anthropic") || raw.contains("opus")
            || raw.contains("sonnet") || raw.contains("haiku") || raw.contains("fable") {
            return .claude
        }
        if raw.contains("copilot") || raw.contains("github-copilot") { return .copilot }
        if raw.contains("deepseek") { return .deepseek }
        if raw.contains("qwen") || raw.contains("qwq") { return .qwen }
        if raw.contains("nvidia") || raw.contains("nemotron") { return .nvidia }
        if raw.contains("meta") || raw.contains("llama") { return .meta }
        if raw.contains("mistral") || raw.contains("codestral") || raw.contains("devstral") || raw.contains("mixtral") {
            return .mistral
        }
        if raw.contains("grok") || raw.contains("xai") || raw.contains("x-ai") { return .xai }
        if raw.contains("openrouter") { return .openrouter }
        if raw.contains("openai") || raw.contains("chatgpt") || raw.contains("codex")
            || raw.contains("gpt") || raw.contains("sol") || raw.contains("luna")
            || raw.contains("astra") || raw.contains("terra")
            || raw.hasPrefix("o1") || raw.hasPrefix("o3") || raw.hasPrefix("o4") {
            return .openai
        }
        if raw.contains("antigravity") { return .antigravity }
        if raw.contains("opencode") || raw.contains("zen") || raw.contains("big-pickle")
            || raw.contains("beam") || raw.contains("tidepool") {
            return .opencode
        }
        return .auto
    }

    var accentColor: Color {
        if CockpitTheme.monochromeAccent { return CockpitTheme.ink }
        let dark = CockpitTheme.isDark
        switch self {
        case .claude: return Color(hex: dark ? 0xD97757 : 0xC6613F)
        case .openai: return CockpitTheme.ink
        case .gemini, .antigravity: return Color(hex: dark ? 0x5B95FF : 0x1A73E8)
        case .copilot, .opencode, .xai: return CockpitTheme.ink
        case .deepseek: return Color(hex: dark ? 0x4D6BFE : 0x3B5BDB)
        case .qwen: return Color(hex: dark ? 0x615CED : 0x4F46E5)
        case .nvidia: return Color(hex: dark ? 0x76B900 : 0x5A8F00)
        case .meta: return Color(hex: dark ? 0x1877F2 : 0x0668E1)
        case .mistral: return Color(hex: dark ? 0xFA520F : 0xD94308)
        case .openrouter: return CockpitTheme.muted
        case .auto: return CockpitTheme.accent
        }
    }
}

private enum CockpitBrandSvgPaths {
    static let openai = "M9.205 8.658v-2.26c0-.19.072-.333.238-.428l4.543-2.616c.619-.357 1.356-.523 2.117-.523 2.854 0 4.662 2.212 4.662 4.566 0 .167 0 .357-.024.547l-4.71-2.759a.797.797 0 00-.856 0l-5.97 3.473zm10.609 8.8V12.06c0-.333-.143-.57-.429-.737l-5.97-3.473 1.95-1.118a.433.433 0 01.476 0l4.543 2.617c1.309.76 2.189 2.378 2.189 3.948 0 1.808-1.07 3.473-2.76 4.163zM7.802 12.703l-1.95-1.142c-.167-.095-.239-.238-.239-.428V5.899c0-2.545 1.95-4.472 4.591-4.472 1 0 1.927.333 2.712.928L8.23 5.067c-.285.166-.428.404-.428.737v6.898zM12 15.128l-2.795-1.57v-3.33L12 8.658l2.795 1.57v3.33L12 15.128zm1.796 7.23c-1 0-1.927-.332-2.712-.927l4.686-2.712c.285-.166.428-.404.428-.737v-6.898l1.974 1.142c.167.095.238.238.238.428v5.233c0 2.545-1.974 4.472-4.614 4.472zm-5.637-5.303l-4.544-2.617c-1.308-.761-2.188-2.378-2.188-3.948A4.482 4.482 0 014.21 6.327v5.423c0 .333.143.571.428.738l5.947 3.449-1.95 1.118a.432.432 0 01-.476 0zm-.262 3.9c-2.688 0-4.662-2.021-4.662-4.519 0-.19.024-.38.047-.57l4.686 2.71c.286.167.571.167.856 0l5.97-3.448v2.26c0 .19-.07.333-.237.428l-4.543 2.616c-.619.357-1.356.523-2.117.523zm5.899 2.83a5.947 5.947 0 005.827-4.756C22.287 18.339 24 15.84 24 13.296c0-1.665-.713-3.282-1.998-4.448.119-.5.19-.999.19-1.498 0-3.401-2.759-5.947-5.946-5.947-.642 0-1.26.095-1.88.31A5.962 5.962 0 0010.205 0a5.947 5.947 0 00-5.827 4.757C1.713 5.447 0 7.945 0 10.49c0 1.666.713 3.283 1.998 4.448-.119.5-.19 1-.19 1.499 0 3.401 2.759 5.946 5.946 5.946.642 0 1.26-.095 1.88-.309a5.96 5.96 0 004.162 1.713z"
    static let claude = "M4.709 15.955l4.72-2.647.08-.23-.08-.128H9.2l-.79-.048-2.698-.073-2.339-.097-2.266-.122-.571-.121L0 11.784l.055-.352.48-.321.686.06 1.52.103 2.278.158 1.652.097 2.449.255h.389l.055-.157-.134-.098-.103-.097-2.358-1.596-2.552-1.688-1.336-.972-.724-.491-.364-.462-.158-1.008.656-.722.881.06.225.061.893.686 1.908 1.476 2.491 1.833.365.304.145-.103.019-.073-.164-.274-1.355-2.446-1.446-2.49-.644-1.032-.17-.619a2.97 2.97 0 01-.104-.729L6.283.134 6.696 0l.996.134.42.364.62 1.414 1.002 2.229 1.555 3.03.456.898.243.832.091.255h.158V9.01l.128-1.706.237-2.095.23-2.695.08-.76.376-.91.747-.492.584.28.48.685-.067.444-.286 1.851-.559 2.903-.364 1.942h.212l.243-.242.985-1.306 1.652-2.064.73-.82.85-.904.547-.431h1.033l.76 1.129-.34 1.166-1.064 1.347-.881 1.142-1.264 1.7-.79 1.36.073.11.188-.02 2.856-.606 1.543-.28 1.841-.315.833.388.091.395-.328.807-1.969.486-2.309.462-3.439.813-.042.03.049.061 1.549.146.662.036h1.622l3.02.225.79.522.474.638-.079.485-1.215.62-1.64-.389-3.829-.91-1.312-.329h-.182v.11l1.093 1.068 2.006 1.81 2.509 2.33.127.578-.322.455-.34-.049-2.205-1.657-.851-.747-1.926-1.62h-.128v.17l.444.649 2.345 3.521.122 1.08-.17.353-.608.213-.668-.122-1.374-1.925-1.415-2.167-1.143-1.943-.14.08-.674 7.254-.316.37-.729.28-.607-.461-.322-.747.322-1.476.389-1.924.315-1.53.286-1.9.17-.632-.012-.042-.14.018-1.434 1.967-2.18 2.945-1.726 1.845-.414.164-.717-.37.067-.662.401-.589 2.388-3.036 1.44-1.882.93-1.086-.006-.158h-.055L4.132 18.56l-1.13.146-.487-.456.061-.746.231-.243 1.908-1.312-.006.006z"
    static let gemini = "M20.616 10.835a14.147 14.147 0 01-4.45-3.001 14.111 14.111 0 01-3.678-6.452.503.503 0 00-.975 0 14.134 14.134 0 01-3.679 6.452 14.155 14.155 0 01-4.45 3.001c-.65.28-1.318.505-2.002.678a.502.502 0 000 .975c.684.172 1.35.397 2.002.677a14.147 14.147 0 014.45 3.001 14.112 14.112 0 013.679 6.453.502.502 0 00.975 0c.172-.685.397-1.351.677-2.003a14.145 14.145 0 013.001-4.45 14.113 14.113 0 016.453-3.678.503.503 0 000-.975 13.245 13.245 0 01-2.003-.678z"
    static let geminiColorMask65 = "M32.447 0c.68 0 1.273.465 1.439 1.125a38.904 38.904 0 001.999 5.905c2.152 5 5.105 9.376 8.854 13.125 3.751 3.75 8.126 6.703 13.125 8.855a38.98 38.98 0 005.906 1.999c.66.166 1.124.758 1.124 1.438 0 .68-.464 1.273-1.125 1.439a38.902 38.902 0 00-5.905 1.999c-5 2.152-9.375 5.105-13.125 8.854-3.749 3.751-6.702 8.126-8.854 13.125a38.973 38.973 0 00-2 5.906 1.485 1.485 0 01-1.438 1.124c-.68 0-1.272-.464-1.438-1.125a38.913 38.913 0 00-2-5.905c-2.151-5-5.103-9.375-8.854-13.125-3.75-3.749-8.125-6.702-13.125-8.854a38.973 38.973 0 00-5.905-2A1.485 1.485 0 010 32.448c0-.68.465-1.272 1.125-1.438a38.903 38.903 0 005.905-2c5-2.151 9.376-5.104 13.125-8.854 3.75-3.749 6.703-8.125 8.855-13.125a38.972 38.972 0 001.999-5.905A1.485 1.485 0 0132.447 0z"
    static let antigravity = "M21.751 22.607c1.34 1.005 3.35.335 1.508-1.508C17.73 15.74 18.904 1 12.037 1 5.17 1 6.342 15.74.815 21.1c-2.01 2.009.167 2.511 1.507 1.506 5.192-3.517 4.857-9.714 9.715-9.714 4.857 0 4.522 6.197 9.714 9.715z"
    static let copilot = "M19.245 5.364c1.322 1.36 1.877 3.216 2.11 5.817.622 0 1.2.135 1.592.654l.73.964c.21.278.323.61.323.955v2.62c0 .339-.173.669-.453.868C20.239 19.602 16.157 21.5 12 21.5c-4.6 0-9.205-2.583-11.547-4.258-.28-.2-.452-.53-.453-.868v-2.62c0-.345.113-.679.321-.956l.73-.963c.392-.517.974-.654 1.593-.654l.029-.297c.25-2.446.81-4.213 2.082-5.52 2.461-2.54 5.71-2.851 7.146-2.864h.198c1.436.013 4.685.323 7.146 2.864zm-7.244 4.328c-.284 0-.613.016-.962.05-.123.447-.305.85-.57 1.108-1.05 1.023-2.316 1.18-2.994 1.18-.638 0-1.306-.13-1.851-.464-.516.165-1.012.403-1.044.996a65.882 65.882 0 00-.063 2.884l-.002.48c-.002.563-.005 1.126-.013 1.69.002.326.204.63.51.765 2.482 1.102 4.83 1.657 6.99 1.657 2.156 0 4.504-.555 6.985-1.657a.854.854 0 00.51-.766c.03-1.682.006-3.372-.076-5.053-.031-.596-.528-.83-1.046-.996-.546.333-1.212.464-1.85.464-.677 0-1.942-.157-2.993-1.18-.266-.258-.447-.661-.57-1.108-.32-.032-.64-.049-.96-.05zm-2.525 4.013c.539 0 .976.426.976.95v1.753c0 .525-.437.95-.976.95a.964.964 0 01-.976-.95v-1.752c0-.525.437-.951.976-.951zm5 0c.539 0 .976.426.976.95v1.753c0 .525-.437.95-.976.95a.964.964 0 01-.976-.95v-1.752c0-.525.437-.951.976-.951zM7.635 5.087c-1.05.102-1.935.438-2.385.906-.975 1.037-.765 3.668-.21 4.224.405.394 1.17.657 1.995.657h.09c.649-.013 1.785-.176 2.73-1.11.435-.41.705-1.433.675-2.47-.03-.834-.27-1.52-.63-1.813-.39-.336-1.275-.482-2.265-.394zm6.465.394c-.36.292-.6.98-.63 1.813-.03 1.037.24 2.06.675 2.47.968.957 2.136 1.104 2.776 1.11h.044c.825 0 1.59-.263 1.995-.657.555-.556.765-3.187-.21-4.224-.45-.468-1.335-.804-2.385-.906-.99-.088-1.875.058-2.265.394zM12 7.615c-.24 0-.525.015-.84.044.03.16.045.336.06.526l-.001.159a2.94 2.94 0 01-.014.25c.225-.022.425-.027.612-.028h.366c.187 0 .387.006.612.028-.015-.146-.015-.277-.015-.409.015-.19.03-.365.06-.526a9.29 9.29 0 00-.84-.044z"
    static let opencode = "M16 6H8v12h8V6zm4 16H4V2h16v20z"
    static let deepseek = "M23.748 4.482c-.254-.124-.364.113-.512.234-.051.039-.094.09-.137.136-.372.397-.806.657-1.373.626-.829-.046-1.537.214-2.163.848-.133-.782-.575-1.248-1.247-1.548-.352-.156-.708-.311-.955-.65-.172-.241-.219-.51-.305-.774-.055-.16-.11-.323-.293-.35-.2-.031-.278.136-.356.276-.313.572-.434 1.202-.422 1.84.027 1.436.633 2.58 1.838 3.393.137.093.172.187.129.323-.082.28-.18.552-.266.833-.055.179-.137.217-.329.14a5.526 5.526 0 01-1.736-1.18c-.857-.828-1.631-1.742-2.597-2.458a11.365 11.365 0 00-.689-.471c-.985-.957.13-1.743.388-1.836.27-.098.093-.432-.779-.428-.872.004-1.67.295-2.687.684a3.055 3.055 0 01-.465.137 9.597 9.597 0 00-2.883-.102c-1.885.21-3.39 1.102-4.497 2.623C.082 8.606-.231 10.684.152 12.85c.403 2.284 1.569 4.175 3.36 5.653 1.858 1.533 3.997 2.284 6.438 2.14 1.482-.085 3.133-.284 4.994-1.86.47.234.962.327 1.78.397.63.059 1.236-.03 1.705-.128.735-.156.684-.837.419-.961-2.155-1.004-1.682-.595-2.113-.926 1.096-1.296 2.746-2.642 3.392-7.003.05-.347.007-.565 0-.845-.004-.17.035-.237.23-.256a4.173 4.173 0 001.545-.475c1.396-.763 1.96-2.015 2.093-3.517.02-.23-.004-.467-.247-.588zM11.581 18c-2.089-1.642-3.102-2.183-3.52-2.16-.392.024-.321.471-.235.763.09.288.207.486.371.739.114.167.192.416-.113.603-.673.416-1.842-.14-1.897-.167-1.361-.802-2.5-1.86-3.301-3.307-.774-1.393-1.224-2.887-1.298-4.482-.02-.386.093-.522.477-.592a4.696 4.696 0 011.529-.039c2.132.312 3.946 1.265 5.468 2.774.868.86 1.525 1.887 2.202 2.891.72 1.066 1.494 2.082 2.48 2.914.348.292.625.514.891.677-.802.09-2.14.11-3.054-.614zm1-6.44a.306.306 0 01.415-.287.302.302 0 01.2.288.306.306 0 01-.31.307.303.303 0 01-.304-.308zm3.11 1.596c-.2.081-.399.151-.59.16a1.245 1.245 0 01-.798-.254c-.274-.23-.47-.358-.552-.758a1.73 1.73 0 01.016-.588c.07-.327-.008-.537-.239-.727-.187-.156-.426-.199-.688-.199a.559.559 0 01-.254-.078c-.11-.054-.2-.19-.114-.358.028-.054.16-.186.192-.21.356-.202.767-.136 1.146.016.352.144.618.408 1.001.782.391.451.462.576.685.914.176.265.336.537.445.848.067.195-.019.354-.25.452z"
    static let qwen = "M19.713 2.825h-5.907c0-.251-.066-.503-.196-.728L12.819.728A1.46 1.46 0 0 0 11.559 0h-1.58c-.52 0-1 .275-1.26.728l-2.42 4.19a1.45 1.45 0 0 0 0 1.453l.791 1.37c.26.448.74.727 1.26.727h11.36c.52 0 1-.275 1.26-.728l.79-1.37a1.45 1.45 0 0 0 0-1.451l-.79-1.37a1.46 1.46 0 0 0-1.26-.728zM.195 9.905l2.951 5.115a1.46 1.46 0 0 0-.531.531l-.791 1.37a1.45 1.45 0 0 0 0 1.452l.79 1.37c.26.448.74.727 1.26.727h4.84c.52 0 1-.275 1.26-.728l.79-1.37a1.45 1.45 0 0 0 0-1.451L5.086 7.083a1.46 1.46 0 0 0-1.26-.728h-1.58c-.52 0-1 .276-1.26.728l-.79 1.37a1.45 1.45 0 0 0 0 1.452m15.888 13.367 2.951-5.115c.217.125.469.196.728.196h1.582c.52 0 1-.275 1.26-.728l.79-1.37a1.45 1.45 0 0 0 0-1.451l-2.42-4.191a1.46 1.46 0 0 0-1.259-.728h-1.582c-.52 0-1 .276-1.259.728l-5.678 9.838a1.45 1.45 0 0 0 0 1.452l.79 1.37c.26.448.74.727 1.26.727h1.582c.52 0 1-.275 1.26-.728z"
    static let nvidia = "M10.212 8.976V7.62c.127-.01.256-.017.388-.021 3.596-.117 5.957 3.184 5.957 3.184s-2.548 3.647-5.282 3.647a3.227 3.227 0 01-1.063-.175v-4.109c1.4.174 1.681.812 2.523 2.258l1.873-1.627a4.905 4.905 0 00-3.67-1.846 6.594 6.594 0 00-.729.044m0-4.476v2.025c.13-.01.259-.019.388-.024 5.002-.174 8.261 4.226 8.261 4.226s-3.743 4.69-7.643 4.69c-.338 0-.675-.031-1.007-.092v1.25c.278.038.558.057.838.057 3.629 0 6.253-1.91 8.794-4.169.421.347 2.146 1.193 2.501 1.564-2.416 2.083-8.048 3.763-11.24 3.763-.308 0-.603-.02-.894-.048V19.5H24v-15H10.21zm0 9.756v1.068c-3.356-.616-4.287-4.21-4.287-4.21a7.173 7.173 0 014.287-2.138v1.172h-.005a3.182 3.182 0 00-2.502 1.178s.615 2.276 2.507 2.931m-5.961-3.3c1.436-1.935 3.604-3.148 5.961-3.336V6.523C5.81 6.887 2 10.723 2 10.723s2.158 6.427 8.21 7.015v-1.166C5.77 16 4.25 10.958 4.25 10.958h-.002z"
    static let meta = "M6.897 4c1.915 0 3.516.932 5.43 3.376l.282-.373c.19-.246.383-.484.58-.71l.313-.35C14.588 4.788 15.792 4 17.225 4c1.273 0 2.469.557 3.491 1.516l.218.213c1.73 1.765 2.917 4.71 3.053 8.026l.011.392.002.25c0 1.501-.28 2.759-.818 3.7l-.14.23-.108.153c-.301.42-.664.758-1.086 1.009l-.265.142-.087.04a3.493 3.493 0 01-.302.118 4.117 4.117 0 01-1.33.208c-.524 0-.996-.067-1.438-.215-.614-.204-1.163-.56-1.726-1.116l-.227-.235c-.753-.812-1.534-1.976-2.493-3.586l-1.43-2.41-.544-.895-1.766 3.13-.343.592C7.597 19.156 6.227 20 4.356 20c-1.21 0-2.205-.42-2.936-1.182l-.168-.184c-.484-.573-.837-1.311-1.043-2.189l-.067-.32a8.69 8.69 0 01-.136-1.288L0 14.468c.002-.745.06-1.49.174-2.23l.1-.573c.298-1.53.828-2.958 1.536-4.157l.209-.34c1.177-1.83 2.789-3.053 4.615-3.16L6.897 4zm-.033 2.615l-.201.01c-.83.083-1.606.673-2.252 1.577l-.138.199-.01.018c-.67 1.017-1.185 2.378-1.456 3.845l-.004.022a12.591 12.591 0 00-.207 2.254l.002.188c.004.18.017.36.04.54l.043.291c.092.503.257.908.486 1.208l.117.137c.303.323.698.492 1.17.492 1.1 0 1.796-.676 3.696-3.641l2.175-3.4.454-.701-.139-.198C9.11 7.3 8.084 6.616 6.864 6.616zm10.196-.552l-.176.007c-.635.048-1.223.359-1.82.933l-.196.198c-.439.462-.887 1.064-1.367 1.807l.266.398c.18.274.362.56.55.858l.293.475 1.396 2.335.695 1.114c.583.926 1.03 1.6 1.408 2.082l.213.262c.282.326.529.54.777.673l.102.05c.227.1.457.138.718.138.176.002.35-.023.518-.073.338-.104.61-.32.813-.637l.095-.163.077-.162c.194-.459.29-1.06.29-1.785l-.006-.449c-.08-2.871-.938-5.372-2.2-6.798l-.176-.189c-.67-.683-1.444-1.074-2.27-1.074z"
    static let mistral = "M3.428 3.4h3.429v3.428h3.429v3.429h-.002 3.431V6.828h3.427V3.4h3.43v13.714H24v3.429H13.714v-3.428h-3.428v-3.429h-3.43v3.428h3.43v3.429H0v-3.429h3.428V3.4zm10.286 13.715h3.428v-3.429h-3.427v3.429z"
    static let xai = "M2.6 20L13.5 4h3.2L5.8 20H2.6zm15.2-16H21v16h-3.2V4zM3.8 4h3.6l3.9 5.6-1.9 2.7L3.8 4zm9.6 8.3l1.9-2.7 2.5 3.6V20h-1.6l-2.8-7.7z"
    static let openrouter = "M18.654 3.87a5.087 5.087 0 110 10.174L23.7 19.09c.64.641.187 1.737-.72 1.737H8.48a8.479 8.479 0 010-16.958h10.175zM8.479 7.26a5.087 5.087 0 100 10.176 5.087 5.087 0 000-10.175z"

    private static var cache: [String: Path] = [:]
    private static let lock = NSLock()

    static func path(for d: String) -> Path {
        lock.lock()
        if let hit = cache[d] {
            lock.unlock()
            return hit
        }
        lock.unlock()
        let parsed = parse(d)
        lock.lock()
        cache[d] = parsed
        lock.unlock()
        return parsed
    }

    private static func parse(_ d: String) -> Path {
        var path = Path()
        let bytes = Array(d.utf8)
        let n = bytes.count
        var i = 0

        func skipWs() {
            while i < n && (bytes[i] == 32 || bytes[i] == 44 || bytes[i] == 10 || bytes[i] == 13 || bytes[i] == 9) {
                i += 1
            }
        }
        func hasNum() -> Bool {
            skipWs()
            guard i < n else { return false }
            let c = bytes[i]
            return (c >= 48 && c <= 57) || c == 45 || c == 43 || c == 46
        }
        func readNum() -> CGFloat {
            skipWs()
            let start = i
            if i < n && (bytes[i] == 45 || bytes[i] == 43) { i += 1 }
            var dot = false
            while i < n && ((bytes[i] >= 48 && bytes[i] <= 57) || (bytes[i] == 46 && !dot)) {
                if bytes[i] == 46 { dot = true }
                i += 1
            }
            if i < n && (bytes[i] == 101 || bytes[i] == 69) {
                i += 1
                if i < n && (bytes[i] == 45 || bytes[i] == 43) { i += 1 }
                while i < n && (bytes[i] >= 48 && bytes[i] <= 57) { i += 1 }
            }
            guard i > start, let s = String(bytes: bytes[start..<i], encoding: .utf8), let v = Double(s) else { return 0 }
            return CGFloat(v)
        }
        func readFlag() -> Bool {
            skipWs()
            guard i < n else { return false }
            let c = bytes[i]
            i += 1
            return c == 49
        }
        func appendArc(x1: Double, y1: Double, rxIn: Double, ryIn: Double, phiDeg: Double, largeArc: Bool, sweep: Bool, x2: Double, y2: Double) {
            if x1 == x2 && y1 == y2 { return }
            var rx = abs(rxIn)
            var ry = abs(ryIn)
            if rx < 1e-6 || ry < 1e-6 {
                path.addLine(to: CGPoint(x: x2, y: y2))
                return
            }
            let phi = phiDeg * .pi / 180.0
            let cosPhi = cos(phi), sinPhi = sin(phi)
            let dx2 = (x1 - x2) / 2.0, dy2 = (y1 - y2) / 2.0
            let x1p = cosPhi * dx2 + sinPhi * dy2
            let y1p = -sinPhi * dx2 + cosPhi * dy2
            let lam = (x1p * x1p) / (rx * rx) + (y1p * y1p) / (ry * ry)
            if lam > 1.0 {
                let sc = sqrt(lam)
                rx *= sc; ry *= sc
            }
            let rx2 = rx * rx, ry2 = ry * ry
            let num = max(0.0, rx2 * ry2 - rx2 * y1p * y1p - ry2 * x1p * x1p)
            let den = rx2 * y1p * y1p + ry2 * x1p * x1p
            let coef = (den > 1e-12 ? sqrt(num / den) : 0.0) * (largeArc == sweep ? -1.0 : 1.0)
            let cxp = coef * (rx * y1p / ry)
            let cyp = coef * (-ry * x1p / rx)
            let cx = cosPhi * cxp - sinPhi * cyp + (x1 + x2) / 2.0
            let cy = sinPhi * cxp + cosPhi * cyp + (y1 + y2) / 2.0
            func angle(_ ux: Double, _ uy: Double, _ vx: Double, _ vy: Double) -> Double {
                atan2(ux * vy - uy * vx, ux * vx + uy * vy)
            }
            let ux = (x1p - cxp) / rx, uy = (y1p - cyp) / ry
            let vx = (-x1p - cxp) / rx, vy = (-y1p - cyp) / ry
            let theta1 = angle(1.0, 0.0, ux, uy)
            var dtheta = angle(ux, uy, vx, vy)
            if !sweep && dtheta > 0 { dtheta -= 2.0 * .pi }
            else if sweep && dtheta < 0 { dtheta += 2.0 * .pi }
            let segs = max(1, Int(ceil(abs(dtheta) / (.pi / 2.0))))
            let delta = dtheta / Double(segs)
            let alpha = (4.0 / 3.0) * tan(delta / 4.0)
            func pt(_ px: Double, _ py: Double) -> CGPoint {
                CGPoint(x: cx + cosPhi * rx * px - sinPhi * ry * py, y: cy + sinPhi * rx * px + cosPhi * ry * py)
            }
            for seg in 0..<segs {
                let t1 = theta1 + Double(seg) * delta
                let t2 = t1 + delta
                let cos1 = cos(t1), sin1 = sin(t1)
                let cos2 = cos(t2), sin2 = sin(t2)
                path.addCurve(
                    to: pt(cos2, sin2),
                    control1: pt(cos1 - alpha * sin1, sin1 + alpha * cos1),
                    control2: pt(cos2 + alpha * sin2, sin2 - alpha * cos2)
                )
            }
        }

        var cx: CGFloat = 0, cy: CGFloat = 0
        var sx: CGFloat = 0, sy: CGFloat = 0
        var lcx: CGFloat = 0, lcy: CGFloat = 0
        var cmd: UInt8 = 0
        var prevCmd: UInt8 = 0
        while true {
            skipWs()
            if i >= n { break }
            let ch = bytes[i]
            if (ch >= 65 && ch <= 90) || (ch >= 97 && ch <= 122) {
                cmd = ch
                i += 1
            } else if cmd == 0 {
                break
            }
            switch cmd {
            case 77, 109: // M, m
                var first = true
                while hasNum() {
                    let nx = readNum(), ny = readNum()
                    let ax = cmd == 109 ? cx + nx : nx
                    let ay = cmd == 109 ? cy + ny : ny
                    if first {
                        path.move(to: CGPoint(x: ax, y: ay))
                        sx = ax; sy = ay; first = false
                    } else {
                        path.addLine(to: CGPoint(x: ax, y: ay))
                    }
                    cx = ax; cy = ay; lcx = cx; lcy = cy
                }
                prevCmd = cmd
                cmd = cmd == 109 ? 108 : 76
            case 76, 108: // L, l
                while hasNum() {
                    let nx = readNum(), ny = readNum()
                    cx = cmd == 108 ? cx + nx : nx
                    cy = cmd == 108 ? cy + ny : ny
                    path.addLine(to: CGPoint(x: cx, y: cy))
                    lcx = cx; lcy = cy
                }
                prevCmd = cmd
            case 72, 104: // H, h
                while hasNum() {
                    let nx = readNum()
                    cx = cmd == 104 ? cx + nx : nx
                    path.addLine(to: CGPoint(x: cx, y: cy))
                    lcx = cx; lcy = cy
                }
                prevCmd = cmd
            case 86, 118: // V, v
                while hasNum() {
                    let ny = readNum()
                    cy = cmd == 118 ? cy + ny : ny
                    path.addLine(to: CGPoint(x: cx, y: cy))
                    lcx = cx; lcy = cy
                }
                prevCmd = cmd
            case 67, 99: // C, c
                while hasNum() {
                    let x1 = readNum(), y1 = readNum()
                    let x2 = readNum(), y2 = readNum()
                    let x = readNum(), y = readNum()
                    let rel = cmd == 99
                    let ax1 = rel ? cx + x1 : x1, ay1 = rel ? cy + y1 : y1
                    let ax2 = rel ? cx + x2 : x2, ay2 = rel ? cy + y2 : y2
                    let ax = rel ? cx + x : x, ay = rel ? cy + y : y
                    path.addCurve(to: CGPoint(x: ax, y: ay), control1: CGPoint(x: ax1, y: ay1), control2: CGPoint(x: ax2, y: ay2))
                    lcx = ax2; lcy = ay2; cx = ax; cy = ay
                }
                prevCmd = cmd
            case 83, 115: // S, s
                while hasNum() {
                    let x2 = readNum(), y2 = readNum()
                    let x = readNum(), y = readNum()
                    let rel = cmd == 115
                    let reflect = prevCmd == 67 || prevCmd == 99 || prevCmd == 83 || prevCmd == 115
                    let ax1 = reflect ? 2 * cx - lcx : cx
                    let ay1 = reflect ? 2 * cy - lcy : cy
                    let ax2 = rel ? cx + x2 : x2, ay2 = rel ? cy + y2 : y2
                    let ax = rel ? cx + x : x, ay = rel ? cy + y : y
                    path.addCurve(to: CGPoint(x: ax, y: ay), control1: CGPoint(x: ax1, y: ay1), control2: CGPoint(x: ax2, y: ay2))
                    lcx = ax2; lcy = ay2; cx = ax; cy = ay; prevCmd = cmd
                }
            case 81, 113: // Q, q
                while hasNum() {
                    let x1 = readNum(), y1 = readNum()
                    let x = readNum(), y = readNum()
                    let rel = cmd == 113
                    let ax1 = rel ? cx + x1 : x1, ay1 = rel ? cy + y1 : y1
                    let ax = rel ? cx + x : x, ay = rel ? cy + y : y
                    path.addQuadCurve(to: CGPoint(x: ax, y: ay), control: CGPoint(x: ax1, y: ay1))
                    lcx = ax1; lcy = ay1; cx = ax; cy = ay
                }
                prevCmd = cmd
            case 84, 116: // T, t
                while hasNum() {
                    let x = readNum(), y = readNum()
                    let rel = cmd == 116
                    let reflect = prevCmd == 81 || prevCmd == 113 || prevCmd == 84 || prevCmd == 116
                    let ax1 = reflect ? 2 * cx - lcx : cx
                    let ay1 = reflect ? 2 * cy - lcy : cy
                    let ax = rel ? cx + x : x, ay = rel ? cy + y : y
                    path.addQuadCurve(to: CGPoint(x: ax, y: ay), control: CGPoint(x: ax1, y: ay1))
                    lcx = ax1; lcy = ay1; cx = ax; cy = ay; prevCmd = cmd
                }
            case 65, 97: // A, a
                while hasNum() {
                    let rx = readNum(), ry = readNum(), rot = readNum()
                    let large = readFlag(), sweep = readFlag()
                    let x = readNum(), y = readNum()
                    let rel = cmd == 97
                    let ax = rel ? cx + x : x, ay = rel ? cy + y : y
                    appendArc(x1: Double(cx), y1: Double(cy), rxIn: Double(rx), ryIn: Double(ry), phiDeg: Double(rot), largeArc: large, sweep: sweep, x2: Double(ax), y2: Double(ay))
                    cx = ax; cy = ay; lcx = cx; lcy = cy
                }
                prevCmd = cmd
            case 90, 122: // Z, z
                path.closeSubpath()
                cx = sx; cy = sy; lcx = cx; lcy = cy
                prevCmd = cmd
            default:
                break
            }
        }
        return path
    }
}

struct CockpitBrandLogo: View {
    let brand: CockpitAiBrand
    var size: CGFloat = 14
    var tintOverride: Color? = nil

    var body: some View {
        let mono = CockpitTheme.monochromeAccent || tintOverride != nil
        let color = tintOverride ?? brand.accentColor
        Canvas { ctx, canvasSize in
            let s = min(canvasSize.width, canvasSize.height) / 24.0
            let dx = (canvasSize.width - 24.0 * s) / 2.0
            let dy = (canvasSize.height - 24.0 * s) / 2.0
            ctx.translateBy(x: dx, y: dy)
            ctx.scaleBy(x: s, y: s)

            let eo = FillStyle(eoFill: true)

            switch brand {
            case .claude:
                ctx.fill(CockpitBrandSvgPaths.path(for: CockpitBrandSvgPaths.claude), with: .color(color), style: eo)
            case .openai:
                ctx.fill(CockpitBrandSvgPaths.path(for: CockpitBrandSvgPaths.openai), with: .color(color), style: eo)
            case .gemini:
                let star65 = CockpitBrandSvgPaths.path(for: CockpitBrandSvgPaths.geminiColorMask65)
                ctx.drawLayer { layer in
                    layer.scaleBy(x: 24.0 / 65.0, y: 24.0 / 65.0)
                    if mono {
                        layer.fill(star65, with: .color(color), style: eo)
                    } else {
                        layer.clip(to: star65, style: eo)
                        // Base Google Blue anchors right point and center-right cleanly; Red top, Green bottom, Yellow left paint over it.
                        layer.fill(Path(CGRect(x: 0, y: 0, width: 65, height: 65)), with: .color(Color(hex: 0x3186FF)))
                        func lobe(_ cx: CGFloat, _ cy: CGFloat, _ r: CGFloat, _ hex: UInt32, _ midAlpha: Double = 0.88, _ midStop: CGFloat = 0.48) {
                            let c = Color(hex: hex)
                            let g = Gradient(stops: [
                                .init(color: c, location: 0),
                                .init(color: c.opacity(midAlpha), location: midStop),
                                .init(color: c.opacity(0), location: 1),
                            ])
                            layer.fill(
                                Path(ellipseIn: CGRect(x: cx - r, y: cy - r, width: r * 2, height: r * 2)),
                                with: .radialGradient(g, center: CGPoint(x: cx, y: cy), startRadius: 0, endRadius: r)
                            )
                        }
                        lobe(46, 13, 15, 0x749BFF, 0.48, 0.42)
                        // Bottom Green
                        lobe(25, 60, 30, 0x00B95C, 0.90, 0.48)
                        lobe(33, 60, 20, 0x00B95C, 0.85, 0.44)
                        // Top Red
                        lobe(26, 5, 29, 0xFC413D, 0.90, 0.48)
                        lobe(33, 6, 19, 0xFC413D, 0.85, 0.44)
                        // Left Yellow
                        lobe(3, 32, 27, 0xFBBC04, 0.88, 0.48)
                        lobe(8, 36, 17, 0xFFE432, 0.80, 0.45)
                    }
                }
            case .antigravity:
                let ribbon = CockpitBrandSvgPaths.path(for: CockpitBrandSvgPaths.antigravity)
                if mono {
                    ctx.fill(ribbon, with: .color(color), style: eo)
                } else {
                    ctx.drawLayer { layer in
                        layer.clip(to: ribbon, style: eo)
                        layer.fill(Path(CGRect(x: 0, y: 0, width: 24, height: 24)), with: .color(Color(hex: 0x3186FF)))
                        func lobe(_ cx: CGFloat, _ cy: CGFloat, _ r: CGFloat, _ hex: UInt32) {
                            let c = Color(hex: hex)
                            let g = Gradient(stops: [
                                .init(color: c, location: 0),
                                .init(color: c.opacity(0.72), location: 0.45),
                                .init(color: c.opacity(0), location: 1),
                            ])
                            layer.fill(
                                Path(ellipseIn: CGRect(x: cx - r, y: cy - r, width: r * 2, height: r * 2)),
                                with: .radialGradient(g, center: CGPoint(x: cx, y: cy), startRadius: 0, endRadius: r)
                            )
                        }
                        lobe(5, 18, 14, 0x3186FF)
                        lobe(17, 19, 12, 0x3186FF)
                        lobe(4, 9, 11, 0x00B95C)
                        lobe(10, 2, 11, 0xFBBC04)
                        lobe(18, 7, 12, 0xFC413D)
                    }
                }
            case .copilot:
                ctx.fill(CockpitBrandSvgPaths.path(for: CockpitBrandSvgPaths.copilot), with: .color(color), style: eo)
            case .opencode:
                ctx.fill(CockpitBrandSvgPaths.path(for: CockpitBrandSvgPaths.opencode), with: .color(color), style: eo)
            case .deepseek:
                ctx.fill(CockpitBrandSvgPaths.path(for: CockpitBrandSvgPaths.deepseek), with: .color(color), style: eo)
            case .qwen:
                ctx.fill(CockpitBrandSvgPaths.path(for: CockpitBrandSvgPaths.qwen), with: .color(color), style: eo)
            case .nvidia:
                ctx.fill(CockpitBrandSvgPaths.path(for: CockpitBrandSvgPaths.nvidia), with: .color(color), style: eo)
            case .meta:
                ctx.fill(CockpitBrandSvgPaths.path(for: CockpitBrandSvgPaths.meta), with: .color(color), style: eo)
            case .mistral:
                ctx.fill(CockpitBrandSvgPaths.path(for: CockpitBrandSvgPaths.mistral), with: .color(color), style: eo)
            case .xai:
                ctx.fill(CockpitBrandSvgPaths.path(for: CockpitBrandSvgPaths.xai), with: .color(color), style: eo)
            case .openrouter:
                ctx.fill(CockpitBrandSvgPaths.path(for: CockpitBrandSvgPaths.openrouter), with: .color(color), style: eo)
            case .auto:
                var big = Path()
                big.move(to: CGPoint(x: 10.2, y: 3.2))
                big.addQuadCurve(to: CGPoint(x: 17.2, y: 11.0), control: CGPoint(x: 11.1, y: 10.1))
                big.addQuadCurve(to: CGPoint(x: 10.2, y: 18.8), control: CGPoint(x: 11.1, y: 11.9))
                big.addQuadCurve(to: CGPoint(x: 3.2, y: 11.0), control: CGPoint(x: 9.3, y: 11.9))
                big.addQuadCurve(to: CGPoint(x: 10.2, y: 3.2), control: CGPoint(x: 9.3, y: 10.1))
                big.closeSubpath()
                ctx.fill(big, with: .color(color))
                var small = Path()
                small.move(to: CGPoint(x: 18.0, y: 14.2))
                small.addQuadCurve(to: CGPoint(x: 20.8, y: 17.4), control: CGPoint(x: 18.4, y: 17.0))
                small.addQuadCurve(to: CGPoint(x: 18.0, y: 20.6), control: CGPoint(x: 18.4, y: 17.8))
                small.addQuadCurve(to: CGPoint(x: 15.2, y: 17.4), control: CGPoint(x: 17.6, y: 17.8))
                small.addQuadCurve(to: CGPoint(x: 18.0, y: 14.2), control: CGPoint(x: 17.6, y: 17.0))
                small.closeSubpath()
                ctx.fill(small, with: .color(color))
            }
        }
        .frame(width: size, height: size)
        .accessibilityHidden(true)
    }
}

/// Arco orbital continuo de Cockpit (paridad con `usage_ring::orbital_arc`).
struct CockpitOrbitalSpinner: View {
    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    var size: CGFloat = 15
    var color: Color = CockpitTheme.accent

    var body: some View {
        TimelineView(.animation(minimumInterval: 1.0 / 24.0, paused: reduceMotion)) { ctx in
            let t = reduceMotion ? 0.15 : (ctx.date.timeIntervalSinceReferenceDate.truncatingRemainder(dividingBy: 1.15) / 1.15)
            let startDeg = t * 360.0 - 90.0
            let sweepDeg = 105.0 + 35.0 * sin(t * 2.0 * .pi)
            Canvas { g, sz in
                let side = min(sz.width, sz.height)
                let lw = max(1.6, min(2.8, side * 0.125))
                let r = (side - lw) / 2.0
                let center = CGPoint(x: sz.width / 2.0, y: sz.height / 2.0)
                let track = Path(ellipseIn: CGRect(x: center.x - r, y: center.y - r, width: r * 2, height: r * 2))
                g.stroke(track, with: .color(color.opacity(0.18)), style: StrokeStyle(lineWidth: lw))
                var arc = Path()
                arc.addArc(center: center, radius: r, startAngle: .degrees(startDeg), endAngle: .degrees(startDeg + sweepDeg), clockwise: false)
                g.stroke(arc, with: .color(color), style: StrokeStyle(lineWidth: lw, lineCap: .round))
            }
        }
        .frame(width: size, height: size)
        .accessibilityHidden(true)
    }
}

/// Ondas concéntricas de pensamiento (paridad con `usage_ring::thinking_ripple`).
struct CockpitThinkingRipple: View {
    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    var size: CGFloat = 15
    var color: Color = CockpitTheme.accent

    var body: some View {
        TimelineView(.animation(minimumInterval: 1.0 / 20.0, paused: reduceMotion)) { ctx in
            let phase = reduceMotion ? 0.35 : (ctx.date.timeIntervalSinceReferenceDate.truncatingRemainder(dividingBy: 1.6) / 1.6)
            Canvas { g, sz in
                let side = min(sz.width, sz.height)
                let center = CGPoint(x: sz.width / 2.0, y: sz.height / 2.0)
                let maxR = side * 0.45
                let lw = max(1.1, min(2.0, side * 0.09))
                for i in 0..<2 {
                    let t = (phase + Double(i) * 0.5).truncatingRemainder(dividingBy: 1.0)
                    let r = maxR * (0.28 + 0.72 * t)
                    let ring = Path(ellipseIn: CGRect(x: center.x - r, y: center.y - r, width: r * 2, height: r * 2))
                    g.stroke(ring, with: .color(color.opacity((1.0 - t) * 0.72)), style: StrokeStyle(lineWidth: lw))
                }
                let coreR = maxR * 0.30
                let core = Path(ellipseIn: CGRect(x: center.x - coreR, y: center.y - coreR, width: coreR * 2, height: coreR * 2))
                g.fill(core, with: .color(color.opacity(0.88)))
            }
        }
        .frame(width: size, height: size)
        .accessibilityHidden(true)
    }
}

/// Ecualizador de 3 barras animado (paridad con `usage_ring::sidebar_eq_bars`).
struct CockpitEqBars: View {
    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    var color: Color = CockpitTheme.accent
    var size: CGSize = CGSize(width: 13, height: 12)

    var body: some View {
        TimelineView(.animation(minimumInterval: 1.0 / 20.0, paused: reduceMotion)) { ctx in
            let phase = reduceMotion ? 0.0 : (ctx.date.timeIntervalSinceReferenceDate.truncatingRemainder(dividingBy: 1.1) / 1.1)
            Canvas { g, sz in
                let barW = max(1.8, min(3.2, sz.width / 5.2))
                let gap = max(1.2, (sz.width - barW * 3.0) / 2.0)
                let midY = sz.height / 2.0
                for i in 0..<3 {
                    let wave: Double = reduceMotion ? [0.45, 0.85, 0.60][i] : (0.5 + 0.5 * sin((phase + Double(i) * 0.33) * 2.0 * .pi))
                    let h = sz.height * (0.30 + 0.65 * wave)
                    let x = CGFloat(i) * (barW + gap)
                    let rect = CGRect(x: x, y: midY - h / 2.0, width: barW, height: h)
                    g.fill(Path(roundedRect: rect, cornerRadius: barW / 2.0), with: .color(color.opacity(0.45 + 0.55 * wave)))
                }
            }
        }
        .frame(width: size.width, height: size.height)
        .accessibilityHidden(true)
    }
}
