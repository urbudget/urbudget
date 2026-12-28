import SwiftUI

/// The tip a budget is at, as a card at the top of Budget: what it says, its button (and the
/// welcome's quieter second way on), and a close. Any of them marks it seen.
struct GuideTipCard: View {
    var tip: GuideTip
    /// The tip's sentence, its amounts (in bold) and months filled in (`Guide.phrase`).
    var text: AttributedString
    var act: (GuideTip.Action) -> Void
    var hide: () -> Void

    var body: some View {
        VStack(alignment: .leading, spacing: 6) {
            HStack(alignment: .firstTextBaseline, spacing: 8) {
                Image(systemName: "lightbulb.fill").foregroundStyle(Color.urAccent).font(.subheadline)
                    .accessibilityHidden(true)
                Text(tip.title).font(.headline).fixedSize(horizontal: false, vertical: true)
                    .frame(maxWidth: .infinity, alignment: .leading)
                    .accessibilityAddTraits(.isHeader)
                Button(action: hide) {
                    Image(systemName: "xmark").font(.footnote.weight(.bold)).foregroundStyle(Color.secondary).frame(width: 28, height: 28)
                }
                .buttonStyle(.borderless)
                .accessibilityLabel("Hide tip")
            }
            Text(amounts: text).font(.subheadline).foregroundStyle(Color.secondary).fixedSize(horizontal: false, vertical: true)
            HStack(spacing: 16) {
                Button(tip.action.label) { act(tip.action) }
                    .buttonStyle(.borderedProminent).controlSize(.small)
                if let other = tip.other {
                    Button(other.label) { act(other) }
                        .font(.subheadline.weight(.semibold)).buttonStyle(.borderless)
                }
            }
        }
        .guideCard()
    }
}

extension View {
    /// The look the cards at the top of Budget share (a tip, setting up, the first month, practice):
    /// a tint across the page, close-set, as the categories under them are what the page is for.
    func guideCard(_ fill: Color = .urAccent.opacity(0.08)) -> some View {
        padding(.horizontal, 16)
            .padding(.vertical, 12)
            .frame(maxWidth: .infinity, alignment: .leading)
            .background(fill, in: RoundedRectangle(cornerRadius: 18, style: .continuous))
    }
}

/// The tour over everything, the tabs and their bar included: the page dimmed but for a rounded
/// gap around the stop's control, and a bubble beside it with what it is, how far along the tour
/// is, Next (Done at the last) and a close. The tabs measure the window here for the tour to know
/// what's on screen.
struct GuideTourLayer: View {
    var body: some View {
        let tour = GuideTour.shared
        GeometryReader { _ in
            Color.clear
                .onGeometryChange(for: CGRect.self) { $0.frame(in: .global) } action: { tour.visible = $0 }
                .allowsHitTesting(false)
                .accessibilityHidden(true)
        }
        .overlay {
            if let stop = tour.current, let frame = tour.frames[stop] {
                GuideTourOverlay(text: tour.text(stop), target: frame, step: tour.step, total: tour.stops.count,
                                 next: { tour.next() }, close: { tour.end() })
                    .ignoresSafeArea()
                    .transition(.opacity)
            }
        }
        .animation(.easeInOut(duration: 0.2), value: tour.running)
    }
}

private struct GuideTourOverlay: View {
    /// What the bubble says at this stop.
    var text: String
    /// The control, in window coordinates.
    var target: CGRect
    var step: Int
    var total: Int
    /// On to the next stop, or the end after the last.
    var next: () -> Void
    var close: () -> Void
    /// Room around the control inside the gap: a form's row is its field and the row's margins.
    var margin = CGSize(width: 6, height: 6)
    @Environment(\.layoutDirection) private var direction
    @AccessibilityFocusState private var focused: Bool

    /// Room between the gap and the bubble, where its pointer is.
    private let gap: CGFloat = 14

    var body: some View {
        GeometryReader { proxy in
            let origin = proxy.frame(in: .global).origin
            let size = proxy.size
            let hole = target.offsetBy(dx: -origin.x, dy: -origin.y).insetBy(dx: -margin.width, dy: -margin.height)
            let width = min(size.width - 32, 380)
            let left = min(max(hole.midX - width / 2, 16), size.width - 16 - width)
            let below = size.height - hole.maxY >= hole.minY
            let radius = min(14, hole.height / 2)
            ZStack(alignment: .topLeading) {
                // Taps anywhere but the bubble do nothing: the tour is closed with its own buttons.
                GuideDim(hole: hole, radius: radius)
                    .fill(Color.black.opacity(0.55), style: FillStyle(eoFill: true))
                    .contentShape(Rectangle())
                    .onTapGesture {}
                    .accessibilityHidden(true)
                RoundedRectangle(cornerRadius: radius, style: .continuous)
                    .stroke(Color.white.opacity(0.9), lineWidth: 2)
                    .frame(width: hole.width, height: hole.height)
                    .offset(x: hole.minX, y: hole.minY)
                    .allowsHitTesting(false)
                    .accessibilityHidden(true)
                GuidePointer(up: below)
                    .fill(Color.guideBubble)
                    .frame(width: 22, height: gap - 3)
                    .offset(x: min(max(hole.midX, left + 24), left + width - 24) - 11,
                            y: below ? hole.maxY + 3 : hole.minY - gap)
                    .accessibilityHidden(true)
                VStack(spacing: 0) {
                    if below {
                        Color.clear.frame(height: hole.maxY + gap)
                        bubble
                        Spacer(minLength: 0)
                    } else {
                        Spacer(minLength: 0)
                        bubble
                        Color.clear.frame(height: max(0, size.height - hole.minY + gap))
                    }
                }
                .frame(width: width)
                .offset(x: left)
            }
            .frame(width: size.width, height: size.height, alignment: .topLeading)
        }
        // Laid out in the window's own coordinates, which the controls' frames are in; the bubble
        // reads in the app's direction.
        .environment(\.layoutDirection, .leftToRight)
        .animation(.snappy(duration: 0.3), value: step)
        .animation(.snappy(duration: 0.3), value: target)
        // VoiceOver keeps to the bubble while the tour runs, and reads each stop as it comes.
        .accessibilityElement(children: .contain)
        .accessibilityAddTraits(.isModal)
        .onAppear { focused = true }
        .onChange(of: step) {
            focused = false
            Task {
                try? await Task.sleep(for: .milliseconds(350))
                focused = true
            }
        }
    }

    private var bubble: some View {
        let last = step + 1 >= total
        return VStack(alignment: .leading, spacing: 10) {
            HStack {
                Text("\(step + 1) of \(total)").font(.footnote.weight(.semibold)).foregroundStyle(Color.urAccent)
                Spacer()
                Button { withAnimation { close() } } label: {
                    Image(systemName: "xmark").font(.footnote.weight(.bold)).foregroundStyle(Color.secondary).frame(width: 28, height: 28)
                }
                .buttonStyle(.borderless)
                .accessibilityLabel("Close")
                .keyboardShortcut(.cancelAction)
            }
            Text(text).font(.subheadline).foregroundStyle(Color.primary).fixedSize(horizontal: false, vertical: true)
                .accessibilityFocused($focused)
            HStack {
                Spacer()
                Button { withAnimation(.snappy) { next() } } label: {
                    Text(last ? String(localized: "Done") : String(localized: "Next")).fontWeight(.semibold).padding(.horizontal, 8)
                }
                .buttonStyle(.borderedProminent)
                .buttonBorderShape(.capsule)
                .controlSize(.small)
                .keyboardShortcut(.defaultAction)
            }
        }
        .padding(14)
        // A step up from the cards under the dimming, with a hairline edge: in dark mode the
        // dimmed page and a card's colour are nearly the same, and a shadow doesn't show.
        .background(Color.guideBubble, in: RoundedRectangle(cornerRadius: 16, style: .continuous))
        .overlay { RoundedRectangle(cornerRadius: 16, style: .continuous).strokeBorder(Color.guideBubbleEdge, lineWidth: 1) }
        .shadow(color: .black.opacity(0.25), radius: 16, y: 6)
        .environment(\.layoutDirection, direction)
        .accessibilityElement(children: .contain)
    }
}

extension View {
    /// Starts `page`'s tour when one is asked for (from its help, a lesson or Help), once whatever
    /// asked has gone and the page is laid out: the stops are the engine's for the page, as on
    /// desktop and Android. `prepare` gets the page ready first (its list at the top).
    func startsGuideTour(_ page: String, prepare: @escaping () -> Void = {}) -> some View {
        modifier(GuideTourStarter(page: page, prepare: prepare))
    }
}

private struct GuideTourStarter: ViewModifier {
    var page: String
    var prepare: () -> Void

    func body(content: Content) -> some View {
        content.onChange(of: GuideTour.shared.request, initial: true) { _, request in
            guard request != nil, GuideTour.shared.page == page else { return }
            prepare()
            Task { await start() }
        }
    }

    @MainActor private func start() async {
        try? await Task.sleep(for: .milliseconds(450))
        let learn = await Task.detached(priority: .userInitiated) { Guide.learn() }.value
        let stops = learn?.stops(page) ?? []
        var texts: [GuideStop: String] = [:]
        for stop in stops { texts[stop.stop] = stop.text }
        withAnimation(.easeInOut(duration: 0.2)) { GuideTour.shared.begin(stops.map(\.stop), texts: texts) }
    }
}

/// The page's dimming with a rounded gap: filled even-odd, so the gap shows the control.
private struct GuideDim: Shape {
    var hole: CGRect
    var radius: CGFloat

    var animatableData: AnimatablePair<AnimatablePair<CGFloat, CGFloat>, AnimatablePair<CGFloat, CGFloat>> {
        get { AnimatablePair(AnimatablePair(hole.minX, hole.minY), AnimatablePair(hole.width, hole.height)) }
        set { hole = CGRect(x: newValue.first.first, y: newValue.first.second, width: newValue.second.first, height: newValue.second.second) }
    }

    func path(in rect: CGRect) -> Path {
        var path = Path(rect)
        path.addRoundedRect(in: hole, cornerSize: CGSize(width: min(radius, hole.height / 2), height: min(radius, hole.height / 2)), style: .continuous)
        return path
    }
}

/// The bubble's point toward the control: up when the bubble is under it.
private struct GuidePointer: Shape {
    var up: Bool

    func path(in rect: CGRect) -> Path {
        var path = Path()
        if up {
            path.move(to: CGPoint(x: rect.midX, y: rect.minY))
            path.addLine(to: CGPoint(x: rect.maxX, y: rect.maxY))
            path.addLine(to: CGPoint(x: rect.minX, y: rect.maxY))
        } else {
            path.move(to: CGPoint(x: rect.minX, y: rect.minY))
            path.addLine(to: CGPoint(x: rect.maxX, y: rect.minY))
            path.addLine(to: CGPoint(x: rect.midX, y: rect.maxY))
        }
        path.closeSubpath()
        return path
    }
}

// MARK: The forms' tours

/// A form's tour: what each of its fields is for, one at a time, from the form's ? or by itself
/// the first time the guide opens the form (`Guide.formTourStartsItself`). The words are the
/// engine's (guide/content.rs `forms`); the stops are the ones the form shows as it stands, in
/// its order. Forms are sheets, over the page tours' layer, so the form owns its tour, hands it
/// down to its fields (`guideField`) and draws it over itself (`GuideFormTourLayer`).
@MainActor @Observable
final class GuideFormTour {
    /// "transaction", "account" or "target", as the engine names the form.
    let form: String
    @ObservationIgnored private let defaults: UserDefaults
    /// Where each field is in the window, by "field" or "field#part" for a field of several rows.
    private(set) var frames: [String: CGRect] = [:]
    @ObservationIgnored private var owners: [String: UUID] = [:]
    /// The stops of the tour running, by the engine's ids; empty when none is.
    private(set) var stops: [String] = []
    private(set) var texts: [String: String] = [:]
    private(set) var step = 0
    /// Asked for, and waiting for the form to settle: the keypad and keyboard away, the sheet up.
    private(set) var starting = false
    /// Where the gap was at the stop before, kept while the next field scrolls into view.
    private var held: CGRect?
    @ObservationIgnored private var waiting: Task<Void, Never>?

    init(_ form: String, defaults: UserDefaults = .standard) {
        self.form = form
        self.defaults = defaults
    }

    static func scrollID(_ field: String) -> String { "guide.form.\(field)" }

    var current: String? { stops.indices.contains(step) ? stops[step] : nil }
    var running: Bool { current != nil }
    /// Starting or running: the form keeps its keypad and keyboard put away meanwhile.
    var active: Bool { starting || running }
    /// The field the stop running points at.
    var field: String? { current.map { Guide.formField(form, $0) } }
    var text: String { current.flatMap { texts[$0] } ?? "" }

    /// Where the gap goes: around the field, as wide as the form's rows, or where it was while the
    /// field comes into view.
    var target: CGRect? {
        guard let field else { return nil }
        return Guide.fieldFrame(frames, field).map { Guide.acrossRows($0, frames) } ?? held
    }

    /// Starts the tour once the form has settled: the stops `order` gives then (the form's, as it
    /// stands) that the engine has words for. The keyboard goes at once.
    func start(after delay: Duration = .milliseconds(350), order: @escaping @MainActor () -> [String]) {
        guard !active else { return }
        Self.hideKeyboard()
        starting = true
        waiting = Task {
            try? await Task.sleep(for: delay)
            let learn = await Task.detached(priority: .userInitiated) { Guide.learn() }.value
            guard !Task.isCancelled else { return }
            begin(learn?.formStops(form, order: order()) ?? [])
        }
    }

    /// Runs these stops from the first, and marks the form's tour seen: it doesn't start by
    /// itself again. With none, there's no tour.
    func begin(_ stops: [(id: String, text: String)]) {
        starting = false
        waiting = nil
        guard !stops.isEmpty else { return end() }
        Guide.mark(form, in: Guide.formsKey, defaults: defaults)
        held = nil
        var texts: [String: String] = [:]
        for stop in stops { texts[stop.id] = stop.text }
        self.texts = texts
        withAnimation(.easeInOut(duration: 0.2)) {
            self.stops = stops.map(\.id)
            step = min(Guide.formTourLaunchStep ?? 0, stops.count - 1)
        }
    }

    func next() {
        held = target
        if step + 1 < stops.count { step += 1 } else { end() }
    }

    func end() {
        waiting?.cancel()
        waiting = nil
        starting = false
        stops = []
        step = 0
        held = nil
    }

    func place(_ key: String, _ frame: CGRect, owner: UUID) {
        owners[key] = owner
        if frames[key] != frame { frames[key] = frame }
    }

    func remove(_ key: String, owner: UUID) {
        guard owners[key] == owner else { return }
        owners[key] = nil
        frames[key] = nil
    }

    /// Puts away whatever keyboard is up (a name or note being typed).
    static func hideKeyboard() {
        #if canImport(UIKit)
        UIApplication.shared.sendAction(#selector(UIResponder.resignFirstResponder), to: nil, from: nil, for: nil)
        #endif
    }
}

/// A form's tour drawn over the form, its bar included, inside its sheet: the page tours' dimming
/// with a gap around the field, and their bubble.
struct GuideFormTourLayer: View {
    var tour: GuideFormTour

    var body: some View {
        Group {
            if let target = tour.target {
                GuideTourOverlay(text: tour.text, target: target, step: tour.step, total: tour.stops.count,
                                 next: { tour.next() }, close: { tour.end() }, margin: CGSize(width: 6, height: 14))
                    .ignoresSafeArea()
                    .transition(.opacity)
            }
        }
        .animation(.easeInOut(duration: 0.2), value: tour.running)
    }
}

/// The ? in a form's bar: the form's tour, from its first stop.
struct GuideFormHelpButton: View {
    var action: () -> Void

    var body: some View {
        Button(action: action) { Image(systemName: "questionmark.circle") }
            .accessibilityLabel("Help with this form")
    }
}

extension View {
    /// Marks this row as a field of its form's tour, or as one part of a field of several rows
    /// (the parts' frames together are the field's), and where the form scrolls to for it. With
    /// no field, it's left as it is.
    @ViewBuilder func guideField(_ field: String?, part: Int? = nil, scrollsHere: Bool = true) -> some View {
        if let field {
            // The row's width, not just its label's (a button's), is the field's.
            let marked = frame(maxWidth: .infinity, alignment: .leading)
                .background { GuideFieldMark(key: part.map { "\(field)#\($0)" } ?? field) }
            if scrollsHere { marked.id(GuideFormTour.scrollID(field)) } else { marked }
        } else {
            self
        }
    }

    /// Scrolls the form to the field its tour is at, from inside the form's `ScrollViewReader`.
    func scrollsToGuideField(_ proxy: ScrollViewProxy) -> some View {
        modifier(GuideFieldScroller(proxy: proxy))
    }
}

/// Reports where a field is, in window coordinates, to the tour of the form it's in.
private struct GuideFieldMark: View {
    var key: String
    @Environment(GuideFormTour.self) private var tour: GuideFormTour?
    @State private var owner = UUID()

    var body: some View {
        GeometryReader { proxy in
            let frame = proxy.frame(in: .global)
            Color.clear
                .onAppear { tour?.place(key, frame, owner: owner) }
                .onChange(of: frame) { _, frame in tour?.place(key, frame, owner: owner) }
                .onDisappear { tour?.remove(key, owner: owner) }
        }
        .allowsHitTesting(false)
        .accessibilityHidden(true)
    }
}

private struct GuideFieldScroller: ViewModifier {
    var proxy: ScrollViewProxy
    @Environment(GuideFormTour.self) private var tour: GuideFormTour?
    /// The tour's first field: the form goes back to it once the tour ends.
    @State private var first: String?

    func body(content: Content) -> some View {
        content.onChange(of: tour?.field) { last, field in
            guard let field, let tour else {
                if let first { withAnimation(.snappy(duration: 0.35)) { proxy.scrollTo(GuideFormTour.scrollID(first), anchor: .top) } }
                first = nil
                return
            }
            if last == nil { first = field }
            withAnimation(.snappy(duration: 0.35)) { proxy.scrollTo(GuideFormTour.scrollID(field), anchor: .center) }
            // A field that never comes into view isn't in the form as it stands: on past it.
            let step = tour.step
            Task {
                try? await Task.sleep(for: .seconds(1))
                if tour.step == step, tour.field == field, Guide.fieldFrame(tour.frames, field) == nil { tour.next() }
            }
        }
    }
}

extension Color {
    /// A tour's bubble: the cards' white in light; in dark, a step lighter than any card, so it
    /// stands out from the dimmed page.
    static let guideBubble = Color(light: 0xFFFFFF, dark: 0x2B3045)
    /// Its edge: none to speak of in light, a faint line in dark.
    static let guideBubbleEdge = Color(light: 0xFFFFFF, dark: 0x3A4058)
}
