import SwiftUI

/// Where the messages over the tabs stand, and how much room they take. Each tab's screen says
/// where its foot begins (the tab bar, a selection's actions, the keyboard) and the messages stand
/// just above the highest; the add button rises over them while they show.
@MainActor @Observable
final class ToastFloor {
    static let shared = ToastFloor()

    private var feet: [UUID: CGFloat] = [:]
    /// The feet of a screen over the tabs, whose bar it hides.
    private var covers: [UUID: CGFloat] = [:]
    /// The top of the screen's foot, in the window; nil where no screen says (the welcome screen).
    var y: CGFloat? { covers.values.min() ?? feet.values.min() }
    /// The height of the messages showing, or 0.
    var stackHeight: CGFloat = 0

    fileprivate func report(_ id: UUID, _ y: CGFloat?, cover: Bool) {
        if cover { if covers[id] != y { covers[id] = y } } else if feet[id] != y { feet[id] = y }
    }
}

extension View {
    /// Tells the messages over the tabs where this screen's foot begins: they stand just above it. `cover`: the screen is over the tabs, and has the messages over itself.
    func toastFloor(cover: Bool = false) -> some View { modifier(ToastFloorReporter(cover: cover)) }
}

private struct ToastFloorReporter: ViewModifier {
    let cover: Bool
    @State private var id = UUID()

    func body(content: Content) -> some View {
        content
            .background {
                GeometryReader { proxy in
                    // The reader keeps to the screen's safe area, so its foot is where that ends: above
                    // the tab bar, a selection's actions or the keyboard.
                    let foot = proxy.frame(in: .global).maxY
                    Color.clear
                        .onAppear { ToastFloor.shared.report(id, foot, cover: cover) }
                        .onChange(of: foot) { _, foot in ToastFloor.shared.report(id, foot, cover: cover) }
                }
            }
            .onDisappear { ToastFloor.shared.report(id, nil, cover: cover) }
    }
}

/// The messages over the tabs: the newest in front, just above the tab bar, and up to two before
/// it tucked behind until a tap fans them out. Each goes by itself after a while; a swipe to the
/// side puts one away, a swipe down all of them.
struct ToastStack: View {
    @Environment(BudgetStore.self) private var store
    @Environment(\.fold) private var fold
    @Environment(\.accessibilityVoiceOverEnabled) private var voiceOver
    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    @State private var span = WindowSpan()
    /// The overlay's foot in the window, to measure the screen's foot from.
    @State private var bottom: CGFloat = 0
    @State private var heights: [UUID: CGFloat] = [:]
    @State private var fanned = false
    /// Counts touches while fanned out: they fold back once left alone for a while.
    @State private var touches = 0
    /// How far a swipe down has taken them all.
    @State private var lowered: CGFloat = 0
    @State private var said: Set<UUID> = []
    @State private var arrivals = 0

    private static let gap: CGFloat = 10
    private static let spacing: CGFloat = 8
    private static let peek: CGFloat = 9
    private static let guess: CGFloat = 50

    /// Fanned out: each shows in full above the newer ones. VoiceOver reads them that way.
    private var open: Bool { store.toasts.count > 1 && (fanned || voiceOver) }

    private func height(_ id: UUID) -> CGFloat { heights[id] ?? Self.guess }

    private var stackHeight: CGFloat {
        let toasts = store.toasts
        guard let front = toasts.last else { return 0 }
        if open { return toasts.reduce(CGFloat(0)) { $0 + height($1.id) } + Self.spacing * CGFloat(toasts.count - 1) }
        return height(front.id) + Self.peek * CGFloat(min(toasts.count - 1, 2))
    }

    private struct Motion: Equatable {
        var ids: [UUID]
        var open: Bool
        var heights: [UUID: CGFloat]
    }

    var body: some View {
        let toasts = store.toasts
        let hinge = WideLayout.hinge(across: span, fold: fold)
        // Just above the tab bar (or what stands in its place); clear of the home indicator where nothing does.
        let floor = ToastFloor.shared.y.map { max(bottom - $0, 0) + Self.gap } ?? 16
        let dock = fold.docksTabs && hinge != nil ? FoldDock.room : 0
        ZStack(alignment: .bottom) {
            ForEach(Array(toasts.enumerated()), id: \.element.id) { index, toast in
                card(toast, depth: toasts.count - 1 - index)
                    .zIndex(Double(index))
            }
        }
        .frame(height: stackHeight, alignment: .bottom)
        .frame(maxWidth: 600)
        .offset(y: lowered)
        .opacity(1 - min(max(lowered, 0) / 220, 0.8))
        .padding(.horizontal, 20)
        .padding(.bottom, floor + dock)
        // On a fold the messages keep to the start side, over the dock, clear of what's open on the other.
        .frame(width: hinge?.before)
        .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: hinge == nil ? .bottom : .bottomLeading)
        .background {
            GeometryReader { proxy in
                let foot = proxy.frame(in: .global).maxY
                Color.clear
                    .onAppear { bottom = foot }
                    .onChange(of: foot) { _, foot in bottom = foot }
            }
        }
        .measuringSpan($span)
        .animation(reduceMotion ? .easeInOut(duration: 0.2) : .spring(duration: 0.42, bounce: 0.2),
                   value: Motion(ids: toasts.map(\.id), open: open, heights: heights))
        .onChange(of: stackHeight, initial: true) { _, height in ToastFloor.shared.stackHeight = height }
        .onChange(of: toasts.map(\.id)) { _, ids in arrived(ids) }
        // Fanned out, they wait while in use and fold back once left alone.
        .task(id: Fan(open: fanned, touches: touches)) {
            guard fanned, (try? await Task.sleep(for: .seconds(6))) != nil else { return }
            fanned = false
        }
        .sensoryFeedback(.success, trigger: arrivals)
    }

    private struct Fan: Equatable { var open: Bool; var touches: Int }

    @ViewBuilder private func card(_ toast: Toast, depth: Int) -> some View {
        let toasts = store.toasts
        let tucked = !open && depth > 0
        let frontHeight = toasts.last.map { height($0.id) } ?? Self.guess
        // Fanned out each stands above the newer ones; tucked, a strip of each shows above the front.
        let rise = open
            ? toasts.suffix(depth).reduce(CGFloat(0)) { $0 + height($1.id) } + Self.spacing * CGFloat(depth)
            : Self.peek * CGFloat(min(depth, 2))
        ToastCard(toast: toast, tucked: tucked, tuckedHeight: frontHeight, front: depth == 0, paused: fanned && toasts.count > 1,
                  lowered: $lowered,
                  measured: { heights[toast.id] = $0 },
                  dismiss: { dismiss(toast.id) },
                  dismissAll: dismissAll,
                  tapped: {
                      touches += 1
                      if store.toasts.count > 1 { fanned.toggle() }
                  },
                  touched: { touches += 1 })
            .scaleEffect(tucked ? 1 - 0.05 * CGFloat(depth) : 1, anchor: .top)
            .offset(y: -rise)
            .transition(reduceMotion ? .opacity : .asymmetric(
                insertion: .offset(y: 28).combined(with: .scale(scale: 0.9, anchor: .bottom)).combined(with: .opacity),
                removal: .scale(scale: 0.92, anchor: .bottom).combined(with: .opacity)))
    }

    private func dismiss(_ id: UUID) {
        store.dismissToast(id)
        heights[id] = nil
        if store.toasts.count < 2 { fanned = false }
    }

    /// A swipe down puts them all away: they go on down out of sight, then leave.
    private func dismissAll() {
        let ids = Set(store.toasts.map(\.id))
        withAnimation(.easeIn(duration: 0.2)) {
            lowered = stackHeight + 80
        } completion: {
            var quietly = Transaction()
            quietly.disablesAnimations = true
            withTransaction(quietly) {
                store.toasts.removeAll { ids.contains($0.id) }
                heights = heights.filter { !ids.contains($0.key) }
                fanned = false
                lowered = 0
            }
        }
    }

    /// A new message: VoiceOver reads it out, with the button it offers, and the phone taps once.
    private func arrived(_ ids: [UUID]) {
        said.formIntersection(ids)
        heights = heights.filter { ids.contains($0.key) }
        guard let toast = store.toasts.last, !said.contains(toast.id) else { return }
        said.insert(toast.id)
        arrivals += 1
        let offer = toast.action?.label ?? (toast.undo ? String(localized: "Undo") : toast.offer?.label)
        // A figure in it is read as "Amount hidden" while amounts are hidden (AmountPrivacy).
        let message = AmountPrivacy.spoken(toast.message)
        AccessibilityNotification.Announcement(offer.map { String(localized: "\(message) \($0) available.") } ?? message).post()
    }
}

/// One message: its words, and Undo (or the action it offers in Undo's place) beside them, and
/// anything more it offers on a line below.
private struct ToastCard: View {
    let toast: Toast
    /// Behind the front one, showing only its edge at the front one's height.
    let tucked: Bool
    let tuckedHeight: CGFloat
    let front: Bool
    let paused: Bool
    @Binding var lowered: CGFloat
    var measured: (CGFloat) -> Void
    var dismiss: () -> Void
    var dismissAll: () -> Void
    var tapped: () -> Void
    var touched: () -> Void

    @Environment(BudgetStore.self) private var store
    @Environment(\.dynamicTypeSize) private var typeSize
    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    @State private var sideways: CGFloat = 0
    @State private var axis: Axis?
    /// Past the point where letting go puts it away: the phone ticks as it's crossed.
    @State private var past = false
    @State private var leaving = false
    @State private var left: Duration
    @State private var deadline: ContinuousClock.Instant?

    /// How far a swipe to the side or down must go to put messages away.
    private static let sideReach: CGFloat = 110
    private static let downReach: CGFloat = 44

    init(toast: Toast, tucked: Bool, tuckedHeight: CGFloat, front: Bool, paused: Bool, lowered: Binding<CGFloat>,
         measured: @escaping (CGFloat) -> Void, dismiss: @escaping () -> Void, dismissAll: @escaping () -> Void,
         tapped: @escaping () -> Void, touched: @escaping () -> Void) {
        self.toast = toast
        self.tucked = tucked
        self.tuckedHeight = tuckedHeight
        self.front = front
        self.paused = paused
        _lowered = lowered
        self.measured = measured
        self.dismiss = dismiss
        self.dismissAll = dismissAll
        self.tapped = tapped
        self.touched = touched
        // An offer (Add rule, Apply, the assistant) waits longest, as the desktop's does; one with
        // Undo long enough to reach it, and longer still for VoiceOver to get there.
        let offers = toast.action != nil || toast.offer != nil || toast.undo
        var seconds = toast.action != nil || toast.offer != nil ? 10 : toast.undo ? 8 : 4
        if UIAccessibility.isVoiceOverRunning && offers { seconds = 14 }
        #if DEBUG
        // `-toasts` keeps its sample messages up long enough to try them out.
        if ProcessInfo.processInfo.arguments.contains("-toasts") { seconds *= 6 }
        #endif
        _left = State(initialValue: .seconds(seconds))
    }

    private var running: Bool { !paused && axis == nil && !leaving }

    var body: some View {
        content
            .fixedSize(horizontal: false, vertical: true)
            .background {
                GeometryReader { proxy in
                    Color.clear
                        .onAppear { measured(proxy.size.height) }
                        .onChange(of: proxy.size.height) { _, height in measured(height) }
                }
            }
            .opacity(tucked ? 0 : 1)
            .allowsHitTesting(!tucked)
            .frame(maxWidth: .infinity)
            .frame(height: tucked ? tuckedHeight : nil, alignment: .top)
            .clipped()
            .toastGlass()
            .contentShape(RoundedRectangle(cornerRadius: ToastCard.radius, style: .continuous))
            .offset(x: sideways)
            .opacity(1 - min(abs(sideways) / 280, 0.85))
            .onTapGesture(perform: tapped)
            .toastSwipe(enabled: !tucked, changed: dragChanged, ended: dragEnded)
            .sensoryFeedback(.selection, trigger: past) { _, past in past }
            .accessibilityElement(children: .contain)
            .accessibilityAction(named: Text("Dismiss"), dismiss)
            .accessibilityHidden(tucked)
            .onChange(of: running, initial: true) { _, running in
                if running {
                    deadline = .now + left
                } else if let deadline {
                    left = max(deadline - .now, .zero)
                    self.deadline = nil
                }
            }
            // A message that comes to the front gets a moment to be read there.
            .onChange(of: front) { _, front in
                guard front else { return }
                if let deadline { self.deadline = max(deadline, ContinuousClock.now + .seconds(2.5)) } else { left = max(left, .seconds(2.5)) }
            }
            .task(id: deadline) {
                guard let deadline else { return }
                try? await Task.sleep(until: deadline, clock: .continuous)
                if !Task.isCancelled { dismiss() }
            }
    }

    static let radius: CGFloat = 26

    private var inline: (label: String, symbol: String?, run: () -> Void)? {
        if let action = toast.action { return (action.label, nil, action.run) }
        if toast.undo { return (String(localized: "Undo"), "arrow.uturn.backward", { [store] in store.undo() }) }
        return nil
    }

    @ViewBuilder private var content: some View {
        let inline = inline
        let stacked = typeSize.isAccessibilitySize
        VStack(alignment: .leading, spacing: 10) {
            if stacked {
                message
                if let inline { pill(inline.label, symbol: inline.symbol, wraps: false, run: inline.run) }
            } else {
                HStack(spacing: 12) {
                    message
                    if let inline { pill(inline.label, symbol: inline.symbol, wraps: false, run: inline.run) }
                }
            }
            // Something more the message offers, on a line of its own: its words are longer than
            // there's room for beside Undo.
            if let offer = toast.offer { pill(offer.label, symbol: nil, wraps: true, run: offer.run) }
        }
        .padding(.leading, 18)
        .padding(.trailing, inline != nil && !stacked ? 8 : 18)
        .padding(.top, inline != nil && !stacked ? 8 : 14)
        .padding(.bottom, (inline != nil || toast.offer != nil) ? 8 : 14)
        .frame(minHeight: 50)
    }

    private var message: some View {
        Text(amounts: toast.message)
            .font(.subheadline.weight(.medium))
            .foregroundStyle(Color.primary)
            .lineLimit(5)
            .frame(maxWidth: .infinity, alignment: .leading)
    }

    /// `wraps`: an offer on its own line may take two; Undo beside the words keeps to its size.
    private func pill(_ label: String, symbol: String?, wraps: Bool, run: @escaping () -> Void) -> some View {
        Button {
            leaving = true
            dismiss()
            run()
        } label: {
            HStack(spacing: 5) {
                if let symbol { Image(systemName: symbol).font(.footnote.weight(.bold)) }
                Text(label).lineLimit(2).multilineTextAlignment(.leading)
            }
            .font(.subheadline.weight(.semibold))
            .foregroundStyle(Color.urAccent)
            .padding(.horizontal, 14)
            .padding(.vertical, 7)
            .frame(minHeight: 34)
            .background(Color.urAccent.opacity(0.15), in: Capsule())
            .contentShape(Capsule())
        }
        .buttonStyle(ToastPillStyle())
        .fixedSize(horizontal: !wraps, vertical: true)
    }

    private func dragChanged(_ moved: CGSize) {
        if axis == nil {
            // Which way it goes is told by its first few points, not by where it starts.
            guard max(abs(moved.width), abs(moved.height)) > 3 else { return }
            axis = abs(moved.width) > abs(moved.height) ? .horizontal : .vertical
        }
        touched()
        if axis == .horizontal {
            sideways = moved.width
            past = abs(moved.width) > Self.sideReach
        } else {
            // Down follows the finger; up gives a little and no more.
            lowered = moved.height > 0 ? moved.height : -12 * log1p(-moved.height / 24)
            past = moved.height > Self.downReach
        }
    }

    /// `flung`: where the swipe would come to rest at the speed it was let go.
    private func dragEnded(_ moved: CGSize, _ flung: CGSize) {
        defer { axis = nil; past = false }
        if axis == .horizontal {
            if abs(moved.width) > Self.sideReach || abs(flung.width) > 240 {
                let side: CGFloat = moved.width + flung.width < 0 ? -1 : 1
                leaving = true
                withAnimation(reduceMotion ? .easeOut(duration: 0.15) : .easeOut(duration: 0.22)) {
                    sideways = side * 520
                } completion: { dismiss() }
            } else {
                withAnimation(.spring(duration: 0.35, bounce: 0.3)) { sideways = 0 }
            }
        } else if axis == .vertical, moved.height > Self.downReach || flung.height > 140 {
            dismissAll()
        } else {
            withAnimation(.spring(duration: 0.35, bounce: 0.3)) { lowered = 0 }
        }
    }
}

extension View {
    /// A message's swipe. The messages are drawn over the tabs' own views, where a SwiftUI drag
    /// loses a swipe to the list under it (its rows' swipe actions, its scrolling); from iOS 18 a
    /// pan of UIKit's has the list wait for it.
    @ViewBuilder fileprivate func toastSwipe(enabled: Bool, changed: @escaping (CGSize) -> Void,
                                             ended: @escaping (_ moved: CGSize, _ flung: CGSize) -> Void) -> some View {
        if #available(iOS 18.0, *) {
            gesture(ToastPan(enabled: enabled, changed: changed, ended: ended))
        } else {
            gesture(DragGesture(minimumDistance: 8)
                .onChanged { changed($0.translation) }
                .onEnded { ended($0.translation, $0.predictedEndTranslation) },
                including: enabled ? .all : .subviews)
        }
    }
}

@available(iOS 18.0, *)
private struct ToastPan: UIGestureRecognizerRepresentable {
    var enabled: Bool
    var changed: (CGSize) -> Void
    var ended: (_ moved: CGSize, _ flung: CGSize) -> Void

    final class Coordinator: NSObject, UIGestureRecognizerDelegate {
        /// SwiftUI hands it only touches that start on its message; a tucked one takes none.
        var enabled = true

        func gestureRecognizer(_ recognizer: UIGestureRecognizer, shouldReceive touch: UITouch) -> Bool { enabled }

        // A touch that starts on a message is the message's until it's clearly not a swipe: what's
        // under it (and the message's own buttons) wait for that.
        func gestureRecognizer(_ recognizer: UIGestureRecognizer, shouldBeRequiredToFailBy other: UIGestureRecognizer) -> Bool {
            true
        }
    }

    func makeCoordinator(converter: CoordinateSpaceConverter) -> Coordinator { Coordinator() }

    func makeUIGestureRecognizer(context: Context) -> UIPanGestureRecognizer {
        let pan = UIPanGestureRecognizer()
        pan.delegate = context.coordinator
        return pan
    }

    func updateUIGestureRecognizer(_ pan: UIPanGestureRecognizer, context: Context) {
        context.coordinator.enabled = enabled
    }

    func handleUIGestureRecognizerAction(_ pan: UIPanGestureRecognizer, context: Context) {
        let moved = pan.translation(in: nil), speed = pan.velocity(in: nil)
        let size = CGSize(width: moved.x, height: moved.y)
        switch pan.state {
        case .began, .changed:
            changed(size)
        case .ended, .cancelled:
            // Where it would come to rest, about as SwiftUI's drag reckons it.
            ended(size, CGSize(width: moved.x + speed.x * 0.25, height: moved.y + speed.y * 0.25))
        default:
            break
        }
    }
}

/// A message's button gives a little under the finger.
private struct ToastPillStyle: ButtonStyle {
    func makeBody(configuration: Configuration) -> some View {
        configuration.label
            .scaleEffect(configuration.isPressed ? 0.94 : 1)
            .opacity(configuration.isPressed ? 0.75 : 1)
            .animation(.snappy(duration: 0.16), value: configuration.isPressed)
    }
}

extension View {
    /// Liquid Glass on iOS 26, clear enough for the page to show through as the tab bar's does;
    /// a thin frosted card before it.
    @ViewBuilder fileprivate func toastGlass() -> some View {
        let shape = RoundedRectangle(cornerRadius: ToastCard.radius, style: .continuous)
        if #available(iOS 26.0, *) {
            glassEffect(.regular.interactive(), in: shape)
        } else {
            background(.thinMaterial, in: shape)
                .overlay { shape.strokeBorder(Color.primary.opacity(0.08), lineWidth: 0.5) }
                .shadow(color: .black.opacity(0.14), radius: 16, y: 6)
        }
    }
}

/// "Couldn't complete that", over whatever is in front. An alert of the tabs' own can't show while
/// a sheet is up, and most saves are made from one: a refused change (someone else's budget,
/// shared for viewing) then did nothing and said nothing.
struct ErrorAlert: UIViewRepresentable {
    var message: String?
    var dismissed: () -> Void

    func makeUIView(context: Context) -> Presenter { Presenter() }
    func updateUIView(_ view: Presenter, context: Context) {
        view.dismissed = dismissed
        view.message = message
    }

    @MainActor final class Presenter: UIView {
        var dismissed: () -> Void = {}
        var message: String? { didSet { if message != oldValue { show() } } }
        private weak var alert: UIAlertController?

        override func didMoveToWindow() {
            super.didMoveToWindow()
            show()
        }

        private func show() {
            guard let message else { alert?.dismiss(animated: true); alert = nil; return }
            if let alert, alert.presentingViewController != nil { alert.message = message; return }
            guard let front = Self.front(of: window?.rootViewController) else { return }
            // A sheet on its way in or out takes no alert: once it's over, whatever is in front does.
            if front.isBeingPresented || front.isBeingDismissed || front.transitionCoordinator != nil {
                DispatchQueue.main.asyncAfter(deadline: .now() + 0.2) { [weak self] in self?.show() }
                return
            }
            let alert = UIAlertController(title: String(localized: "Couldn’t complete that"), message: message, preferredStyle: .alert)
            alert.addAction(UIAlertAction(title: String(localized: "OK"), style: .cancel) { [weak self] _ in
                self?.alert = nil
                self?.dismissed()
            })
            self.alert = alert
            front.present(alert, animated: true)
        }

        static func front(of root: UIViewController?) -> UIViewController? {
            var front = root
            while let next = front?.presentedViewController { front = next }
            return front
        }
    }
}
