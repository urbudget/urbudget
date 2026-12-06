#if DEBUG
import Foundation

/// Debug builds only, and only against a development server on this Mac (`wrangler dev`, named
/// by URBUDGET_API): signs a synthetic account in and sets sync up from launch arguments, as
/// Android's `SyncV2RuntimeTest` does through the same services, so sync can be seen working on
/// a Simulator without typing. `-syncQa <email> <passphrase>`; `-syncQaBudget` first makes a
/// budget where there's none.
@MainActor enum SyncQA {
    private static var ran = false

    static func run(store: BudgetStore, sync: SyncCoordinator) async {
        let arguments = ProcessInfo.processInfo.arguments
        guard !ran, let index = arguments.firstIndex(of: "-syncQa"), arguments.indices.contains(index + 2),
              let server = ProcessInfo.processInfo.environment["URBUDGET_API"],
              server.hasPrefix("http://127.0.0.1:") || server.hasPrefix("http://localhost:") else { return }
        ran = true
        let email = arguments[index + 1], passphrase = arguments[index + 2]
        do {
            // A sample budget stays on its device by design, so the one made here is an ordinary one.
            if arguments.contains("-syncQaBudget"), store.budget == nil {
                store.createBudget(name: "Sync QA \(Int(Date().timeIntervalSince1970) % 100_000)", currency: "SAR")
                for _ in 0..<100 where store.budget == nil { try await Task.sleep(for: .milliseconds(100)) }
            }
            await sync.refreshStatus()
            if !sync.signedIn {
                let start = try await store.service("account_start", ["email": .string(email)])
                _ = try await store.service("account_verify", ["email": .string(email), "code": .string(start.text("devCode"))])
            }
            await sync.refreshStatus()
            if !sync.unlocked { _ = try await store.service("sync_setup", ["passphrase": .string(passphrase)]) }
            var report = try await sync.syncNow()
            try await Task.sleep(for: .seconds(3))
            report = try await sync.syncNow()
            await sync.refreshStatus()
            let library = try await store.service("library_snapshot")
            // A device with nothing open opens what sync brought it.
            if store.budget == nil, let first = library.rows("entries").first(where: { ["", "active"].contains($0.text("lifecycle")) }) {
                store.openBudget(id: first.text("id"))
            } else {
                store.reload()
            }
            NSLog("SYNCQA done protocol=%@ state=%@ report=%@ library=%@", String(describing: sync.status?["sync"]["protocol"].int), report.text("state"),
                  report.rows("budgets").map { "\($0.text("name")):\($0.text("state"))" }.joined(separator: ", "),
                  library.rows("entries").map { "\($0.text("name")):\($0.text("scope")):\($0.flag("pending") ? "pending" : "sent")" }.joined(separator: ", "))
        } catch {
            NSLog("SYNCQA failed %@", BudgetStore.readable(error))
        }
    }
}

/// Debug builds only. The development server this copy was last launched against (URBUDGET_API
/// in the launch environment) is remembered, so reopening the app from the Home Screen, which
/// passes no environment, keeps it there instead of sending a test account to urbudget.app.
/// Launching once with URBUDGET_API set to nothing forgets it.
enum DebugServer {
    private static let key = "debugServer"

    /// Before the engine is first asked for anything: it reads URBUDGET_API each time.
    static func restore() {
        let defaults = UserDefaults.standard
        if let given = ProcessInfo.processInfo.environment["URBUDGET_API"] {
            if given.isEmpty {
                defaults.removeObject(forKey: key)
                unsetenv("URBUDGET_API")
            } else {
                defaults.set(given, forKey: key)
            }
        } else if let kept = defaults.string(forKey: key) {
            setenv("URBUDGET_API", kept, 1)
        }
    }
}

#if canImport(UIKit)
import UIKit
import UIKit.UIGestureRecognizerSubclass

/// Debug builds only. `-perfLog` writes, to `perf.log` in the app's tmp folder, every stretch
/// the main thread was busy for 3 ms or more (`B <start ms> <length ms>`: from the run loop
/// waking to its going back to sleep, the frame's commit included) and every touch
/// (`T <ms> down|up <x> <y>`), so what a tap costs, and whether it held a frame up, can be read
/// off afterwards for each page and sheet in turn. Times are milliseconds since 1970.
enum PerfLog {
    private static let queue = DispatchQueue(label: "perflog", qos: .utility)
    nonisolated(unsafe) private static var handle: FileHandle?
    nonisolated(unsafe) private static var woke: CFAbsoluteTime = 0
    nonisolated(unsafe) private static var observers: [CFRunLoopObserver] = []
    nonisolated(unsafe) private static var watcher: NSObjectProtocol?

    static func startIfAsked() {
        guard ProcessInfo.processInfo.arguments.contains("-perfLog"), handle == nil else { return }
        let url = URL(fileURLWithPath: NSTemporaryDirectory()).appendingPathComponent("perf.log")
        FileManager.default.createFile(atPath: url.path, contents: nil)
        handle = try? FileHandle(forWritingTo: url)
        // First of the pass's observers as the loop wakes, last as it goes to sleep (after
        // Core Animation's commit, which is one of them).
        let wake = CFRunLoopObserverCreateWithHandler(nil, CFRunLoopActivity.afterWaiting.rawValue, true, CFIndex.min) { _, _ in
            woke = CFAbsoluteTimeGetCurrent()
        }
        let sleep = CFRunLoopObserverCreateWithHandler(nil, CFRunLoopActivity.beforeWaiting.rawValue, true, CFIndex.max) { _, _ in
            guard woke > 0 else { return }
            let now = CFAbsoluteTimeGetCurrent(), length = (now - woke) * 1000
            if length >= 3 { write("B \(stamp(woke)) \(String(format: "%.1f", length))") }
            woke = 0
        }
        for observer in [wake, sleep].compactMap({ $0 }) {
            CFRunLoopAddObserver(CFRunLoopGetMain(), observer, .commonModes)
            observers.append(observer)
        }
        watcher = NotificationCenter.default.addObserver(forName: UIWindow.didBecomeKeyNotification, object: nil, queue: .main) { note in
            guard let window = note.object as? UIWindow else { return }
            MainActor.assumeIsolated {
                guard !(window.gestureRecognizers ?? []).contains(where: { $0 is Touches }) else { return }
                window.addGestureRecognizer(Touches())
            }
        }
    }

    private static func stamp(_ time: CFAbsoluteTime) -> String {
        String(format: "%.1f", (time + kCFAbsoluteTimeIntervalSince1970) * 1000)
    }

    /// A line of its own in the log (`N <ms> <words>`), for a moment worth finding again.
    static func note(_ words: String) {
        guard handle != nil else { return }
        write("N \(stamp(CFAbsoluteTimeGetCurrent())) \(words)")
    }

    private static func write(_ line: String) {
        queue.async { handle?.write(Data((line + "\n").utf8)) }
    }

    /// Sees every touch of its window and takes none.
    private final class Touches: UIGestureRecognizer, UIGestureRecognizerDelegate {
        init() {
            super.init(target: nil, action: nil)
            cancelsTouchesInView = false
            delaysTouchesBegan = false
            delaysTouchesEnded = false
            delegate = self
        }

        private func log(_ what: String, _ touches: Set<UITouch>) {
            guard let touch = touches.first else { return }
            let point = touch.location(in: view)
            PerfLog.write("T \(PerfLog.stamp(CFAbsoluteTimeGetCurrent())) \(what) \(Int(point.x)) \(Int(point.y))")
        }

        override func touchesBegan(_ touches: Set<UITouch>, with event: UIEvent) { log("down", touches) }
        override func touchesEnded(_ touches: Set<UITouch>, with event: UIEvent) { log("up", touches); state = .failed }
        override func touchesCancelled(_ touches: Set<UITouch>, with event: UIEvent) { log("cancel", touches); state = .failed }

        func gestureRecognizer(_ recognizer: UIGestureRecognizer, shouldRecognizeSimultaneouslyWith other: UIGestureRecognizer) -> Bool { true }
        override func canPrevent(_ other: UIGestureRecognizer) -> Bool { false }
        override func canBePrevented(by other: UIGestureRecognizer) -> Bool { false }
    }
}
#endif
#endif
