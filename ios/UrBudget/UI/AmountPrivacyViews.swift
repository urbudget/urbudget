import SwiftUI
#if canImport(UIKit)
import UIKit
#endif

// Hide amounts in the app (F16, Request 54): the views that go with Core/AmountPrivacy.swift.
//
// Masked, revealed and accessible, in use:
//
//     // An amount: "•••" while hidden, read as "Amount hidden".
//     AmountText(cents, currency)
//
//     // A card the engine wrote, with figures in its words: kept off the screen whole, with its eye.
//     struct ProposalView: View {
//         @State private var reveal = AmountReveal()
//         var body: some View {
//             MaskedBlock(reveal: reveal, label: "Card hidden while amounts are hidden", show: "Show card") {
//                 CardBody()  // inside, `@Environment(\.amountsRevealed)` is true
//             }
//         }
//     }
//
//     // Under a reveal, a figure is written with `exactMoney`:
//     @Environment(\.amountsRevealed) private var revealed
//     Text(revealed ? exactMoney(cents, currency) : money(cents, currency))
//
//     // A chart of amounts: nothing of its shape while they're hidden.
//     ConcealedChart.when(model.tickLabels.contains(AmountPrivacy.mask), height: 220) { ReportColumnChart(...) }
//
//     // Before real figures leave the app (a copy, a share, an export):
//     @State private var realValues: RealValuesRequest?
//     Button("Export") { RealValuesRequest.ask(.export, into: $realValues) { exporting = true } }
//         .realValuesConfirmation($realValues)

/// A reveal one view holds: shown until it's hidden again or until every reveal ends
/// (`AmountPrivacy.remask`: the setting changing, the app leaving the screen, another budget).
struct AmountReveal: DynamicProperty {
    @State private var at: Int?

    var revealed: Bool { AmountPrivacy.shared.hidden && at != nil && at == AmountPrivacy.shared.epoch }

    func toggle() { at = revealed ? nil : AmountPrivacy.shared.epoch }
    func reveal() { at = AmountPrivacy.shared.epoch }
    func hide() { at = nil }
}

private struct AmountsRevealedKey: EnvironmentKey {
    static let defaultValue = false
}

extension EnvironmentValues {
    /// A reveal above this view holds: its amounts are written exactly (`exactMoney`).
    var amountsRevealed: Bool {
        get { self[AmountsRevealedKey.self] }
        set { self[AmountsRevealedKey.self] = newValue }
    }
}

extension View {
    /// Passes a reveal down; one further up still holds.
    func amountsRevealed(_ revealed: Bool) -> some View {
        transformEnvironment(\.amountsRevealed) { $0 = $0 || revealed }
    }
}

/// An amount as text, with a name for VoiceOver that says nothing of it while it's hidden.
struct AmountText: View {
    var cents: Int64
    var currency: String
    @Environment(\.amountsRevealed) private var revealed

    init(_ cents: Int64, _ currency: String) {
        self.cents = cents
        self.currency = currency
    }

    var body: some View {
        Text(verbatim: Self.shown(cents, currency, revealed: revealed)).accessibilityLabel(Text(verbatim: Self.spoken(cents, currency, revealed: revealed)))
    }

    /// What it shows: the mask while hidden, unless a reveal above holds.
    static func shown(_ cents: Int64, _ currency: String, revealed: Bool = false) -> String {
        AmountPrivacy.shared.hidden && !revealed ? AmountPrivacy.mask : exactMoney(cents, currency)
    }

    /// What VoiceOver reads: "Amount hidden" in place of the mask.
    static func spoken(_ cents: Int64, _ currency: String, revealed: Bool = false) -> String {
        AmountPrivacy.shared.hidden && !revealed ? String(localized: "Amount hidden") : exactMoney(cents, currency)
    }
}

/// The eye beside hidden amounts, as the passphrase field's (AccountSyncView): only while they're
/// hidden, and pressed while its reveal holds.
struct AmountRevealButton: View {
    var reveal: AmountReveal
    var show: LocalizedStringKey = "Show amounts"
    var hide: LocalizedStringKey = "Hide amounts"

    var body: some View {
        if AmountPrivacy.shared.hidden {
            Button { reveal.toggle() } label: { Image(systemName: reveal.revealed ? "eye.slash" : "eye") }
                .buttonStyle(.borderless)
                .accessibilityLabel(Text(reveal.revealed ? hide : show))
                .accessibilityAddTraits(reveal.revealed ? .isSelected : [])
        }
    }
}

/// Text with figures in its words, as the engine or the assistant wrote it: while amounts are
/// hidden, kept off the screen whole (never filtered), with its eye.
struct MaskedBlock<Content: View>: View {
    var reveal: AmountReveal
    var label: LocalizedStringKey
    var show: LocalizedStringKey = "Show"
    @ViewBuilder var content: () -> Content
    @Environment(\.amountsRevealed) private var above

    var body: some View {
        if !AmountPrivacy.shared.hidden || above {
            content()
        } else if reveal.revealed {
            VStack(alignment: .leading, spacing: 6) {
                HStack {
                    Spacer()
                    AmountRevealButton(reveal: reveal, show: show)
                }
                content().amountsRevealed(true)
            }
        } else {
            HStack(spacing: 8) {
                Text(verbatim: AmountPrivacy.mask).foregroundStyle(.secondary).accessibilityHidden(true)
                Text(label).font(.footnote).foregroundStyle(.secondary)
                Spacer(minLength: 0)
                AmountRevealButton(reveal: reveal, show: show)
            }
            .frame(minHeight: 28)
            .accessibilityElement(children: .combine)
        }
    }
}

/// In place of a chart while amounts are hidden: its room kept, nothing of its shape or figures.
struct ConcealedChart: View {
    var height: CGFloat

    var body: some View {
        Text("Chart hidden while amounts are hidden")
            .font(.footnote)
            .foregroundStyle(.secondary)
            .multilineTextAlignment(.center)
            .frame(maxWidth: .infinity, minHeight: height)
            .background(Color.secondary.opacity(0.08), in: RoundedRectangle(cornerRadius: 8))
            .accessibilityElement(children: .ignore)
            .accessibilityLabel(Text("Chart hidden while amounts are hidden"))
            .accessibilityAddTraits(.isImage)
    }

    /// The chart, or this in its place while `amounts` (its labels are masked: an amounts chart).
    @ViewBuilder
    static func when<Chart: View>(_ amounts: Bool, height: CGFloat, @ViewBuilder _ chart: () -> Chart) -> some View {
        if amounts && AmountPrivacy.shared.hidden { ConcealedChart(height: height) } else { chart() }
    }
}

/// Asks before real figures leave the app while amounts are hidden: a copy, a share or an export
/// has the real figures. Without hidden amounts the action just runs.
struct RealValuesRequest: Identifiable {
    enum Kind { case copy, share, export }
    let id = UUID()
    var kind: Kind
    var run: () -> Void

    @MainActor
    static func ask(_ kind: Kind, into request: Binding<RealValuesRequest?>, _ run: @escaping () -> Void) {
        if AmountPrivacy.shared.hidden { request.wrappedValue = RealValuesRequest(kind: kind, run: run) } else { run() }
    }

    var title: LocalizedStringKey {
        switch kind {
        case .copy: "Copy real amounts?"
        case .share: "Share real amounts?"
        case .export: "Export real amounts?"
        }
    }

    var message: LocalizedStringKey {
        switch kind {
        case .copy: "Amounts are hidden in the app, but what you copy has the real figures."
        case .share: "Amounts are hidden in the app, but what you share has the real figures."
        case .export: "Amounts are hidden in the app, but the file you export has the real figures."
        }
    }

    var action: LocalizedStringKey {
        switch kind {
        case .copy: "Copy"
        case .share: "Share"
        case .export: "Export"
        }
    }
}

extension View {
    /// Hosts `RealValuesRequest.ask`'s question here.
    func realValuesConfirmation(_ request: Binding<RealValuesRequest?>) -> some View {
        alert(request.wrappedValue?.title ?? "", isPresented: Binding(get: { request.wrappedValue != nil }, set: { if !$0 { request.wrappedValue = nil } }),
              presenting: request.wrappedValue) { asked in
            Button("Cancel", role: .cancel) {}
            Button(asked.action) {
                // After the alert has gone, so what it opens (a share sheet, the file exporter) can show.
                DispatchQueue.main.async { asked.run() }
            }
        } message: { asked in
            Text(asked.message)
        }
    }
}

/// The plain cover over the app while amounts are hidden and it isn't the one in front: what the
/// app switcher keeps, Control Center and a notification show over, and every window of an iPad's.
@MainActor enum AmountPrivacyCover {
    #if canImport(UIKit)
    private static var windows: [ObjectIdentifier: UIWindow] = [:]
    #endif

    /// Over every window of the app, above sheets and covers too.
    static func show() {
        #if canImport(UIKit)
        guard AmountPrivacy.shared.hidden else { return }
        for case let scene as UIWindowScene in UIApplication.shared.connectedScenes {
            let key = ObjectIdentifier(scene)
            if let window = windows[key] {
                window.isHidden = false
                continue
            }
            let window = UIWindow(windowScene: scene)
            window.windowLevel = .alert + 1
            let host = UIHostingController(rootView: AmountPrivacyCoverView())
            host.view.backgroundColor = .systemBackground
            window.rootViewController = host
            window.isHidden = false
            windows[key] = window
        }
        #endif
    }

    static func hide() {
        #if canImport(UIKit)
        for window in windows.values { window.isHidden = true }
        windows = windows.filter { $0.value.windowScene != nil }
        #endif
    }

    /// Whether it's up, for tests.
    static var showing: Bool {
        #if canImport(UIKit)
        windows.values.contains { !$0.isHidden }
        #else
        false
        #endif
    }
}

/// What the cover shows: the app's mark and nothing of the budget.
struct AmountPrivacyCoverView: View {
    var body: some View {
        ZStack {
            Color(.systemBackground).ignoresSafeArea()
            Image("Logo").resizable().scaledToFit().frame(width: 72, height: 72).accessibilityHidden(true)
        }
    }
}
