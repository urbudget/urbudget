import XCTest
@testable import UrBudget

/// Register typing on the shared search workload (Search UrBudget, Request 57, check S05), timed on
/// this simulator. Each state of the workload's keystrokes is filtered two ways:
///
/// - **base**: the register's own filter, `RegisterIndex.matching` with no matcher answer, as the
///   register filtered at de282f1f (the fallback now; it also reads the money-back label words);
/// - **candidate**: what the register does now: the filters as the matcher's query
///   (`RegisterMatchQuery.make`), `register_query` on the handle `register_prepare` gave once, the
///   answer as `RegisterMatched`, then the register's selection and order (`matching` with it).
///
/// Base and candidate alternate, three rounds each; a round is one warm-up pass, then three timed
/// passes of every keystroke. p50 and p95 are over every timed keystroke of a side's rounds (the
/// sorted sample at ⌈0.5n⌉ and ⌈0.95n⌉), as the desktop and Android report them.
///
/// Opt-in, as the Rust benchmarks are. Write the workload, then run this class on your own
/// simulator (`TEST_RUNNER_` passes the variables to the test process; `RUST_PROFILE=release`
/// links the optimized engine):
///
///     cargo run -p urbudget-core --features test-support --example search_workload -- crates/target/search-workload/workload.json
///     RUST_PROFILE=release TEST_RUNNER_URBUDGET_SEARCH_BENCH=1 xcodebuild test \
///       -project ios/UrBudget.xcodeproj -scheme UrBudget -destination "id=<your sim>" -derivedDataPath build/dd \
///       CODE_SIGN_STYLE=Manual CODE_SIGN_IDENTITY=- SWIFT_OPTIMIZATION_LEVEL=-O -only-testing:UrBudgetTests/RegisterTypingBenchTests
@MainActor
final class RegisterTypingBenchTests: XCTestCase {
    private let clock = ContinuousClock()
    private func ms(_ d: Duration) -> Double { Double(d.components.seconds) * 1000 + Double(d.components.attoseconds) / 1e15 }

    func testRegisterTypingOnTheSharedSearchWorkload() async throws {
        let env = ProcessInfo.processInfo.environment
        guard env["URBUDGET_SEARCH_BENCH"] == "1" else { throw XCTSkip("Opt-in: set TEST_RUNNER_URBUDGET_SEARCH_BENCH=1.") }
        let root = URL(fileURLWithPath: #filePath).deletingLastPathComponent().deletingLastPathComponent().deletingLastPathComponent()
        let path = env["URBUDGET_SEARCH_WORKLOAD"] ?? root.appendingPathComponent("crates/target/search-workload/workload.json").path
        let document = try JSON.parse(Data(contentsOf: URL(fileURLWithPath: path)))
        XCTAssertEqual(document.text("format"), "urbudget-search-workload")
        let keystrokes = document["keystrokes"].array.map(\.string)

        // The workload as a budget of the library, as the register reads it.
        let repository = try await TestLibrary.repository()
        let snapshot = try await repository.importAsNew(Data(CanonicalJSON.string(document["budget"]).utf8))
        let budget = try XCTUnwrap(snapshot.budget)
        var index: RegisterIndex?
        let built = ms(clock.measure { index = RegisterIndex(budget: budget) })
        let register = try XCTUnwrap(index)
        let matcher = EngineRegisterMatcher()
        var prepared: RegisterPrepared?
        let preparing = try clock.measure { prepared = try matcher.prepare(expectedToken: snapshot.revision) }
        let preparedMs = ms(preparing)
        let handle = try XCTUnwrap(prepared)
        defer { try? matcher.release(handle: handle.handle) }
        let today = Dates.today

        let base = { (keys: String) -> Int in register.matching(.init(search: keys)).count }
        let candidate = { (keys: String) throws -> Int in
            var filter = RegisterIndex.Filter(search: keys)
            guard let query = RegisterMatchQuery.make(filter) else { return register.matching(filter).count }
            let matches = try matcher.query(handle: handle.handle, query: query, account: "", today: today)
            filter.matched = RegisterMatched(key: keys, prepared: handle, matches: matches)
            return register.matching(filter).count
        }
        // Where the two sides count different rows: the matcher reads more than the register's own
        // filter did (amounts as typed, prefixes, label words), so some may differ; listed, not failed.
        var apart: [String] = []
        for keys in keystrokes {
            let own = base(keys), shared = try candidate(keys)
            if own != shared { apart.append("\(keys): \(own) vs \(shared)") }
        }

        var samples: [String: [Double]] = ["base": [], "candidate": []]
        for _ in 0..<3 {
            for side in ["base", "candidate"] {
                for pass in 0..<4 {
                    for keys in keystrokes {
                        let elapsed = try clock.measure { _ = side == "base" ? base(keys) : try candidate(keys) }
                        if pass > 0 { samples[side, default: []].append(ms(elapsed)) }
                    }
                }
            }
        }
        func percentile(_ sorted: [Double], _ p: Double) -> Double { sorted[max(0, Int((p * Double(sorted.count)).rounded(.up)) - 1)] }
        func rounded(_ v: Double) -> Double { (v * 10).rounded() / 10 }
        func stats(_ values: [Double]) -> [String: Double] {
            let sorted = values.sorted()
            return ["p50": rounded(percentile(sorted, 0.5)), "p95": rounded(percentile(sorted, 0.95)), "max": rounded(sorted.last ?? 0)]
        }
        let result: [String: Any] = [
            "client": "ios",
            "environment": "simulator \(env["SIMULATOR_MODEL_IDENTIFIER"] ?? ""), base RegisterIndex.matching, candidate register_query + RegisterIndex.matching",
            "transactions": budget.rows("transactions").count,
            "keystrokes": keystrokes.count,
            "samplesPerSide": samples["base"]?.count ?? 0,
            "indexMs": rounded(built),
            "prepareMs": rounded(preparedMs),
            "base": stats(samples["base"] ?? []),
            "candidate": stats(samples["candidate"] ?? []),
            "keystrokesApart": apart,
        ]
        let data = try JSONSerialization.data(withJSONObject: result, options: [.sortedKeys])
        print("register-typing \(String(decoding: data, as: UTF8.self))")
        if let out = env["URBUDGET_SEARCH_BENCH_OUT"] { try data.write(to: URL(fileURLWithPath: out)) }
    }
}
