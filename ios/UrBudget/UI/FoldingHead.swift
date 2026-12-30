import SwiftUI

// What stands over a page and folds small as the page scrolls (Plan ahead's sentence and bars). The
// page's lists start with room for all of it, so it follows the finger by itself: their rows go up,
// and it gives way as much, until it's as small as it gets and they go on under it.

/// How far a page's head has folded. Lists tell it (`FoldingPage`); its parts say what folding them saves.
@MainActor @Observable
final class FoldingHead: NSObject {
    enum Part: Hashable { case room, title, rest, caption, bars }

    /// How large its title is once it's folded, beside its usual size.
    static let title: CGFloat = 0.78
    /// How tall its bars are then, without their figures.
    static let bars: CGFloat = 34

    /// What folding it saves, how much of that is gone, and how tall it is with all of it gone.
    private(set) var saves: CGFloat = 0
    private(set) var folded: CGFloat = 0
    private(set) var least: CGFloat = 0
    /// Rows have gone up under it.
    private(set) var over = false

    var amount: CGFloat { saves > 0 ? min(1, folded / saves) : 0 }
    /// It knows its height, so the page can take its place under it.
    var ready: Bool { least > 0 }

    @ObservationIgnored private var tall: CGFloat = 0
    private var heights: [Part: CGFloat] = [:]
    @ObservationIgnored private var pages: [String: Page] = [:]
    @ObservationIgnored private var front: String?
    @ObservationIgnored private var movedAt: CFTimeInterval = 0
    @ObservationIgnored private var resting: Task<Void, Never>?

    /// A page's list. One just made takes the head as it finds it, rather than opening it.
    private final class Page {
        weak var list: UIScrollView?
        var fresh = true
        var watches: [NSKeyValueObservation] = []
        init(_ list: UIScrollView) { self.list = list }

        /// How far it's scrolled, and how far it can be.
        var offset: CGFloat {
            get { list.map { $0.contentOffset.y + $0.adjustedContentInset.top } ?? 0 }
            set { if let list, abs(offset - newValue) > 0.5 { list.setContentOffset(CGPoint(x: list.contentOffset.x, y: newValue - list.adjustedContentInset.top), animated: false) } }
        }
        var most: CGFloat { list.map { max(0, $0.contentSize.height + $0.adjustedContentInset.top + $0.adjustedContentInset.bottom - $0.bounds.height) } ?? 0 }
        var laidOut: Bool { list.map { $0.contentSize.height > 1 && $0.bounds.height > 1 } == true }
    }

    // MARK: Its height

    /// The sentence at its full height: at least the usual one's, so what's under it stays put from month to month.
    var sentence: CGFloat? {
        guard let title = heights[.title], let rest = heights[.rest] else { return nil }
        return max(heights[.room] ?? 0, title + 4 + rest)
    }
    func height(_ part: Part) -> CGFloat? { heights[part] }

    func measured(_ part: Part, _ height: CGFloat) {
        guard abs((heights[part] ?? -1) - height) > 0.25 else { return }
        heights[part] = height
        let sentence = sentence.map { $0 - (heights[.title] ?? 0) * Self.title } ?? 0
        let now = sentence + (heights[.caption] ?? 0) + (heights[.bars].map { $0 - Self.bars } ?? 0)
        guard abs(now - saves) > 0.25 else { return }
        let was = saves, amount = amount
        // Its lists get as much more room: each keeps its place under it.
        let kept = pages.mapValues { $0.offset }
        saves = now
        folded = amount * now
        Task { @MainActor in
            place()
            guard was > 0 else { return }
            for (id, page) in pages { if let offset = kept[id] { page.offset = min(offset >= was ? offset - was + now : amount * now, page.most) } }
        }
    }

    func stands(_ height: CGFloat) {
        tall = height
        if ready { place() }
    }

    /// Where the page starts, from how tall it is as it stands: taken only at either end, where nothing's on the move.
    private func place() {
        guard saves > 0, tall > 0, folded == 0 || folded == saves else { return }
        let now = tall - (saves - folded)
        if abs(now - least) > 0.5 { least = now }
    }

    // MARK: Its pages

    /// `page` is the one in front: the head stands as that one has it.
    func show(_ page: String) {
        front = page
        guard let page = pages[page], !page.fresh else { return }
        settle(as: page)
    }

    func put(_ id: String, _ list: UIScrollView) {
        if front == nil { front = id }
        guard pages[id]?.list !== list else { return }
        let page = Page(list)
        pages[id] = page
        page.watches = [
            list.observe(\.contentOffset) { [weak self, weak page] _, _ in MainActor.assumeIsolated { if let page { self?.moved(id, page) } } },
            list.observe(\.contentSize) { [weak self, weak page] _, _ in MainActor.assumeIsolated { if let page { self?.sized(id, page) } } },
        ]
        list.panGestureRecognizer.addTarget(self, action: #selector(panned(_:)))
        sized(id, page)
    }

    private func sized(_ id: String, _ page: Page) {
        guard page.fresh, page.laidOut else { return }
        // Once this pass of layout is over.
        Task { @MainActor in
            guard page.fresh, pages[id] === page else { return }
            page.offset = min(folded, page.most)
            page.fresh = false
            if id == front { settle(as: page) }
        }
    }

    private func moved(_ id: String, _ page: Page) {
        guard id == front, !page.fresh else { return }
        let now = min(max(0, page.offset), saves), under = page.offset > saves + 1
        if now != folded { folded = now }
        if under != over { over = under }
        movedAt = CACurrentMediaTime()
        if resting == nil {
            resting = Task { @MainActor [weak self] in
                while let self, CACurrentMediaTime() - movedAt < 0.1 || busy { try? await Task.sleep(for: .milliseconds(50)) }
                self?.resting = nil
                self?.rested()
            }
        }
    }

    private var busy: Bool { front.flatMap { pages[$0]?.list }.map { $0.isTracking || $0.isDecelerating } ?? false }

    /// The page in front has come to rest: the ones beside it take the head as it stands now, and a head left part of the way goes on to the nearer end.
    private func rested() {
        pages = pages.filter { $0.value.list?.window != nil || $0.key == front }
        if let front, let page = pages[front] { finish(page, at: page.offset) }
        for (id, page) in pages where id != front && !page.fresh {
            if folded < saves { page.offset = min(folded, page.most) } else if page.offset < saves { page.offset = min(saves, page.most) }
        }
    }

    /// Stands as `page` has it: a short page has no use for the room, and opens it.
    private func settle(as page: Page) {
        let now = min(max(0, page.offset), saves)
        over = page.offset > saves + 1
        if abs(now - folded) > 0.5 { withAnimation(.snappy(duration: 0.28)) { folded = now } }
    }

    /// Goes on to the nearer end from between them.
    private func finish(_ page: Page, at end: CGFloat) {
        guard let list = page.list, end > 0.5, end < saves - 0.5, page.most > saves - 0.5 || end < page.most - 0.5 else { return }
        let to = end > saves / 2 ? min(saves, page.most) : 0
        list.setContentOffset(CGPoint(x: list.contentOffset.x, y: to - list.adjustedContentInset.top), animated: true)
    }

    /// A finger let go: where the page would coast to between the ends, it goes to one of them instead.
    @objc private func panned(_ pan: UIPanGestureRecognizer) {
        guard pan.state == .ended, let list = pan.view as? UIScrollView, let front, let page = pages[front], page.list === list else { return }
        let end = page.offset - pan.velocity(in: list).y * 0.499
        Task { @MainActor in finish(page, at: end) }
    }

    // MARK: A finger on the head itself

    @ObservationIgnored private var pulled: CGFloat?

    /// Moves the page as a finger going up or down the head would move it on the page.
    func pull(_ by: CGFloat) {
        guard let front, let page = pages[front] else { return }
        let from = pulled ?? page.offset
        pulled = from
        page.offset = min(max(0, from - by), page.most)
    }

    func letGo(_ by: CGFloat) {
        guard let from = pulled, let front, let page = pages[front], let list = page.list else { return }
        pulled = nil
        var end = min(max(0, from - by), page.most)
        if end > 0, end < saves { end = end > saves / 2 ? min(saves, page.most) : 0 }
        list.setContentOffset(CGPoint(x: list.contentOffset.x, y: end - list.adjustedContentInset.top), animated: true)
    }
}

extension EnvironmentValues {
    /// The head that folds over this page, if there's one.
    @Entry var foldingHead: FoldingHead?
}

/// `page` under `top`, which folds as the page's lists scroll.
struct UnderFoldingHead<Top: View, Page: View>: View {
    var head: FoldingHead
    @ViewBuilder var top: Top
    @ViewBuilder var page: Page

    var body: some View {
        ZStack(alignment: .top) {
            // Its frame starts where the folded head ends, and stays there: only the rows move.
            ZStack { if head.ready { page } }
                .frame(maxWidth: .infinity, maxHeight: .infinity)
                .padding(.top, head.least)
            top
                .onGeometryChange(for: CGFloat.self) { $0.size.height } action: { head.stands($0) }
                .background(Color.groupedBackground.ignoresSafeArea(edges: .top))
                .contentShape(Rectangle())
                .simultaneousGesture(pull)
                .overlay(alignment: .bottom) { FoldingEdge(head: head) }
        }
        .environment(\.foldingHead, head)
    }

    /// A drag up or down it is the page's; one along the bars is theirs.
    @GestureState private var upright: Bool?
    private var pull: some Gesture {
        DragGesture(minimumDistance: 10, coordinateSpace: .global)
            .updating($upright) { drag, upright, _ in if upright == nil { upright = abs(drag.translation.height) > abs(drag.translation.width) } }
            .onChanged { if upright == true { head.pull($0.translation.height) } }
            .onEnded { head.letGo($0.predictedEndTranslation.height) }
    }
}

/// Rows thin out into the page's colour before they reach the head, rather than being cut off along it.
private struct FoldingEdge: View {
    var head: FoldingHead

    var body: some View {
        let ground = Color.groupedBackground
        LinearGradient(stops: [.init(color: ground, location: 0), .init(color: ground, location: 0.18), .init(color: ground.opacity(0.82), location: 0.4),
                               .init(color: ground.opacity(0.32), location: 0.7), .init(color: ground.opacity(0), location: 1)],
                       startPoint: .top, endPoint: .bottom)
            .frame(height: 34)
            .offset(y: 34)
            .opacity(head.over ? 1 : 0)
            .animation(.easeOut(duration: 0.18), value: head.over)
            .allowsHitTesting(false)
            .accessibilityHidden(true)
    }
}

/// A part that's gone once the head is folded, faded out before it's cut short.
struct FoldsAway: ViewModifier {
    @Environment(\.foldingHead) private var head
    var part: FoldingHead.Part

    func body(content: Content) -> some View {
        if let head {
            content.fixedSize(horizontal: false, vertical: true)
                .onGeometryChange(for: CGFloat.self) { $0.size.height } action: { head.measured(part, $0) }
                .opacity(max(0, 1 - head.amount * 1.7))
                .frame(height: head.height(part).map { $0 * (1 - head.amount) }, alignment: .top)
                .clipped()
                .allowsHitTesting(head.amount < 0.5)
        } else {
            content
        }
    }
}

/// A list that scrolls under a folding head: it starts with room for all of it, and tells it how far it has scrolled.
struct ScrollsUnderHead: ViewModifier {
    @Environment(\.foldingHead) private var head
    /// The page it is, among those the head is over.
    var page: String

    func body(content: Content) -> some View {
        if let head {
            content.contentMargins(.top, head.saves + 8, for: .scrollContent)
                .background(ListFinder { head.put(page, $0) })
        } else {
            content
        }
    }
}

/// Finds the scroll view behind the list it's the background of: the one that fills the same place.
private struct ListFinder: UIViewRepresentable {
    var found: (UIScrollView) -> Void

    func makeUIView(context: Context) -> Finder { let view = Finder(); view.isUserInteractionEnabled = false; view.found = found; return view }
    func updateUIView(_ view: Finder, context: Context) { view.found = found }

    final class Finder: UIView {
        var found: ((UIScrollView) -> Void)?
        private weak var list: UIScrollView?

        override func didMoveToWindow() { super.didMoveToWindow(); look() }
        override func layoutSubviews() { super.layoutSubviews(); look() }

        /// The list can come a moment after what's behind it.
        private func look(again: Int = 12) {
            guard window != nil, bounds.width > 1, list?.window == nil else { return }
            var above = superview
            while let view = above {
                if let match = search(view) { list = match; found?(match); return }
                above = view.superview
            }
            if again > 0 { DispatchQueue.main.asyncAfter(deadline: .now() + 0.03) { [weak self] in self?.look(again: again - 1) } }
        }

        private func search(_ view: UIView) -> UIScrollView? {
            if let list = view as? UICollectionView {
                let place = list.convert(list.bounds, to: self)
                return abs(place.minX) < 2 && abs(place.width - bounds.width) < 2 && abs(place.minY) < 2 ? list : nil
            }
            for child in view.subviews { if let match = search(child) { return match } }
            return nil
        }
    }
}
