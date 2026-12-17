import XCTest
@testable import UrBudget

/// Register typing on the shared search workload (Search UrBudget, Request 57, check S05): the
/// register index is prepared once, then each state of the workload's keystrokes is matched as
/// the Transactions page matches it (`RegisterIndex.matching`), timed on this simulator.
///
/// Opt-in, as the Rust benchmarks are. Write the workload, then run this class on your own
/// simulator (`TEST_RUNNER_` passes the variables to the test process):
///
///     cargo run -p urbudget-core --features test-support --example search_workload -- crates/target/search-workload/workload.json
///     TEST_RUNNER_URBUDGET_SEARCH_BENCH=1 TEST_RUNNER_URBUDGET_SEARCH_BENCH_LABEL=baseline xcodebuild test \
///       -project ios/UrBudget.xcodeproj -scheme UrBudget -destination "id=<your sim>" -derivedDataPath build/dd \
///       CODE_SIGN_STYLE=Manual CODE_SIGN_IDENTITY=- SWIFT_OPTIMIZATION_LEVEL=-O -only-testing:UrBudgetTests/RegisterTypingBenchTests
///
/// One warm-up pass, then three timed passes of every keystroke; p50 and p95 are over all timed
/// keystrokes (the sorted sample at ⌈0.5n⌉ and ⌈0.95n⌉), as the desktop and Android report them.
final class RegisterTypingBenchTests: XCTestCase {
    func testRegisterTypingOnTheSharedSearchWorkload() throws {
        let env = ProcessInfo.processInfo.environment
        guard env["URBUDGET_SEARCH_BENCH"] == "1" else { throw XCTSkip("Opt-in: set TEST_RUNNER_URBUDGET_SEARCH_BENCH=1.") }
        let root = URL(fileURLWithPath: #filePath).deletingLastPathComponent().deletingLastPathComponent().deletingLastPathComponent()
        let path = env["URBUDGET_SEARCH_WORKLOAD"] ?? root.appendingPathComponent("crates/target/search-workload/workload.json").path
        let document = try JSON.parse(Data(contentsOf: URL(fileURLWithPath: path)))
        XCTAssertEqual(document.text("format"), "urbudget-search-workload")
        let keystrokes = document["keystrokes"].array.map { $0.text }
        let budget = document["budget"]

        let clock = ContinuousClock()
        let ms = { (d: Duration) in Double(d.components.seconds) * 1000 + Double(d.components.attoseconds) / 1e15 }
        var index: RegisterIndex?
        let prepared = clock.measure { index = RegisterIndex(budget: budget) }
        let register = try XCTUnwrap(index)

        // The keystrokes, phrase by phrase: each phrase starts from one character in an empty field.
        var phrases: [[String]] = []
        for keys in keystrokes {
            if keys.count == 1 || phrases.isEmpty { phrases.append([]) }
            phrases[phrases.count - 1].append(keys)
        }
        var samples: [Double] = []
        var byPhrase: [String: [Double]] = [:]
        var found = 0
        for pass in 0..<4 {
            for phrase in phrases {
                for keys in phrase {
                    var rows: [RegisterIndex.Entry] = []
                    let elapsed = ms(clock.measure { rows = register.matching(.init(search: keys)) })
                    found &+= rows.count
                    if pass == 0 { continue }
                    samples.append(elapsed)
                    byPhrase[phrase.last!, default: []].append(elapsed)
                }
            }
        }
        samples.sort()
        func percentile(_ sorted: [Double], _ p: Double) -> Double { sorted[max(0, Int((p * Double(sorted.count)).rounded(.up)) - 1)] }
        func rounded(_ v: Double) -> Double { (v * 10).rounded() / 10 }
        var phraseStats: [String: Any] = [:]
        for (name, values) in byPhrase {
            let sorted = values.sorted()
            phraseStats[name] = ["p50": rounded(percentile(sorted, 0.5)), "p95": rounded(percentile(sorted, 0.95))]
        }
        let result: [String: Any] = [
            "client": "ios",
            "label": env["URBUDGET_SEARCH_BENCH_LABEL"] ?? "",
            "environment": "simulator, RegisterIndex.matching, \(ProcessInfo.processInfo.environment["SIMULATOR_MODEL_IDENTIFIER"] ?? "")",
            "transactions": budget.rows("transactions").count,
            "keystrokes": keystrokes.count,
            "samples": samples.count,
            "initialMs": rounded(ms(prepared)),
            "p50": rounded(percentile(samples, 0.5)),
            "p95": rounded(percentile(samples, 0.95)),
            "max": rounded(samples.last ?? 0),
            "phrases": phraseStats,
            "found": found,
        ]
        let data = try JSONSerialization.data(withJSONObject: result, options: [.sortedKeys])
        print("register-typing \(String(decoding: data, as: UTF8.self))")
        if let out = env["URBUDGET_SEARCH_BENCH_OUT"] { try data.write(to: URL(fileURLWithPath: out)) }
    }
}
