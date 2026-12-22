import SwiftUI
import UIKit

/// A result to show on a tab's own navigation stack (`searchResults(tab:)`), pushed over whatever
/// that tab shows so its Back comes back to search.
struct SearchResultItem: Identifiable, Hashable {
    let id = UUID()
    var tab: AppTab
    var target: SearchTarget
    var args: SearchDestinationArgs
}

/// A result that's another tab, or something a tab's page opens itself (Budget's sheets, a report).
struct SearchRouteRequest: Identifiable, Equatable {
    let id = UUID()
    var target: SearchTarget
    var args: SearchDestinationArgs
}

/// Search in one window (Request 57, plan sections 3 and 5): the scene's root view owns it, above
/// Welcome and the tabs, so there is one session per window and routing stays in that window.
/// It presents the sheet from whatever is on top (never behind a modal), dismisses it before a
/// result opens, brings it back on Back, and gives the original screen back on Close.
@MainActor @Observable
final class SearchHost {
    let session: SearchSession
    /// The tab on screen, kept by the tabs.
    var currentTab: AppTab = .budget
    /// A result that's a tab or a page of one: the tabs take it.
    var route: SearchRouteRequest?
    /// Results pushed on a tab's stack, each by the page it's pushed from (`SearchResultsOnStack`).
    private(set) var pushed: [UUID: SearchResultItem] = [:]
    /// The pages of each tab's stack that can push a result, in stack order. A result goes above
    /// the last of the tab's, the page search was opened over, so what's under it (a drill-down, a
    /// filtered register) stays as it was for Back.
    @ObservationIgnored private var anchors: [AppTab: [UUID]] = [:]
    /// Budget's part of a route (a month, a category's sheet), taken by Budget once it shows.
    var budgetRequest: SearchRouteRequest?
    /// A report and its period, taken by Reports.
    var reportRequest: SearchRouteRequest?
    /// The browsing pane's frame in the window, where an iPad's panel is anchored: the tabs, kept
    /// by them, which beside the assistant is the app's side of the window.
    @ObservationIgnored var paneFrame: CGRect = .zero
    /// Whether the sheet is up.
    private(set) var presented = false
    /// The tab a route is taking the tabs to: that change is search's own, not the person's.
    @ObservationIgnored var expectedTab: AppTab?

    /// The scene as it is now: read when search opens and whenever the budget or a setting changes.
    @ObservationIgnored var environment: () -> SearchEnvironment? = { nil }
    /// Puts the app's environment (store, sync, locale) around a view hosted outside the tabs.
    @ObservationIgnored var wrap: (AnyView) -> AnyView = { $0 }
    @ObservationIgnored private weak var controller: UIViewController?
    @ObservationIgnored private weak var formController: UIViewController?
    /// This window's own: one shared by every window's search told only the last one opened.
    @ObservationIgnored private let dismissal = DismissWatcher()
    @ObservationIgnored private let popoverAdapter = PopoverAdapter()

    /// Local midnight, or the clock or time zone changed (`dayChanged`).
    private final class DayObservers {
        var tokens: [NSObjectProtocol] = []
        deinit { for token in tokens { NotificationCenter.default.removeObserver(token) } }
    }
    @ObservationIgnored private let dayWatch = DayObservers()

    init(service: SearchService) {
        session = SearchSession(service: service)
        for name in [Notification.Name.NSCalendarDayChanged, UIApplication.significantTimeChangeNotification] {
            dayWatch.tokens.append(NotificationCenter.default.addObserver(forName: name, object: nil, queue: .main) { [weak self] _ in
                MainActor.assumeIsolated { self?.dayChanged() }
            })
        }
    }

    /// A new day while search is open (plan section 4, "Refresh at local midnight"): today's
    /// figures, what's due and relative dates move on, so the session refreshes on the new day
    /// rather than keep answering for yesterday until something else changes.
    func dayChanged() {
        guard session.phase != .closed, let environment = environment() else { return }
        session.update(environment)
    }

    /// The engine's search (`search_*` through the shared service), in every build. The stand-in
    /// (`SampleSearchService`) is for tests only.
    static func makeService() -> SearchService { EngineSearchService() }

    // MARK: Opening

    /// More's field (Request 70), Welcome's magnifier or ⌘K: one action, and the field is ready to type in.
    func open(page: String, accountId: String? = nil, categoryId: String? = nil, text: String = "", scope: SearchScope = .all) {
        guard begin(page: page, accountId: accountId, categoryId: categoryId, text: text, scope: scope) else { return }
        present()
    }

    /// Starts the window's search, or brings back the one a result was opened from, without
    /// showing it yet: its origin, and the words and scope it opens with. Whether it started.
    @discardableResult
    func begin(page: String, accountId: String? = nil, categoryId: String? = nil, text: String = "", scope: SearchScope = .all) -> Bool {
        guard !presented, var environment = environment() else { return false }
        // Nothing opens over a tour or the setup walkthrough, asked for or running (⌘K reaches
        // past the tour's layer): they own the screen until done.
        guard GuideTour.shared.request == nil, !GuideTour.shared.running else { return false }
        // Nor over an editor, a form, a confirmation or any other sheet over the tabs (⌘K reaches
        // past them too): it owns the interaction until it's finished or cancelled, and a result
        // opened from there would land on the tabs behind it (plan section 3, S06's editor guards).
        guard !modalAbove() else { return false }
        environment.page = SearchPageContext(page: page, accountId: accountId, categoryId: categoryId)
        let origin = SearchOrigin(tab: currentTab, page: page, accountId: accountId, categoryId: categoryId)
        session.start(origin: session.phase == .showingResult ? (session.origin ?? origin) : origin, environment: environment)
        // A local field's "Search all of UrBudget" copies its words, and only them; Help's
        // "Search Learn" opens on Learn.
        if !text.isEmpty || scope != .all { session.restore(text: text, scope: scope) }
        return true
    }

    private func present() {
        guard let top = Self.topmost() else { return }
        // A sheet on its way out (Help, closed to search Learn): search comes up once it's gone.
        if let leaving = top.presentedViewController, leaving.isBeingDismissed, let coordinator = leaving.transitionCoordinator {
            coordinator.animate(alongsideTransition: nil) { [weak self] _ in self?.present() }
            return
        }
        let sheet = SearchSheetController(rootView: wrap(AnyView(SearchSheet(host: self))))
        sheet.onEscape = { [weak self] in self?.escape() }
        let wide = top.traitCollection.horizontalSizeClass == .regular && top.view.window.map { $0.bounds.width >= 700 } == true
        if wide, let window = top.view.window {
            // iPad and wide windows: a bounded panel over the pane in use, clear of the assistant.
            let panel = Self.panel(pane: paneFrame, window: window.bounds)
            sheet.modalPresentationStyle = .popover
            sheet.preferredContentSize = panel.size
            if let popover = sheet.popoverPresentationController {
                popover.sourceView = window
                popover.sourceRect = panel.source
                popover.permittedArrowDirections = []
                popover.delegate = popoverAdapter
            }
        } else {
            // A phone: full height, the field just under the safe area, Close in reach.
            sheet.modalPresentationStyle = .pageSheet
            if let controller = sheet.sheetPresentationController {
                controller.detents = [.large()]
                controller.prefersGrabberVisible = false
            }
            sheet.presentationController?.delegate = dismissal
        }
        dismissal.onDismiss = { [weak self] in self?.dismissedBySwipe() }
        popoverAdapter.onDismiss = dismissal.onDismiss
        controller = sheet
        presented = true
        top.present(sheet, animated: true)
    }

    /// An iPad's panel: as wide as reads well, never wider than the pane in use less a margin each
    /// side, and centred on that pane (a popover with no arrow centres on its source). A pane not
    /// measured yet, or too narrow to hold a panel, gives way to the whole window.
    static func panel(pane: CGRect, window: CGRect) -> (size: CGSize, source: CGRect) {
        let measured = pane.intersection(window)
        let area = !measured.isNull && measured.width >= 320 && measured.height >= 320 ? measured : window
        let size = CGSize(width: min(620, area.width - 48), height: min(720, window.height - 120))
        return (size, CGRect(x: area.midX, y: area.midY, width: 1, height: 1))
    }

    /// Escape from a hardware keyboard: Back, one step at a time (Related links close first, then
    /// an expanded group goes back to every group), and then Close, which restores the screen
    /// search was opened over.
    func escape() {
        guard !session.stepBack() else { return }
        close()
    }

    /// Swiped down or tapped outside: the same as Close.
    private func dismissedBySwipe() {
        presented = false
        close(dismissing: false)
    }

    // MARK: Results

    /// A row, an answer's evidence or a Related link: checked against the budget as it is now,
    /// then opened with the sheet gone. A destination that's no longer valid refreshes in place.
    func open(_ destination: SearchDestinationWire) {
        guard let handler = SearchRoutes.handler(destination.key) else { return }
        // One of this app's own attention groups: its handle is checked against the sources as they
        // are now; gone or emptied, the results refresh in place and nothing opens.
        if let handle = destination.args.handle, !handle.isEmpty,
           !SearchClientSourcesReader.stillHas(handle, in: session.sources?()) {
            session.sendSources()
            return
        }
        guard let opened = session.opened, let context = session.context else {
            // The Welcome shortcuts can be tapped before the engine opens. Only
            // these static, argument-free destinations need no budget validation.
            if destination.args == SearchDestinationArgs(),
               ["learn.home", "learn.startHere", "library.create"].contains(destination.key) {
                follow(handler, destination)
            }
            return
        }
        let service = SearchHost.service(for: session)
        Task.detached(priority: .userInitiated) {
            let resolved = try? service.resolve(session: opened.session, context: context, destination: destination)
            await MainActor.run {
                guard self.presented, self.session.opened?.session == opened.session,
                      self.session.opened?.contextKey == opened.contextKey, self.session.context == context else { return }
                guard let resolved, resolved.valid else {
                    // Gone or changed since the results were read: the results refresh, nothing opens.
                    self.session.update(self.environment() ?? context.environmentFallback)
                    self.session.ask()
                    return
                }
                self.follow(handler, resolved.destination)
            }
        }
    }

    private func follow(_ handler: SearchHandler, _ destination: SearchDestinationWire) {
        session.openedResult()
        dismissSheet { [self] in
            switch handler.target {
            case .tab, .budget, .report:
                expectedTab = SearchHost.tab(of: handler.target)
                route = SearchRouteRequest(target: handler.target, args: destination.args)
            case .register, .page, .learn:
                pushResult(SearchResultItem(tab: currentTab, target: handler.target, args: destination.args))
            case .form(let form):
                presentForm(AnyView(SearchFormView(form: form, args: destination.args)))
            case .help:
                presentForm(AnyView(GuidePageHelp(page: session.origin?.page ?? "budget")))
            }
        }
    }

    /// A reviewed action's page, asked for from its form: search ends there, as any other way out.
    func goToPlace(of form: SearchForm, args: SearchDestinationArgs) {
        let place = SearchFormView.place(form)
        session.close()
        switch place {
        case .tab, .budget, .report: route = SearchRouteRequest(target: place, args: args)
        default: pushResult(SearchResultItem(tab: currentTab, target: place, args: args))
        }
    }

    /// A result goes on the tab's stack above the page in use.
    private func pushResult(_ item: SearchResultItem) {
        guard let anchor = anchors[item.tab]?.last else { return }
        pushed[anchor] = item
    }

    /// A page that can push a result is on `tab`'s stack (from when it first shows).
    func hold(_ anchor: UUID, on tab: AppTab) {
        guard !anchors.values.contains(where: { $0.contains(anchor) }) else { return }
        anchors[tab, default: []].append(anchor)
    }

    /// The page is off its stack, and anything it pushed with it.
    func release(_ anchor: UUID) {
        for tab in anchors.keys { anchors[tab]?.removeAll { $0 == anchor } }
        pushed[anchor] = nil
    }

    /// Back from the result `anchor` pushed: the same search, as it was left.
    func popped(_ anchor: UUID) {
        guard pushed[anchor] != nil else { return }
        pushed[anchor] = nil
        returnFromResult()
    }

    /// Back from a result: the same search, as it was left.
    func returnFromResult() {
        guard session.phase == .showingResult, !presented else { return }
        session.resume(environment())
        present()
    }

    /// Close: the session ends and the screen it was opened from is back as it was.
    func close(dismissing: Bool = true) {
        let origin = session.origin
        session.close()
        if dismissing { dismissSheet {} }
        if let origin, origin.tab != currentTab {
            expectedTab = origin.tab
            route = SearchRouteRequest(target: .tab(origin.tab), args: SearchDestinationArgs())
        }
    }

    /// The tabs moved to `tab`. Unless a route took them there, the person went elsewhere while a
    /// result was open, and the search ends (plan section 3, "Return").
    func tabChanged(to tab: AppTab) {
        currentTab = tab
        if expectedTab == tab { expectedTab = nil; return }
        expectedTab = nil
        guard session.phase == .showingResult else { return }
        session.close()
    }

    private func dismissSheet(then: @escaping () -> Void) {
        guard let controller, presented else { then(); return }
        presented = false
        controller.dismiss(animated: true, completion: then)
    }

    // MARK: Forms

    /// A form or picker to review, over whatever is on top; when it closes, search comes back.
    private func presentForm(_ view: AnyView) {
        guard let top = Self.topmost() else { return }
        let form = UIHostingController(rootView: wrap(AnyView(view.onDisappear { [weak self] in self?.formClosed() })))
        form.modalPresentationStyle = .pageSheet
        formController = form
        top.present(form, animated: true)
    }

    private func formClosed() {
        formController = nil
        returnFromResult()
    }

    // MARK: Helpers

    /// The tab a route shows.
    static func tab(of target: SearchTarget) -> AppTab? {
        switch target {
        case .tab(let tab): return tab
        case .budget: return .budget
        case .report: return .reports
        default: return nil
        }
    }

    /// Whether something other than search is up over the window's tabs or Welcome: a sheet,
    /// a cover, a popover or an alert, and not on its way out. Tests replace it.
    @ObservationIgnored var modalAbove: () -> Bool = { SearchHost.modalOpen() }

    static func modalOpen() -> Bool {
        let scenes = UIApplication.shared.connectedScenes.compactMap { $0 as? UIWindowScene }
        let window = scenes.flatMap(\.windows).first(where: \.isKeyWindow) ?? scenes.first?.windows.first
        guard let root = window?.rootViewController, let top = topmost() else { return false }
        return top !== root
    }

    static func topmost() -> UIViewController? {
        let scenes = UIApplication.shared.connectedScenes.compactMap { $0 as? UIWindowScene }
        let window = scenes.flatMap(\.windows).first(where: \.isKeyWindow) ?? scenes.first?.windows.first
        var top = window?.rootViewController
        while let presented = top?.presentedViewController, !presented.isBeingDismissed { top = presented }
        return top
    }

    private static func service(for session: SearchSession) -> SearchService { session.serviceForResolve }

    /// Keeps the iPad's panel a panel when the window narrows (compact width uses the phone's sheet).
    private final class PopoverAdapter: NSObject, UIPopoverPresentationControllerDelegate {
        var onDismiss: (() -> Void)?
        func adaptivePresentationStyle(for controller: UIPresentationController, traitCollection: UITraitCollection) -> UIModalPresentationStyle {
            traitCollection.horizontalSizeClass == .compact ? .pageSheet : .none
        }
        func presentationControllerDidDismiss(_ presentationController: UIPresentationController) { onDismiss?() }
    }

    /// Tells the host the sheet was swiped away or the panel tapped outside.
    private final class DismissWatcher: NSObject, UIAdaptivePresentationControllerDelegate {
        var onDismiss: (() -> Void)?
        func presentationControllerDidDismiss(_ presentationController: UIPresentationController) { onDismiss?() }
    }
}

/// The search sheet's (or iPad panel's) controller. Escape from a hardware keyboard is Back
/// (`SearchHost.escape`: Related, then an expanded group, then Close), whatever has focus, asked
/// ahead of the field's own handling of the key; it was a hidden button's shortcut that only
/// closed. Escape that ends a composition in the field (Japanese, Chinese) stays the field's.
final class SearchSheetController: UIHostingController<AnyView> {
    var onEscape: () -> Void = {}

    override var keyCommands: [UIKeyCommand]? {
        let escape = UIKeyCommand(input: UIKeyCommand.inputEscape, modifierFlags: [], action: #selector(escapePressed))
        escape.wantsPriorityOverSystemBehavior = true
        return (super.keyCommands ?? []) + [escape]
    }

    override func canPerformAction(_ action: Selector, withSender sender: Any?) -> Bool {
        // Not for something shown over search (a menu, a form): Escape is theirs.
        if action == #selector(escapePressed) { return presentedViewController == nil && !Self.composing(in: view) }
        return super.canPerformAction(action, withSender: sender)
    }

    @objc func escapePressed() { onEscape() }

    /// Whether the field being typed in holds marked text an input method is still composing.
    static func composing(in view: UIView) -> Bool {
        if let field = view as? UITextField, field.isFirstResponder { return field.markedTextRange != nil }
        return view.subviews.contains { composing(in: $0) }
    }
}

private extension SearchContextWire {
    /// The context as an environment, for a refresh when the host can't read the scene.
    var environmentFallback: SearchEnvironment {
        SearchEnvironment(scene: scene, profile: profile, budgetId: budget?.id, token: budget?.token ?? "", access: access,
                          language: language, hideAmounts: privacy.hideAmounts, viewMonth: calculation.viewMonth,
                          today: calculation.asOfDate, dateFormat: formatting.dateFormat, decimal: formatting.decimal, page: page,
                          capabilities: capabilities)
    }
}

private struct SearchHostKey: EnvironmentKey {
    static let defaultValue: SearchHost? = nil
}

extension EnvironmentValues {
    /// This window's search.
    var searchHost: SearchHost? {
        get { self[SearchHostKey.self] }
        set { self[SearchHostKey.self] = newValue }
    }
}
