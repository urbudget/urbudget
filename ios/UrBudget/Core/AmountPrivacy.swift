import Foundation
import Observation

/// Hide amounts in the app (F16, Request 54): a setting of this device alone, off until chosen,
/// kept in `UserDefaults.standard` (never the budget, a backup, sync, the App Group or the
/// assistant). The widgets' "Hide amounts while locked" is a setting of its own.
///
/// While amounts are hidden, `Money.format`, `Money.plain`, `money()` and `ReportMath.compactMoney`
/// write one constant mask, `•••`, for every figure: its length, sign and size say nothing. What's
/// kept, searched, sent to the engine, typed or exported uses the exact forms, which never mask:
///
///     Text(money(cents, currency))            // "•••" while hidden, read by VoiceOver as-is
///     AmountText(cents, currency)             // the same, read by VoiceOver as "Amount hidden"
///     exactMoney(cents, currency)             // always the figure: search, export, stored text
///     Money.plus(cents, currency: currency)   // "+12.00" for a gain; no "+" before the mask
///
/// Reading `hidden` in a view's body (as `money()` does) makes that view follow the setting. Work
/// done outside a body (a page's figures, worked out ahead) is told apart by `PageLoader`, which
/// counts the setting as part of a page's scope, so a page never shows figures from the other one.
///
/// A reveal is never global: a view holds its own (`AmountReveal`), shows its eye
/// (`AmountRevealButton`), and passes it down (`.amountsRevealed(_:)`); views under it ask
/// `@Environment(\.amountsRevealed)` and write `exactMoney` while it holds. Every reveal ends at the
/// next `remask()`: the setting changing, the app leaving the screen, or another budget opening.
final class AmountPrivacy: Observable, @unchecked Sendable {
    static let shared = AmountPrivacy()
    /// Its key in `UserDefaults.standard`.
    static let key = "hideAmounts"
    /// What's written for any amount while they're hidden: the widgets' mark, three times.
    static let mask = "•••"

    private let registrar = ObservationRegistrar()
    private let lock = NSLock()
    private let defaults: UserDefaults
    private var storedHidden: Bool
    private var storedEpoch = 0

    /// Read before the first frame: the app's first body already writes masks.
    init(defaults: UserDefaults = .standard) {
        self.defaults = defaults
        storedHidden = defaults.bool(forKey: Self.key)
    }

    /// Whether amounts are hidden. From any thread; in a view's body, the view follows it.
    var hidden: Bool {
        registrar.access(self, keyPath: \.hidden)
        return lock.withLock { storedHidden }
    }

    /// Counts the times every reveal ended: a reveal holds only for the count it was made at.
    var epoch: Int {
        registrar.access(self, keyPath: \.epoch)
        return lock.withLock { storedEpoch }
    }

    /// Changes the setting on this device. Nothing in the budget changes and nothing is sent.
    func setHidden(_ value: Bool) {
        guard value != lock.withLock({ storedHidden }) else { return }
        defaults.set(value, forKey: Self.key)
        registrar.withMutation(of: self, keyPath: \.hidden) { lock.withLock { storedHidden = value } }
        remask()
    }

    /// Ends every reveal: the app left the screen, another budget opened, or the setting changed.
    func remask() {
        registrar.withMutation(of: self, keyPath: \.epoch) { lock.withLock { storedEpoch += 1 } }
    }

    /// A page's scope with the setting in it, so what's kept while amounts show is never given
    /// back while they're hidden (and the other way round).
    static func scope(_ scope: AnyHashable, hidden: Bool = AmountPrivacy.shared.hidden) -> AnyHashable {
        hidden ? AnyHashable(HiddenScope(scope: scope)) : scope
    }

    private struct HiddenScope: Hashable {
        var scope: AnyHashable
    }
}

/// The exact figure, whatever the setting: for what's kept, searched, sent, exported or typed.
func exactMoney(_ amount: Int64, _ currency: String) -> String { Money.exact(amount, currency: currency) }

extension BudgetStore {
    /// What says amounts went hidden (Request 64).
    static var amountsHiddenMessage: String { String(localized: "Amounts are hidden on this device.") }

    /// Hide amounts or show them, as the page menu and Settings do. Going from shown to hidden
    /// says so in the usual message, with Show amounts to take it back (Request 64); showing them
    /// again says nothing, and puts that message away if it's still up. Settings passes `say: false`:
    /// its switch already shows the setting, and the message would wait behind its sheet.
    func setAmountsHidden(_ hidden: Bool, say: Bool = true, privacy: AmountPrivacy = .shared) {
        let was = privacy.hidden
        privacy.setHidden(hidden)
        let message = Self.amountsHiddenMessage
        if hidden && !was && say {
            showToast(message, action: ToastAction(label: String(localized: "Show amounts")) { [weak self] in
                self?.setAmountsHidden(false, privacy: privacy)
            })
        } else if !hidden {
            toasts.removeAll { $0.message == message }
        }
    }
}
