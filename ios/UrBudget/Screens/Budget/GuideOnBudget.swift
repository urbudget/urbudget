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
        VStack(alignment: .leading, spacing: 10) {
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
            Text(text).font(.subheadline).foregroundStyle(Color.secondary).fixedSize(horizontal: false, vertical: true)
            HStack(spacing: 16) {
                Button(tip.action.label) { act(tip.action) }
                    .buttonStyle(.borderedProminent).controlSize(.small)
                if let other = tip.other {
                    Button(other.label) { act(other) }
                        .font(.subheadline.weight(.semibold)).buttonStyle(.borderless)
                }
            }
        }
        .padding(16)
        .frame(maxWidth: .infinity, alignment: .leading)
        .background(Color.urAccent.opacity(0.08), in: RoundedRectangle(cornerRadius: 18, style: .continuous))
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
                GuideTourOverlay(text: tour.text(stop), target: frame, step: tour.step, total: tour.stops.count)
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
    @Environment(\.layoutDirection) private var direction
    @AccessibilityFocusState private var focused: Bool

    /// Room between the gap and the bubble, where its pointer is.
    private let gap: CGFloat = 14

    var body: some View {
        GeometryReader { proxy in
            let origin = proxy.frame(in: .global).origin
            let size = proxy.size
            let hole = target.offsetBy(dx: -origin.x, dy: -origin.y).insetBy(dx: -6, dy: -6)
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
                    .fill(Color.cardBackground)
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
                Button { withAnimation { GuideTour.shared.end() } } label: {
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
                Button { withAnimation(.snappy) { GuideTour.shared.next() } } label: {
                    Text(last ? String(localized: "Done") : String(localized: "Next")).fontWeight(.semibold).padding(.horizontal, 8)
                }
                .buttonStyle(.borderedProminent)
                .buttonBorderShape(.capsule)
                .controlSize(.small)
                .keyboardShortcut(.defaultAction)
            }
        }
        .padding(14)
        .background(Color.cardBackground, in: RoundedRectangle(cornerRadius: 16, style: .continuous))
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
