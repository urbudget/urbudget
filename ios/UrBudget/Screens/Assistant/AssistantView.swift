import Observation
import PhotosUI
import QuickLook
import SwiftUI
import UIKit
import UniformTypeIdentifiers
import VisionKit

/// A report, import or reply the chat opens in a sheet of its own.
struct AssistantSheetItem<Value>: Identifiable {
    let id = UUID()
    var value: Value
}

/// The import card's converted statement, for the bank-file review.
struct AssistantImportRequest {
    var file: JSON
    var threadId: String
    var proposalId: String
}

/// What another screen asks the assistant about: a question to send and transactions to discuss,
/// put in the composer for the person to send, as the desktop's ask() does. It says where it was
/// asked from, which goes with the messages sent from this sheet.
struct AssistantRequest: Identifiable {
    let id = UUID()
    /// The page it was asked from, by the key the service knows it by ("budget", "transactions",
    /// "accounts", "import"…); "assistant" when it's opened from nowhere in particular.
    var page = "assistant"
    /// The account in view there, by id: an account's register, or the account a file is imported into.
    var account = ""
    /// The category in view there, by id: the category's sheet.
    var category = ""
    var text = ""
    var selected: [String] = []
    /// Files to attach, such as a PDF statement chosen to import.
    var files: [URL] = []
    /// The bank file being imported when the assistant is opened over its import ({account,
    /// content, session}): the assistant is told its lines.
    var importing: JSON?
    /// Applies fixes the assistant proposes for that import, from their card (its thread, the proposal).
    var applyFix: ((String, JSON) -> Void)?
    /// From a widget: send `text` at once rather than leave it to edit; open a conversation; or
    /// offer the camera, photos or files for a receipt.
    var send = false
    var thread = ""
    var receipt = false
}

/// A reply to report: the excerpt to edit down, and the tools its turn had called, for the
/// details offered with the report.
struct AssistantReplyReport {
    var excerpt: String
    var tools: [String]
}

#if DEBUG
/// A debug build opens a saved conversation at launch, for screenshots:
/// `-open assistant -conversation <id>`. Release builds have no such thing.
enum AssistantLaunch {
    nonisolated(unsafe) static var conversation: String? = {
        let arguments = ProcessInfo.processInfo.arguments
        guard let index = arguments.firstIndex(of: "-conversation"), arguments.indices.contains(index + 1) else { return nil }
        return arguments[index + 1]
    }()
}
#endif

/// The top and bottom of the conversation's content, in its scroll view's coordinates.
struct AssistantScrollExtent: Equatable, Sendable {
    var top: CGFloat
    var bottom: CGFloat
}

/// Finds the scroll view behind the conversation, for gliding after a reply as it's written
/// (`AssistantScroll.glide`): set inside the scroll view's content, it looks up its own views
/// for the first that scrolls once it's on screen.
private struct AssistantScrollFinder: UIViewRepresentable {
    var scroll: AssistantScroll

    func makeUIView(context: Context) -> Finder {
        let view = Finder()
        view.scroll = scroll
        view.isUserInteractionEnabled = false
        return view
    }

    func updateUIView(_ view: Finder, context: Context) { view.scroll = scroll }

    final class Finder: UIView {
        weak var scroll: AssistantScroll?

        override func didMoveToWindow() {
            super.didMoveToWindow()
            var view = superview
            while let current = view, !(current is UIScrollView) { view = current.superview }
            guard let found = view as? UIScrollView else { return }
            // Another conversation's scroll view can come before this one goes: only the one on
            // screen is moved, and one leaving forgets only itself.
            if window != nil {
                scroll?.scrollView = found
            } else if scroll?.scrollView === found {
                scroll?.scrollView = nil
            }
        }
    }
}

/// Whether the conversation follows new text (`AssistantFollow`). A class of its own, so
/// scrolling redraws only the Jump to latest button and never the conversation.
@MainActor @Observable
final class AssistantScroll {
    /// The end of the conversation is on screen, so new text keeps it there.
    private(set) var following = true
    @ObservationIgnored private var viewport: CGFloat = 0
    /// Where the content's top rests while following: a scroll up is measured from it.
    @ObservationIgnored private var restingTop = CGFloat.greatestFiniteMagnitude
    /// How tall the content was when it last moved.
    @ObservationIgnored private var height: CGFloat = 0

    /// The content moved under the finger, or was laid out again. True when the list should be
    /// brought to its end again (`AssistantFollow.pins`): it grew past the screen's end while
    /// that end is followed.
    @discardableResult
    func moved(_ extent: AssistantScrollExtent) -> Bool {
        let was = height
        height = extent.bottom - extent.top
        // A finger moves the content and leaves its height alone.
        let relaid = abs(height - was) > 0.5
        // Only the person's own scrolling brings back an end that was let go (`hold`).
        let byHand = scrollView.map { $0.isTracking || $0.isDecelerating } ?? !relaid
        held = AssistantFollow.stillHeld(held, bottom: extent.bottom, viewport: viewport, byHand: byHand)
        let next = !held && AssistantFollow.next(following, top: extent.top, restingTop: restingTop, bottom: extent.bottom, viewport: viewport, relaid: relaid)
        restingTop = AssistantFollow.resting(restingTop, top: extent.top, bottom: extent.bottom, viewport: viewport)
        if next != following { following = next }
        // While it glides to its end on its own, the glide catches up with what grew; a card the
        // person is changing grows where it stands.
        return !gliding && CACurrentMediaTime() >= stayUntil && AssistantFollow.pins(following: next, height: height, was: was, bottom: extent.bottom, viewport: viewport)
    }

    /// The scroll view behind the conversation (`AssistantScrollFinder`), for gliding.
    @ObservationIgnored weak var scrollView: UIScrollView?
    /// The conversation is moving to its end on its own, a little each frame (`glide`).
    @ObservationIgnored private(set) var gliding = false
    @ObservationIgnored private var glidedAt: CFTimeInterval?

    /// One frame of following a reply as it's written: the conversation moves a little nearer
    /// its end, closing the distance with a 90 ms time constant, so it glides after new lines
    /// rather than jumping a line at a time. `still` (Reduce Motion) goes straight there. False
    /// when there's nothing to follow: the end is in place, isn't followed, or a finger is on it.
    func glide(at time: CFTimeInterval, still: Bool) -> Bool {
        guard following, let view = scrollView, !view.isTracking, !view.isDecelerating, view.bounds.height > 0 else { return rest() }
        let inset = view.adjustedContentInset
        let end = max(-inset.top, view.contentSize.height + inset.bottom - view.bounds.height)
        let remaining = end - view.contentOffset.y
        guard remaining > 0.5 else { return rest() }
        let elapsed = glidedAt.map { min(0.05, max(0, time - $0)) } ?? 1 / 60
        glidedAt = time
        gliding = true
        var next = still ? end : end - remaining * exp(-elapsed / 0.09)
        if end - next < 0.5 { next = end }
        view.contentOffset = CGPoint(x: view.contentOffset.x, y: next)
        return true
    }

    private func rest() -> Bool {
        gliding = false
        glidedAt = nil
        return false
    }

    /// The conversation's end is drawn and within the screen (`endAt`). Not observed.
    @ObservationIgnored private(set) var endShown = false

    /// Where the conversation's end marker is, in the scroll view.
    func endAt(_ y: CGFloat) {
        endShown = y >= -1 && y <= viewport + 1
    }

    /// The scroll view's height changed: the keyboard, or a longer message in the field.
    func resized(_ height: CGFloat) { viewport = height }

    /// Another conversation, a message sent, or Jump to latest: at the end, following again.
    func follow() {
        restingTop = .greatestFiniteMagnitude
        height = 0
        held = false
        if !following { following = true }
    }

    /// A card opened to be read (`hold`): not followed until the person brings the end back.
    @ObservationIgnored private var held = false

    /// Until when what grows is the person's own doing (`stay`).
    @ObservationIgnored private var stayUntil: CFTimeInterval = 0

    /// The person changed a card (left a row out, gave it another amount): it grows or shrinks
    /// where it stands for a moment, rather than the list holding to its end and moving the card
    /// under their finger.
    func stay() { stayUntil = CACurrentMediaTime() + 0.6 }

    /// Something above the end is being read where it stands (a finished card was opened):
    /// new text isn't followed until the end is back on screen.
    func hold() {
        held = true
        if following { following = false }
    }
}

/// Which rows of the conversation arrived while it was on screen, after a message sent from
/// it: those rise into place, once (`assistantArrival`). A conversation opened, or read again,
/// just shows. Not observed: nothing is drawn from it but a row's first look.
@MainActor
final class AssistantArrivals {
    private var from = Int.max
    private var risen: Set<Int> = []
    /// The first row to come while the conversation is open: it and those after it are drawn in
    /// a plain stack under the lazy one (`AssistantView.conversation`). Set once a visit.
    private(set) var since = Int.max

    /// A message is on its way: the rows from `count` on are new.
    func expect(from count: Int) {
        from = count
        risen = []
        begin(at: count)
    }

    /// A reply is under way with the conversation open: rows from `count` on come while it's
    /// watched. Only the first time in a visit, so no row ever moves from one stack to the other.
    func begin(at count: Int) {
        if since == .max { since = count }
    }

    /// Another conversation: its rows were all there already.
    func reset() {
        from = .max
        risen = []
        since = .max
    }

    /// Whether the row `id` is new and hasn't risen yet. Asking changes nothing: a lazy list
    /// can make a row's view more than once before it shows one.
    func rises(_ id: Int) -> Bool { id >= from && !risen.contains(id) }

    /// The row `id` has come on screen and risen: scrolled away and back, it just shows.
    func rose(_ id: Int) { risen.insert(id) }
}

/// Something that has just arrived fades in and rises into place, once, from just under its
/// size when it `grows`. `order` staggers a group of them, 40 ms apart. With Reduce Motion it
/// only fades, quickly.
private struct AssistantArrival: ViewModifier {
    var rise: CGFloat
    var order: Int
    var grows = false
    /// Told once it has come on screen and begun to rise.
    var rose: (() -> Void)?
    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    @State private var arrived: Bool

    init(rise: CGFloat, order: Int, grows: Bool = false, fresh: Bool, rose: (() -> Void)?) {
        self.rise = rise
        self.order = order
        self.grows = grows
        self.rose = rose
        _arrived = State(initialValue: !fresh)
    }

    func body(content: Content) -> some View {
        let still = arrived || reduceMotion
        content
            .opacity(arrived ? 1 : 0)
            .scaleEffect(still || !grows ? 1 : 0.97, anchor: .top)
            .offset(y: still ? 0 : rise)
            .onAppear {
                guard !arrived else { return }
                rose?()
                let animation: Animation = reduceMotion ? .easeOut(duration: 0.15) : .easeOut(duration: grows ? 0.28 : 0.22).delay(Double(order) * 0.04)
                withAnimation(animation) { arrived = true }
            }
    }
}

private extension View {
    /// Where the conversation starts out and aligns. Its length changing keeps what's at the top
    /// of the screen where it is, rather than holding the end in place: what follows the end is
    /// `AssistantScroll`, which lets a card the person opens or changes grow where it stands,
    /// where held to the end it pushed the card's title up out of view. Before iOS 18 the anchor
    /// is one for everything.
    @ViewBuilder
    func assistantScrollAnchor(_ anchor: UnitPoint) -> some View {
        if #available(iOS 18, *) {
            defaultScrollAnchor(anchor, for: .initialOffset)
                .defaultScrollAnchor(anchor, for: .alignment)
                .defaultScrollAnchor(.top, for: .sizeChanges)
        } else {
            defaultScrollAnchor(anchor)
        }
    }

    /// Fades in and rises `rise` points into place when it first appears.
    func assistantArrival(rise: CGFloat = 8, order: Int = 0) -> some View {
        modifier(AssistantArrival(rise: rise, order: order, fresh: true, rose: nil))
    }

    /// A row of the conversation: it rises into place when `arrivals` has it new, once. A card
    /// `grows` into place too, as on the desktop.
    func assistantArrival(rise: CGFloat, grows: Bool = false, row id: Int, _ arrivals: AssistantArrivals) -> some View {
        modifier(AssistantArrival(rise: rise, order: 0, grows: grows, fresh: arrivals.rises(id), rose: { arrivals.rose(id) }))
    }
}

/// The assistant: a conversation about the budget whose changes arrive as proposals to review,
/// apply and undo. Presented as a large sheet with its own navigation stack.
struct AssistantView: View {
    @Environment(BudgetStore.self) private var store
    @Environment(\.dismiss) private var dismiss
    @Environment(\.scenePhase) private var phase
    private let controller = AssistantController.shared

    @State private var settingsShown = false
    @State private var historyShown = false
    @State private var contextShown = false
    /// What waits on the notice of what gets sent: a message, or a reply asked for again.
    @State private var afterNotice: AssistantSheetItem<() -> Void>?
    @State private var choosingFiles = false
    @State private var choosingPhotos = false
    /// A widget's Read a receipt: the camera, a photo or a file, as the person picks.
    @State private var choosingReceipt = false
    @State private var scanning = false
    @State private var photoItems: [PhotosPickerItem] = []
    @State private var report: AssistantSheetItem<JSON>?
    @State private var importReview: AssistantSheetItem<AssistantImportRequest>?
    @State private var replyReport: AssistantSheetItem<AssistantReplyReport>?
    @State private var share: AssistantSheetItem<URL>?
    /// Hidden amounts (AmountPrivacy): a file shared from here (a conversation, a card's spreadsheet
    /// or converted CSV) has the real figures, so it's asked about first.
    @State private var realValues: RealValuesRequest?
    @State private var changing: AssistantSheetItem<AssistantRowChange>?
    @State private var preview: URL?
    @State private var localError: String?
    @State private var sent = 0
    /// Parts of "With this message" taken off the message being written.
    @State private var placeOff = false
    @State private var importOff = false
    @State private var renaming = false
    @State private var newTitle = ""
    /// Export was asked for in the conversations' sheet: done once that sheet has closed.
    @State private var exportAfterHistory = false
    @State private var scroll = AssistantScroll()
    @State private var arrivals = AssistantArrivals()
    /// Going to the conversation's end, again until it's there (`toEnd`).
    @State private var settling: Task<Void, Never>?
    /// This view, to the reveal it tells how to follow a reply.
    @State private var follower = UUID()
    /// Loading has taken a moment: only then does the bar's spinner show.
    /// The assistant's status, or a file being attached, has taken a moment: only then does it say so.
    @State private var slowStatus = false
    @State private var slowAttach = false
    @FocusState private var composing: Bool

    private let request: AssistantRequest?
    /// Open beside the app on a wide window, not as a sheet over it: Done closes the panel, and
    /// what a card shows in the budget appears beside the conversation, which stays open.
    private let beside: Bool
    /// Beside the app: the page the app is on now, which the next message is said to be about.
    private let place: String?

    init(request: AssistantRequest? = nil, beside: Bool = false, place: String? = nil) {
        self.request = request
        self.beside = beside
        self.place = place
    }

    /// Closes the assistant: its panel beside the app, or its sheet.
    private func close() {
        if beside { AppActions.shared.panel = nil } else { dismiss() }
    }

    private var sheetShown: Bool {
        historyShown || contextShown || afterNotice != nil || report != nil || importReview != nil || replyReport != nil || share != nil || preview != nil || changing != nil
    }

    /// The open budget's currency, for the amounts on cards and in an exported conversation.
    private var currency: String { store.budget?.text("currency") ?? "" }

    /// What goes with the next message: where this sheet was opened from, the month the app is
    /// on, the selected transactions and the file being imported, less what was taken off.
    private var with: AssistantWith {
        // Beside the app the page follows the app; what the request named of its own page
        // (an account, a category) goes with it only while the app is still there.
        let asked = request?.page ?? "assistant"
        let page = place ?? asked
        let there = page == asked
        return AssistantWith(page: page, month: store.month, account: there ? request?.account ?? "" : "", category: there ? request?.category ?? "" : "",
                             selected: controller.selected, importing: request?.importing, placeOff: placeOff, importOff: importOff)
    }

    var body: some View {
        NavigationStack {
            conversation
                // A panel of its own, as on Android: the card's white, with its fields and cards one step in.
                .background(Color.cardBackground)
                .safeAreaInset(edge: .top, spacing: 0) {
                    VStack(spacing: 0) {
                        header
                        noticeBar
                        quietBar
                    }
                    // A notice comes down over the conversation and goes back up, rather than
                    // the conversation jumping under it.
                    .animation(.snappy, value: controller.notice)
                    .animation(.snappy, value: controller.quiet.line)
                }
                .safeAreaInset(edge: .bottom, spacing: 0) { composer }
                // In a sheet it doesn't take the window's "no scroll bars".
                .scrollIndicators(.hidden)
                // Beside the app on a fold's far side, it has that side to its edge.
                .awayFromSideBar()
                // Its name and buttons are the panel's own header, not a bar's; the name still
                // titles Settings' way back.
                .navigationTitle("Assistant")
                .toolbar(.hidden, for: .navigationBar)
                .navigationDestination(isPresented: $settingsShown) { AssistantSettingsView() }
                .alert("Rename conversation", isPresented: $renaming) {
                    TextField("Conversation name", text: $newTitle)
                    Button("Save") {
                        let title = newTitle.trimmingCharacters(in: .whitespacesAndNewlines)
                        if !title.isEmpty && !controller.threadId.isEmpty { controller.renameThread(controller.threadId, to: title) }
                    }
                    Button("Cancel", role: .cancel) {}
                }
        }
        // The panel's handle, as Android's has: it's swiped down to close.
        .presentationDragIndicator(.visible)
        .task {
            controller.connect(store)
            controller.refresh()
            if let request, request.send || !request.thread.isEmpty || request.receipt {
                await fromWidget(request)
            } else if let request {
                controller.take(request)
                // Words handed over are there to finish; opened from a page's button, the
                // keyboard waits for the field to be tapped, as on Android.
                if !request.text.isEmpty { composing = true }
            }
            #if DEBUG
            if let id = AssistantLaunch.conversation {
                AssistantLaunch.conversation = nil
                controller.openThread(id)
            }
            #endif
        }
        .task {
            // While a reply runs, catch up on anything the event stream missed.
            while !Task.isCancelled {
                try? await Task.sleep(for: .milliseconds(1200))
                if controller.running { controller.reloadThread() }
            }
        }
        // The controller follows the services' events itself; here it's only told whether the
        // assistant is on screen, for the dot that says something arrived while it wasn't.
        .onAppear { controller.shown(true) }
        .onDisappear { controller.shown(false) }
        .onChange(of: phase) { _, phase in if phase == .active { controller.refresh() } }
        .onChange(of: store.identity) { _, _ in
            controller.connect(store)
            controller.refresh()
        }
        // The budget changed under the open conversation (sync, another screen, its own Undo or
        // Redo): its waiting cards are brought up to date, and an applied one is shown where it stands.
        .onChange(of: store.revision) { _, _ in controller.budgetChanged() }
        .sensoryFeedback(.impact(weight: .light), trigger: sent)
        .sensoryFeedback(.success, trigger: controller.successes)
        .fileImporter(isPresented: $choosingFiles, allowedContentTypes: AssistantAttachments.contentTypes,
                      allowsMultipleSelection: true) { result in
            switch result {
            case .success(let urls):
                let room = max(0, AssistantAttachments.limit - controller.attachments.count)
                if urls.count > room { localError = String(localized: "Attach up to five files per message.") }
                controller.attach(files: Array(urls.prefix(room)))
            case .failure(let error):
                localError = BudgetStore.readable(error)
            }
        }
        .photosPicker(isPresented: $choosingPhotos, selection: $photoItems,
                      maxSelectionCount: max(1, AssistantAttachments.limit - controller.attachments.count), matching: .images)
        .onChange(of: photoItems) { _, items in
            guard !items.isEmpty else { return }
            controller.attach(photos: items)
            photoItems = []
        }
        // Export is offered with the conversations, as on Android; it's shared once their sheet has gone.
        .sheet(isPresented: $historyShown, onDismiss: {
            if exportAfterHistory {
                exportAfterHistory = false
                exportConversation()
            }
        }) {
            AssistantHistorySheet(export: controller.thread == nil || controller.entries.isEmpty ? nil : {
                exportAfterHistory = true
                historyShown = false
            })
        }
        .sheet(isPresented: $contextShown) {
            AssistantContextPicker(selected: Binding(get: { controller.selected }, set: { controller.select($0) }))
        }
        .sheet(item: $afterNotice) { waiting in
            AssistantSendNotice {
                afterNotice = nil
                waiting.value()
            }
        }
        .sheet(item: $report) { AssistantReportView(report: $0.value) }
        .sheet(item: $importReview) { item in
            AssistantImportReview(request: item.value) {
                controller.imported(thread: item.value.threadId, proposal: item.value.proposalId)
            }
        }
        .sheet(item: $replyReport) { AssistantReplyReportForm(excerpt: $0.value.excerpt, tools: $0.value.tools) }
        .sheet(item: $changing) { item in
            AssistantRowEditor(row: item.value.row) { change in
                // Made on the person's choices as they stand now, not as they were when the editor opened.
                let id = item.value.proposal.text("id")
                scroll.stay()
                controller.choose(id, ProposalChoices.change(controller.choicesNow(id), key: item.value.row.text("key"), change: change))
            }
        }
        .sheet(item: $share) { AssistantShareSheet(items: [$0.value]) { share = nil }.sheetDetents([.medium, .large]) }
        .realValuesConfirmation($realValues)
        .quickLookPreview($preview)
        .alert("Couldn’t complete that", isPresented: Binding(get: {
            (controller.error != nil || localError != nil) && !settingsShown && !sheetShown
        }, set: { shown in
            if !shown { controller.dismissError(); localError = nil }
        })) {
            Button("OK", role: .cancel) {}
        } message: {
            Text(localError ?? controller.error ?? "")
        }
    }

    // MARK: Conversation

    /// The conversation, following new text only while its end is on screen. Where it is
    /// scrolled to is measured from the content's own frame (`AssistantScroll`), not from a row
    /// at the end appearing, which a lazy stack can report for a row that's off screen.
    private var conversation: some View {
        // The message just sent is a row of the conversation at once, in the place its entry will take.
        let entries = controller.entries + (controller.echo.map { [$0] } ?? [])
        // So is the reply being written, in the place the finished reply will take.
        let rows = AssistantRows.of(entries, writing: controller.reveal.writing)
        // What was there when the conversation was opened is drawn lazily, as it comes on screen;
        // what comes while it's open, the reply being written among it, is drawn in a plain stack
        // under it. A lazy stack only guesses at the rows it hasn't drawn, and a reply finishing
        // at its end could leave it drawing nothing at all until the list was touched.
        let since = arrivals.since
        let earlier = rows.filter { $0.id < since }
        let later = rows.filter { $0.id >= since }
        // Found once for the list: which reply is the latest, and where the turn being answered begins.
        let marks = AssistantReplyTools.marks(entries.map(\.kind))
        return ScrollViewReader { proxy in
            ScrollView {
                VStack(spacing: 0) {
                    VStack(alignment: .leading, spacing: 0) {
                        LazyVStack(alignment: .leading, spacing: 0) {
                            if startScreen {
                                emptyState.padding(.vertical, 12)
                            }
                            if let from = controller.thread?.text("continuedFrom"), !from.isEmpty {
                                Label("Continued from “\(from)”", systemImage: "arrow.turn.down.right")
                                    .font(.footnote)
                                    .foregroundStyle(Color.secondary)
                                    .padding(.vertical, 7)
                            }
                            // Lookups in a row are one row; a kind this version doesn't know takes no room at all.
                            ForEach(earlier) { row in
                                rowCell(row, marks: marks, proxy: proxy)
                            }
                        }
                        VStack(alignment: .leading, spacing: 0) {
                            ForEach(later) { row in
                                rowCell(row, marks: marks, proxy: proxy)
                            }
                            if controller.running || controller.busy.contains("send") {
                                // Only while no words are arriving: under words being written it went down
                                // a line with each one, and the words say it's under way. A lookup between
                                // them brings it back.
                                if !controller.reveal.writing || !controller.activity.isEmpty {
                                    AssistantWorkingRow(controller: controller)
                                }
                            } else if controller.entries.last?.kind == "user" {
                                Button("Continue interrupted reply", systemImage: "arrow.clockwise") { retry() }
                                    .font(.subheadline)
                                    .disabled(controller.busy.contains("send"))
                                    .padding(.vertical, 8)
                            } else if !controller.next.isEmpty {
                                nextSteps
                            }
                        }
                    }
                    .padding(.horizontal, 16)
                    .padding(.vertical, 8)
                    .onGeometryChange(for: AssistantScrollExtent.self) { geometry in
                        let frame = geometry.frame(in: .named("assistantScroll"))
                        return AssistantScrollExtent(top: frame.minY, bottom: frame.maxY)
                    } action: { extent in
                        // The lazy stack measures its rows as they come on screen: a conversation
                        // opened at its end would otherwise rest wherever the first guess left it.
                        if scroll.moved(extent) { toEnd(proxy) }
                    }
                    // Where the conversation ends, under the stacks rather than in one: a lazy stack
                    // finds only the rows of its own list to scroll to, and sent "Jump to latest" to
                    // the top. Whether it's on screen is read from it, not from the stacks' frame,
                    // whose undrawn rows are sized by guesswork.
                    Color.clear.frame(height: 1).id("bottom")
                        .background(AssistantScrollFinder(scroll: scroll))
                        .onGeometryChange(for: CGFloat.self) { geometry in
                            geometry.frame(in: .named("assistantScroll")).minY
                        } action: { y in
                            scroll.endAt(y)
                        }
                }
            }
            // A new conversation keeps this scroll view when its first message gives it an id.
            .id(controller.conversation)
            .coordinateSpace(.named("assistantScroll"))
            // Each frame a reply is shown at, the conversation glides a little nearer its end.
            .onAppear {
                controller.reveal.follow = { time in scroll.glide(at: time, still: UIAccessibility.isReduceMotionEnabled) }
                controller.reveal.follower = follower
            }
            .onDisappear {
                guard controller.reveal.follower == follower else { return }
                controller.reveal.follow = nil
                controller.reveal.follower = nil
            }
            // A conversation stands on its latest line; before there is one, what the assistant is
            // for starts at the top of the page, as on Android, where it's all in view.
            .assistantScrollAnchor(startScreen ? .top : .bottom)
            .scrollDismissesKeyboard(.interactively)
            // A tap anywhere on the conversation puts the keyboard away. Alongside its buttons,
            // not instead of them: a card's button still does what it says.
            .simultaneousGesture(TapGesture().onEnded { composing = false })
            .onGeometryChange(for: CGFloat.self) { geometry in
                geometry.size.height
            } action: { height in
                scroll.resized(height)
                // The keyboard, or a longer message in the field, doesn't cover the end.
                if scroll.following { proxy.scrollTo("bottom", anchor: .bottom) }
            }
            // At the trailing edge, over the end of a line rather than the middle of a card's
            // wide button, which it covered there.
            .overlay(alignment: .bottomTrailing) {
                AssistantJumpButton(scroll: scroll) {
                    scroll.follow()
                    toEnd(proxy)
                }
            }
            .onChange(of: controller.conversation) { _, _ in
                scroll.follow()
                arrivals.reset()
            }
            .onChange(of: controller.entries.count) { before, count in
                // A reply that was under way when the conversation was opened: what comes of it
                // comes while it's watched.
                if controller.running { arrivals.begin(at: count) }
                // A conversation's first entries are gone to as well (the list is only then put
                // in place of the start screen); after them, someone who scrolled up stays put.
                if AssistantFollow.goesToEnd(following: scroll.following, before: before) { toEnd(proxy) }
            }
            .onChange(of: controller.running) { _, running in
                if running { arrivals.begin(at: controller.entries.count) }
                if scroll.following { toEnd(proxy) }
            }
            .onChange(of: sent) { _, _ in
                scroll.follow()
                toEnd(proxy)
            }
        }
    }

    /// What the assistant is for, while there's no conversation and no message on its way.
    private var startScreen: Bool {
        controller.entries.isEmpty && !controller.running && controller.threadId.isEmpty && controller.echo == nil
    }

    /// Brings the list to its very end, straight there. A lazy stack only guesses at the rows
    /// it hasn't drawn, so one go can land short of the end, and an animated one sets off for
    /// where the end was guessed to be: it's gone to again until it's on screen, unless the
    /// person scrolls away meanwhile.
    private func toEnd(_ proxy: ScrollViewProxy) {
        proxy.scrollTo("bottom", anchor: .bottom)
        settling?.cancel()
        settling = Task { @MainActor in
            for _ in 0..<20 {
                try? await Task.sleep(for: .milliseconds(50))
                guard !Task.isCancelled, scroll.following, !scroll.endShown else { return }
                proxy.scrollTo("bottom", anchor: .bottom)
            }
        }
    }

    /// What's waiting in the budget that the assistant can help with, under the last reply while
    /// nothing is running: each a small button in the service's words that sends its request.
    private var nextSteps: some View {
        // Small ones in a row that wraps: stacked, each stretched down the screen under the reply.
        AssistantFlow(spacing: 8, lineSpacing: 8) {
            ForEach(Array(controller.next.enumerated()), id: \.offset) { index, step in
                // Outlined chips, as Android's assist chips are.
                Button { say(step.text("prompt")) } label: {
                    Text(step.text("text"))
                        .font(.subheadline)
                        .foregroundStyle(canSay ? Color(uiColor: .label) : Color.urTertiary)
                        .padding(.horizontal, 12)
                        .padding(.vertical, 7)
                        .overlay(RoundedRectangle(cornerRadius: 8, style: .continuous).strokeBorder(Color.rowSeparator))
                        .contentShape(RoundedRectangle(cornerRadius: 8, style: .continuous))
                }
                    .buttonStyle(.plain)
                    .disabled(!canSay)
                    // Under a reply just finished they come in one after another.
                    .assistantArrival(order: index)
            }
        }
        .frame(maxWidth: .infinity, alignment: .leading)
        .padding(.vertical, 7)
    }

    /// What the assistant is for, as on Android: a heading and a line under it, then what to do
    /// next: wait a moment, try again, set it up, or a question to ask, which a tap sends.
    private var emptyState: some View {
        VStack(alignment: .leading, spacing: 8) {
            Text("Ask about your budget. Review every change.").font(.title2.weight(.semibold))
            Text("Look up spending, cover overspending, categorize selected transactions, read statements, or create a report. Proposed changes are checked again before you apply them.")
                .font(.subheadline).foregroundStyle(Color.secondary)
            if controller.status == nil {
                if controller.statusFailed {
                    Text("The assistant couldn't be loaded.").font(.subheadline).padding(.top, 8)
                    Button("Try again") { controller.refresh() }
                        .font(.subheadline.weight(.semibold))
                        .disabled(controller.busy.contains("refresh"))
                } else if slowStatus {
                    ProgressRow("Checking the assistant…", small: true).padding(.top, 12)
                }
            } else if !controller.ready {
                // A quiet button, as Android's tonal one: the panel's grey with the text's colour.
                Button { settingsShown = true } label: {
                    Text("Set up assistant")
                        .font(.subheadline.weight(.semibold))
                        .foregroundStyle(Color(uiColor: .label))
                        .padding(.horizontal, 18)
                        .padding(.vertical, 10)
                        .background(Color.insetBackground, in: Capsule())
                }
                .buttonStyle(.plain)
                .padding(.top, 8)
            } else {
                VStack(spacing: 10) {
                    ForEach(Array(Self.suggestions.enumerated()), id: \.element) { index, prompt in
                        // A whole question: tapping it asks.
                        Button { say(prompt) } label: {
                            HStack(spacing: 12) {
                                Text(prompt).multilineTextAlignment(.leading).foregroundStyle(Color(uiColor: .label))
                                Spacer(minLength: 8)
                                Image(systemName: "paperplane").font(.subheadline).foregroundStyle(Color.urAccent)
                                    .flipsForRightToLeftLayoutDirection(true)
                                    .accessibilityHidden(true)
                            }
                            .padding(.horizontal, 16)
                            .padding(.vertical, 14)
                            .frame(maxWidth: .infinity)
                            .background(Color.insetBackground, in: RoundedRectangle(cornerRadius: 16, style: .continuous))
                            .contentShape(RoundedRectangle(cornerRadius: 16, style: .continuous))
                        }
                        .buttonStyle(.plain)
                        .disabled(!canSay)
                        .assistantArrival(order: index)
                    }
                }
                .padding(.top, 12)
            }
        }
        .frame(maxWidth: .infinity, alignment: .leading)
        .whenSlow(controller.status == nil && !controller.statusFailed, $slowStatus)
    }

    /// Questions to start with, put in the message field in the app's language.
    private static let suggestions = [String(localized: "Where is my money going this month?"), String(localized: "Help me fix overspending"),
                                      String(localized: "Make a report of this month's budget")]

    /// A row's name in the scroll view, for going to it.
    private static func rowID(_ id: Int) -> String { "entry-\(id)" }

    /// A row of the conversation, in either stack. One view whatever it draws, so it stays the
    /// same row when it's drawn another way: the reply being written becoming the finished one,
    /// or a message on its way becoming the one sent.
    private func rowCell(_ row: AssistantRow, marks: (user: Int, assistant: Int), proxy: ScrollViewProxy) -> some View {
        VStack(alignment: .leading, spacing: 0) {
            rowView(row, marks: marks, proxy: proxy)
        }
        .padding(.vertical, 7)
        .id(Self.rowID(row.id))
    }

    @ViewBuilder
    private func rowView(_ row: AssistantRow, marks: (user: Int, assistant: Int), proxy: ScrollViewProxy) -> some View {
        if row.kind == AssistantRows.live {
            AssistantLiveReply(controller: controller, scroll: scroll, proxy: proxy, id: row.id)
        } else if row.kind == "step" {
            AssistantSteps(steps: row.entries, cards: controller.cards, id: row.id).assistantArrival(rise: 4, row: row.id, arrivals)
        } else if let entry = row.entries.first {
            entryView(entry, marks: marks)
        }
    }

    @ViewBuilder
    private func entryView(_ entry: AssistantEntry, marks: (user: Int, assistant: Int)) -> some View {
        switch entry.kind {
        case "proposal":
            let proposal = entry.json["proposal"]
            if proposal.isObject {
                let id = proposal.text("id")
                // Only its own action makes a card wait, and the button that asked spins. Undo
                // shows on the card the conversation's view names as the one that can be undone.
                let working = controller.cardWork[id]
                AssistantProposalCard(proposal: proposal, currency: currency, busy: working != nil, working: working,
                                      choices: controller.choices[id], canUndo: controller.undoable == id, canSend: canSay,
                                      categoryName: { planningCategoryName(store.budget, $0 ?? Unassigned) ?? "" },
                                      actions: actions(for: proposal), cards: controller.cards) { opening in
                    // A card opened is read where it stands: its title stays where it was tapped
                    // and its rows unfold under it. With the end on screen the list would hold to
                    // it as the card grew and take the title out of view; scrolling the card to
                    // the top put its title under the bar.
                    guard opening, scroll.following else { return }
                    scroll.hold()
                }
                // It settles into place: fading in, rising a little and growing from just under its size.
                .assistantArrival(rise: 6, grows: true, row: entry.id, arrivals)
            }
        case "stopped":
            Label("Reply stopped", systemImage: "stop.circle").font(.footnote).foregroundStyle(Color.secondary)
                .assistantArrival(rise: 4, row: entry.id, arrivals)
        case "user":
            // The message just sent rises into place; a reply takes the place of the one being
            // written exactly, so it has no entrance of its own.
            AssistantUserBubble(entry: entry.json).assistantArrival(rise: 12, row: entry.id, arrivals)
        case "cut":
            VStack(alignment: .leading, spacing: 6) {
                Label("The reply was cut short.", systemImage: "scissors").font(.footnote).foregroundStyle(Color.secondary)
                // Only the conversation's last entry can be carried on from.
                if entry.id == controller.entries.last?.id && !controller.running {
                    Button("Continue") { retry() }
                        .font(.subheadline.weight(.semibold))
                        .disabled(controller.busy.contains("send"))
                }
            }
            .assistantArrival(rise: 4, row: entry.id, arrivals)
        case "error":
            VStack(alignment: .leading, spacing: 8) {
                Text("Couldn’t finish").font(.subheadline.weight(.semibold)).foregroundStyle(Color.urWarning)
                Text(entry.json.text("text")).font(.subheadline).textSelection(.enabled)
                // Only the conversation's last error says what helps; an earlier one has no button.
                if let action = AssistantErrorAction.of(entry.json) {
                    errorButton(action)
                        .font(.subheadline.weight(.semibold))
                        .disabled(controller.running || controller.busy.contains("send") || controller.signingIn)
                }
            }
            .padding(14)
            .frame(maxWidth: .infinity, alignment: .leading)
            .background(Color.urWarning.opacity(0.12), in: RoundedRectangle(cornerRadius: 18, style: .continuous))
            .assistantArrival(rise: 4, row: entry.id, arrivals)
        case "assistant":
            let text = entry.json.text("text")
            // A reply just written has no entrance (it takes the live reply's place as it was);
            // only its buttons fade in, once.
            AssistantReply(text: text, blocks: entry.blocks, cards: controller.cards, id: entry.id, whole: controller.wasWritten(text),
                           tools: AssistantReplyTools.of(entry.id, marks: marks, running: controller.running),
                           rating: entry.json.text("rating"), rate: rating(entry.json),
                           toolsArrive: arrivals.rises(entry.id), toolsArrived: { arrivals.rose(entry.id) }) { excerpt in
                replyReport = AssistantSheetItem(value: AssistantReplyReport(excerpt: excerpt, tools: entry.json["tools"].array.map(\.string)))
            }
        default:
            // A kind this version doesn't know draws nothing, rather than an empty reply.
            EmptyView()
        }
    }

    /// Sets or takes off the person's thumb on a reply; nil for one the service gave no place
    /// in the conversation, which can't be rated.
    private func rating(_ entry: JSON) -> ((Bool?) -> Void)? {
        guard entry.has("index") else { return nil }
        let index = entry.long("index")
        return { up in controller.rate(index, up: up) }
    }

    /// The button under the conversation's last error, doing what the service says helps.
    @ViewBuilder
    private func errorButton(_ action: AssistantErrorAction) -> some View {
        switch action {
        case .retry:
            Button("Try again") { retry() }
        case .settings:
            Button("Assistant settings") { settingsShown = true }
        case .usage:
            Button("Plan usage") { controller.openLink("usage") }
        case .newConversation:
            Button("Continue in a new conversation") { controller.continueInNew() }
        case .signIn:
            Button("Continue with ChatGPT") {
                // Signed in, it asks again, unless another conversation was opened meanwhile.
                let thread = controller.threadId
                controller.signIn {
                    if controller.threadId == thread { retry() }
                }
            }
        }
    }

    private func actions(for proposal: JSON) -> AssistantProposalActions {
        let id = proposal.text("id")
        return AssistantProposalActions(
            apply: { controller.apply(id) },
            undo: { controller.undo(id) },
            discard: { controller.discard(id) },
            restore: { controller.restore(id) },
            refine: {
                // Added under whatever is being written, never over it.
                controller.addToDraft(String(localized: "Revise the proposal ‘\(proposal.text("title"))’: "))
                composing = true
            },
            askAgain: { say(AssistantCard.askAgain(proposal)) },
            show: { show(proposal["card"]["highlight"]) },
            answer: { say($0) },
            reviewImport: {
                controller.importFile(id) { file, thread in
                    importReview = AssistantSheetItem(value: AssistantImportRequest(file: file, threadId: thread, proposalId: id))
                }
            },
            saveImport: { controller.saveImport(id) { path in shareFile(path) } },
            report: { controller.report(id) { report = AssistantSheetItem(value: $0) } },
            spreadsheet: { open in
                controller.spreadsheet(id, opening: open) { path in
                    if open {
                        do { preview = try AssistantExport.savedFile(path) } catch { localError = BudgetStore.readable(error) }
                    } else {
                        shareFile(path)
                    }
                }
            },
            // The import applies the card as the service has it once its waiting choices are sent.
            applyFix: request?.applyFix.map { fix -> () -> Void in { controller.whenSettled(id) { thread, settled in fix(thread, settled) } } },
            // Back to the assistant's version goes at once; a tick waits a moment for the next.
            // The card changes where it stands, under the person's finger, not followed to the end.
            revise: { revision in
                scroll.stay()
                controller.choose(id, revision, now: revision == ProposalChoices.original)
            },
            change: { changing = AssistantSheetItem(value: AssistantRowChange(proposal: proposal, row: $0)) })
    }

    /// A message can be sent for the person now: a question's answer, a next step, or a card
    /// asked for again.
    private var canSay: Bool { controller.ready && !controller.running && !controller.busy.contains("send") }

    /// What a widget or a link asked for: a conversation opened, a question sent once the
    /// assistant is ready (a moment after opening), or the camera, photos or files for a receipt.
    /// Each request is carried out once: this view is made again with the same one when its
    /// sheet comes back, and would send the question, or offer the receipt, a second time.
    private func fromWidget(_ request: AssistantRequest) async {
        guard controller.begin(request) else { return }
        // Words that aren't to be sent for the person go to the field, to finish, send or
        // clear: the field of the conversation asked for, or a new conversation's.
        let unsent = request.send ? "" : request.text
        if !request.thread.isEmpty { controller.openThread(request.thread, adding: unsent) }
        if request.receipt {
            if !controller.entries.isEmpty || controller.running { controller.newChat() }
            choosingReceipt = true
        }
        guard !request.text.isEmpty else { return }
        guard request.send else {
            if request.thread.isEmpty { controller.take(AssistantRequest(text: request.text)) }
            // The keyboard comes up for them, as for words handed over from a page; not over
            // the choice of where a receipt comes from.
            if !request.receipt { composing = true }
            return
        }
        if !controller.entries.isEmpty || controller.running { controller.newChat() }
        for _ in 0..<40 where !canSay {
            try? await Task.sleep(for: .milliseconds(150))
        }
        if canSay { say(request.text) } else { controller.take(AssistantRequest(text: request.text)) }
    }

    /// Sends `text` as the person's message, as Send does the field's: after the notice of what
    /// gets sent when it's due, and with what's on "With this message". The message being
    /// written stays in the field.
    private func say(_ text: String) {
        guard canSay, !text.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty else { return }
        whenTold {
            sent += 1
            arrivals.expect(from: controller.entries.count)
            controller.send(text, screen: with.screen, with: with.kept(budget: store.budget)) {
                placeOff = false
                importOff = false
            }
        }
    }

    /// Goes to what a card names, once the assistant has closed: its transactions in the
    /// Transactions tab, or else the Budget tab on its month with its categories marked, or
    /// else the page of the app it points to.
    private func show(_ highlight: JSON) {
        let destination = AppActions.Destination(month: highlight.text("month"), transactions: highlight["transactions"].array.map(\.string),
                                                 categories: highlight["categories"].array.map(\.string),
                                                 page: highlight.text("page"), account: highlight.text("account"))
        if !beside { dismiss() }
        AppActions.shared.destination = destination
    }

    private func shareFile(_ path: String) {
        do {
            let item = AssistantSheetItem(value: try AssistantExport.savedFile(path))
            RealValuesRequest.ask(.share, into: $realValues) { share = item }
        } catch {
            localError = BudgetStore.readable(error)
        }
    }

    private func exportConversation() {
        guard let thread = controller.thread else { return }
        let currency = currency
        Task {
            do {
                let url = try await Task.detached(priority: .userInitiated) {
                    let text = AssistantExport.conversationMarkdown(thread, currency: currency)
                    return try AssistantExport.temporaryFile(named: AssistantExport.fileName(thread.text("title"), extension: "md"), data: Data(text.utf8))
                }.value
                RealValuesRequest.ask(.share, into: $realValues) { share = AssistantSheetItem(value: url) }
            } catch {
                localError = BudgetStore.readable(error)
            }
        }
    }

    // MARK: Bars

    /// The panel's header, as Android's: "Assistant" at the leading edge with the open
    /// conversation's title under it, which a tap renames (what the assistant is for, before
    /// there's one), and the panel's four buttons: the conversations, a new one, settings, close.
    private var header: some View {
        let title = controller.thread?.text("title") ?? ""
        let renamable = !title.isEmpty && !controller.threadId.isEmpty
        // Only for loading that lasts, not for each quick read of the conversation.
        let loading = !controller.busy.subtracting(["send", "models", "status"]).isEmpty
        let name = VStack(alignment: .leading, spacing: 2) {
            HStack(spacing: 8) {
                Text("Assistant").font(.title3.bold()).foregroundStyle(Color(uiColor: .label))
                ProgressMark(busy: loading)
            }
            HStack(spacing: 4) {
                Text(title.isEmpty ? String(localized: "Your budget, with a second pair of eyes") : title).lineLimit(1)
                if renamable { Image(systemName: "pencil").font(.caption2).accessibilityHidden(true) }
            }
            .font(.footnote)
            .foregroundStyle(Color.secondary)
        }
        .frame(maxWidth: .infinity, alignment: .leading)
        .contentShape(Rectangle())
        return HStack(alignment: .top, spacing: 0) {
            if renamable {
                Button {
                    newTitle = title
                    renaming = true
                } label: { name }
                .buttonStyle(.plain)
                .accessibilityHint("Rename conversation")
            } else {
                name.accessibilityElement(children: .combine)
            }
            headerButton("clock.arrow.circlepath", label: "Conversation history") { historyShown = true }
            // What's typed comes along; a reply still running in the conversation left carries on there.
            headerButton("plus.bubble", label: "New conversation") { controller.startNew() }
            headerButton("gearshape", label: "Assistant settings") { settingsShown = true }
            headerButton("xmark", label: "Close assistant") { close() }
        }
        .padding(.leading, 20)
        .padding(.trailing, 8)
        .padding(.top, beside ? 8 : 18)
        .padding(.bottom, 6)
        .background(Color.cardBackground)
    }

    /// One of the header's buttons: an icon in the text's colour, as Android's are, with room to tap.
    private func headerButton(_ symbol: String, label: LocalizedStringKey, action: @escaping () -> Void) -> some View {
        Button(action: action) {
            Image(systemName: symbol)
                .font(.body.weight(.medium))
                .imageScale(.large)
                .foregroundStyle(Color(uiColor: .label))
                .frame(width: 44, height: 44)
                .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .accessibilityLabel(Text(label))
    }

    /// Something done unasked failed (reading the conversation again, a refresh on coming
    /// back): a line here, not an alert.
    @ViewBuilder
    private var quietBar: some View {
        if let quiet = controller.quiet.line {
            HStack(alignment: .firstTextBaseline, spacing: 8) {
                Text(quiet).font(.footnote).foregroundStyle(Color.urWarning).frame(maxWidth: .infinity, alignment: .leading)
                Button { controller.dismissQuiet() } label: {
                    Image(systemName: "xmark").font(.footnote.weight(.semibold)).foregroundStyle(Color.secondary)
                        .frame(minWidth: 32, minHeight: 32).contentShape(Rectangle())
                }
                .buttonStyle(.plain)
                .accessibilityLabel("Dismiss")
            }
            .padding(.leading, 16)
            .padding(.trailing, 8)
            .background(Color.cardBackground)
            .transition(.move(edge: .top).combined(with: .opacity))
        }
    }

    @ViewBuilder
    private var noticeBar: some View {
        if let notice = controller.notice {
            // An import's notice offers Undo while the import is still the budget's last change.
            let undo = controller.undoNotice?.text == notice && controller.undoNotice?.revision == store.revision
            Group { if let categorize = controller.categorizeNotice, categorize.text == notice {
                // Its new transactions without a category go to a conversation of their own, as on Android.
                Notice(text: notice, tone: "info", icon: "info.circle.fill", action: String(localized: "Categorize with the assistant"),
                       secondary: undo ? Notice.Secondary(label: String(localized: "Undo"), symbol: "arrow.uturn.backward") {
                           store.undo()
                           controller.dismissNotice()
                       } : nil) {
                    controller.dismissNotice()
                    controller.take(categorize.request)
                }
            } else {
                Notice(text: notice, tone: "info", icon: "info.circle.fill", action: undo ? String(localized: "Undo") : String(localized: "Dismiss")) {
                    if undo { store.undo() }
                    controller.dismissNotice()
                }
            } }
            .padding(.horizontal, 16)
            .padding(.vertical, 6)
            .background(Color.cardBackground)
            .transition(.move(edge: .top).combined(with: .opacity))
            .task(id: notice) {
                // An offer to go on with the assistant stays longer to be read and taken.
                try? await Task.sleep(for: .seconds(controller.categorizeNotice?.text == notice ? 15 : 8))
                if controller.notice == notice { controller.dismissNotice() }
            }
        }
    }

    /// Runs `action` at once, or once the person has read the notice of what gets sent when it's due
    /// for the chosen service (the first message to it, or a reply asked for again after another
    /// was chosen): nothing goes to a service before that. Not now there leaves `action` undone.
    private func whenTold(_ action: @escaping () -> Void) {
        if controller.ready && controller.noticeDue {
            afterNotice = AssistantSheetItem(value: action)
        } else {
            action()
        }
    }

    private func send() {
        guard controller.canSend else { return }
        whenTold {
            sent += 1
            arrivals.expect(from: controller.entries.count)
            controller.send(screen: with.screen, with: with.kept(budget: store.budget)) {
                // The next message starts with everything that goes with it again.
                placeOff = false
                importOff = false
            }
        }
    }

    /// Asks for the reply again, after an error or an interrupted reply, or for the rest of one
    /// that was cut short. The selected transactions wait for the next message.
    private func retry() {
        whenTold {
            var again = with
            again.selected = []
            controller.retry(screen: again.screen)
        }
    }

    /// Takes a part of "With this message" off the message being written.
    private func remove(_ part: AssistantWithPart.Kind) {
        switch part {
        case .place: placeOff = true
        case .selection: controller.select([])
        case .importing: importOff = true
        }
    }

    /// Above the field in a conversation that can't be carried on as things stand: the
    /// assistant couldn't be loaded, a sign-in is under way or needed, there's no key, or the
    /// conversation has grown long. Each has the one action that helps, not just a greyed Send.
    private var bannerKind: AssistantComposerBanner? {
        let started = !controller.entries.isEmpty || !(controller.thread?.text("continuedFrom") ?? "").isEmpty
        return AssistantComposerBanner.of(started: started, status: controller.status, statusFailed: controller.statusFailed, signingIn: controller.signingIn,
                                          long: controller.thread?.flag("long") == true)
    }

    @ViewBuilder
    private var composerBanner: some View {
        switch bannerKind {
        case .notLoaded:
            AssistantBanner(text: String(localized: "The assistant couldn't be loaded."), action: String(localized: "Try again"),
                            busy: controller.busy.contains("refresh")) { controller.refresh() }
        case .signingIn:
            AssistantBanner(text: String(localized: "Waiting for ChatGPT…"), action: String(localized: "Cancel sign-in")) { controller.cancelSignIn() }
        case .signIn:
            AssistantBanner(text: String(localized: "Set up the assistant to send messages"), action: String(localized: "Continue with ChatGPT")) {
                controller.signIn()
            }
        case .setUp:
            AssistantBanner(text: String(localized: "Set up the assistant to send messages"), action: String(localized: "Assistant settings")) {
                settingsShown = true
            }
        case .long:
            // It stays while a reply is written, its button waiting, rather than going and coming
            // back with every reply.
            AssistantBanner(text: String(localized: "This conversation is getting long, so replies are slower and use more of your plan or key."),
                            action: String(localized: "Continue in a new conversation"), busy: controller.busy.contains("continue") || controller.running) {
                controller.continueInNew()
            }
        case nil:
            EmptyView()
        }
    }

    /// What goes with the next message, each part with its own ×, and the sentence for a
    /// selection that was cut to its first 200.
    @ViewBuilder
    private var withLine: some View {
        // Where the person is, alone, is listed only where a message can go.
        let parts = AssistantWith.listed(with.parts(budget: store.budget), canSend: controller.ready || controller.status == nil)
        if !parts.isEmpty {
            // As on Android: the words, then each part, wrapping onto another line if they need one.
            AssistantFlow(spacing: 6, lineSpacing: 6) {
                Text("With this message").font(.caption).foregroundStyle(Color.secondary).frame(minHeight: 30)
                ForEach(parts) { part in
                    withChip(part)
                }
            }
            .frame(maxWidth: .infinity, alignment: .leading)
            .padding(.horizontal, 12)
        }
        if let total = controller.selectionTotal {
            Text("Only the first 200 of \(total) selected transactions are attached.")
                .font(.caption)
                .foregroundStyle(Color.secondary)
                .padding(.horizontal, 12)
        }
    }

    /// One part of "With this message". The selected transactions open their picker when tapped.
    private func withChip(_ part: AssistantWithPart) -> some View {
        var tap: (() -> Void)?
        var removeLabel = String(localized: "Remove \(part.text)")
        if part.kind == .selection {
            tap = { contextShown = true }
            removeLabel = String(localized: "Clear selected transactions")
        }
        return AssistantChip(text: part.text, symbol: Self.symbol(part.kind), removeLabel: removeLabel, onTap: tap) {
            remove(part.kind)
        }
    }

    private static func symbol(_ part: AssistantWithPart.Kind) -> String {
        switch part {
        case .place: return "mappin.and.ellipse"
        case .selection: return "checklist"
        case .importing: return "doc.text"
        }
    }

    private var composer: some View {
        VStack(alignment: .leading, spacing: 8) {
            composerBanner
            // A file being attached shows only once that takes a moment; a quick one just arrives.
            if !controller.attachments.isEmpty || slowAttach {
                ScrollView(.horizontal, showsIndicators: false) {
                    HStack(spacing: 8) {
                        ForEach(Array(controller.attachments.enumerated()), id: \.offset) { _, file in
                            AssistantChip(text: file.text("name"), symbol: AssistantAttachments.symbol(file.text("kind")),
                                          removeLabel: String(localized: "Remove attachment \(file.text("name"))")) {
                                controller.removeAttachment(file.text("id"))
                            }
                        }
                        if slowAttach {
                            ProgressRow("Attaching…", small: true).padding(.horizontal, 10)
                        }
                    }
                    .padding(.horizontal, 12)
                }
            }
            withLine
            // As on Android: one button for what goes with the message, the field in the panel's
            // grey, and Send. The buttons keep to the field's foot as it grows.
            HStack(alignment: .bottom, spacing: 6) {
                addMenu
                AssistantMessageField(controller: controller, composing: $composing, send: { send() })
            }
            .padding(.leading, 4)
            .padding(.trailing, 12)
        }
        .padding(.top, 6)
        .padding(.bottom, 10)
        .background(Color.cardBackground)
        // A banner, an attachment or what goes with the message makes room for itself, and the
        // conversation above moves up with it.
        .animation(.snappy, value: bannerKind)
        .animation(.snappy, value: controller.attachments.count)
        .animation(.snappy, value: slowAttach)
        .whenSlow(controller.busy.contains("attach"), $slowAttach)
        // Here rather than on the body, whose long chain of modifiers is slow to type-check.
        .confirmationDialog("Read a receipt", isPresented: $choosingReceipt, titleVisibility: .visible) {
            if DocumentScanner.isSupported {
                Button("Scan with camera") { scanning = true }
            }
            Button("Photo library") { choosingPhotos = true }
            Button("Choose file") { choosingFiles = true }
        }
        .fullScreenCover(isPresented: $scanning) {
            DocumentScanner { pages in
                scanning = false
                controller.attach(scans: pages)
            } onCancel: {
                scanning = false
            }
            .ignoresSafeArea()
        }
    }

    /// What goes with the message, from one button as on Android: a photo taken or chosen, a
    /// file, or transactions to talk about.
    private var addMenu: some View {
        // Nothing is uploaded for a message that can't be sent, and a message takes five files.
        let room = controller.ready && controller.attachments.count < AssistantAttachments.limit && !controller.busy.contains("attach")
        return Menu {
            if DocumentScanner.isSupported {
                Button("Scan with camera", systemImage: "camera") { scanning = true }.disabled(!room)
            }
            Button("Photo library", systemImage: "photo.on.rectangle") { choosingPhotos = true }.disabled(!room)
            Button("Choose file", systemImage: "doc") { choosingFiles = true }.disabled(!room)
            Button("Select transactions…", systemImage: "checklist") { contextShown = true }
            if !controller.selected.isEmpty {
                Button("Clear selected transactions", systemImage: "xmark.circle", role: .destructive) { controller.select([]) }
            }
        } label: {
            Image(systemName: "plus.circle")
                .font(.title2.weight(.regular))
                .foregroundStyle(controller.running ? Color.urTertiary : Color(uiColor: .label))
                .frame(width: 44, height: 44)
                .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .disabled(controller.running)
        .accessibilityLabel("Add a file or transactions")
    }
}

/// The field the message is written in, and Send. A view of their own: what's typed is read
/// only here, so a character typed draws these two again and not the conversation above them
/// with every card and reply in it.
private struct AssistantMessageField: View {
    var controller: AssistantController
    /// Whether the field has the keyboard, which the assistant's view gives and takes away.
    var composing: FocusState<Bool>.Binding
    /// Sends the message being written, as the assistant's view does it.
    var send: () -> Void
    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    /// Send's round button.
    @ScaledMetric(relativeTo: .body) private var iconSize: CGFloat = 40

    var body: some View {
        // The field in the panel's grey, and Send, which keeps to the field's foot as it grows.
        HStack(alignment: .bottom, spacing: 6) {
            TextField(controller.ready || controller.status == nil ? "Ask about your budget" : "Set up the assistant",
                      text: Binding(get: { controller.draft }, set: { controller.draft = $0.count > 20_000 ? String($0.prefix(20_000)) : $0 }),
                      axis: .vertical)
                .lineLimit(1...6)
                .focused(composing)
                .padding(.horizontal, 14)
                .padding(.vertical, 12)
                .background(Color.insetBackground, in: RoundedRectangle(cornerRadius: 12, style: .continuous))
            sendButton.padding(.bottom, 2)
        }
    }

    /// Send, which becomes Stop while a reply is written: one round button, as Android's, filled
    /// with the accent while it can do something and the panel's grey while it can't. Only the
    /// sign in it changes as a reply starts and ends, one shrinking away as the other grows in.
    private var sendButton: some View {
        let stopping = controller.running
        let canSend = controller.canSend
        let live = stopping || canSend
        let shrunk: CGFloat = reduceMotion ? 1 : 0.5
        return Button {
            if stopping { controller.stop() } else { send() }
        } label: {
            ZStack {
                Image(systemName: "paperplane.fill")
                    .flipsForRightToLeftLayoutDirection(true)
                    .opacity(stopping ? 0 : 1)
                    .scaleEffect(stopping ? shrunk : 1)
                Image(systemName: "stop.fill")
                    .opacity(stopping ? 1 : 0)
                    .scaleEffect(stopping ? 1 : shrunk)
            }
            .font(.body.weight(.semibold))
            .foregroundStyle(live ? Color.urOnSolid : Color.urTertiary)
            .frame(width: iconSize, height: iconSize)
            .background(live ? Color.urAccent : Color.insetBackground, in: Circle())
        }
        // Its grey says it can't send yet; the plain style's fading on top made it all but vanish.
        .buttonStyle(AssistantPressStyle())
        .disabled(stopping ? controller.busy.contains("stop") : !canSend)
        .accessibilityLabel(stopping ? Text("Stop reply") : Text("Send message"))
        .animation(reduceMotion ? .easeOut(duration: 0.15) : .snappy(duration: 0.3), value: stopping)
        .animation(.easeOut(duration: 0.18), value: live)
    }
}

/// A button that dims while pressed and otherwise draws itself as it is, disabled or not.
private struct AssistantPressStyle: ButtonStyle {
    func makeBody(configuration: Configuration) -> some View {
        configuration.label.opacity(configuration.isPressed ? 0.6 : 1)
    }
}

/// "Working…", or what the assistant is doing now while no text is arriving, and the latest
/// line of its thinking. A view of its own, so a new activity redraws this row and not the
/// conversation.
private struct AssistantWorkingRow: View {
    var controller: AssistantController

    var body: some View {
        let activity = controller.activity
        // What it's doing reads as under way: "Looking at October…".
        let doing = activity.isEmpty || activity.hasSuffix("…") ? activity : activity + "…"
        let thinking = controller.thinking
        VStack(alignment: .leading, spacing: 4) {
            // A reply always takes a while: this shows from the start, with what it's doing.
            AssistantWorkingLine(text: doing.isEmpty ? String(localized: "Working…") : doing)
            // The latest line of its thinking: one line, however long it thinks.
            // Its thinking can say figures: while amounts are hidden, it isn't shown.
            if !thinking.isEmpty && !AmountPrivacy.shared.hidden {
                Text("Thinking: \(thinking)").font(.caption).foregroundStyle(Color.secondary).lineLimit(1).truncationMode(.tail)
                    .transition(.opacity)
            }
        }
        .animation(.snappy, value: thinking.isEmpty)
        .padding(.vertical, 8)
        .accessibilityElement(children: .combine)
        .accessibilityLabel(doing.isEmpty ? String(localized: "The assistant is working") : doing)
        .assistantArrival(rise: 4)
    }
}

/// Three small dots pulsing in turn, and what the assistant is doing with a soft light sweeping
/// along its words, as the desktop's. One line, so a longer activity never changes its height.
/// With Reduce Motion nothing moves: the dots and words are still.
private struct AssistantWorkingLine: View {
    var text: String
    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    @Environment(\.layoutDirection) private var layoutDirection
    @ScaledMetric(relativeTo: .footnote) private var dot: CGFloat = 5

    var body: some View {
        TimelineView(.animation(minimumInterval: nil, paused: reduceMotion)) { context in
            let time = context.date.timeIntervalSinceReferenceDate
            HStack(spacing: 9) {
                HStack(spacing: 3) {
                    ForEach(0..<3, id: \.self) { index in
                        let lift = reduceMotion ? 0.35 : Self.pulse(time, delay: Double(index) * 0.15)
                        Circle().fill(Color.secondary)
                            .frame(width: dot, height: dot)
                            .opacity(0.25 + 0.75 * lift)
                            .offset(y: reduceMotion ? 0 : -2 * lift)
                    }
                }
                .accessibilityHidden(true)
                Text(text)
                    .font(.footnote)
                    .lineLimit(1)
                    .truncationMode(.tail)
                    .foregroundStyle(reduceMotion ? AnyShapeStyle(Color.secondary) : AnyShapeStyle(Self.shimmer(time, rightToLeft: layoutDirection == .rightToLeft)))
            }
        }
    }

    /// How far up a dot is, 0…1: each rises and fades back over 1.2 s, the next 0.15 s behind.
    static func pulse(_ time: TimeInterval, delay: Double) -> Double {
        let period = 1.2
        let t = (time - delay).truncatingRemainder(dividingBy: period) / period
        let x = t < 0.4 ? t / 0.4 : t < 0.8 ? (0.8 - t) / 0.4 : 0
        return x * x * (3 - 2 * x)
    }

    /// The words' colour: secondary, with a band of the primary colour crossing them every 2.4 s,
    /// along the way they read.
    static func shimmer(_ time: TimeInterval, rightToLeft: Bool) -> LinearGradient {
        let period = 2.4
        let progress = time.truncatingRemainder(dividingBy: period) / period
        let center = rightToLeft ? 1.5 - 2 * progress : -0.5 + 2 * progress
        return LinearGradient(colors: [Color.secondary, Color.primary, Color.secondary],
                              startPoint: UnitPoint(x: center - 0.45, y: 0.5), endPoint: UnitPoint(x: center + 0.45, y: 0.5))
    }
}

/// Jump to latest, over the end of the conversation once the person has scrolled up from it. A
/// small round button at the trailing edge, as a phone's messages have: it covers the end of a
/// line of what's being read, where a line of words across the middle covered a card's row or
/// its buttons, and in the middle it still covered a card's wide button.
private struct AssistantJumpButton: View {
    var scroll: AssistantScroll
    var action: () -> Void
    @Environment(\.accessibilityReduceMotion) private var reduceMotion

    var body: some View {
        // It grows in from the middle and fades as it comes and goes; with Reduce Motion it fades.
        ZStack {
            if !scroll.following {
                Button(action: action) {
                    Image(systemName: "arrow.down")
                        .font(.body.weight(.semibold))
                        .foregroundStyle(Color.urAccent)
                        .padding(10)
                        .background(.regularMaterial, in: Circle())
                        .overlay(Circle().strokeBorder(Color.secondary.opacity(0.25)))
                        .shadow(color: .black.opacity(0.12), radius: 3, y: 1)
                }
                .buttonStyle(.plain)
                .accessibilityLabel("Jump to latest")
                // In the conversation's margin as far as it goes, so it covers as little of a
                // card's last row as it can.
                .padding(.trailing, 8)
                .padding(.bottom, 8)
                .transition(reduceMotion ? .opacity : .opacity.combined(with: .scale(scale: 0.6)))
            }
        }
        .animation(reduceMotion ? .easeOut(duration: 0.15) : .snappy(duration: 0.25), value: scroll.following)
    }
}

/// Lookups in a row: the latest and any that failed, with the rest a tap away. What was looked
/// up is a note beside the conversation: smaller and quieter than a reply's words or a card's title.
private struct AssistantSteps: View {
    var steps: [AssistantEntry]
    /// Where it's kept that the row is unfolded (`AssistantCards`), by the row's place in the
    /// conversation: kept in the view, it was lost when the row scrolled away, and the row was
    /// folded again, a different height, on coming back.
    var cards: AssistantCards
    var id: Int
    /// Hidden amounts (AmountPrivacy): the engine's lines can say figures, so they're kept off the screen whole.
    @State private var amounts = AmountReveal()

    var body: some View {
        MaskedBlock(reveal: amounts, label: "Steps hidden while amounts are hidden", show: "Show steps") { list }
    }

    @ViewBuilder private var list: some View {
        let name = AssistantCards.steps(id)
        let open = cards.opened(name)
        let shown = AssistantRows.shown(steps, open: open)
        let more = steps.count - shown.count
        VStack(alignment: .leading, spacing: 2) {
            ForEach(Array(shown.enumerated()), id: \.element.id) { index, step in
                // The latest line says how many more there are, and is the button that shows
                // them: tall enough to tap, though its words are small.
                if more > 0 && index == shown.count - 1 {
                    Button { withAnimation(.easeOut(duration: 0.2)) { cards.open(name, true) } } label: {
                        line(step, more: more).frame(minHeight: 44).contentShape(Rectangle())
                    }
                    .buttonStyle(.plain)
                } else {
                    line(step, more: 0)
                }
            }
            if open && steps.count > AssistantRows.shown(steps, open: false).count {
                Button("Show fewer") { withAnimation(.easeOut(duration: 0.2)) { cards.open(name, false) } }
                    .font(.caption.weight(.semibold))
                    .buttonStyle(.borderless)
                    .padding(.leading, 20)
                    .frame(minHeight: 44)
            }
        }
        .frame(maxWidth: .infinity, alignment: .leading)
    }

    private func line(_ step: AssistantEntry, more: Int) -> some View {
        let failed = step.json.flag("failed")
        let text = step.json.text("text")
        return HStack(alignment: .firstTextBaseline, spacing: 6) {
            Image(systemName: failed ? "exclamationmark.circle" : "checkmark")
                .font(.caption2.weight(.semibold))
                .frame(width: 14)
                .accessibilityHidden(true)
            Text(failed ? String(localized: "Couldn’t complete: \(text)") : text)
                .fixedSize(horizontal: false, vertical: true)
            if more > 0 {
                Text("\(more) more steps").foregroundStyle(Color.urAccent).lineLimit(1).layoutPriority(1)
            }
        }
        .font(.caption)
        .foregroundStyle(failed ? Color.urWarning : Color.secondary)
        .accessibilityElement(children: .combine)
    }
}

/// Wraps its children onto as many lines as they need: the buttons for what's waiting.
private struct AssistantFlow: Layout {
    var spacing: CGFloat = 8
    var lineSpacing: CGFloat = 8

    private func sizes(_ subviews: Subviews, width: CGFloat) -> [CGSize] {
        subviews.map { view in
            let ideal = view.sizeThatFits(.unspecified)
            return ideal.width > width ? view.sizeThatFits(ProposedViewSize(width: width, height: nil)) : ideal
        }
    }

    func sizeThatFits(proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) -> CGSize {
        let width = proposal.width ?? .infinity
        var x: CGFloat = 0, y: CGFloat = 0, line: CGFloat = 0, widest: CGFloat = 0
        for size in sizes(subviews, width: width) {
            if x > 0 && x + size.width > width {
                y += line + lineSpacing
                x = 0
                line = 0
            }
            x += size.width + spacing
            line = max(line, size.height)
            widest = max(widest, x - spacing)
        }
        return CGSize(width: widest, height: y + line)
    }

    func placeSubviews(in bounds: CGRect, proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) {
        var x: CGFloat = 0, y: CGFloat = 0, line: CGFloat = 0
        for (view, size) in zip(subviews, sizes(subviews, width: bounds.width)) {
            if x > 0 && x + size.width > bounds.width {
                y += line + lineSpacing
                x = 0
                line = 0
            }
            view.place(at: CGPoint(x: bounds.minX + x, y: bounds.minY + y), proposal: ProposedViewSize(size))
            x += size.width + spacing
            line = max(line, size.height)
        }
    }
}

/// A notice above the message field, with the one action that helps.
private struct AssistantBanner: View {
    var text: String
    var action: String
    var busy = false
    var onAction: () -> Void

    var body: some View {
        // As on Android: a card in the panel's grey, the words, and the action at its end.
        VStack(alignment: .trailing, spacing: 4) {
            Text(text).font(.footnote).foregroundStyle(Color.secondary)
                .fixedSize(horizontal: false, vertical: true)
                .frame(maxWidth: .infinity, alignment: .leading)
            Button(action, action: onAction)
                .font(.subheadline.weight(.semibold))
                .buttonStyle(.borderless)
                .frame(minHeight: 36)
                .disabled(busy)
        }
        .padding(.leading, 14)
        .padding(.trailing, 12)
        .padding(.top, 10)
        .padding(.bottom, 2)
        .background(Color.insetBackground, in: RoundedRectangle(cornerRadius: 16, style: .continuous))
        .padding(.horizontal, 12)
    }
}

/// Your message: a bubble at the trailing edge, with its attachments and what went with it under it.
private struct AssistantUserBubble: View {
    var entry: JSON

    var body: some View {
        let sentWith = AssistantWith.sent(entry["with"])
        // As on Android: the accent's soft tint with the text's own colour, its corner by the
        // trailing edge tucked in, and no wider than a phone's message.
        let shape = UnevenRoundedRectangle(topLeadingRadius: 18, bottomLeadingRadius: 18, bottomTrailingRadius: 6, topTrailingRadius: 18, style: .continuous)
        HStack {
            Spacer(minLength: 48)
            VStack(alignment: .trailing, spacing: 4) {
                if !entry.text("text").isEmpty {
                    Text(entry.text("text"))
                        .foregroundStyle(Color(uiColor: .label))
                        .padding(.horizontal, 14)
                        .padding(.vertical, 10)
                        .background(Color.urAccent.opacity(0.13), in: shape)
                        .frame(maxWidth: 320, alignment: .trailing)
                        .contextMenu {
                            Button("Copy", systemImage: "doc.on.doc") { UIPasteboard.general.string = entry.text("text") }
                        }
                }
                ForEach(Array(entry.rows("attachments").enumerated()), id: \.offset) { _, file in
                    Label(file.text("name"), systemImage: AssistantAttachments.symbol(file.text("kind")))
                        .font(.footnote)
                        .foregroundStyle(Color.secondary)
                        .lineLimit(1)
                        .accessibilityLabel("Attachment \(file.text("name"))")
                }
                if let sentWith {
                    Text(sentWith).font(.caption).foregroundStyle(Color.secondary).multilineTextAlignment(.trailing)
                }
            }
        }
        .accessibilityElement(children: .combine)
        .accessibilityLabel("You: \(entry.text("text"))")
        .accessibilityValue(sentWith ?? "")
    }
}

/// The assistant's reply in Markdown, with copying, sharing, reporting and rating it to hand:
/// out under the latest reply, behind one quiet button under an earlier one, and not there yet
/// while its turn is still answered (`AssistantReplyTools`).
private struct AssistantReply: View {
    var text: String
    var blocks: [AssistantMarkdownBlock]
    /// Where what the person did with it is kept (`AssistantCards`), by its place in the
    /// conversation (`id`): the page a long reply is on, the page of each of its tables, and
    /// that its buttons were asked for. Kept in the view, they were lost when its row scrolled
    /// away, and it came back another height.
    var cards: AssistantCards
    var id: Int
    /// It was written live while the assistant was open: it's shown whole, as it was then.
    var whole = false
    var tools = AssistantReplyTools.shown
    /// The person's thumb on this reply: "up", "down", or nothing.
    var rating: String
    /// Sets the thumb (true is up), or takes it off (nil). Nil for a reply that can't be rated.
    var rate: ((Bool?) -> Void)?
    /// The reply has just arrived: its buttons fade in when they first show, even when its turn
    /// was over by the time it came (`AssistantArrivals`).
    var toolsArrive = false
    var toolsArrived: (() -> Void)?
    var report: (String) -> Void
    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    /// Hidden amounts (AmountPrivacy): a reply is kept off the screen whole until its eye shows it.
    @State private var amounts = AmountReveal()
    @State private var realValues: RealValuesRequest?

    var body: some View {
        MaskedBlock(reveal: amounts, label: "Reply hidden while amounts are hidden", show: "Show reply") { reply }
            .realValuesConfirmation($realValues)
    }

    @ViewBuilder private var reply: some View {
        // An earlier reply's buttons were asked for: asked only of a reply that folds them, so
        // bringing one reply's out draws no other reply again.
        let unfolded = AssistantCards.replyTools(id)
        let folded = tools == .folded && !cards.opened(unfolded)
        let waiting = tools == .waiting
        VStack(alignment: .leading, spacing: 8) {
            AssistantMarkdownView(blocks: blocks, whole: whole, cards: cards, reply: id)
            // The buttons and the button that unfolds them take the same room, one over the
            // other, so the reply's height never changes with them: when a newer reply folds
            // them, this one is often above the screen, and a row there changing its height
            // made the list lose its place and draw nothing until touched. While its turn is
            // still answered the room is kept, empty, as the reply being written kept it: the
            // buttons fade in there once it's done, and nothing moves.
            ZStack(alignment: .leading) {
                AssistantReplyActions(text: text, rating: rating, rate: rate, report: report)
                    .modifier(AssistantArrival(rise: 0, order: 0, fresh: toolsArrive, rose: toolsArrived))
                    .opacity(waiting || folded ? 0 : 1)
                    .allowsHitTesting(!waiting && !folded)
                    .accessibilityHidden(waiting || folded)
                    .animation(.easeOut(duration: reduceMotion ? 0.15 : 0.3), value: waiting)
                Self.unfold {
                    withAnimation(.easeOut(duration: reduceMotion ? 0.15 : 0.2)) { cards.open(unfolded, true) }
                }
                .opacity(folded ? 1 : 0)
                .allowsHitTesting(folded)
                .accessibilityHidden(!folded)
            }
        }
        .frame(maxWidth: .infinity, alignment: .leading)
        .contextMenu {
            Button("Copy", systemImage: "doc.on.doc") { RealValuesRequest.ask(.copy, into: $realValues) { UIPasteboard.general.string = text } }
            // While amounts are hidden, a reply isn't shared from here: Copy asks first.
            if !AmountPrivacy.shared.hidden { ShareLink(item: text) { Label("Share", systemImage: "square.and.arrow.up") } }
            Button("Report reply", systemImage: "flag") { report(String(text.prefix(4000))) }
        }
    }
}

private extension AssistantReply {
    /// Under an earlier reply, the one quiet button that brings out its buttons.
    static func unfold(_ action: @escaping () -> Void) -> some View {
        Button(action: action) {
            Image(systemName: "ellipsis")
                .font(.footnote.weight(.semibold))
                .foregroundStyle(Color.secondary)
                .frame(minWidth: 32, minHeight: 24, alignment: .leading)
                .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .accessibilityLabel("Copy, report or rate this reply")
    }

    /// The room a reply's buttons take, kept empty under a reply being written.
    static var room: some View {
        ZStack(alignment: .leading) {
            AssistantReplyActions(text: "", rating: "", rate: { _ in }, report: { _ in })
            unfold {}
        }
        .hidden()
        .accessibilityHidden(true)
    }
}

/// Copy, share, report and the thumbs, under a reply. Copy turns into a checkmark for a moment
/// once it's done, and a thumb given bounces as it fills.
private struct AssistantReplyActions: View {
    var text: String
    /// The person's thumb on this reply: "up", "down", or nothing.
    var rating: String
    /// Sets the thumb (true is up), or takes it off (nil). Nil for a reply that can't be rated.
    var rate: ((Bool?) -> Void)?
    var report: (String) -> Void
    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    @State private var copies = 0
    /// Copy's checkmark is showing.
    @State private var copied = false
    @State private var upFills = 0
    @State private var downFills = 0
    @State private var realValues: RealValuesRequest?

    var body: some View {
        HStack(spacing: 18) {
            Button {
                // While amounts are hidden, it asks first: what's copied has the real figures.
                RealValuesRequest.ask(.copy, into: $realValues) {
                    UIPasteboard.general.string = text
                    copies += 1
                    withAnimation(.snappy(duration: 0.25)) { copied = true }
                }
            } label: {
                // The checkmark takes the copy icon's room, so the buttons beside it stay put.
                Image(systemName: "doc.on.doc").hidden().overlay {
                    Image(systemName: copied ? "checkmark" : "doc.on.doc")
                        .contentTransition(reduceMotion ? .opacity : .symbolEffect(.replace))
                }
            }
            .accessibilityLabel("Copy reply")
            if !AmountPrivacy.shared.hidden {
                ShareLink(item: text) { Image(systemName: "square.and.arrow.up") }
                    .accessibilityLabel("Share reply")
            }
            Button { report(String(text.prefix(4000))) } label: { Image(systemName: "flag") }
                .accessibilityLabel("Report reply")
            if let rate {
                thumb(up: true, rate)
                thumb(up: false, rate)
            }
        }
        .font(.footnote)
        .foregroundStyle(Color.secondary)
        .buttonStyle(.borderless)
        .realValuesConfirmation($realValues)
        .sensoryFeedback(.success, trigger: copies)
        .task(id: copies) {
            // The checkmark says it's copied for a moment, then it's Copy again.
            guard copied else { return }
            try? await Task.sleep(for: .milliseconds(1500))
            guard !Task.isCancelled else { return }
            withAnimation(.snappy(duration: 0.25)) { copied = false }
        }
        .onChange(of: rating) { _, rating in
            if rating == "up" { upFills += 1 } else if rating == "down" { downFills += 1 }
        }
    }

    /// A thumb: pressing it sets it, and pressing the one that's set takes it off.
    private func thumb(up: Bool, _ rate: @escaping (Bool?) -> Void) -> some View {
        let on = rating == (up ? "up" : "down")
        let symbol = up ? "hand.thumbsup" : "hand.thumbsdown"
        return Button {
            rate(on ? nil : up)
        } label: {
            Image(systemName: on ? symbol + ".fill" : symbol)
                .symbolEffect(.bounce, value: reduceMotion ? 0 : up ? upFills : downFills)
        }
        .foregroundStyle(on ? Color.urAccent : Color.secondary)
        .accessibilityLabel(up ? Text("Good reply") : Text("Bad reply"))
        .accessibilityAddTraits(on ? .isSelected : [])
    }
}

/// The reply as it streams in, drawn as Markdown like a finished one so nothing jumps when it
/// completes: the same blocks, and under them the room its buttons will take. A soft dot pulses
/// after its last words. Only this redraws as its words arrive. It has no entrance of its own:
/// its first words take the working line's place at once.
private struct AssistantLiveReply: View {
    var controller: AssistantController
    var scroll: AssistantScroll
    var proxy: ScrollViewProxy
    /// Its row's place in the conversation, which its finished reply takes: the page a long
    /// table of it was turned to is kept under it, and is the finished reply's table's too.
    var id: Int

    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    /// Hidden amounts (AmountPrivacy): the reply being written is kept off the screen too.
    @State private var amounts = AmountReveal()

    var body: some View {
        let reveal = controller.reveal
        let blocks = reveal.blocks
        MaskedBlock(reveal: amounts, label: "Reply hidden while amounts are hidden", show: "Show reply") {
            written(blocks: blocks, reveal: reveal)
        }
        .onChange(of: blocks) { _, _ in
            // The conversation glides after new text frame by frame (`AssistantScroll.glide`).
            // Without its scroll view to move, it goes to the end with the text, only while the
            // end of the conversation is on screen.
            guard scroll.scrollView == nil, scroll.following else { return }
            proxy.scrollTo("bottom", anchor: .bottom)
        }
    }

    @ViewBuilder private func written(blocks: [AssistantMarkdownBlock], reveal: AssistantReveal) -> some View {
        VStack(alignment: .leading, spacing: 8) {
            if !blocks.isEmpty {
                // Spaced as a finished reply's blocks are. The last ends with the writing dot,
                // and its newest characters fade in (without Reduce Motion, they just show).
                VStack(alignment: .leading, spacing: 10) {
                    ForEach(Array(blocks.indices), id: \.self) { index in
                        let last = index == blocks.count - 1
                        AssistantMarkdownBlockView(block: blocks[index], writing: last, fading: last && !reduceMotion ? reveal.fading : 0,
                                                   cards: controller.cards, reply: id, index: index)
                    }
                }
                .frame(maxWidth: .infinity, alignment: .leading)
                AssistantReply.room
            }
        }
    }
}

/// An attachment or the selected transactions above the composer, with a remove button.
private struct AssistantChip: View {
    var text: String
    var symbol: String
    var removeLabel: String
    var onTap: (() -> Void)?
    var remove: () -> Void

    var body: some View {
        HStack(spacing: 6) {
            Button { onTap?() } label: {
                Label(text, systemImage: symbol).font(.footnote).lineLimit(1)
            }
            .buttonStyle(.plain)
            .disabled(onTap == nil)
            Button(action: remove) {
                Image(systemName: "xmark").font(.caption.weight(.semibold)).foregroundStyle(Color.secondary)
                    .frame(minWidth: 20, minHeight: 20).contentShape(Rectangle())
            }
            .buttonStyle(.plain)
            .accessibilityLabel(removeLabel)
        }
        .padding(.leading, 10)
        .padding(.trailing, 6)
        .padding(.vertical, 5)
        // An outlined chip, as Android's input chips are.
        .overlay(RoundedRectangle(cornerRadius: 8, style: .continuous).strokeBorder(Color.rowSeparator))
    }
}

/// What gets sent, and to whom, shown before the first message to each service. Continue has the
/// service remember it was read, then sends what waited on it; Not now sends nothing and leaves
/// the message as typed. The memo switch is here so it can be turned off before anything goes.
private struct AssistantSendNotice: View {
    /// Called once the service has it that the notice was read.
    var proceed: () -> Void
    @Environment(\.dismiss) private var dismiss
    private let controller = AssistantController.shared

    var body: some View {
        let company = AssistantNotice.recipient(controller.provider)
        NavigationStack {
            CompactForm {
                Section {
                    Text("Your messages, what's on screen, the files you attach, and the budget details the assistant looks up to answer you go to \(company). Its terms and privacy policy govern how it processes and retains them.")
                        .font(.subheadline)
                    Text("Your budget file, conversation history and sign-in are kept on this device. Nothing in the budget changes until you apply a change yourself.")
                        .font(.subheadline)
                }
                Section {
                    AssistantMemosToggle()
                }
                if let error = controller.error { FormErrorView(message: error) }
            }
            .navigationTitle("What gets sent")
            .inlineTitle()
            .toolbar {
                ToolbarItem(placement: .cancellationAction) {
                    Button("Not now") {
                        controller.dismissError()
                        dismiss()
                    }
                }
                ToolbarItem(placement: .confirmationAction) {
                    Button("Continue") { controller.settings(["told": true], done: { proceed() }) }
                        .fontWeight(.semibold)
                        .disabled(controller.busy.contains("settings"))
                }
            }
        }
        .sheetDetents([.medium, .large])
    }
}

/// The camera's document scanner, which finds a receipt or page, straightens it and crops it;
/// it works on the device, and a page is sent only with a message, as a photo is.
struct DocumentScanner: UIViewControllerRepresentable {
    /// Not in the Simulator, nor on an iPad without a camera.
    static var isSupported: Bool { VNDocumentCameraViewController.isSupported }

    var onScan: ([UIImage]) -> Void
    var onCancel: () -> Void

    func makeCoordinator() -> Coordinator { Coordinator(onScan: onScan, onCancel: onCancel) }

    func makeUIViewController(context: Context) -> VNDocumentCameraViewController {
        let scanner = VNDocumentCameraViewController()
        scanner.delegate = context.coordinator
        return scanner
    }

    func updateUIViewController(_ scanner: VNDocumentCameraViewController, context: Context) {}

    final class Coordinator: NSObject, VNDocumentCameraViewControllerDelegate {
        let onScan: ([UIImage]) -> Void
        let onCancel: () -> Void

        init(onScan: @escaping ([UIImage]) -> Void, onCancel: @escaping () -> Void) {
            self.onScan = onScan
            self.onCancel = onCancel
        }

        func documentCameraViewController(_ controller: VNDocumentCameraViewController, didFinishWith scan: VNDocumentCameraScan) {
            onScan((0..<scan.pageCount).map { scan.imageOfPage(at: $0) })
        }

        func documentCameraViewControllerDidCancel(_ controller: VNDocumentCameraViewController) { onCancel() }

        func documentCameraViewController(_ controller: VNDocumentCameraViewController, didFailWithError error: Error) { onCancel() }
    }
}
