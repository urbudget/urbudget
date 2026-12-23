import Foundation
import Observation
import PhotosUI
import SwiftUI
import UIKit

extension Notification.Name {
    /// Posted when ChatGPT sign-in finishes, fails or is cancelled, so an in-app browser that
    /// shows the sign-in page can close itself.
    static let assistantSignInFinished = Notification.Name("AssistantSignInFinished")
}

/// What the person has done with the open conversation's cards that the service doesn't keep:
/// the page of rows each shows, and the finished ones opened to read. The conversation's other
/// rows keep theirs here too, under names of their own (`replyPage`, `tablePage`, `replyTools`,
/// `steps`). It lives with the controller, so a card scrolled away and back is as it was left
/// (a lazy stack drops a row's own state when it leaves the screen). A class of its own, so
/// turning a card's page redraws the cards and not the conversation.
@MainActor @Observable
final class AssistantCards {
    private var pages: [String: Int] = [:]
    private var open: Set<String> = []

    /// The names the rows that aren't cards keep their state under, by their entry's place in
    /// the conversation: the page a long reply is on, the page of the table that is a reply's
    /// block `block`, a reply's buttons brought out from behind their one button, and a row of
    /// lookups unfolded. A card's name is its proposal's id, which has no colon in it.
    nonisolated static func replyPage(_ entry: Int) -> String { "reply:\(entry)" }
    nonisolated static func tablePage(_ entry: Int, block: Int) -> String { "table:\(entry):\(block)" }
    nonisolated static func replyTools(_ entry: Int) -> String { "tools:\(entry)" }
    nonisolated static func steps(_ row: Int) -> String { "steps:\(row)" }

    /// The page of its rows the card `proposal` shows, from 0.
    func page(_ proposal: String) -> Int { pages[proposal] ?? 0 }
    func show(page: Int, of proposal: String) { pages[proposal] = page }
    /// Whether the finished card `proposal` is opened to show its rows.
    func opened(_ proposal: String) -> Bool { open.contains(proposal) }
    func open(_ proposal: String, _ opened: Bool) {
        if opened { open.insert(proposal) } else { open.remove(proposal) }
    }

    func clear() {
        if !pages.isEmpty { pages = [:] }
        if !open.isEmpty { open = [] }
    }
}

/// Calls `tick` with each frame's time while it runs: a display link, on the main run loop.
@MainActor
private final class AssistantFrames: NSObject {
    private var link: CADisplayLink?
    private let tick: @MainActor (CFTimeInterval) -> Void

    init(_ tick: @escaping @MainActor (CFTimeInterval) -> Void) {
        self.tick = tick
    }

    var running: Bool { link != nil }

    func start() {
        guard link == nil else { return }
        let link = CADisplayLink(target: self, selector: #selector(frame(_:)))
        link.add(to: .main, forMode: .common)
        self.link = link
    }

    func stop() {
        link?.invalidate()
        link = nil
    }

    @objc private func frame(_ link: CADisplayLink) { tick(link.targetTimestamp) }
}

/// The reply being written, shown at a steady pace rather than in the bursts it arrives in:
/// each frame shows a few more of the characters that have come (`AssistantPacing`), and the
/// newest fade in. Only the part after the last finished paragraph is read into blocks again
/// each frame (`AssistantMarkdown.settledEnd`); what's before it was read once. Only the live
/// reply reads `blocks` and `fading`, so the frames redraw it and nothing else.
@MainActor @Observable
final class AssistantReveal {
    /// The reply as far as it shows, read as Markdown like a finished one.
    private(set) var blocks: [AssistantMarkdownBlock] = []
    /// How many of the characters shown last are still fading in: they're shown fainter the
    /// newer they are.
    private(set) var fading: Double = 0
    /// Words show: from the first of a reply's characters to the reply's end.
    private(set) var writing = false

    @ObservationIgnored private var text = ""
    @ObservationIgnored private var characters: [Character] = []
    @ObservationIgnored private var shown: Double = 0
    @ObservationIgnored private var drawn = 0
    /// The characters read once into `settledBlocks`: whole paragraphs, which can't change.
    @ObservationIgnored private var settled = 0
    @ObservationIgnored private var settledBlocks: [AssistantMarkdownBlock] = []
    /// The blocks the part after them was last read into. One that reads the same at the next
    /// frame keeps the words read for it then: only the block being written is read again.
    @ObservationIgnored private var tailBlocks: [AssistantMarkdownBlock] = []
    /// How many characters showed at each recent frame, for the fade.
    @ObservationIgnored private var recent: [(time: CFTimeInterval, shown: Double)] = []
    @ObservationIgnored private var last: CFTimeInterval?
    @ObservationIgnored private var waiting: [CheckedContinuation<Void, Never>] = []
    @ObservationIgnored private lazy var frames = AssistantFrames { [weak self] time in self?.frame(time) }
    /// Told each frame the reply is shown at: the conversation gliding after its end. It returns
    /// whether it still has some way to go, which keeps the frames coming.
    @ObservationIgnored var follow: ((CFTimeInterval) -> Bool)?
    /// Whose `follow` that is: a conversation going off screen takes away only its own, not the
    /// one another conversation's view has put there since.
    @ObservationIgnored var follower: UUID?

    /// Characters that have come and aren't shown yet.
    var behind: Int { max(0, characters.count - Int(shown)) }

    /// The reply as it has come so far.
    var reply: String { text }

    /// The reply as it has come so far. Text that carries on what came before is shown at the
    /// reveal's pace; any other text (another round's reply, or the finished one correcting
    /// what was missed) shows at once.
    func take(_ reply: String) {
        guard reply != text else { return }
        if reply.isEmpty {
            clear()
            return
        }
        if text.isEmpty || reply.hasPrefix(text) {
            let added = String(decoding: reply.utf8.dropFirst(text.utf8.count), as: UTF8.self)
            characters.append(contentsOf: added)
            text = reply
        } else {
            characters = Array(reply)
            text = reply
            shown = Double(characters.count)
            settled = 0
            settledBlocks = []
            tailBlocks = []
            draw(characters.count)
        }
        last = nil
        frames.start()
    }

    /// Shows what has come at once: the app is leaving the screen, or it's too far behind to
    /// wait for.
    func finish() {
        shown = Double(characters.count)
        if Int(shown) != drawn { draw(Int(shown)) }
        recent = []
        if fading != 0 { fading = 0 }
        release()
    }

    /// No reply is being written.
    func clear() {
        frames.stop()
        text = ""
        characters = []
        shown = 0
        drawn = 0
        settled = 0
        settledBlocks = []
        tailBlocks = []
        recent = []
        last = nil
        if !blocks.isEmpty { blocks = [] }
        if fading != 0 { fading = 0 }
        if writing { writing = false }
        release()
    }

    /// Returns once everything that has come shows, whole: the finished reply can take this
    /// one's place then without its last words jumping in.
    func caughtUp() async {
        guard frames.running, behind > 0 || fading > 0 else { return }
        await withCheckedContinuation { waiting.append($0) }
    }

    private func release() {
        let resumed = waiting
        waiting = []
        for continuation in resumed { continuation.resume() }
    }

    private func frame(_ time: CFTimeInterval) {
        let elapsed = last.map { min(0.05, max(0, time - $0)) } ?? 1 / 60
        last = time
        if shown < Double(characters.count) {
            shown = AssistantPacing.next(shown: shown, arrived: characters.count, elapsed: elapsed)
        }
        // The newest characters fade in over a moment: those shown within it are still fading.
        recent.append((time, shown))
        recent.removeAll { time - $0.time > AssistantPacing.fade }
        let fade = min(16, max(0, shown - (recent.first?.shown ?? shown)))
        if abs(fade - fading) > 0.01 || (fade == 0 && fading != 0) { fading = fade }
        if Int(shown) != drawn { draw(Int(shown)) }
        let moving = follow?(time) ?? false
        if behind == 0 && fading == 0 {
            release()
            if !moving {
                frames.stop()
                last = nil
            }
        }
    }

    private func draw(_ count: Int) {
        let cut = AssistantMarkdown.settledEnd(characters, from: settled, to: count)
        if cut > settled {
            // What has just become whole was the start of the part being written.
            let whole = AssistantMarkdown.blocks(String(characters[settled..<cut]), reusing: tailBlocks)
            settledBlocks += whole
            tailBlocks.removeFirst(min(whole.count, tailBlocks.count))
            settled = cut
        }
        let tail = String(characters[settled..<count])
        tailBlocks = tail.isEmpty ? [] : AssistantMarkdown.blocks(AssistantMarkdown.live(tail), reusing: tailBlocks)
        let next = settledBlocks + tailBlocks
        if next != blocks { blocks = next }
        drawn = count
        if !writing && !blocks.isEmpty { writing = true }
    }
}

/// The assistant's presentation state, as Android's AssistantController. Providers, tools,
/// history, validation and proposals live in Rust (`assistant_*` services); this class only
/// follows them. One instance serves the chat and its settings and follows the services' events
/// itself, so a conversation and the message being written survive closing the sheet.
@MainActor @Observable
final class AssistantController {
    static let shared = AssistantController()

    private(set) var status: JSON?
    /// The status couldn't be read, and there's none from before to go by.
    private(set) var statusFailed = false
    private(set) var models: [JSON] = []
    private(set) var threads: [JSON] = []
    private(set) var thread: JSON?
    private(set) var entries: [AssistantEntry] = []
    private(set) var running = false
    private(set) var attachments: [JSON] = []
    private(set) var busy: Set<String> = []
    /// The action running on a proposal card, by the proposal's id: only that card's button spins.
    private(set) var cardWork: [String: String] = [:]
    /// The person's choices on proposal cards that the service doesn't have yet, by the
    /// proposal's id (`ProposalChoices`): a card shows them at once, and they're sent in one
    /// call a moment after the last of them.
    private(set) var choices: [String: JSON] = [:]
    /// The reply as it streams in, shown at a steady pace and read as Markdown like a finished
    /// one; only the live reply reads its words, so they don't redraw the history.
    let reveal = AssistantReveal()
    /// The latest line of the model's thinking, while it thinks: gone once words arrive or the
    /// round moves on.
    private(set) var thinking = ""
    /// What the assistant is doing now ("Looking at October"), shown while no text is arriving.
    private(set) var activity = ""
    /// The message being written. It's kept here, with the transactions selected for it, so
    /// swiping the sheet away doesn't lose it; each conversation has its own.
    var draft = ""
    private(set) var selected: [String] = []
    /// How many transactions another screen handed over when only the first 200 could be attached.
    private(set) var selectionTotal: Int?
    /// Changes when another conversation is opened or started, and not when a new one gets its
    /// id with its first message: the conversation's scroll view is rebuilt only for the former.
    private(set) var conversation = 0
    /// A reply finished or a card arrived while the assistant wasn't on screen.
    private(set) var unseen = false
    var error: String?
    var notice: String?
    /// A failure of something nobody asked for (reading the conversation again, a refresh on
    /// coming back), said in a line of the assistant instead of an alert.
    private(set) var quiet = AssistantQuiet()
    /// Each card's page of rows, and the finished cards opened to read.
    let cards = AssistantCards()
    /// The notice that offers Undo, and the budget revision its change left. The notice offers
    /// it only while it's the one showing and the budget hasn't changed since.
    private(set) var undoNotice: (text: String, revision: String)?
    /// The notice of an import whose new transactions still need a category, and the request
    /// that hands them to the assistant ("Categorize with the assistant"), as on Android.
    private(set) var categorizeNotice: (text: String, request: AssistantRequest)?
    /// Counts applied proposals and finished imports, for a success haptic.
    private(set) var successes = 0
    /// A message on its way, shown in the conversation at once (`echo`).
    private(set) var sent: AssistantSent?

    var threadId: String { thread?.text("id") ?? "" }
    /// The card whose change the budget's Undo would take back, as the conversation's view
    /// names it; empty when it's none of this conversation's.
    var undoable: String { thread?.text("undoable") ?? "" }
    /// What's waiting in the budget that the assistant can help with, offered under the last
    /// reply: each is a button's words (`text`) and the message it sends (`prompt`).
    var next: [JSON] { thread?.rows("next") ?? [] }
    var ready: Bool { status?.flag("ready") == true }
    /// Ready, or another service is connected and only its model is still to be chosen.
    var reached: Bool { status.map(Self.reached) == true }
    private static func reached(_ status: JSON) -> Bool { status.flag("connected", status.flag("ready")) }
    /// The message being written can go: the assistant is ready, nothing is being sent or
    /// attached, and there are words or a file to send.
    var canSend: Bool {
        ready && !busy.contains("send") && !busy.contains("attach")
            && (!draft.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty || !attachments.isEmpty)
    }
    var provider: String { status?.text("provider", "chatgpt") ?? "chatgpt" }
    var signingIn: Bool { busy.contains("signIn") || status?.flag("signingIn") == true }
    /// The notice of what gets sent hasn't been read for the chosen service yet.
    var noticeDue: Bool { status?.flag("noticeDue") == true }

    @ObservationIgnored private weak var store: BudgetStore?
    @ObservationIgnored private var identity: String?
    @ObservationIgnored private var connected = false
    /// The wait before a card's choices are sent, and the call sending them, by proposal id.
    @ObservationIgnored private var choiceTimers: [String: Task<Void, Never>] = [:]
    @ObservationIgnored private var revising: [String: Task<Void, Error>] = [:]
    @ObservationIgnored private let stream = AssistantStreamBuffer()
    @ObservationIgnored private var streamPublish: Task<Void, Never>?
    /// A finished message is in the buffer's past: keep showing it until the reloaded thread has it.
    @ObservationIgnored private var replyPending = false
    /// The live reply's text as it should show, and the one reading of it into blocks under way.
    @ObservationIgnored private var reload: Task<Void, Never>?
    @ObservationIgnored private var presentation: AssistantThreadPresentation?
    @ObservationIgnored private var generation = 0
    /// Changes when the message being written is swapped for another conversation's: a file
    /// still being read then belongs to no message.
    @ObservationIgnored private var drafting = 0
    @ObservationIgnored private var loadRequest = 0
    /// The open conversation was opened while its reply ran: what's left of the round under way
    /// would show as a fragment, so the live text waits for the next round.
    @ObservationIgnored private var joined = false
    /// The replies written live while the assistant was open: each stays whole once finished.
    @ObservationIgnored private var written = AssistantWritten()
    @ObservationIgnored private var signInCancelled = false
    /// The messages being written in the conversations that aren't open, by conversation id
    /// ("" is a new conversation).
    @ObservationIgnored private var drafts: [String: AssistantDraft] = [:]
    /// The requests from other screens that have been carried out (`begin`), and the files of
    /// one already uploaded for the message being written.
    @ObservationIgnored private var carriedOut: Set<UUID> = []
    @ObservationIgnored private var requestFiles: Set<URL> = []
    /// How many of the assistant's sheets are on screen.
    @ObservationIgnored private var presented = 0
    /// The reply under way has written something to announce when it's done.
    @ObservationIgnored private var replied = false
    @ObservationIgnored private var inBackground = false
    @ObservationIgnored private var backgroundID: UIBackgroundTaskIdentifier = .invalid

    init() {
        // The conversation follows its events whether or not the sheet is up. They're posted on
        // the main thread (HostEvents), where this class lives.
        _ = NotificationCenter.default.addObserver(forName: .urbudgetHostEvent, object: nil, queue: .main) { [weak self] notification in
            guard let event = notification.hostEvent else { return }
            MainActor.assumeIsolated {
                guard let self else { return }
                self.receive(event.name, event.payload)
            }
        }
    }

    /// Called by the screens: the budget whose conversations and services to use. Another
    /// budget's conversation, and the message being written in it, never stay after switching budgets.
    func connect(_ store: BudgetStore) {
        self.store = store
        if connected && identity != store.identity {
            // Choices not yet sent were for the other budget's cards: they have nowhere to go here.
            dropChoices()
            // Its unsent messages go too, with the files that waited on them.
            for kept in drafts.values { detach(kept.attachments.map { $0.text("id") }) }
            drafts = [:]
            dropAttachments()
            clearDraft()
            close(aside: false)
            threads = []
            quiet.clear()
        }
        connected = true
        identity = store.identity
    }

    /// The assistant's sheet came on screen or left it. While it's on screen nothing is unseen.
    func shown(_ visible: Bool) {
        presented = max(0, presented + (visible ? 1 : -1))
        if presented > 0 && unseen { unseen = false }
    }

    // MARK: Service calls

    /// Saves the notes, or applies or undoes a card's change, as an edit (`BudgetStore.edit`): its
    /// reply patches the budget. One that needs the person's approval (a protected reconciled
    /// entry) is reviewed first and, approved, made again with its key. Nil when declined.
    private func edit(_ method: String, _ params: JSON) async throws -> JSON? {
        guard let store else { throw AppError(String(localized: "Budget services are still starting. Try again.")) }
        do { return try await store.edit(method, params) } catch is ReviewDeclined { return nil }
    }

    private func call(_ method: String, _ params: JSON = [:]) async throws -> JSON {
        guard let store else { throw AppError(String(localized: "Budget services are still starting. Try again.")) }
        return try await store.service(method, params)
    }

    /// Runs `work` once at a time per label, showing its error as Android's operation does: in
    /// an alert, or for `quiet` work (what the person didn't just ask for) in a line of the
    /// assistant, which leaves an alert that's up alone.
    private func operation(_ label: String, quiet: Bool = false, _ work: @escaping @MainActor () async throws -> Void) {
        guard !busy.contains(label) else { return }
        busy.insert(label)
        if !quiet { error = nil }
        Task { @MainActor in
            defer { busy.remove(label) }
            do {
                try await work()
                if quiet { self.quiet.worked(label) }
            } catch is CancellationError {
            } catch {
                if quiet { self.quiet.failed(label, Self.message(error)) } else { self.error = Self.message(error) }
            }
        }
    }

    func dismissQuiet() { quiet.dismiss() }

    private static func message(_ error: Error) -> String {
        let text = error.localizedDescription
        return text.isEmpty ? String(localized: "The assistant could not complete that action.") : text
    }

    private func proposalParams(_ thread: String, _ proposal: String) -> JSON {
        ["threadId": .string(thread), "proposalId": .string(proposal)]
    }

    /// Runs one action of a proposal card and marks that card while it runs: only its buttons
    /// wait, and only the one that asked spins, while other cards carry on. An action given a
    /// `label` (a report, an export) still runs one at a time across the conversation.
    private func card(_ proposal: String, _ action: String, label: String? = nil, _ work: @escaping @MainActor () async throws -> Void) {
        let label = label ?? "card:" + proposal
        guard !busy.contains(label), cardWork[proposal] == nil else { return }
        cardWork[proposal] = action
        operation(label) { [self] in
            defer { cardWork[proposal] = nil }
            try await work()
        }
    }

    // MARK: Loading

    private func loadStatus() async throws {
        let previous = status
        let next: JSON
        do {
            next = try await call("assistant_status")
        } catch {
            if status == nil { statusFailed = true }
            throw error
        }
        if statusFailed { statusFailed = false }
        status = next
        // Another service is connected before a model is chosen from its list, and its address can change.
        if Self.reached(next) && (previous?.text("provider") != next.text("provider") || previous?.text("customAddress") != next.text("customAddress")
                                    || previous.map(Self.reached) != true) {
            operation("models") { [self] in try await loadModels(refresh: false) }
        }
    }

    private func loadModels(refresh: Bool) async throws {
        do {
            models = try await call("assistant_models", ["refresh": .bool(refresh)]).array.filter(\.isObject)
        } catch {
            models = []
            if refresh { throw error }
        }
    }

    private func loadHistory() async throws {
        threads = try await call("assistant_threads").array.filter(\.isObject)
    }

    private func loadThread(_ id: String) async throws {
        let generation = generation
        guard !id.isEmpty, threadId == id else { return }
        loadRequest += 1
        let request = loadRequest
        let value = try await call("assistant_thread", ["id": .string(id)])
        let prior = presentation
        let prepared = await Task.detached(priority: .userInitiated) { AssistantThreadPresentation.make(value, previous: prior) }.value
        // A reply from a conversation left while this request ran must not navigate back, and an
        // older reload must not replace a newer one.
        guard threadId == id, generation == self.generation, request == loadRequest else { return }
        let running = value.flag("running")
        // A finished reply takes the place of the one being shown once that shows whole, so its
        // last words don't jump in. One far behind (the app was away) shows at once instead.
        if (replyPending || !running) && reveal.writing {
            // Off screen no frames come to show the rest, so there is nothing to wait for.
            if inBackground || reveal.behind > 600 { reveal.finish() } else { await reveal.caughtUp() }
            guard threadId == id, generation == self.generation, request == loadRequest else { return }
        }
        presentation = prepared
        if !running { clearStream() }
        thread = prepared.thread
        entries = prepared.entries
        setRunning(running)
        if running {
            replyPending = false
            publishStream()
        } else {
            thinking = ""
        }
    }

    /// Status, history and the open conversation; on appearing and returning to the app.
    func refresh() {
        if statusFailed { statusFailed = false }
        operation("refresh", quiet: true) { [self] in
            do {
                try await loadStatus()
            } catch {
                // With no status to go by, the screen says it couldn't be loaded and offers
                // Try again itself: no alert on top of that.
                if status == nil { return }
                throw error
            }
            try await loadHistory()
            let id = threadId
            if !id.isEmpty && threads.contains(where: { $0.text("id") == id }) {
                try await loadThread(id)
            } else if !id.isEmpty && !running {
                newChat()
            }
        }
    }

    func refreshStatus() { operation("status") { [self] in try await loadStatus() } }

    /// Tool and message bursts need one history fetch, not one per event.
    func reloadThread() {
        guard !threadId.isEmpty, reload == nil else { return }
        reload = Task { @MainActor in
            try? await Task.sleep(for: .milliseconds(80))
            reload = nil
            let id = threadId
            do {
                try await loadThread(id)
                quiet.worked("reload")
            } catch {
                // Nobody asked for this read, and while a reply runs it comes again every second.
                if threadId == id && !(error is CancellationError) { quiet.failed("reload", Self.message(error)) }
            }
        }
    }

    /// The saved conversations, for the history list.
    func reloadHistory() { operation("history", quiet: true) { [self] in try await loadHistory() } }

    /// Whether the reply `text` was written live while the assistant was open: it showed whole
    /// then, and stays whole now.
    func wasWritten(_ text: String) -> Bool { written.contains(text) }

    // MARK: Streaming

    /// An `assistant://event` for the open conversation: tokens, what it's doing, steps,
    /// proposals and the end of a reply.
    private func receive(_ name: String, _ event: JSON) {
        guard name == "assistant://event", !threadId.isEmpty, event.text("threadId") == threadId else { return }
        let type = event.text("type")
        // Anything but text marks the edge of a round: from here its text is whole, and its
        // thinking is done.
        if type != "delta" && type != "thinking" {
            joined = false
            stream.rested()
            if !thinking.isEmpty { thinking = "" }
        }
        switch type {
        case "started":
            replied = false
            setRunning(true)
        case "delta", "thinking":
            // Only a reply under way has a live text. Events are polled, so tokens written just
            // before Stop can arrive after the conversation was read back with that text kept in
            // it, and would show a second time under it. A conversation opened part way through
            // a round shows nothing of that round.
            guard running, !joined else { break }
            // Text is arriving: that says what it's doing better than the last lookup's name.
            if type == "delta" && !activity.isEmpty { activity = "" }
            stream.append(event.text("text"), thinking: type == "thinking")
            scheduleStreamPublish()
        case "activity":
            // As the live text, only for a reply under way: a late one would outlive it.
            if running { activity = event.text("text") }
        case "message", "step", "proposal", "error", "cut", "done":
            if !activity.isEmpty { activity = "" }
            if type == "message" {
                // It was read as it was written: finished, it's shown whole as it was.
                let finished = event.text("text")
                written.add(finished.isEmpty ? reveal.reply : finished)
                // Words that were missed come now, before the finished reply takes its place.
                if !finished.isEmpty { reveal.take(finished) }
                stream.clearReply()
                replyPending = true
                replied = true
            }
            reloadThread()
            if type == "done" { reloadHistory() }
            tell(type, stopped: event.flag("stopped"))
        case "replaced":
            // The assistant made a newer proposal in an earlier one's place. The earlier card's
            // new view takes its place at once (never a second card), and what was being chosen
            // on it has nothing left to change; the newer card comes as a proposal of its own.
            forgetChoices(event["proposal"].text("id"))
            place(event["proposal"])
            reloadThread()
        default:
            // Anything newer: the conversation shows it when it's next read.
            break
        }
    }

    /// Says a finished reply or a new card once: read aloud by VoiceOver, never the text as it
    /// streams, and as the dot on More's Assistant row when the assistant isn't on screen.
    private func tell(_ type: String, stopped: Bool) {
        switch type {
        case "proposal":
            AccessibilityNotification.Announcement(String(localized: "A proposal is ready to review.")).post()
            if presented == 0 { unseen = true }
        case "done":
            // A reply the person stopped, or one that only failed, isn't a reply to announce.
            let written = replied
            replied = false
            guard written, !stopped else { break }
            AccessibilityNotification.Announcement(String(localized: "The assistant replied.")).post()
            if presented == 0 { unseen = true }
        default:
            break
        }
    }

    /// A reply started or ended. While one is written events are read faster, so its text shows
    /// as it's written; when it ends, the time asked of iOS to finish it is given back.
    private func setRunning(_ value: Bool) {
        guard running != value else { return }
        running = value
        HostEvents.shared.fast = value
        if !value {
            if !activity.isEmpty { activity = "" }
            endBackgroundTime()
        }
    }

    private func scheduleStreamPublish() {
        guard streamPublish == nil else { return }
        streamPublish = Task { @MainActor in
            // About ten times a second: often enough to read as writing, and no more often than
            // the text can be read into blocks and drawn.
            try? await Task.sleep(for: .milliseconds(100))
            streamPublish = nil
            if !replyPending { publishStream() }
        }
    }

    private func publishStream() {
        guard let (reply, reasoning) = stream.drain() else { return }
        thinking = reasoning
        reveal.take(reply)
    }

    private func clearStream() {
        streamPublish?.cancel()
        streamPublish = nil
        replyPending = false
        joined = false
        stream.clear()
        reveal.clear()
    }

    // MARK: Leaving the app

    /// The app went to the background. While a reply is being written, asks iOS for time to
    /// finish it, as sync does for its last attempt, and returns true: events are still read
    /// for that time. iOS can end it whenever it likes; the conversation is read back on return.
    func enterBackground() -> Bool {
        inBackground = true
        // No frames come off screen to show the rest at the reveal's pace.
        reveal.finish()
        guard running else { return false }
        if backgroundID == .invalid {
            backgroundID = UIApplication.shared.beginBackgroundTask(withName: "Finish assistant reply") { [weak self] in
                self?.endBackgroundTime()
            }
        }
        return backgroundID != .invalid
    }

    /// The app is in front again: the conversation is read back with whatever was written
    /// meanwhile. A reply that was cut off offers Continue interrupted reply.
    func enterForeground() {
        inBackground = false
        endBackgroundTime()
        if connected && !threadId.isEmpty { reloadThread() }
    }

    private func endBackgroundTime() {
        guard backgroundID != .invalid else { return }
        // Nothing reads events in the background once the reply is over.
        if inBackground { HostEvents.shared.stop() }
        UIApplication.shared.endBackgroundTask(backgroundID)
        backgroundID = .invalid
    }

    // MARK: Conversations

    func dismissError() { error = nil }
    func dismissNotice() { notice = nil }

    /// Says that the assistant's import review imported a statement, as the app's own message
    /// does after a bank file's import: with Undo, while the import is still the budget's last
    /// change (`revision` is the budget's once it was saved).
    func sayImported(_ text: String, revision: String, categorize: AssistantRequest? = nil) {
        notice = text
        undoNotice = (text: text, revision: revision)
        categorizeNotice = categorize.map { (text: text, request: $0) }
    }

    /// Shows no conversation. With `aside`, the open one's unsent message is set aside and a
    /// new conversation's own is brought back; otherwise what's typed, selected and attached
    /// stays in the field.
    private func close(aside: Bool) {
        if aside { keepDraft() }
        leaveChoices()
        generation += 1
        conversation += 1
        clearStream()
        presentation = nil
        thread = nil
        entries = []
        setRunning(false)
        thinking = ""
        if aside { bringDraft() }
    }

    /// The assistant with no conversation open. The one that was open keeps its unsent message.
    func newChat() { close(aside: true) }

    /// A new conversation, as the person asks for one. What's typed, selected and attached
    /// comes along, unless a new conversation's own unsent message is waiting. A reply still
    /// running in the conversation left carries on there.
    func startNew() {
        guard thread != nil else { return }
        close(aside: !(drafts[""]?.isEmpty ?? true))
    }

    func openThread(_ id: String) {
        operation("open") { [self] in try await open(id, aside: true) }
    }

    /// Opens the conversation `id` with `words` added to the message being written in it,
    /// unsent: a link from outside the app that names a conversation and brings words for it.
    /// They're kept with that conversation, as a message left unsent in it is, so they're in
    /// its field once it's the open one, however long it takes to open.
    func openThread(_ id: String, adding words: String) {
        if !words.isEmpty {
            if threadId == id {
                addToDraft(words)
            } else {
                var kept = drafts[id] ?? AssistantDraft()
                kept.text = AssistantDraft.adding(words, to: kept.text)
                drafts[id] = kept
            }
        }
        openThread(id)
    }

    /// Opens the conversation `id`. With `aside`, the one being left keeps its unsent message
    /// and this one's is brought back; otherwise what's typed comes along.
    private func open(_ id: String, aside: Bool) async throws {
        if aside { keepDraft() }
        leaveChoices()
        generation += 1
        conversation += 1
        clearStream()
        presentation = nil
        thread = ["id": .string(id)]
        entries = []
        setRunning(false)
        thinking = ""
        if aside { bringDraft() }
        // Its reply may be part way through a round: only whole rounds are shown from here.
        joined = true
        try await loadThread(id)
    }

    func deleteThread(_ id: String) {
        operation("delete") { [self] in
            _ = try await call("assistant_delete_thread", ["id": .string(id)])
            if threadId == id {
                // Its cards are gone with it, and what was being chosen on them. What's typed
                // for it isn't lost with it.
                dropChoices()
                close(aside: false)
            } else {
                // Another conversation's unsent message goes with it.
                forget(id)
            }
            try await loadHistory()
        }
    }

    func deleteAll() {
        operation("delete") { [self] in
            _ = try await call("assistant_delete_all")
            // Every attached file went too, so no unsent message can keep one. What's typed stays.
            drafts = [:]
            attachments = []
            requestFiles = []
            dropChoices()
            close(aside: false)
            try await loadHistory()
        }
    }

    /// Gives a conversation another title: the open one from its menu, any from the history list.
    func renameThread(_ id: String, to title: String) {
        operation("rename") { [self] in
            _ = try await call("assistant_rename_thread", ["id": .string(id), "title": .string(title)])
            try await loadHistory()
            if threadId == id { try await loadThread(id) }
        }
    }

    /// Carries a conversation that has grown long on in a new one, which begins with what was
    /// said last in this one, and opens it. What's typed comes along.
    func continueInNew() {
        operation("continue") { [self] in
            let from = threadId
            let id = try await call("assistant_continue", ["threadId": .string(from)]).string
            // Another conversation opened meanwhile keeps its own message.
            try await open(id, aside: threadId != from)
            try? await loadHistory()
        }
    }

    // MARK: The message being written

    /// Adds text to the message being written, on a line of its own when there's something
    /// there already: a request from another screen, a suggestion, or a card's Ask for changes.
    func addToDraft(_ text: String) { draft = AssistantDraft.adding(text, to: draft) }

    /// The transactions that go with the next message, as the picker or a × leaves them.
    func select(_ ids: [String]) {
        selected = ids
        selectionTotal = nil
    }

    func clearDraft() {
        draft = ""
        select([])
    }

    /// Whether `request` is still to be carried out: true the first time it's asked about, and
    /// never again. A view is made with the same request each time its sheet comes back (the
    /// sheet closes while the window has room for the assistant beside the app, and returns when
    /// it hasn't), and each of them would otherwise send a widget's question again, open its
    /// conversation again, or put the request's words in the field again.
    func begin(_ request: AssistantRequest) -> Bool { carriedOut.insert(request.id).inserted }

    /// What another screen asks about (its words, its selected transactions, its file) goes to
    /// the message being written, in a conversation of its own unless the open one has nothing
    /// in it yet. A selection over 200 is cut to its first 200 here, with the count kept for the
    /// sentence by the field. The same request is taken once, and a file already uploaded for the
    /// message being written isn't uploaded again.
    func take(_ request: AssistantRequest) {
        guard begin(request) else { return }
        // A request that only says where it's asked from (a bar's Assistant button) keeps the open
        // conversation, as Android's does; one that hands something over starts its own.
        let handsOver = !request.text.isEmpty || !request.selected.isEmpty || !request.files.isEmpty || request.importing != nil
        if handsOver && (!entries.isEmpty || running) { newChat() }
        if !request.selected.isEmpty {
            let capped = AssistantSelection.capped(request.selected)
            selected = capped.ids
            selectionTotal = capped.total
        }
        if !request.text.isEmpty { addToDraft(request.text) }
        let files = request.files.filter { !requestFiles.contains($0) }
        if !files.isEmpty { attach(files: files, fromRequest: true) }
    }

    /// Keeps the message being written with the conversation being left: its words, its
    /// selected transactions and its files, which wait with the service until they're sent.
    private func keepDraft() {
        let kept = AssistantDraft(text: draft, selected: selected, total: selectionTotal, attachments: attachments)
        drafts[threadId] = kept.isEmpty ? nil : kept
    }

    /// Brings back the message that was being written in the conversation now open.
    private func bringDraft() {
        let kept = drafts.removeValue(forKey: threadId) ?? AssistantDraft()
        drafting += 1
        draft = kept.text
        selected = kept.selected
        selectionTotal = kept.total
        attachments = kept.attachments
        requestFiles = []
    }

    /// Forgets the unsent message of a conversation that's gone, with its files.
    private func forget(_ id: String) {
        guard let kept = drafts.removeValue(forKey: id) else { return }
        detach(kept.attachments.map { $0.text("id") })
    }

    // MARK: Settings

    /// The settings being saved, by their key. A switch or a picker shows its new value meanwhile:
    /// showing the saved one until the status is read again, it sprang back and then over.
    private(set) var saving: [String: JSON] = [:]

    /// `done` runs once the change is saved and the status read again.
    func settings(_ change: JSON, done: (@MainActor () -> Void)? = nil) {
        // One change at a time (`operation`): one made while another is being saved isn't taken,
        // and its control goes back to what's saved.
        guard !busy.contains("settings") else { return }
        var fields: [String: JSON] = [:]
        if case .object(let object) = change { fields = object }
        saving.merge(fields) { _, new in new }
        operation("settings") { [self] in
            // Saved or not, the status is what's true again.
            defer { for (key, value) in fields where saving[key] == value { saving[key] = nil } }
            _ = try await call("assistant_settings", ["change": change])
            try await loadStatus()
            done?()
        }
    }

    func refreshModels() { operation("models") { [self] in try await loadModels(refresh: true) } }

    /// Starts ChatGPT sign-in. The service asks the app to show ChatGPT's page (host://open-url)
    /// and waits on its one-time 127.0.0.1 listener until the page redirects back or it's cancelled.
    /// `done` runs only when it signed in.
    func signIn(done: (@MainActor () -> Void)? = nil) {
        signInCancelled = false
        operation("signIn") { [self] in
            if var shown = status {
                shown["signingIn"] = true
                status = shown
            }
            defer { NotificationCenter.default.post(name: .assistantSignInFinished, object: nil) }
            do {
                _ = try await call("assistant_sign_in")
                try? await loadStatus()
                done?()
            } catch {
                try? await loadStatus()
                // Cancelling here is the person's own choice, not a failure to report.
                if !signInCancelled { throw error }
            }
        }
    }

    func cancelSignIn() {
        signInCancelled = true
        operation("cancel") { [self] in
            _ = try await call("assistant_cancel_sign_in")
            try await loadStatus()
        }
    }

    func signOut() {
        operation("signOut") { [self] in
            do {
                _ = try await call("assistant_sign_out")
            } catch {
                try? await loadStatus()
                throw error
            }
            try await loadStatus()
        }
    }

    /// Checks the key with its provider and keeps it in the sealed vault. The key goes only to
    /// the service; `done` lets the form clear its field. `at` is another service's address, and
    /// its model by name where it doesn't list any.
    func setKey(provider: String, key: String, at: JSON? = nil, done: @escaping @MainActor () -> Void) {
        operation("key") { [self] in
            var arguments: JSON = ["provider": .string(provider), "key": .string(key)]
            if let at { arguments["at"] = at }
            _ = try await call("assistant_set_key", arguments)
            done()
            try await loadStatus()
        }
    }

    func forgetKey(provider: String) {
        operation("key") { [self] in
            _ = try await call("assistant_forget_key", ["provider": .string(provider)])
            try await loadStatus()
        }
    }

    /// One of the service's fixed pages ("usage", "disconnect", "openaiKeys", "anthropicKeys"),
    /// shown through the app's host://open-url handler.
    func openLink(_ link: String) {
        operation("link") { [self] in _ = try await call("assistant_open", ["link": .string(link)]) }
    }

    /// Saves the budget's notes for the assistant, always as the whole list: one change to the
    /// budget, which is read again with it as an applied proposal's is. `done` gets nil once
    /// it's saved, or why it wasn't (the service says when there are too many).
    func saveNotes(_ notes: [String], done: @escaping @MainActor (String?) -> Void) {
        guard !busy.contains("notes") else { return }
        busy.insert("notes")
        Task { @MainActor in
            defer { busy.remove("notes") }
            do {
                _ = try await edit("assistant_notes_commit", ["notes": JSON(notes)])
                done(nil)
            } catch {
                done(Self.message(error))
            }
        }
    }

    // MARK: Attachments

    /// Files chosen in Files, read and sent to the service one by one. One that came with
    /// another screen's request is remembered once it's up, so asking again doesn't upload it twice.
    func attach(files: [URL], fromRequest: Bool = false) {
        operation("attach") { [self] in
            let drafting = drafting
            for url in files {
                guard attachments.count < AssistantAttachments.limit else { throw AppError(String(localized: "Attach up to five files per message.")) }
                let file = try await Task.detached(priority: .userInitiated) { () throws -> (name: String, data: Data) in
                    let read = try AssistantAttachments.read(url)
                    return AssistantAttachments.prepare(name: read.name, data: read.data)
                }.value
                try await upload(file.name, file.data, drafting: drafting)
                if fromRequest && drafting == self.drafting { requestFiles.insert(url) }
            }
        }
    }

    /// Photos from the library: formats the service reads stay as they are, others become JPEG.
    func attach(photos: [PhotosPickerItem]) {
        operation("attach") { [self] in
            let drafting = drafting
            for item in photos {
                guard attachments.count < AssistantAttachments.limit else { throw AppError(String(localized: "Attach up to five files per message.")) }
                guard let data = try await item.loadTransferable(type: Data.self) else {
                    throw AppError(String(localized: "This photo couldn't be read. Choose another, or attach it as a file."))
                }
                guard data.count <= AssistantAttachments.maxBytes * 2 else { throw AppError(String(localized: "Choose a photo smaller than 50 MiB.")) }
                let type = item.supportedContentTypes.first { $0.conforms(to: .image) }
                let number = attachments.count + 1
                let file = try await Task.detached(priority: .userInitiated) {
                    try AssistantAttachments.photo(data, type: type, number: number)
                }.value
                guard file.data.count <= AssistantAttachments.maxBytes else { throw AppError(String(localized: "Choose a file smaller than 25 MiB.")) }
                try await upload(file.name, file.data, drafting: drafting)
            }
        }
    }

    /// Pages scanned with the camera, each sent as a photo is: JPEG, at most 2,400 pixels.
    func attach(scans: [UIImage]) {
        // Made JPEG here, where the scan's images are, before anything else is done with them:
        // only the pages there is room for, and one more so the rest are said to be left out.
        let room = max(0, AssistantAttachments.limit - attachments.count)
        let pages = scans.prefix(room + 1).compactMap { $0.jpegData(compressionQuality: 0.9) }
        operation("attach") { [self] in
            let drafting = drafting
            for page in pages {
                guard attachments.count < AssistantAttachments.limit else { throw AppError(String(localized: "Attach up to five files per message.")) }
                let number = attachments.count + 1
                let file = try await Task.detached(priority: .userInitiated) {
                    try AssistantAttachments.photo(page, type: .jpeg, number: number)
                }.value
                guard file.data.count <= AssistantAttachments.maxBytes else { throw AppError(String(localized: "Choose a file smaller than 25 MiB.")) }
                try await upload(file.name, file.data, drafting: drafting)
            }
        }
    }

    private func upload(_ name: String, _ data: Data, drafting: Int) async throws {
        let encoded = await Task.detached(priority: .userInitiated) { data.base64EncodedString() }.value
        let meta = try await call("assistant_attach", ["name": .string(name), "data": .string(encoded)])
        if drafting == self.drafting && attachments.count < AssistantAttachments.limit {
            attachments.append(meta)
        } else {
            // It went on no message: another conversation's message took the field while the
            // file was read.
            detach([meta.text("id")])
        }
    }

    func removeAttachment(_ id: String) {
        attachments.removeAll { $0.text("id") == id }
        // Taken off by hand: a request that brings the file again may attach it again.
        requestFiles = []
        // A message being sent takes its files with it; only one still waiting is forgotten.
        if !busy.contains("send") { detach([id]) }
    }

    /// Takes every file off the message being written: another budget's assistant has no use for them.
    private func dropAttachments() {
        let ids = attachments.map { $0.text("id") }
        drafting += 1
        attachments = []
        requestFiles = []
        if !busy.contains("send") { detach(ids) }
    }

    /// Has the service forget files taken off a message before it was sent: they wait in its
    /// staging folder until Send. A failure isn't shown; the service clears that folder itself
    /// in a later session.
    private func detach(_ ids: [String]) {
        let ids = ids.filter { !$0.isEmpty }
        guard !ids.isEmpty else { return }
        Task { @MainActor in
            for id in ids { _ = try? await call("assistant_detach", ["id": .string(id)]) }
        }
    }

    // MARK: Messages

    /// Sends the message being written with what goes with it (`screen`, from `AssistantWith`).
    /// Once it's sent, the field keeps only what was typed since and the selection is used up;
    /// `done` then lets the screen start the next message with everything on it again.
    /// With `preset`, those words are sent for the person instead (a question's answer, a next
    /// step, a card asked for again): the message being written and its files stay as they are.
    func send(_ preset: String? = nil, screen: JSON, with line: JSON = .null, done: @escaping @MainActor () -> Void) {
        let text = preset ?? draft
        guard !busy.contains("send") else { return }
        guard screen["selected"].array.count <= AssistantSelection.limit else {
            error = String(localized: "Select up to 200 transactions per message.")
            return
        }
        // The conversation and the field answer the tap, not the service: the message shows at
        // once in the place its entry will take, and what was typed and attached leaves the
        // field now. They go back there if it doesn't go.
        let files = preset == nil ? attachments : []
        sent = AssistantSent(text: text, with: line, attachments: files.map { ["name": $0["name"], "kind": $0["kind"]] },
                             after: entries.count, conversation: conversation)
        if preset == nil {
            draft = ""
            attachments = []
        }
        let drafted = drafting
        operation("send") { [self] in
            var delivered = false
            defer { if sent?.text == text { sent = nil } }
            do {
                let generation = generation
                // The assistant reads the cards as the person left them: choices still waiting go first.
                for proposal in Array(choices.keys) { try? await settleChoices(proposal) }
                guard generation == self.generation else { return }
                clearStream()
                thinking = ""
                let params: JSON = ["threadId": threadId.isEmpty ? .null : .string(threadId), "text": .string(text),
                                    "attachments": JSON(files.map { $0.text("id") }), "screen": screen]
                let result = try await call("assistant_send", params).string
                delivered = true
                guard generation == self.generation else { return }
                if threadId != result { thread = ["id": .string(result)] }
                setRunning(true)
                if preset == nil { requestFiles = [] }
                select([])
                done()
                try await loadThread(result)
                try await loadHistory()
            } catch {
                // It didn't go: what was typed and attached is back in the field to send again,
                // unless the field has been given another message meanwhile.
                if !delivered && preset == nil && drafted == drafting {
                    if draft.isEmpty { draft = text }
                    if self.attachments.isEmpty { self.attachments = files }
                }
                throw error
            }
        }
    }

    /// The message just sent, as an entry in the place its own will take, until the
    /// conversation the service gives back has it (`AssistantSent`).
    var echo: AssistantEntry? {
        guard let sent, sent.waiting(entries: entries.count, conversation: conversation) else { return nil }
        return sent.entry
    }

    /// Asks again after an error or an interrupted reply, and for the rest of a reply that was
    /// cut short, without a new message.
    func retry(screen: JSON) {
        operation("send") { [self] in
            let id = threadId
            _ = try await call("assistant_retry", ["threadId": .string(id), "screen": screen])
            try await loadThread(id)
        }
    }

    func stop() {
        // What has come shows at once: the reply ends where it was stopped.
        reveal.finish()
        operation("stop") { [self] in
            let id = threadId
            _ = try await call("assistant_stop", ["threadId": .string(id)])
            try await loadThread(id)
        }
    }

    // MARK: Proposals

    /// A proposal card of the open conversation, as the service last showed it.
    private func shownCard(_ proposal: String) -> JSON? {
        entries.first { $0.kind == "proposal" && $0.json["proposal"].text("id") == proposal }?.json["proposal"]
    }

    /// Puts a card's newer view (from an event, or from a call that returns the card) in the
    /// open conversation in place of the one it shows: the card changes where it is.
    private func place(_ proposal: JSON) {
        let id = proposal.text("id")
        guard proposal.isObject, !id.isEmpty, var shown = thread else { return }
        var rows = shown["entries"].array
        guard let index = rows.firstIndex(where: { $0.text("kind") == "proposal" && $0["proposal"].text("id") == id }) else { return }
        rows[index]["proposal"] = proposal
        shown["entries"] = .array(rows)
        let prepared = AssistantThreadPresentation.make(shown, previous: presentation)
        presentation = prepared
        thread = prepared.thread
        entries = prepared.entries
    }

    /// The budget changed while the conversation is on screen. A change that waits is made
    /// again on it when the conversation is read, and the budget's own Undo and Redo move an
    /// applied card between applied and undone: with such a card, the conversation is read again.
    func budgetChanged() {
        guard entries.contains(where: { $0.kind == "proposal" && AssistantCard.followsBudget($0.json["proposal"]) }) else { return }
        reloadThread()
    }

    /// Rechecks the proposal against the budget as it is now, then commits it as one change:
    /// the service saves the budget first and marks the card applied after. Choices still
    /// waiting on the card go to the service first. A proposal the budget has moved past comes
    /// back changed instead, and its card says why: the card is the one place that's said.
    func apply(_ proposal: String) {
        card(proposal, "apply") { [self] in
            let id = threadId
            try await settleChoices(proposal)
            let outcome: JSON
            do {
                guard let reviewed = try await edit("assistant_apply_commit", proposalParams(id, proposal)) else {
                    // Declined at its review: nothing was saved, and the card stays to apply later.
                    if threadId == id { try await loadThread(id) }
                    return
                }
                outcome = reviewed
            } catch {
                // Where the card stands is read again before the error shows.
                if threadId == id { try? await loadThread(id) }
                throw error
            }
            guard threadId == id else { return }
            // The card folds to what became of it, and the notice comes down over the
            // conversation, both moving there rather than snapping.
            withAnimation(.snappy) {
                place(outcome["proposal"])
                if !outcome["patch"].isNull {
                    notice = String(localized: "Proposal applied")
                    successes += 1
                }
            }
            try await loadThread(id)
        }
    }

    /// Takes an applied proposal's change back. The service allows it only while that change is
    /// still the budget's latest, and says so when it isn't; the budget's revision goes with the
    /// call as `expectedToken` (`BudgetStore.edit`).
    func undo(_ proposal: String) {
        card(proposal, "undo") { [self] in
            let id = threadId
            do {
                // Declined at its review (a protected reconciled entry): the change and the card stay.
                guard let outcome = try await edit("assistant_undo_commit", proposalParams(id, proposal)) else { return }
                if threadId == id { withAnimation(.snappy) { place(outcome["proposal"]) } }
            } catch {
                // Whether it can still be undone is read again before the error shows.
                if threadId == id { try? await loadThread(id) }
                throw error
            }
            if threadId == id { try await loadThread(id) }
        }
    }

    /// Records where a card stands (`assistant_mark`) and shows the card as the service has it
    /// then. A step that can't follow from where the card stands is refused: the conversation
    /// is read again, and the service's reason shows.
    private func mark(_ thread: String, _ proposal: String, _ status: String, note: String? = nil) async throws {
        do {
            var params = proposalParams(thread, proposal)
            params["status"] = .string(status)
            if let note { params["note"] = .string(note) }
            let marked = try await call("assistant_mark", params)
            if threadId == thread { place(marked) }
        } catch {
            if threadId == thread { try? await loadThread(thread) }
            throw error
        }
        if threadId == thread { try await loadThread(thread) }
    }

    /// Sets a card aside. A thing the assistant made (a report, a spreadsheet, a converted
    /// file, figures) is removed the same way.
    func discard(_ proposal: String) {
        card(proposal, "discard") { [self] in
            let id = threadId
            // What was being chosen on it has nothing left to change; a call already sending
            // some of it finishes first, so it isn't refused by a card that's gone.
            forgetChoices(proposal)
            _ = try? await revising[proposal]?.value
            try await mark(id, proposal, "discarded")
        }
    }

    /// Puts a discarded, removed or replaced card back to wait again.
    func restore(_ proposal: String) {
        card(proposal, "restore") { [self] in try await mark(threadId, proposal, "proposed") }
    }

    /// The bank-file review imported a converted statement, or an import applied a card's
    /// fixes: its card is done. `note` says which of the fixes didn't take, when some didn't.
    func imported(thread: String, proposal: String, note: String? = nil) {
        successes += 1
        card(proposal, "mark") { [self] in try await mark(thread, proposal, "applied", note: note) }
    }

    /// A `fix` card as the service has it once the choices still waiting on it are sent: what
    /// its import applies. `done` gets the conversation's id and the card.
    func whenSettled(_ proposal: String, done: @escaping @MainActor (String, JSON) -> Void) {
        card(proposal, "apply") { [self] in
            let id = threadId
            try await settleChoices(proposal)
            guard threadId == id, let settled = shownCard(proposal) else { return }
            done(id, settled)
        }
    }

    // MARK: Choices on a card

    /// The person's choices on a card as they stand: those still waiting to be sent, else the
    /// ones the service made the card with.
    func choicesNow(_ proposal: String) -> JSON {
        choices[proposal] ?? shownCard(proposal)?["choices"] ?? .null
    }

    /// Keeps the person's choices on a card (`ProposalChoices`: rows left out, categories or
    /// amounts given). The card shows them at once. They go to the service in one call, about
    /// 600 ms after the last of them or at once with `now`, and always before Apply.
    func choose(_ proposal: String, _ revision: JSON, now: Bool = false) {
        guard !threadId.isEmpty, cardWork[proposal] == nil else { return }
        choices[proposal] = revision
        choiceTimers[proposal]?.cancel()
        choiceTimers[proposal] = Task { @MainActor in
            if !now { try? await Task.sleep(for: .milliseconds(600)) }
            // Another choice was made meanwhile: its own wait sends them all.
            guard !Task.isCancelled else { return }
            choiceTimers[proposal] = nil
            do {
                try await settleChoices(proposal)
            } catch {
                if !(error is CancellationError) { self.error = Self.message(error) }
            }
        }
    }

    /// Has the service make a card again with every choice made on it so far, and waits for
    /// that: what Apply does first, and the wait after the last choice.
    private func settleChoices(_ proposal: String) async throws {
        choiceTimers[proposal]?.cancel()
        choiceTimers[proposal] = nil
        // A call on its way took the choices as they were then; those made since go in another.
        while let sending = sendChoices(proposal) { try await sending.value }
    }

    /// The call sending a card's waiting choices: the one on its way, or a new one. There is
    /// one `assistant_revise` per card at a time. Nil when the service has every choice.
    private func sendChoices(_ proposal: String) -> Task<Void, Error>? {
        if let running = revising[proposal] { return running }
        guard let revision = choices[proposal], !threadId.isEmpty else { return nil }
        let id = threadId
        let sending = Task { @MainActor () async throws -> Void in
            // Cleared before anyone waiting on this call carries on, so they never find it again.
            defer { revising[proposal] = nil }
            do {
                var params = proposalParams(id, proposal)
                params["revision"] = revision
                let revised = try await call("assistant_revise", params)
                // The conversation was left meanwhile, and its waiting choices with it.
                guard threadId == id else { return }
                place(revised)
                // Choices made while it ran stay, for the next call.
                if choices[proposal] == revision { choices[proposal] = nil }
            } catch {
                // The card goes back to what the service has of it.
                if threadId == id { choices[proposal] = nil }
                throw error
            }
        }
        revising[proposal] = sending
        return sending
    }

    /// Forgets the choices waiting on a card, unsent.
    private func forgetChoices(_ proposal: String) {
        choiceTimers[proposal]?.cancel()
        choiceTimers[proposal] = nil
        if choices[proposal] != nil { choices[proposal] = nil }
    }

    /// Forgets every card's waiting choices, unsent: another budget's, or a deleted conversation's.
    private func dropChoices() {
        for timer in choiceTimers.values { timer.cancel() }
        choiceTimers = [:]
        if !choices.isEmpty { choices = [:] }
        // Its cards start as the service has them when it's opened again.
        cards.clear()
    }

    /// The conversation is being left. The choices still waiting on its cards go to the service
    /// as they are, so its cards have them when it's opened again; a failure isn't shown.
    private func leaveChoices() {
        let id = threadId
        let waiting = choices
        dropChoices()
        guard !id.isEmpty else { return }
        for (proposal, revision) in waiting {
            Task { @MainActor in
                var params = proposalParams(id, proposal)
                params["revision"] = revision
                _ = try? await call("assistant_revise", params)
            }
        }
    }

    // MARK: A card's files

    func report(_ proposal: String, done: @escaping @MainActor (JSON) -> Void) {
        card(proposal, "report", label: "report") { [self] in done(try await call("assistant_report", proposalParams(threadId, proposal))) }
    }

    func importFile(_ proposal: String, done: @escaping @MainActor (JSON, String) -> Void) {
        card(proposal, "import", label: "import") { [self] in
            let thread = threadId
            done(try await call("assistant_import", proposalParams(thread, proposal)), thread)
        }
    }

    func saveImport(_ proposal: String, done: @escaping @MainActor (String) -> Void) {
        card(proposal, "export", label: "export") { [self] in done(try await call("assistant_save_import", proposalParams(threadId, proposal)).string) }
    }

    /// Writes the workbook (or a report's tables) in the budget's exports folder and returns its
    /// path. The app previews or shares the file itself, so `open` is never asked of the service.
    /// `opening` says which of the card's two buttons asked, for the one that spins.
    func spreadsheet(_ proposal: String, opening: Bool, done: @escaping @MainActor (String) -> Void) {
        card(proposal, opening ? "open" : "export", label: "export") { [self] in
            var params = proposalParams(threadId, proposal)
            params["open"] = false
            done(try await call("assistant_spreadsheet", params).string)
        }
    }

    /// Keeps the person's thumb on a reply (`up`), or takes it off (nil). `index` is the reply's
    /// place in the conversation, as its entry gives it. Thumbs stay on this device.
    func rate(_ index: Int64, up: Bool?) {
        operation("rate") { [self] in
            let id = threadId
            let thumb: JSON = up.map(JSON.bool) ?? .null
            _ = try await call("assistant_rate", ["threadId": .string(id), "index": .int(index), "up": thumb])
            try await loadThread(id)
        }
    }

    /// Sends UrBudget only what the person left in the report's fields: the reply's text, and
    /// their explanation with the details under it. `done` gets the report's reference, for the
    /// form to keep on screen.
    func reportReply(text: String, reason: String, done: @escaping @MainActor (String) -> Void) {
        operation("reportReply") { [self] in
            done(try await call("assistant_report_reply", ["text": .string(text), "reason": .string(reason)]).string)
        }
    }
}
