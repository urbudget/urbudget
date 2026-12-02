import SwiftUI
#if canImport(UIKit)
import UIKit
#else
import AppKit
#endif

// The app is iOS-only; these few wrappers keep iOS-specific modifiers in one place, so the shared
// code also type-checks against the macOS SDK on machines without Xcode's iOS platform.

extension Color {
    /// A colour for each appearance, from sRGB hex.
    init(light: UInt32, dark: UInt32) {
        #if canImport(UIKit)
        self.init(uiColor: UIColor { $0.userInterfaceStyle == .dark ? UIColor(hex: dark) : UIColor(hex: light) })
        #else
        self.init(nsColor: NSColor(name: nil) { $0.bestMatch(from: [.darkAqua, .aqua]) == .darkAqua ? NSColor(hex: dark) : NSColor(hex: light) })
        #endif
    }

    /// The page behind grouped lists.
    static var groupedBackground: Color {
        #if canImport(UIKit)
        Color(uiColor: .urGroupedBackground)
        #else
        Color(nsColor: .windowBackgroundColor)
        #endif
    }

    /// A card or row on the grouped page.
    static var cardBackground: Color {
        #if canImport(UIKit)
        Color(uiColor: .urCardBackground)
        #else
        Color(nsColor: .controlBackgroundColor)
        #endif
    }

    /// A field or band one step in from a card.
    static var insetBackground: Color {
        #if canImport(UIKit)
        Color(uiColor: .urInsetBackground)
        #else
        Color(nsColor: .underPageBackgroundColor)
        #endif
    }

    /// The line between a card's rows.
    static var rowSeparator: Color {
        #if canImport(UIKit)
        Color(uiColor: .urRowSeparator)
        #else
        Color(nsColor: .separatorColor)
        #endif
    }
}

#if canImport(UIKit)
extension UIColor {
    convenience init(hex: UInt32) {
        self.init(red: CGFloat((hex >> 16) & 0xFF) / 255, green: CGFloat((hex >> 8) & 0xFF) / 255, blue: CGFloat(hex & 0xFF) / 255, alpha: 1)
    }

    /// iOS's own grouped colour in light; in dark, Android's navy (Theme.kt's `DarkUr`) rather
    /// than iOS's black and charcoal. A sheet is a step lighter than the page, as on Android,
    /// where a sheet is drawn on the cards' colour and its cards a step lighter again.
    private static func navy(light: UIColor, page: UInt32, sheet: UInt32) -> UIColor {
        UIColor { traits in
            guard traits.userInterfaceStyle == .dark else { return light.resolvedColor(with: traits) }
            return UIColor(hex: traits.userInterfaceLevel == .elevated ? sheet : page)
        }
    }

    /// Android's `bg` on a page, `surface` on a sheet.
    static let urGroupedBackground = navy(light: .systemGroupedBackground, page: 0x0C0E18, sheet: 0x171A28)
    /// Android's `surface` on a page, `surface2` on a sheet (`cardFill()`).
    static let urCardBackground = navy(light: .secondarySystemGroupedBackground, page: 0x171A28, sheet: 0x1D2133)
    /// A step in from a card: Android's `surface2`, and its `zeroSoft` on a sheet.
    static let urInsetBackground = navy(light: .tertiarySystemGroupedBackground, page: 0x1D2133, sheet: 0x252A3C)
    /// Android's `border` between a page's rows, and a step stronger on a sheet's lighter cards.
    static let urRowSeparator = navy(light: .separator, page: 0x272B3E, sheet: 0x2E3349)
}
#else
extension NSColor {
    convenience init(hex: UInt32) {
        self.init(srgbRed: CGFloat((hex >> 16) & 0xFF) / 255, green: CGFloat((hex >> 8) & 0xFF) / 255, blue: CGFloat(hex & 0xFF) / 255, alpha: 1)
    }
}
#endif

/// Opens UrBudget's page in the Settings app, where iOS offers the app's own language.
@MainActor func openAppSettings() {
    #if canImport(UIKit)
    if let url = URL(string: UIApplication.openSettingsURLString) { UIApplication.shared.open(url) }
    #endif
}

/// How wide a money figure draws, so a list's columns line up with its widest figure.
func figureWidth(_ text: String, size: CGFloat, bold: Bool) -> CGFloat {
    #if canImport(UIKit)
    let font = UIFont.monospacedDigitSystemFont(ofSize: UIFontMetrics.default.scaledValue(for: size), weight: bold ? .bold : .regular)
    #else
    let font = NSFont.monospacedDigitSystemFont(ofSize: size, weight: bold ? .bold : .regular)
    #endif
    return ceil((text as NSString).size(withAttributes: [.font: font]).width)
}

/// A gap between two buttons of a bar, so each stands on its own (iOS 26 otherwise puts the
/// buttons side by side in one capsule).
struct BarGap: ToolbarContent {
    var placement: ToolbarItemPlacement

    var body: some ToolbarContent {
        if #available(iOS 26.0, macOS 26.0, *) {
            ToolbarSpacer(.fixed, placement: placement)
        }
    }
}

extension ToolbarItemPlacement {
    static var leadingBar: ToolbarItemPlacement {
        #if os(iOS)
        .topBarLeading
        #else
        .navigation
        #endif
    }

    static var trailingBar: ToolbarItemPlacement {
        #if os(iOS)
        .topBarTrailing
        #else
        .primaryAction
        #endif
    }

    static var bottomBarItems: ToolbarItemPlacement {
        #if os(iOS)
        .bottomBar
        #else
        .automatic
        #endif
    }
}

extension View {
    func inlineTitle() -> some View {
        #if os(iOS)
        navigationBarTitleDisplayMode(.inline)
        #else
        self
        #endif
    }

    /// A tab's title, large at the start of the bar's own row beside its buttons, as Android's top
    /// bar has it: the row a large title takes under the bar goes to the page. It stays as it is
    /// while the page scrolls, the bar only turning to glass, as the budget's month does and as
    /// every other page's small title does. (iOS's own large title on the bar's row shrinks as the
    /// page moves, then stays at the start or centres itself by how many buttons there are.)
    /// A page reached from another keeps the bar's small title, beside its back button.
    func barTitle(_ title: Text, large: Bool = true) -> some View {
        modifier(BarTitle(title: title, large: large))
    }

    /// Rows as close together as Android's: about 56 points for a name over a line of detail.
    func compactRows() -> some View { listRowInsets(EdgeInsets(top: 8, leading: 16, bottom: 8, trailing: 16)) }

    /// A tab's first card starts just under its bar, where a grouped list leaves a line's room.
    func tightTop() -> some View { contentMargins(.top, 4, for: .scrollContent) }

    /// A bar of the page's own along its foot, which the list scrolls under: on iOS 26 and later
    /// the rows soften beneath it as they do beneath the tab bar.
    @ViewBuilder func bottomBar<Bar: View>(@ViewBuilder _ bar: () -> Bar) -> some View {
        if #available(iOS 26.0, macOS 26.0, *) {
            safeAreaBar(edge: .bottom, content: bar)
        } else {
            safeAreaInset(edge: .bottom, content: bar)
        }
    }


    /// A plain list on the app's grey page, as Android has the budget and the register: what
    /// stands above the rows (a banner, a card, a notice) is on the page, and the rows are white.
    /// On a window wider than a page reads well at, the list keeps to a column down its middle:
    /// its bands and its rows together, with the page either side.
    func pageGround(maximum: CGFloat = WideLayout.readable) -> some View {
        // No room between sections either: a band follows the rows above it directly.
        #if os(iOS)
        scrollContentBackground(.hidden).listSectionSpacing(0).scrollIndicators(.hidden)
            .modifier(EndsAtSideBar()).readableWidth(maximum).awayFromSideBar()
        #else
        scrollContentBackground(.hidden).background(Color.groupedBackground)
        #endif
    }

    /// A little more room beside a bar iOS stands at the window's side (an unfolded iPhone Duo's
    /// tabs and buttons): see `ClearOfSideBar`.
    func clearOfSideBar() -> some View { modifier(ClearOfSideBar()).modifier(AwayFromSideBar()) }

    /// Gives a page that isn't beside the window's side bar the room kept for it: see `AwayFromSideBar`.
    func awayFromSideBar() -> some View { modifier(AwayFromSideBar()) }

    /// A line under the bar's title, where iOS has one (26 and later): what a selection adds up to.
    @ViewBuilder func barSubtitle(_ text: String) -> some View {
        #if os(iOS)
        if #available(iOS 26.0, *) { navigationSubtitle(Text(text)) } else { self }
        #else
        self
        #endif
    }

    /// A plain list's row with the page's own margins. They're said outright: on an unfolded
    /// iPhone Duo's inner screen a plain list gives its rows no margins of its own, and a row
    /// that relied on them lay against the pane's edge.
    func plainRow(vertical: CGFloat = 8) -> some View { listRowInsets(EdgeInsets(top: vertical, leading: 16, bottom: vertical, trailing: 16)) }

    func largeTitle() -> some View {
        #if os(iOS)
        navigationBarTitleDisplayMode(.large)
        #else
        self
        #endif
    }

    func decimalKeyboard() -> some View {
        #if os(iOS)
        keyboardType(.numbersAndPunctuation)
        #else
        self
        #endif
    }

    func numberKeyboard() -> some View {
        #if os(iOS)
        keyboardType(.numberPad)
        #else
        self
        #endif
    }

    func emailKeyboard() -> some View {
        #if os(iOS)
        keyboardType(.emailAddress).textInputAutocapitalization(.never)
        #else
        self
        #endif
    }

    /// Codes, keys and identifiers: no capitals or corrections added while typing.
    func plainTextEntry() -> some View {
        #if os(iOS)
        textInputAutocapitalization(.never).autocorrectionDisabled()
        #else
        autocorrectionDisabled()
        #endif
    }

    func wordsCapitalized() -> some View {
        #if os(iOS)
        textInputAutocapitalization(.words)
        #else
        self
        #endif
    }

    /// Cards of rows on the grouped page, set as closely as Android's: sections a little apart,
    /// the first card just under the bar, and room after the last one so it doesn't run into the
    /// tabs floating at the foot (compact section spacing leaves almost none).
    func groupedList() -> some View {
        #if os(iOS)
        // No scroll bar, as on Android. It's said here as well as on the window: a sheet doesn't take it from there.
        listStyle(.insetGrouped).listSectionSpacing(.compact).contentMargins(.top, 8, for: .scrollContent)
            .contentMargins(.bottom, 20, for: .scrollContent).clearOfSideBar()
            .scrollIndicators(.hidden)
        #else
        listStyle(.inset)
        #endif
    }

    /// The app's page behind a list or form in place of iOS's own (navy in dark, as on Android).
    /// `AppList` and `CompactForm` set it.
    func appGround() -> some View {
        scrollContentBackground(.hidden).background(Color.groupedBackground)
    }

    /// A screen of its own over the app (a full-screen cover on iPhone).
    /// A form over the screen: the whole of a phone's, and on a wide window (an iPad, an unfolded
    /// iPhone Duo) a panel with the page still in view behind it, as Android opens a form there.
    func cover<Item: Identifiable, Content: View>(item: Binding<Item?>, @ViewBuilder content: @escaping (Item) -> Content) -> some View {
        #if os(iOS)
        modifier(FormCover(item: item, form: content))
        #else
        sheet(item: item, content: content)
        #endif
    }

    /// Hides the tab bar while a screen needs its foot for something else (a selection's
    /// actions). Where the app's own dock stands in for the tab bar (a pretended fold, which the
    /// system's bar would lie across), the tab bar is always hidden and the dock goes with it.
    func tabBarHidden(_ hidden: Bool) -> some View { modifier(TabBarHidden(hidden: hidden)) }

    /// For every tab's screen: no system tab bar where the app's dock stands in for it.
    func tabBarOffFold() -> some View { modifier(TabBarOffFold()) }
}

/// `barTitle`: the bar's small title, or in its place the tab's large one at the start of the row.
/// Both ways the page is the same view with the same modifiers, so a register switching to a
/// selection's small title keeps its place in the list.
private struct BarTitle: ViewModifier {
    var title: Text
    var large: Bool

    func body(content: Content) -> some View {
        #if os(iOS)
        content
            // The title stays the page's, for VoiceOver and the back button's list, where the large one stands in for it on the bar.
            .navigationTitle(title)
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                if large {
                    // In the middle of the bar, asking for more width than it has so the bar gives it all
                    // the room the buttons leave (sized to its words, it would be centred): from the start
                    // of the row up to them, a size smaller before it's cut short, as Android's.
                    ToolbarItem(placement: .principal) {
                        title.font(.largeTitle.bold()).foregroundStyle(Color.primary)
                            .lineLimit(1).minimumScaleFactor(0.6)
                            .frame(minWidth: 0, idealWidth: 4000, maxWidth: .infinity, alignment: .leading)
                            .accessibilityAddTraits(.isHeader)
                    }
                }
            }
        #else
        content.navigationTitle(title)
        #endif
    }
}

private struct TabBarOffFold: ViewModifier {
    @Environment(\.fold) private var fold

    func body(content: Content) -> some View {
        // A rule out here wins over a screen's own, so without a fold it must say nothing of the
        // tab bar (it would bring it back over a selection's actions). It can't be left off
        // either: the screens would be made again each time the phone half opens. So off a fold
        // it names the bottom bar, and leaves that as it is.
        content.toolbar(fold.docksTabs ? .hidden : .automatic, for: fold.docksTabs ? .tabBar : .bottomBar)
    }
}

/// Whether a screen wants the tabs out of the way, for the dock that stands in for the tab bar on a fold.
struct TabsHiddenKey: PreferenceKey {
    static let defaultValue = false
    static func reduce(value: inout Bool, nextValue: () -> Bool) { value = value || nextValue() }
}

private struct TabBarHidden: ViewModifier {
    var hidden: Bool
    @Environment(\.fold) private var fold

    func body(content: Content) -> some View {
        content
            .toolbar(hidden || fold.docksTabs ? .hidden : .visible, for: .tabBar)
            .preference(key: TabsHiddenKey.self, value: hidden)
    }
}

extension View {
    /// Shows the drag handles of a list's movable rows (iOS's edit mode).
    func reorderMode(_ active: Bool) -> some View {
        #if os(iOS)
        environment(\.editMode, .constant(active ? .active : .inactive))
        #else
        self
        #endif
    }
}

/// Keeps a full-width list to a readable column on a wide screen (iPad, or a phone in landscape),
/// centred, as Mail and Settings do; on a phone in portrait it changes nothing.
/// Where iOS stands its tab bar at the window's side (an unfolded iPhone Duo), it keeps a page's
/// cards at the very edge of the room it leaves for the bar, nine points from the bar's glass.
/// This gives a page a little more air on that side. A side inset this wide is a bar: a rounded
/// corner's or a notch's room is narrower, and is left as it is. A page that isn't beside the bar
/// has no such room by the time this sees it (`AwayFromSideBar`), and gets none.
private struct ClearOfSideBar: ViewModifier {
    private struct Sides: Equatable, Sendable { var leading: CGFloat = 0; var trailing: CGFloat = 0 }

    static let least: CGFloat = 40
    static let air: CGFloat = 8

    @State private var sides = Sides()

    func body(content: Content) -> some View {
        content
            .safeAreaPadding(.leading, sides.leading >= Self.least ? Self.air : 0)
            .safeAreaPadding(.trailing, sides.trailing >= Self.least ? Self.air : 0)
            .onGeometryChange(for: Sides.self) { Sides(leading: $0.safeAreaInsets.leading, trailing: $0.safeAreaInsets.trailing) } action: { sides = $0 }
    }
}

/// Inside a navigation stack a page is given the room iOS keeps for the bar at the window's side
/// even when the page isn't beside it: the side of a fold away from the bar, or the half of the
/// window the assistant leaves the app. That's 84 points of nothing at the page's edge (and in
/// Arabic, where the bar stays at the right, it falls on the far side's edge by the fold). This
/// gives that room back to a page that doesn't reach the window's side. It has to be said inside
/// the stack, on the page: from outside it does nothing.
private struct AwayFromSideBar: ViewModifier {
    private struct Place: Equatable, Sendable { var leading: CGFloat = 0, trailing: CGFloat = 0, minX: CGFloat = 0, maxX: CGFloat = 0 }

    @Environment(\.layoutDirection) private var direction
    @State private var place = Place()

    func body(content: Content) -> some View {
        #if canImport(UIKit)
        let phantom = WideLayout.phantomInsets(minX: place.minX, maxX: place.maxX, leading: place.leading, trailing: place.trailing,
                                               window: FoldWindow.width, rightToLeft: direction == .rightToLeft)
        #else
        let phantom = (leading: false, trailing: false)
        #endif
        var edges: Edge.Set { var set: Edge.Set = []; if phantom.leading { set.insert(.leading) }; if phantom.trailing { set.insert(.trailing) }; return set }
        content
            .ignoresSafeArea(.container, edges: edges)
            .onGeometryChange(for: Place.self) { proxy in
                let frame = proxy.frame(in: .global)
                return Place(leading: proxy.safeAreaInsets.leading, trailing: proxy.safeAreaInsets.trailing, minX: frame.minX, maxX: frame.maxX)
            } action: { place = $0 }
    }
}

/// A plain list beside the bar at the window's side: its rows and bands end where the bar's room
/// begins. (The list's own view runs on under the bar, whatever room iOS keeps, and showed
/// through it.) Above and below it's left to run under the bars as iOS has it.
private struct EndsAtSideBar: ViewModifier {
    private struct Sides: Shape {
        var clips: Bool
        func path(in rect: CGRect) -> Path { Path(rect.insetBy(dx: clips ? 0 : -4000, dy: -4000)) }
    }

    @State private var beside = false

    func body(content: Content) -> some View {
        content
            .clipShape(Sides(clips: beside))
            .onGeometryChange(for: Bool.self) { max($0.safeAreaInsets.leading, $0.safeAreaInsets.trailing) >= ClearOfSideBar.least } action: { beside = $0 }
    }
}

/// A list no wider than a page reads well at, down the middle of a wide window with the page's
/// ground either side. The list's own frame is narrowed (margins set on a list take the place of
/// the room iOS keeps for a bar at the window's side, and its cards slid under the bar), so its
/// rows, its bands and its scroll bar keep to the column together.
#if os(iOS)
private struct FormCover<Item: Identifiable, Form: View>: ViewModifier {
    @Binding var item: Item?
    @ViewBuilder var form: (Item) -> Form
    /// Decided when the form opens, and kept while it's open: a window that narrows under an open
    /// form doesn't close it to open it again another way.
    @State private var panel = false

    func body(content: Content) -> some View {
        content
            .onChange(of: item?.id == nil, initial: true) { _, closed in
                if !closed { panel = WideLayout.formIsPanel(window: FoldWindow.width) }
            }
            .fullScreenCover(item: Binding(get: { panel ? nil : item }, set: { item = $0 })) { form($0).scrollIndicators(.hidden) }
            .sheet(item: Binding(get: { panel ? item : nil }, set: { item = $0 })) { opened in
                // What's typed isn't lost to a stray swipe: the form's own Cancel closes it.
                form(opened).interactiveDismissDisabled().scrollIndicators(.hidden)
            }
    }
}
#endif

private struct ReadableWidth: ViewModifier {
    var maximum: CGFloat

    func body(content: Content) -> some View {
        content
            .frame(maxWidth: maximum)
            .frame(maxWidth: .infinity)
            .background(Color.groupedBackground)
    }
}

extension View {
    func readableWidth(_ maximum: CGFloat = WideLayout.readable) -> some View { modifier(ReadableWidth(maximum: maximum)) }
}

// MARK: - Taps that land away

/// Something picked on a chart (a slice, a month, a day) lets go when a tap lands outside the
/// chart: on a margin, a card's blank space, a heading. The window watches every tap without
/// taking it from anything (`TapAwayWatcher`), and each chart compares it with its own frame.
@MainActor @Observable
final class TapAway {
    struct Tap: Equatable {
        let id: Int
        let point: CGPoint
    }

    /// The latest tap, in window coordinates.
    private(set) var last: Tap?
    private var count = 0

    func tapped(at point: CGPoint) {
        count += 1
        last = Tap(id: count, point: point)
    }
}

private struct TapAwayKey: EnvironmentKey {
    static let defaultValue: TapAway? = nil
}

extension EnvironmentValues {
    var tapAway: TapAway? {
        get { self[TapAwayKey.self] }
        set { self[TapAwayKey.self] = newValue }
    }
}

extension View {
    /// Runs `action` when a tap lands outside this view.
    func onTapAway(perform action: @escaping () -> Void) -> some View { modifier(TapAwayModifier(action: action)) }
}

private struct TapAwayModifier: ViewModifier {
    @Environment(\.tapAway) private var taps
    var action: () -> Void
    @State private var frame = CGRect.null

    func body(content: Content) -> some View {
        content
            .onGeometryChange(for: CGRect.self) { $0.frame(in: .global) } action: { frame = $0 }
            .onChange(of: taps?.last) { _, tap in
                if let tap, !frame.contains(tap.point) { action() }
            }
    }
}

#if canImport(UIKit)
/// Tells `TapAway` of each tap in its window. It never delays, cancels or claims a touch, so a
/// button, a row, a scroll or a chart's own tap goes on as before.
struct TapAwayWatcher: UIViewRepresentable {
    var taps: TapAway

    func makeUIView(context: Context) -> Probe { Probe(coordinator: context.coordinator) }
    func updateUIView(_ view: Probe, context: Context) { context.coordinator.taps = taps }
    func makeCoordinator() -> Coordinator { Coordinator(taps: taps) }

    final class Probe: UIView {
        let coordinator: Coordinator

        init(coordinator: Coordinator) {
            self.coordinator = coordinator
            super.init(frame: .zero)
            isUserInteractionEnabled = false
        }

        required init?(coder: NSCoder) { nil }

        override func didMoveToWindow() {
            super.didMoveToWindow()
            coordinator.watch(window)
        }
    }

    @MainActor final class Coordinator: NSObject, UIGestureRecognizerDelegate {
        var taps: TapAway
        private let recognizer = UITapGestureRecognizer()

        init(taps: TapAway) {
            self.taps = taps
            super.init()
            recognizer.addTarget(self, action: #selector(tapped(_:)))
            recognizer.cancelsTouchesInView = false
            recognizer.delaysTouchesEnded = false
            recognizer.delegate = self
        }

        func watch(_ window: UIWindow?) {
            guard recognizer.view !== window else { return }
            recognizer.view?.removeGestureRecognizer(recognizer)
            window?.addGestureRecognizer(recognizer)
        }

        @objc private func tapped(_ recognizer: UITapGestureRecognizer) {
            guard recognizer.state == .ended, let window = recognizer.view else { return }
            taps.tapped(at: recognizer.location(in: window))
        }

        func gestureRecognizer(_ gestureRecognizer: UIGestureRecognizer, shouldRecognizeSimultaneouslyWith other: UIGestureRecognizer) -> Bool { true }
    }
}
#endif

/// Search that opens under a page's bar, as Android's does: from a search button on the bar, or from
/// the page's menu where the bar has no room for one (a phone's Budget, beside the month's arrows,
/// or an account's register, beside its name). It's the app's own field rather than iOS's: the
/// system's minimized search (`searchToolbarBehavior(.minimize)`) loses track of its ✕ and opens
/// again with the keyboard up, and a `searchable` put on only while searching made the page anew at
/// each tap (its list built again and back at the top). Here the page stays as it is; only the
/// field comes and goes.
struct MenuSearch: ViewModifier {
    @Binding var text: String
    @Binding var searching: Bool
    var inMenu: Bool
    var prompt: LocalizedStringKey

    func body(content: Content) -> some View {
        content
            .modifier(TopBarSlot {
                if searching || !text.isEmpty {
                    SearchField(text: $text, searching: $searching, prompt: prompt)
                }
            })
            .toolbar {
                if !inMenu {
                    ToolbarItem(placement: .primaryAction) {
                        Button { searching = true } label: { Label("Search", systemImage: "magnifyingglass") }
                    }
                }
            }
    }
}

/// A bar under the page's own: on iOS 26 the page fades under it as it does under the top bar.
private struct TopBarSlot<Bar: View>: ViewModifier {
    @ViewBuilder var bar: Bar

    func body(content: Content) -> some View {
        if #available(iOS 26.0, macOS 26.0, *) {
            content.safeAreaBar(edge: .top, spacing: 0) { bar }
        } else {
            content.safeAreaInset(edge: .top, spacing: 0) { bar.background(.bar) }
        }
    }
}

/// The search field: the keyboard comes up as it opens; its ✕ empties and closes it. Left empty,
/// it closes once the keyboard goes.
private struct SearchField: View {
    @Binding var text: String
    @Binding var searching: Bool
    var prompt: LocalizedStringKey
    @FocusState private var focused: Bool

    var body: some View {
        HStack(spacing: 8) {
            Image(systemName: "magnifyingglass").foregroundStyle(Color.secondary)
            TextField(prompt, text: $text)
                .focused($focused)
                .submitLabel(.search)
                .autocorrectionDisabled()
                #if canImport(UIKit)
                .textInputAutocapitalization(.never)
                #endif
                .onSubmit { focused = false }
            Button(action: close) {
                Image(systemName: "xmark.circle.fill").foregroundStyle(Color.secondary)
                    .frame(width: 30, height: 30)
                    .contentShape(Rectangle())
            }
            .buttonStyle(.plain)
            .accessibilityLabel("Close search")
        }
        .padding(.leading, 12)
        .padding(.trailing, 4)
        .frame(minHeight: 40)
        .background(Color.secondary.opacity(0.14), in: Capsule())
        .padding(.horizontal, 16)
        .padding(.vertical, 6)
        .onAppear { if searching { focused = true } }
        .onChange(of: searching) { _, open in focused = open }
        .onChange(of: focused) { _, now in if !now, text.isEmpty { searching = false } }
    }

    private func close() {
        text = ""
        focused = false
        searching = false
    }
}

#if canImport(UIKit)
/// Lets the app take a tap on the last tab before the tab bar does: on a phone More's tab opens its
/// sheet over the page, as Android's drawer does, and is never chosen. iOS 26's bar slides its glass
/// mark toward a tab as a finger lands on it, so a choice turned down afterwards still showed the mark
/// going to More and back: the touch on More's button is caught here first, and the bar never sees
/// it. Put in the tabs' pages; it finds their tab bar.
final class TabTapGate: NSObject, UITabBarControllerDelegate, UIGestureRecognizerDelegate {
    /// Whether a tap on the last tab is dealt with here (on a phone, More opens its sheet).
    var takesLast: () -> Bool = { false }
    /// Called for a tap taken here.
    var tapped: () -> Void = {}
    /// How many tabs the bar has: its buttons are known as a row of that many views side by side.
    private var tabCount = 0
    /// The tab bar's own delegate (SwiftUI's), which gets everything else.
    private weak var original: UITabBarControllerDelegate?
    private weak var bar: UITabBar?
    private lazy var catcher: UILongPressGestureRecognizer = {
        let catcher = UILongPressGestureRecognizer(target: self, action: #selector(caught(_:)))
        catcher.minimumPressDuration = 0
        catcher.cancelsTouchesInView = true
        catcher.delaysTouchesBegan = true
        catcher.delegate = self
        return catcher
    }()

    func install(on controller: UITabBarController) {
        if #available(iOS 18.0, *) { tabCount = controller.tabs.count } else { tabCount = controller.viewControllers?.count ?? 0 }
        if controller.delegate !== self {
            original = controller.delegate
            controller.delegate = self
        }
        if bar !== controller.tabBar {
            bar?.removeGestureRecognizer(catcher)
            controller.tabBar.addGestureRecognizer(catcher)
            bar = controller.tabBar
        }
    }

    @objc private func caught(_ catcher: UILongPressGestureRecognizer) {
        guard catcher.state == .ended, let bar else { return }
        // A finger lifted off the button (dragged away) doesn't open it.
        if onLast(catcher.location(in: bar), in: bar) { tapped() }
    }

    /// Whether a point of the bar is on the last tab's button: the view under the finger, or one it's
    /// in, is the last of a row of as many views as there are tabs (the bar keeps them in the tabs'
    /// order whichever way the language reads). A bar laid out otherwise is left to `shouldSelect`.
    private func onLast(_ point: CGPoint, in bar: UITabBar) -> Bool {
        guard tabCount > 1 else { return false }
        var view = bar.hitTest(point, with: nil)
        while let current = view, current !== bar, let row = current.superview {
            if row.subviews.count == tabCount { return row.subviews.last === current }
            view = row
        }
        return false
    }

    func gestureRecognizer(_ recognizer: UIGestureRecognizer, shouldReceive touch: UITouch) -> Bool {
        guard recognizer === catcher, takesLast(), let bar else { return false }
        return onLast(touch.location(in: bar), in: bar)
    }

    // The bar's own touches wait on the catcher, which takes every touch it's given.
    func gestureRecognizer(_ recognizer: UIGestureRecognizer, shouldBeRequiredToFailBy other: UIGestureRecognizer) -> Bool {
        recognizer === catcher
    }

    func tabBarController(_ controller: UITabBarController, shouldSelect viewController: UIViewController) -> Bool {
        if controller.viewControllers?.last === viewController, takesLast() { tapped(); return false }
        return original?.tabBarController?(controller, shouldSelect: viewController) ?? true
    }

    @available(iOS 18.0, *)
    func tabBarController(_ controller: UITabBarController, shouldSelectTab tab: UITab) -> Bool {
        if controller.tabs.last === tab, takesLast() { tapped(); return false }
        return original?.tabBarController?(controller, shouldSelectTab: tab) ?? true
    }

    override func responds(to selector: Selector!) -> Bool {
        super.responds(to: selector) || (original?.responds(to: selector) ?? false)
    }

    override func forwardingTarget(for selector: Selector!) -> Any? {
        original?.responds(to: selector) == true ? original : super.forwardingTarget(for: selector)
    }
}

/// Puts a `TabTapGate` on the tab bar of the page it's in.
struct TabTapGateProbe: UIViewRepresentable {
    var gate: TabTapGate

    func makeUIView(context: Context) -> Probe { Probe(gate: gate) }
    func updateUIView(_ view: Probe, context: Context) { view.install() }

    final class Probe: UIView {
        let gate: TabTapGate

        init(gate: TabTapGate) {
            self.gate = gate
            super.init(frame: .zero)
            isUserInteractionEnabled = false
            isHidden = true
        }

        required init?(coder: NSCoder) { nil }

        override func didMoveToWindow() {
            super.didMoveToWindow()
            install()
        }

        func install() {
            var responder: UIResponder? = next
            while let current = responder {
                if let controller = current as? UITabBarController { gate.install(on: controller); return }
                responder = current.next
            }
        }
    }
}
#endif
