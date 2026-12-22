import XCTest
@testable import UrBudget

/// S05 against December without Search (`ce4c9093`), Search UrBudget (Request 57): the register's
/// own work for a keystroke, end to end, as `TransactionsList` does it once its 150 ms settle has
/// passed (the settle is the same on both and isn't timed): the filter's rows, `RegisterBase.shown`,
/// with the shared matcher's answer (`register_query` on the prepared index) first on this build.
/// December's copy of this test (the same code without the matcher, kept in
/// docs/plans/2026-12-17-search-review/reports/checks-ios-s05-base.swift) runs in a worktree at
/// `ce4c9093` on the same simulator, build settings and workload; the two alternate.
///
/// Three parts, each over the workload's keystrokes:
/// - **warm**: one pass to warm up, then three timed passes;
/// - **edit**: six edits saved elsewhere; each is followed by the register's refresh (its index and
///   lines again, and here the matcher's index of the new revision, side by side as the app does)
///   with the next keystroke's rows (`refresh`), then five keystrokes (`afterEdit`);
/// - **save**: ten saves on another thread; keystrokes are timed while each is in flight (`duringSave`).
///
///     RUST_PROFILE=release TEST_RUNNER_URBUDGET_S05=1 TEST_RUNNER_URBUDGET_S05_OUT=/abs/out.json xcodebuild test \
///       -project ios/UrBudget.xcodeproj -scheme UrBudget -destination "id=<your sim>" -derivedDataPath <dd> \
///       CODE_SIGN_STYLE=Manual CODE_SIGN_IDENTITY=- SWIFT_OPTIMIZATION_LEVEL=-O -only-testing:UrBudgetTests/RegisterTypingS05Tests
@MainActor
final class RegisterTypingS05Tests: XCTestCase {
    private let clock = ContinuousClock()
    private func ms(_ d: Duration) -> Double { Double(d.components.seconds) * 1000 + Double(d.components.attoseconds) / 1e15 }

    private struct Register {
        var base: RegisterBase
        var schedules: [JSON]
        var prepared: RegisterPrepared?
    }

    /// The register's schedules over every account, as `TransactionsList.schedules` lists them.
    private static func schedules(_ budget: JSON) -> [JSON] {
        budget.rows("schedules").filter { !$0.text("nextDate").isEmpty && $0["transaction"].isObject }
            .sorted { ($0.flag("paused") ? 1 : 0, $0.text("nextDate")) < ($1.flag("paused") ? 1 : 0, $1.text("nextDate")) }
    }

    func testRegisterTypingAgainstDecember() async throws {
        let env = ProcessInfo.processInfo.environment
        guard env["URBUDGET_S05"] == "1" else { throw XCTSkip("Opt-in: set TEST_RUNNER_URBUDGET_S05=1.") }
        let root = URL(fileURLWithPath: #filePath).deletingLastPathComponent().deletingLastPathComponent().deletingLastPathComponent()
        let path = env["URBUDGET_SEARCH_WORKLOAD"] ?? root.appendingPathComponent("crates/target/search-workload/workload.json").path
        let document = try JSON.parse(Data(contentsOf: URL(fileURLWithPath: path)))
        XCTAssertEqual(document.text("format"), "urbudget-search-workload")
        let keystrokes = document["keystrokes"].array.map(\.string)
        let repository = try await TestLibrary.repository()
        var snapshot = try await repository.importAsNew(document["budget"].data())
        let today = Dates.today
        let matcher = EngineRegisterMatcher()
        var handles: [String] = []
        defer { for handle in handles { try? matcher.release(handle: handle) } }

        // The register's index and lines, and this build's matcher index, side by side.
        func build(_ snapshot: BudgetSnapshot) async throws -> Register {
            let budget = try XCTUnwrap(snapshot.budget)
            let revision = snapshot.revision
            async let lines = Task.detached(priority: .userInitiated) {
                RegisterBase(index: RegisterIndex(budget: budget), account: "", budget: budget, today: today)
            }.value
            async let prepared = Task.detached(priority: .userInitiated) { try matcher.prepare(expectedToken: revision) }.value
            let register = try await Register(base: lines, schedules: Self.schedules(budget), prepared: prepared)
            if let handle = register.prepared?.handle { handles.append(handle) }
            return register
        }
        func rows(_ keys: String, _ register: Register) throws -> Int {
            var filter = RegisterIndex.Filter(search: keys)
            if let prepared = register.prepared, let query = RegisterMatchQuery.make(filter) {
                let matches = try matcher.query(handle: prepared.handle, query: query, account: "", today: today)
                filter.matched = RegisterMatched(key: keys, prepared: prepared, matches: matches)
            }
            return register.base.shown(filter, schedules: register.schedules).sections.reduce(0) { $0 + $1.lines.count }
        }

        let started = clock.now
        var register = try await build(snapshot)
        let builtMs = ms(clock.now - started)
        var counts: [String: Int] = [:]
        var samples: [String: [Double]] = [:]
        for pass in 0..<4 {
            for keys in keystrokes {
                var count = 0
                let elapsed = try clock.measure { count = try rows(keys, register) }
                if pass == 0 { counts[keys] = count } else { samples["warm", default: []].append(ms(elapsed)) }
            }
        }

        // Edits saved elsewhere: the register refreshes, then typing goes on.
        var next = 0
        for edit in 0..<6 {
            var row = try XCTUnwrap(snapshot.budget).rows("transactions")[edit * 997]
            row["memo"] = .string("S05 edit \(edit)")
            try EngineEdits.elsewhere(["transactions": ["upsert": [row], "delete": []]], at: snapshot)
            snapshot = try await repository.load()
            let refreshing = clock.now
            register = try await build(snapshot)
            _ = try rows(keystrokes[next % keystrokes.count], register)
            samples["refresh", default: []].append(ms(clock.now - refreshing))
            next += 1
            for _ in 0..<5 {
                let keys = keystrokes[next % keystrokes.count]
                next += 1
                samples["afterEdit", default: []].append(ms(try clock.measure { _ = try rows(keys, register) }))
            }
        }

        // Saves landing while typing: keystrokes on the register as it stands while each is in flight.
        final class Flag: @unchecked Sendable {
            private let lock = NSLock()
            private var value = false
            var isSet: Bool { lock.lock(); defer { lock.unlock() }; return value }
            func set() { lock.lock(); value = true; lock.unlock() }
        }
        for save in 0..<10 {
            var row = try XCTUnwrap(snapshot.budget).rows("transactions")[save * 1_009 + 1]
            row["memo"] = .string("S05 save \(save)")
            let patch: JSON = ["transactions": ["upsert": [row], "delete": []]]
            let flag = Flag(), at = snapshot
            let saving = clock.now
            DispatchQueue.global(qos: .userInitiated).async { try? EngineEdits.elsewhere(patch, at: at); flag.set() }
            while !flag.isSet {
                let keys = keystrokes[next % keystrokes.count]
                next += 1
                samples["duringSave", default: []].append(ms(try clock.measure { _ = try rows(keys, register) }))
            }
            samples["save", default: []].append(ms(clock.now - saving))
            snapshot = try await repository.load()
            register = try await build(snapshot)
        }

        func percentile(_ sorted: [Double], _ p: Double) -> Double { sorted[max(0, Int((p * Double(sorted.count)).rounded(.up)) - 1)] }
        func rounded(_ v: Double) -> Double { (v * 10).rounded() / 10 }
        func stats(_ values: [Double]) -> [String: Double] {
            let sorted = values.sorted()
            guard !sorted.isEmpty else { return [:] }
            return ["n": Double(sorted.count), "p50": rounded(percentile(sorted, 0.5)), "p95": rounded(percentile(sorted, 0.95)), "max": rounded(sorted.last ?? 0)]
        }
        let result: [String: Any] = [
            "client": "ios", "side": "candidate",
            "environment": "simulator \(env["SIMULATOR_MODEL_IDENTIFIER"] ?? ""), register_query + RegisterBase.shown",
            "transactions": try XCTUnwrap(snapshot.budget).rows("transactions").count,
            "keystrokes": keystrokes.count,
            "buildMs": rounded(builtMs),
            "counts": counts,
            "parts": samples.mapValues(stats),
        ]
        let data = try JSONSerialization.data(withJSONObject: result, options: [.sortedKeys])
        print("register-typing-s05 \(String(decoding: data, as: UTF8.self))")
        if let out = env["URBUDGET_S05_OUT"] { try data.write(to: URL(fileURLWithPath: out)) }
    }
}
