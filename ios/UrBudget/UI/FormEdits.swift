import SwiftUI
import UIKit

/// Whether a form holds something that isn't saved, for every form that takes typing: it compares
/// what's in it with how it opened, and asks before it closes with changes ("Discard your
/// changes?"), however it's closed: its own Cancel or a swipe down. A form as it opened closes at
/// once. Saving closes it without asking.
@MainActor @Observable
final class FormEdits {
    /// Something was typed or changed since the form opened.
    private(set) var dirty = false
    var asking = false
    @ObservationIgnored private var opening: JSON?
    /// What to do once the changes are let go of.
    @ObservationIgnored private var leaving: (() -> Void)?

    /// The form as it stands. The first is how it opened.
    func note(_ values: JSON) {
        if opening == nil { opening = values }
        mark(values != opening)
    }

    /// For a form that compares itself with how it opened.
    func mark(_ dirty: Bool) {
        if self.dirty != dirty { self.dirty = dirty }
    }

    /// Closes the form with `close`, once the person has said so when there's something to lose.
    func leave(_ close: @escaping () -> Void) {
        guard dirty else { return close() }
        leaving = close
        asking = true
    }

    func discard() {
        let close = leaving
        leaving = nil
        close?()
    }
}

extension View {
    /// Notes the form's fields as they change. Until `ready` the form is still being filled in
    /// with what's saved, and what it holds then is how it opens. A form that keeps a draft of the
    /// same fields gives its `edits` to `retainingEditorDraft` instead.
    func notingEdits(_ edits: FormEdits?, _ values: JSON, ready: Bool = true) -> some View {
        onChange(of: ready ? values : nil, initial: true) { _, values in if let values { edits?.note(values) } }
    }

    /// Asks before the form is closed with changes, by a swipe down or with `edits.leave` (its
    /// Cancel). `close` is how a swipe closes it.
    func asksBeforeDiscarding(_ edits: FormEdits, saving: Bool = false, close: (() -> Void)? = nil) -> some View {
        modifier(DiscardQuestion(edits: edits, saving: saving, close: close))
    }

    /// The same for a form that's a page of a sheet: with changes, its Back gives way to a Cancel
    /// that asks. `close` is how a swipe down on the sheet leaves it.
    func asksBeforeGoingBack(_ edits: FormEdits, saving: Bool = false, close: @escaping () -> Void) -> some View {
        modifier(BackQuestion(edits: edits, saving: saving, close: close))
    }

    /// Runs `action` at a swipe down on a sheet that may not close that way.
    func onDismissAttempt(_ action: @escaping () -> Void) -> some View {
        background { DismissAttempts(attempted: action).accessibilityHidden(true) }
    }
}

/// A form's Cancel, which asks first when there's something to lose.
struct CancelButton: View {
    var edits: FormEdits
    var saving = false
    var action: () -> Void

    var body: some View {
        Button("Cancel") { edits.leave(action) }.lockedWhileSaving(saving)
    }
}

private struct DiscardQuestion: ViewModifier {
    @Environment(\.dismiss) private var dismiss
    @Bindable var edits: FormEdits
    var saving: Bool
    var close: (() -> Void)?

    func body(content: Content) -> some View {
        content
            .interactiveDismissDisabled(saving || edits.dirty)
            .onDismissAttempt { if !saving { edits.leave(close ?? { dismiss() }) } }
            .confirmationDialog("Discard your changes?", isPresented: $edits.asking, titleVisibility: .visible) {
                Button("Discard", role: .destructive) { edits.discard() }
                Button("Keep editing", role: .cancel) {}
            }
    }
}

private struct BackQuestion: ViewModifier {
    @Environment(\.dismiss) private var dismiss
    var edits: FormEdits
    var saving: Bool
    var close: () -> Void

    func body(content: Content) -> some View {
        content
            .navigationBarBackButtonHidden(edits.dirty)
            .toolbar {
                if edits.dirty { ToolbarItem(placement: .cancellationAction) { CancelButton(edits: edits, saving: saving) { dismiss() } } }
            }
            .asksBeforeDiscarding(edits, saving: saving, close: close)
    }
}

/// Tells of a swipe down on a sheet that may not close that way, which SwiftUI refuses without a
/// word: the sheet's own delegate goes on answering everything else.
private struct DismissAttempts: UIViewControllerRepresentable {
    var attempted: () -> Void

    func makeUIViewController(context: Context) -> Probe { Probe() }

    func updateUIViewController(_ probe: Probe, context: Context) {
        probe.relay.attempted = attempted
        probe.attach()
    }

    final class Probe: UIViewController {
        let relay = Relay()

        override func loadView() {
            view = UIView()
            view.isUserInteractionEnabled = false
        }

        override func viewWillAppear(_ animated: Bool) {
            super.viewWillAppear(animated)
            attach()
        }

        func attach() {
            var top: UIViewController = self
            while let parent = top.parent { top = parent }
            // Asked of a controller that isn't presented, `presentationController` makes one.
            guard top.presentingViewController != nil, let sheet = top.presentationController as? UISheetPresentationController,
                  sheet.delegate !== relay else { return }
            // A form made again in the same sheet takes the place of the one before it.
            relay.next = (sheet.delegate as? Relay)?.next ?? sheet.delegate
            sheet.delegate = relay
            // The controller's delegate is weak: the sheet keeps the relay for as long as it's up.
            objc_setAssociatedObject(sheet, &Relay.kept, relay, .OBJC_ASSOCIATION_RETAIN_NONATOMIC)
        }
    }

    final class Relay: NSObject, UISheetPresentationControllerDelegate {
        nonisolated(unsafe) static var kept: UInt8 = 0
        nonisolated(unsafe) weak var next: UIAdaptivePresentationControllerDelegate?
        var attempted: () -> Void = {}

        func presentationControllerDidAttemptToDismiss(_ presentationController: UIPresentationController) {
            next?.presentationControllerDidAttemptToDismiss?(presentationController)
            attempted()
        }

        nonisolated override func responds(to selector: Selector!) -> Bool {
            super.responds(to: selector) || next?.responds(to: selector) == true
        }

        nonisolated override func forwardingTarget(for selector: Selector!) -> Any? {
            next?.responds(to: selector) == true ? next : super.forwardingTarget(for: selector)
        }
    }
}
