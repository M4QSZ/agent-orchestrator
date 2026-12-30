import SwiftUI

struct PerformanceSheetView: View {
    @EnvironmentObject var store: CockpitStore
    @Environment(\.dismiss) private var dismiss
    @State private var perf: PerformanceSnapshot?
    @State private var statusText: String = uiText("Loading…", "Cargando…")

    private static let numFormatter: NumberFormatter = {
        let f = NumberFormatter()
        f.numberStyle = .decimal
        f.maximumFractionDigits = 1
        return f
    }()

    private func fmt(_ value: Int64?) -> String {
        guard let value, value >= 0 else { return "—" }
        return Self.numFormatter.string(from: NSNumber(value: value)) ?? "\(value)"
    }

    private func fmt(_ value: Double) -> String {
        Self.numFormatter.string(from: NSNumber(value: value)) ?? String(format: "%.1f", value)
    }

    var body: some View {
        let usage = store.activeThread?.tokenUsage
        NavigationStack {
            ScrollView {
                VStack(alignment: .leading, spacing: 12) {
                    tokensCard(usage)
                    performanceCard
                }
                .padding(18)
            }
            .background(CockpitTheme.popoverBg.ignoresSafeArea())
            .navigationTitle(uiText("Session & performance", "Sesión y rendimiento"))
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) {
                    Button(uiText("Close", "Cerrar")) { dismiss() }
                        .foregroundColor(CockpitTheme.muted)
                }
            }
        }
        .task {
            while !Task.isCancelled {
                let sample = await store.fetchPerformance()
                let available = sample?.hasAnyMetric == true
                perf = available ? sample : nil
                statusText = available ? "" : uiText("Unavailable", "No disponible")
                try? await Task.sleep(nanoseconds: available ? 2_000_000_000 : 15_000_000_000)
            }
        }
    }

    private func tokensCard(_ usage: ChatTokenUsage?) -> some View {
        VStack(alignment: .leading, spacing: 12) {
            HStack {
                Text(uiText("Chat tokens", "Tokens del chat"))
                    .font(.system(size: 15, weight: .semibold))
                    .foregroundColor(CockpitTheme.ink)
                Spacer()
                Text(fmt(usage?.total))
                    .font(.system(size: 19, weight: .bold).monospacedDigit())
                    .foregroundColor(CockpitTheme.ink)
            }
            Divider().overlay(CockpitTheme.border)
            HStack(spacing: 0) {
                tokenStat(uiText("Input", "Entrada"), fmt(usage?.input), CockpitTheme.ink)
                Divider().frame(height: 30).overlay(CockpitTheme.border)
                tokenStat(uiText("Output", "Salida"), fmt(usage?.output), CockpitTheme.ink)
                Divider().frame(height: 30).overlay(CockpitTheme.border)
                tokenStat(uiText("Cache", "Caché"), fmt(usage?.cache), CockpitTheme.connectedGreen)
            }
        }
        .padding(14)
        .background(CockpitTheme.card)
        .overlay(RoundedRectangle(cornerRadius: 14).stroke(CockpitTheme.border, lineWidth: 1))
        .cornerRadius(14)
    }

    private func tokenStat(_ label: String, _ value: String, _ color: Color) -> some View {
        VStack(spacing: 4) {
            Text(label)
                .font(.system(size: 12))
                .foregroundColor(CockpitTheme.muted)
            Text(value)
                .font(.system(size: 15, weight: .semibold).monospacedDigit())
                .foregroundColor(color)
        }
        .frame(maxWidth: .infinity)
    }

    private var performanceCard: some View {
        VStack(alignment: .leading, spacing: 12) {
            HStack {
                Text(uiText("PC performance", "Rendimiento del equipo"))
                    .font(.system(size: 15, weight: .semibold))
                    .foregroundColor(CockpitTheme.ink)
                Spacer()
                if !statusText.isEmpty {
                    Text(statusText)
                        .font(.system(size: 12))
                        .foregroundColor(CockpitTheme.muted)
                }
            }
            if let p = perf {
                if let cpu = p.cpuPct { metricRow("CPU", pct: cpu, detail: nil) }
                if let gpu = p.gpuPct { metricRow("GPU", pct: gpu, detail: nil) }
                if let ram = p.ramUsedPct {
                    let parts = [
                        p.ramUsedGb.map { "\(fmt($0))\(uiText(" GiB used", " GiB en uso"))" },
                        p.ramFreeGb.map { "\(fmt($0))\(uiText(" GiB free", " GiB libres"))" }
                    ].compactMap { $0 }
                    metricRow("RAM", pct: ram, detail: parts.isEmpty ? nil : parts.joined(separator: " · "))
                }
                if let disk = p.diskUsedPct {
                    let detail = p.diskFreeGb.map { "\(fmt($0))\(uiText(" GiB free", " GiB libres"))" }
                    metricRow(uiText("Disk", "Disco"), pct: disk, detail: detail)
                }
            }
        }
        .padding(14)
        .background(CockpitTheme.card)
        .overlay(RoundedRectangle(cornerRadius: 14).stroke(CockpitTheme.border, lineWidth: 1))
        .cornerRadius(14)
    }

    private func metricRow(_ label: String, pct: Double, detail: String?) -> some View {
        let clamped = min(100, max(0, pct))
        let tint = clamped >= 90 ? CockpitTheme.dangerRed : (clamped >= 75 ? CockpitTheme.workingAmber : CockpitTheme.accent)
        return VStack(alignment: .leading, spacing: 3) {
            HStack(spacing: 10) {
                Text(label)
                    .font(.system(size: 13, weight: .semibold))
                    .foregroundColor(CockpitTheme.ink)
                    .frame(width: 44, alignment: .leading)
                GeometryReader { geo in
                    ZStack(alignment: .leading) {
                        Capsule().fill(CockpitTheme.border)
                        Capsule().fill(tint).frame(width: max(clamped > 0 ? 3 : 0, geo.size.width * clamped / 100))
                    }
                }
                .frame(height: 6)
                Text("\(fmt(clamped))%")
                    .font(.system(size: 13, weight: .semibold).monospacedDigit())
                    .foregroundColor(CockpitTheme.ink)
                    .frame(width: 50, alignment: .trailing)
            }
            if let detail, !detail.isEmpty {
                Text(detail)
                    .font(.system(size: 11).monospacedDigit())
                    .foregroundColor(CockpitTheme.muted)
                    .padding(.leading, 54)
            }
        }
    }
}
