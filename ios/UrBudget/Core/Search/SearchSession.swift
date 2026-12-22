import Foundation
import Observation

/// What the scene is when search is asked for: the context every request carries, read from the
/// store, sync and the device by the host (`SearchHost`), so the session never reads them itself.
struct SearchEnvironment: Hashable, Sendable {
    var scene: String
    var profile = ""
    /// The library id and committed save token of the open budget; nil with none.
    var budgetId: String?
    var token = ""
    var access: SearchAccess = .noBudget
    var language = "en"
    var hideAmounts = false
    var viewMonth: String
    var today: String
    var dateFormat: String?
    var decimal: String?
    var page = SearchPageContext()
    var capabilities: [String] = SearchRoutes.capabilities(signedIn: false)

    /// The wire context, with this app's handler list and titles.
    func context(handlers: [SearchHandlerInfo]) -> SearchContextWire {
        SearchContextWire(scene: scene, profile: profile,
                          budget: budgetId.map { SearchBudgetIdentity(id: $0, token: token) },
                          access: access, platform: .ios, capabilities: capabilities, handlers: handlers, language: language,
                          formatting: SearchFormatting(dateFormat: dateFormat, decimal: decimal),
                          privacy: SearchPrivacy(hideAmounts: hideAmounts),
                          calculation: SearchCalculation(viewMonth: viewMonth, asOfMonth: String(today.prefix(7)), asOfDate: today),
                          page: page)
    }

    /// The same budget, profile and access: what a session may resume or refresh in place.
    func sameIdentity(as other: SearchEnvironment) -> Bool {
        budgetId == other.budgetId && profile == other.profile && access == other.access && scene == other.scene
    }
}

/// Where search was opened: restored by Close, kept while results are opened (plan section 3,
/// "Protect the original task").
struct SearchOrigin: Hashable, Sendable {
    var tab: AppTab
    var page: String
    var accountId: String?
    var categoryId: String?
}

/// One window's search: its words, scope and choices, the engine's session and the last page it
/// accepted. Every reply is bound to the session, request number, context key and language epoch
/// of the latest request, and anything else is dropped (contract section 1, "Binding").
///
/// Private text and ids live only here, in memory: never in scene restoration, saved state or
/// logs. Closing (lock, another budget or profile, a minute in the background) clears them.
@MainActor @Observable
final class SearchSession {
    enum Phase: Equatable {
        /// No search: nothing private held.
        case closed
        /// The sheet is up.
        case open
        /// A result is open; Back (or opening search again) brings the same search back.
        case showingResult
    }

    enum Status: Equatable {
        case idle
        case opening
        case ready
        /// The engine couldn't open a session: its `Failure`.
        case unavailable(SearchContract.Failure)
    }

    private(set) var phase: Phase = .closed
    private(set) var status: Status = .idle
    /// The words in the field. Changing them asks again.
    var text = "" { didSet { if text != oldValue { link = nil; expanded = nil; ask() } } }
    var scope: SearchScope = .all { didSet { if scope != oldValue { expanded = nil; ask() } } }
    /// Chips the person chose (a suggestion's period, a filter); never applied without a choice.
    private(set) var chips: [SearchChip] = []
    /// A follow-up chosen under a row ("Spending this month").
    private(set) var link: SearchQueryLink?
    /// The group expanded in place.
    private(set) var expanded: SearchGroupKind?
    /// The last page accepted for the latest request.
    private(set) var page: SearchPageWire?
    /// Rows whose Related links are open.
    var relatedOpen: Set<String> = []
    /// The row at the top of the results when a result was opened, to scroll back to.
    var anchor: String?
    /// Per-field reveals while amounts are hidden: each ends on close, background and another budget.
    private(set) var revealed: Set<String> = []
    /// Covered while the app isn't in front; uncovered only once the session is checked again.
    private(set) var covered = false
    private(set) var origin: SearchOrigin?
    /// The engine's session and the binding of every reply.
    private(set) var opened: SearchOpened?
    private(set) var request: UInt64 = 0

    /// How long a covered session is kept in the background (plan section 6, "App switching").
    static let backgroundLimit: TimeInterval = 60

    /// Whether this session searches a budget: not on Welcome or with an empty library, where only
    /// the app's own pages and Learn are searched (`SearchPageWire.unanswered`).
    var budgetOpen: Bool { environment.map { $0.access != .noBudget } ?? false }

    @ObservationIgnored private let service: SearchService
    @ObservationIgnored private var environment: SearchEnvironment?
    @ObservationIgnored private var handlers: [SearchHandlerInfo]
    @ObservationIgnored private var lifetime: UInt64 = 0
    @ObservationIgnored private var inFlight = false
    @ObservationIgnored private var pending = false
    /// The expanded group's next page, asked for by `more()`; sent with the next request only.
    @ObservationIgnored private var cursor: String?
    /// The request that carried a cursor: its page adds to the rows already shown.
    @ObservationIgnored private var cursorRequest: UInt64?
    /// The same words asked again shortly while a source is still being read (the budget's index
    /// on a cold open or after a refresh): the engine answers `loading` and expects that.
    @ObservationIgnored private var again: Task<Void, Never>?
    /// How long a page that says a source is loading waits before asking again.
    @ObservationIgnored var loadingRetry: Duration = .milliseconds(300)
    @ObservationIgnored private var backgroundSince: Date?
    /// The engine session a refresh is running for, and whether the environment changed again
    /// while it ran (`refresh`).
    @ObservationIgnored private var refreshing: String?
    @ObservationIgnored private var refreshAgain = false
    /// A refresh the engine refused as older than another one is asked again, once.
    @ObservationIgnored private var staleRetried = false
    @ObservationIgnored private let run: @Sendable (@escaping @Sendable () -> Void) -> Void
    /// This app's own sources (saved views, its attention groups), read fresh at each open and
    /// refresh; sent again only when they've changed (`search_sources`).
    @ObservationIgnored var sources: (() -> SearchClientSources?)?
    @ObservationIgnored private var sentSources: String?

    /// `run` does the engine's blocking calls (off the main thread in the app; inline in tests).
    init(service: SearchService, handlers: [SearchHandlerInfo] = SearchRoutes.handlerInfo,
         run: @escaping @Sendable (@escaping @Sendable () -> Void) -> Void = { work in DispatchQueue.global(qos: .userInitiated).async(execute: work) }) {
        self.service = service
        self.handlers = handlers
        self.run = run
    }

    var context: SearchContextWire? { environment.map { $0.context(handlers: handlers) } }
    /// The engine, for revalidating a destination at selection.
    var serviceForResolve: SearchService { service }
    var hideAmounts: Bool { environment?.hideAmounts ?? false }

    // MARK: Opening and closing

    /// Opening search (More's field, Welcome's magnifier, ⌘K): a fresh search in All, unless a
    /// result is open from one (then it comes back).
    func start(origin: SearchOrigin, environment: SearchEnvironment) {
        if phase == .showingResult, let current = self.environment, current.sameIdentity(as: environment) {
            resume(environment)
            return
        }
        if phase != .closed { close() }
        self.origin = origin
        self.environment = environment
        phase = .open
        openSession(environment)
    }

    private func openSession(_ environment: SearchEnvironment) {
        status = .opening
        let context = environment.context(handlers: handlers)
        let token = environment.token
        let service = service
        let sources = self.sources?()
        let opening = lifetime
        let background = run
        sentSources = sources.map(SearchClientSourcesReader.revision)
        run { [weak self] in
            let result = Result { try service.open(context: context, sources: sources, expectedToken: token) }
            Task { @MainActor in
                guard let self, self.lifetime == opening, self.phase != .closed, self.context == context else {
                    if case .success(let stale) = result { background { try? service.close(session: stale.session) } }
                    // A refresh during open had no session to update. Open the latest context once.
                    if let self, self.lifetime == opening, self.phase != .closed, let current = self.environment {
                        self.openSession(current)
                    }
                    return
                }
                self.didOpen(result, for: context)
            }
        }
    }

    private func didOpen(_ result: Result<SearchOpened, Error>, for context: SearchContextWire) {
        guard phase != .closed, self.context == context else { return }
        switch result {
        case .success(let opened):
            self.opened = opened
            status = .ready
            ask()
        case .failure(let error):
            status = .unavailable(SearchContract.Failure(error))
        }
    }

    /// Back from a result, or search opened again over it: the same words, scope, group and place.
    func resume(_ environment: SearchEnvironment? = nil) {
        guard phase == .showingResult else { return }
        phase = .open
        if let current = self.environment, let environment = environment.map({ keepingPage($0, of: current) }), environment != current {
            // The budget moved on (an edit, the day): refresh against the current revision before showing it.
            self.environment = environment
            refresh()
        } else {
            // A view saved or repaired, a sync reported, while the result was open.
            sendSources()
        }
    }

    /// A result was opened: the sheet goes, the search stays for Back.
    func openedResult() {
        guard phase == .open else { return }
        phase = .showingResult
    }

    /// Close, or navigation elsewhere: the engine's session and everything private go.
    func close() {
        lifetime &+= 1
        inFlight = false
        pending = false
        cursor = nil
        cursorRequest = nil
        refreshing = nil
        refreshAgain = false
        if let session = opened?.session {
            let service = service
            run { try? service.close(session: session) }
        }
        phase = .closed
        status = .idle
        again?.cancel()
        again = nil
        opened = nil
        page = nil
        chips = []
        link = nil
        expanded = nil
        relatedOpen = []
        anchor = nil
        revealed = []
        covered = false
        backgroundSince = nil
        environment = nil
        origin = nil
        sentSources = nil
        withoutAsking { text = ""; scope = .all }
    }

    // MARK: Asking

    /// Sends the latest words, at most one request at a time: the newest waits for the one in
    /// flight and then goes, so the engine never queues keystrokes it would drop anyway.
    func ask() {
        guard !suppressed, phase != .closed, opened != nil, let context else { return }
        if inFlight { pending = true; return }
        // While a refresh is on its way the old key is gone: the refreshed session asks again.
        guard let opened, !opened.contextKey.isEmpty else { return }
        request += 1
        var wire = SearchRequestWire(session: opened.session, request: request, text: text)
        wire.link = link
        wire.scope = scope
        wire.filters = chips
        wire.group = expanded
        if expanded != nil { wire.pageSize = 50 }
        // The expanded group's next rows (`more()`): only with the group it was given for.
        if let next = cursor, expanded != nil { wire.cursor = next; cursorRequest = request } else { cursorRequest = nil }
        cursor = nil
        inFlight = true
        let asking = lifetime
        let service = service
        run { [weak self, wire] in
            let result = Result { try service.query(context: context, request: wire) }
            Task { @MainActor in
                guard let self, self.lifetime == asking, self.opened?.session == opened.session else { return }
                if self.opened?.contextKey != opened.contextKey || self.context != context {
                    self.inFlight = false
                    if self.pending { self.pending = false; self.ask() }
                    return
                }
                self.answered(result)
            }
        }
    }

    private func answered(_ result: Result<SearchPageWire, Error>) {
        inFlight = false
        switch result {
        case .success(let page): accept(page)
        case .failure(let error):
            switch SearchContract.Failure(error) {
            case .staleRequest: break
            case .noSession, .staleContext: refresh()
            default: status = .unavailable(SearchContract.Failure(error))
            }
        }
        if pending {
            pending = false
            ask()
        }
    }

    /// Shows `page` only when it answers the latest request of this session, context and language.
    @discardableResult
    func accept(_ page: SearchPageWire) -> Bool {
        guard bound(page) else { return false }
        if page.request == cursorRequest, let shown = self.page, let kind = expanded {
            // The expanded group's next rows, after the ones already shown.
            self.page = Self.appending(page, to: shown, group: kind)
        } else {
            self.page = page
        }
        status = .ready
        askAgainWhileLoading(page)
        return true
    }

    /// A page that says a source is still loading is asked for again until it isn't, unless newer
    /// words, a refresh or closing came first: otherwise words typed before the budget's index was
    /// ready would show "Searching your budget…" until the next keystroke.
    private func askAgainWhileLoading(_ page: SearchPageWire) {
        again?.cancel()
        again = nil
        guard page.sources.contains(where: { $0.state == .loading }) else { return }
        let asked = request, wait = loadingRetry
        again = Task { [weak self] in
            try? await Task.sleep(for: wait)
            guard !Task.isCancelled, let self, self.request == asked, self.phase != .closed else { return }
            self.ask()
        }
    }

    /// The expanded group's next rows, when the page says there are more (`nextCursor`): they're
    /// added under the ones shown, so "Show all" ends with every match, 50 at a time.
    func more() {
        guard expanded != nil, let next = page?.nextCursor else { return }
        cursor = next
        ask()
    }

    /// Whether the expanded group has rows still to come.
    var hasMore: Bool { expanded != nil && page?.nextCursor != nil }

    /// `next`, a cursor's page of `group`, after `shown`'s rows of it: the rest of `shown` as it was.
    static func appending(_ next: SearchPageWire, to shown: SearchPageWire, group: SearchGroupKind) -> SearchPageWire {
        var merged = next
        merged.best = shown.best
        merged.suggestions = shown.suggestions
        merged.interpretation = shown.interpretation
        var groups = shown.groups
        if let index = groups.firstIndex(where: { $0.kind == group }), let added = next.groups.first(where: { $0.kind == group }) {
            let seen = Set(groups[index].hits.map(\.key))
            groups[index].hits += added.hits.filter { !seen.contains($0.key) }
            groups[index].more = added.more
            groups[index].total = added.total ?? groups[index].total
            groups[index].state = added.state
        }
        merged.groups = groups
        return merged
    }

    /// Whether a reply is the latest request's: session, request number, context key and language epoch.
    func bound(_ page: SearchPageWire) -> Bool {
        guard let opened, !page.superseded else { return false }
        return page.session == opened.session && page.request == request && page.contextKey == opened.contextKey
            && page.languageEpoch == opened.languageEpoch
    }

    /// A failed open needs a new session even when the environment is unchanged.
    func retry(_ environment: SearchEnvironment) {
        guard phase != .closed, status != .opening, let current = self.environment, current.sameIdentity(as: environment) else { return }
        if case .unavailable = status { status = .ready }
        if opened == nil {
            let latest = keepingPage(environment, of: current)
            self.environment = latest
            openSession(latest)
        } else if opened?.contextKey.isEmpty == true {
            self.environment = keepingPage(environment, of: self.environment ?? environment)
            refresh()
        } else {
            update(environment)
            ask()
        }
    }

    /// Refresh the prepared session when the budget, language, date or privacy changes.
    func update(_ environment: SearchEnvironment) {
        guard phase != .closed, let current = self.environment else { return }
        guard environment.sameIdentity(as: current) else { close(); return }
        let environment = keepingPage(environment, of: current)
        guard environment != current else { return }
        // Hiding amounts changes what a page may carry (no memo excerpts): the old page goes now.
        if environment.hideAmounts && !current.hideAmounts { page = nil }
        if environment.language != current.language { page = nil }
        self.environment = environment
        revealed = []
        refresh()
    }

    private func refresh() {
        guard let opened, let context else { return }
        let token = environment?.token
        let service = service
        // Until the refreshed key arrives, nothing from the old one is shown.
        self.opened = SearchOpened(session: opened.session, contextKey: "", languageEpoch: opened.languageEpoch, budget: .loading)
        // One at a time: the runner is concurrent, and two refreshes close together (two quick
        // language switches) could reach the engine out of order and leave it on the older context.
        // A change while one runs is sent after it, as the environment is then.
        if refreshing == opened.session { refreshAgain = true; return }
        refreshing = opened.session
        refreshAgain = false
        run { [weak self] in
            let result = Result { try service.refresh(session: opened.session, context: context, expectedToken: token) }
            Task { @MainActor in self?.refreshed(result, for: context, session: opened.session) }
        }
    }

    private func refreshed(_ result: Result<SearchOpened, Error>, for context: SearchContextWire, session: String? = nil) {
        if let session, opened?.session != session { return }
        if let session, refreshing == session {
            refreshing = nil
            if refreshAgain {
                refreshAgain = false
                if phase != .closed, opened?.session == session { refresh(); return }
            }
        }
        guard phase != .closed, self.context == context else { return }
        switch result {
        case .success(let opened):
            staleRetried = false
            self.opened = opened
            status = .ready
            if !sendSources() { ask() }
        case .failure(let error):
            // The engine took another refresh after this one: this one, the latest, asks again
            // rather than showing search as unavailable.
            if SearchContract.Failure(error) == .staleContext, !staleRetried, opened?.session == session {
                staleRetried = true
                refresh()
                return
            }
            if SearchContract.Failure(error) == .noSession, let environment, let origin {
                // The engine let it go: a new session, the same words.
                let words = text, chosen = scope
                close()
                start(origin: origin, environment: environment)
                withoutAsking { text = words; scope = chosen }
                return
            }
            status = .unavailable(SearchContract.Failure(error))
        }
    }

    /// Sends this app's sources when they've changed since they were last sent: the engine answers
    /// with a new context key, and the search asks again under it. Whether it sent.
    @discardableResult
    func sendSources() -> Bool {
        guard phase != .closed, let opened, !opened.contextKey.isEmpty, let context, let sources = self.sources?() else { return false }
        let revision = SearchClientSourcesReader.revision(of: sources)
        guard revision != sentSources else { return false }
        sentSources = revision
        let service = service
        // Until the new key arrives, nothing from the old one is shown.
        self.opened = SearchOpened(session: opened.session, contextKey: "", languageEpoch: opened.languageEpoch, budget: opened.budget)
        run { [weak self] in
            let result = Result { try service.sources(session: opened.session, sources: sources) }
            Task { @MainActor in self?.sourcesSent(result, opened: opened, for: context) }
        }
        return true
    }

    private func sourcesSent(_ result: Result<String, Error>, opened: SearchOpened, for context: SearchContextWire) {
        guard phase != .closed, self.opened?.session == opened.session, self.context == context else { return }
        switch result {
        case .success(let key):
            self.opened = SearchOpened(session: opened.session, contextKey: key, languageEpoch: opened.languageEpoch, budget: opened.budget)
            ask()
        case .failure(let error) where SearchContract.Failure(error) == .noSession:
            refreshed(.failure(error), for: context)
        case .failure:
            // The engine keeps the sources it had; the search goes on under the key it had.
            sentSources = nil
            self.opened = opened
            ask()
        }
    }

    // MARK: Choices

    func choose(_ suggestion: SearchSuggestion) {
        switch suggestion {
        case .correction(let corrected, _): text = corrected
        case .period(let period, _): add(.dateRange(from: period.from, to: period.to))
        case .filter(let chip, _): add(chip)
        case .date, .other: break
        }
    }

    func add(_ chip: SearchChip) {
        guard !chips.contains(chip) else { return }
        chips.append(chip)
        ask()
    }

    func remove(_ chip: SearchChip) {
        chips.removeAll { $0 == chip }
        ask()
    }

    func follow(_ link: SearchQueryLink) {
        self.link = link
        expanded = nil
        ask()
    }

    func expand(_ group: SearchGroupKind?) {
        expanded = group
        ask()
    }

    /// One step of Back inside the results (Escape from a keyboard): open Related links close
    /// first, then an expanded group goes back to every group. Whether there was a step to take;
    /// when there wasn't, Back closes search.
    func stepBack() -> Bool {
        if !relatedOpen.isEmpty { relatedOpen = []; return true }
        if expanded != nil { expand(nil); return true }
        return false
    }

    func toggleRelated(_ key: String) {
        if relatedOpen.contains(key) { relatedOpen.remove(key) } else { relatedOpen.insert(key) }
    }

    // MARK: Privacy

    func isRevealed(_ field: String) -> Bool { revealed.contains(field) }

    func toggleReveal(_ field: String) {
        if revealed.contains(field) { revealed.remove(field) } else { revealed.insert(field) }
    }

    /// The app is leaving the front (inactive, the app switcher): covered whatever the masking.
    func cover(at now: Date = Date()) {
        guard phase != .closed else { return }
        covered = true
        revealed = []
        if backgroundSince == nil { backgroundSince = now }
    }

    /// Back in front. Within the limit the session is checked against the scene as it is now and
    /// refreshed before the cover comes off; past it, or for another budget or profile, it ends.
    /// Returns whether the session is still there.
    @discardableResult
    func uncover(at now: Date = Date(), environment: SearchEnvironment?) -> Bool {
        guard phase != .closed else { return false }
        let since = backgroundSince
        backgroundSince = nil
        guard let since, now.timeIntervalSince(since) <= Self.backgroundLimit,
              let current = self.environment, let environment = environment.map({ keepingPage($0, of: current) }),
              environment.sameIdentity(as: current) else {
            close()
            return false
        }
        if environment != current {
            self.environment = environment
            refresh()
        }
        covered = false
        return true
    }

    /// Whether a background stay has gone past the limit (checked by a timer while away).
    func expired(at now: Date = Date()) -> Bool {
        guard let backgroundSince else { return false }
        return now.timeIntervalSince(backgroundSince) > Self.backgroundLimit
    }

    // MARK: Helpers

    /// The scene as it is now, on the page search was opened on: the scene's environment doesn't
    /// carry the page, and without it rows on that account or category would drop in rank, and
    /// every comparison would see a change where there was none (Back, the app coming back).
    private func keepingPage(_ environment: SearchEnvironment, of current: SearchEnvironment) -> SearchEnvironment {
        var environment = environment
        environment.page = current.page
        return environment
    }

    @ObservationIgnored private var suppressed = false
    private func withoutAsking(_ change: () -> Void) {
        suppressed = true
        change()
        suppressed = false
    }

    /// Restores words and scope as they were (a new session after the engine let one go).
    func restore(text: String, scope: SearchScope) {
        withoutAsking { self.text = text; self.scope = scope }
        ask()
    }
}
