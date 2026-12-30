import XCTest

/// Runs a capture plan against the UrBudget debug build (`app.urbudget.native`) for
/// scripts/screenshots/visual-ios.mjs. The plan is a JSON file named by the `VISUAL_PLAN`
/// environment variable (`TEST_RUNNER_VISUAL_PLAN` on the xcodebuild command line):
///
///     {"bundleId": "app.urbudget.native", "log": "/abs/run.log",
///      "scenes": [{"name": "loan-plan-form", "launch": ["-seed", "release-en.json", …],
///                  "steps": [{"tap": "Payoff plan"}, {"wait": 1}], "shot": "/abs/out.png"}]}
///
/// Steps: `tap` (a label or identifier; `contains`, `index`, `kind`: button|cell|text|switch|any,
/// `dx`/`dy`: a point inside it),
/// `tapAt` ([x, y] in points), `press` (long press, `duration`), `swipe` (up|down|left|right,
/// optional `on`), `scrollTo` (swipes up until the label is on screen), `type`, `wait`
/// (seconds), `waitFor` (a label, `timeout`), `shot` (a PNG path), `dump` (the element tree to a
/// text file), `launch` (arguments) and `terminate`. A scene whose step fails is logged and
/// skipped; the next scene starts with a fresh launch.
final class DriverTests: XCTestCase {
    struct Failure: Error, CustomStringConvertible { let description: String }

    var app: XCUIApplication!
    var log: FileHandle?

    func note(_ text: String) {
        let line = "\(ISO8601DateFormatter().string(from: Date())) \(text)\n"
        log?.write(line.data(using: .utf8)!)
        print(line, terminator: "")
    }

    func element(_ step: [String: Any], key: String) throws -> XCUIElement {
        let target = step[key] as? String ?? ""
        let contains = step["contains"] as? Bool ?? false
        let predicate = contains
            ? NSPredicate(format: "label CONTAINS %@ OR identifier CONTAINS %@ OR value CONTAINS %@", target, target, target)
            : NSPredicate(format: "label == %@ OR identifier == %@", target, target)
        let kind: XCUIElement.ElementType = switch step["kind"] as? String {
        case "button": .button
        case "cell": .cell
        case "text": .staticText
        case "field": .textField
        case "switch": .switch
        default: .any
        }
        let query = app.descendants(matching: kind).matching(predicate)
        let index = step["index"] as? Int ?? 0
        let timeout = step["timeout"] as? Double ?? 6
        let deadline = Date().addingTimeInterval(timeout)
        repeat {
            let all = query.allElementsBoundByIndex.filter { $0.exists && $0.isHittable }
            if all.count > index { return all[index] }
            Thread.sleep(forTimeInterval: 0.4)
        } while Date() < deadline
        let any = query.allElementsBoundByIndex
        if any.count > index, step["offscreen"] as? Bool == true { return any[index] }
        throw Failure(description: "no hittable '\(target)' (\(any.count) matches)")
    }

    func run(_ step: [String: Any]) throws {
        if let args = step["launch"] as? [String] {
            app.terminate()
            app.launchArguments = args
            app.launch()
            _ = app.wait(for: .runningForeground, timeout: 15)
        } else if step["terminate"] != nil {
            app.terminate()
        } else if step["tap"] != nil {
            let target = try element(step, key: "tap")
            if let dx = step["dx"] as? Double {
                // A point inside the element, e.g. a Toggle's switch at the trailing edge of its row.
                target.coordinate(withNormalizedOffset: CGVector(dx: dx, dy: step["dy"] as? Double ?? 0.5)).tap()
            } else {
                target.tap()
            }
        } else if let point = step["tapAt"] as? [Double] {
            app.coordinate(withNormalizedOffset: .zero).withOffset(CGVector(dx: point[0], dy: point[1])).tap()
        } else if step["press"] != nil {
            try element(step, key: "press").press(forDuration: step["duration"] as? Double ?? 1.0)
        } else if let direction = step["swipe"] as? String {
            let target: XCUIElement = step["on"] != nil ? try element(step, key: "on") : app
            switch direction {
            case "up": target.swipeUp()
            case "down": target.swipeDown()
            case "left": target.swipeLeft()
            default: target.swipeRight()
            }
        } else if let target = step["scrollTo"] as? String {
            let predicate = step["contains"] as? Bool == true
                ? NSPredicate(format: "label CONTAINS %@ OR identifier CONTAINS %@", target, target)
                : NSPredicate(format: "label == %@ OR identifier == %@", target, target)
            for _ in 0..<(step["max"] as? Int ?? 8) {
                let found = app.descendants(matching: .any).matching(predicate).allElementsBoundByIndex.first { $0.isHittable }
                if let found {
                    // `center`: the list may still be coasting, and a row that stops near the top can sit
                    // under a pinned group header, where a tap lands on the header; one near the bottom can
                    // sit under the add button. Let it stop, then drag it slowly (no momentum) back toward
                    // the middle, in its own column (on iPad the middle of the window is another pane).
                    if step["center"] as? Bool == true {
                        Thread.sleep(forTimeInterval: 1.5)
                        let window = app.windows.firstMatch.frame
                        let x = (found.frame.midX - window.minX) / window.width
                        let y = (found.frame.midY - window.minY) / window.height
                        let drag: (CGFloat, CGFloat)? = y < 0.3 ? (0.35, min(0.9, 0.35 + 0.45 - y))
                            : y > 0.72 ? (0.65, max(0.1, 0.65 - (y - 0.5))) : nil
                        if let (from, to) = drag {
                            let start = app.coordinate(withNormalizedOffset: CGVector(dx: x, dy: from))
                            let end = app.coordinate(withNormalizedOffset: CGVector(dx: x, dy: to))
                            start.press(forDuration: 0.05, thenDragTo: end, withVelocity: .slow, thenHoldForDuration: 0.5)
                            Thread.sleep(forTimeInterval: 1.0)
                        }
                    }
                    return
                }
                if step["direction"] as? String == "down" { app.swipeDown() } else { app.swipeUp() }
                Thread.sleep(forTimeInterval: 0.5)
            }
            throw Failure(description: "'\(target)' never came on screen")
        } else if let text = step["type"] as? String {
            app.typeText(text)
        } else if let seconds = step["wait"] as? Double {
            Thread.sleep(forTimeInterval: seconds)
        } else if step["waitFor"] != nil {
            var s = step
            s["timeout"] = step["timeout"] as? Double ?? 15
            _ = try element(s, key: "waitFor")
        } else if let path = step["shot"] as? String {
            try XCUIScreen.main.screenshot().pngRepresentation.write(to: URL(fileURLWithPath: path))
            note("shot \(path)")
        } else if let path = step["dump"] as? String {
            try app.debugDescription.write(toFile: path, atomically: true, encoding: .utf8)
        } else {
            throw Failure(description: "unknown step \(step)")
        }
    }

    func testRunPlan() throws {
        let env = ProcessInfo.processInfo.environment
        guard let planPath = env["VISUAL_PLAN"] else { throw Failure(description: "VISUAL_PLAN is not set") }
        let plan = try JSONSerialization.jsonObject(with: Data(contentsOf: URL(fileURLWithPath: planPath))) as! [String: Any]
        if let path = plan["log"] as? String {
            FileManager.default.createFile(atPath: path, contents: nil)
            log = FileHandle(forWritingAtPath: path)
        }
        app = XCUIApplication(bundleIdentifier: plan["bundleId"] as? String ?? "app.urbudget.native")
        // `attach`: the steps act on the app as it already runs, which capture-ios.mjs launched.
        if plan["attach"] as? Bool == true { app.activate() }
        for scene in plan["scenes"] as? [[String: Any]] ?? [] {
            let name = scene["name"] as? String ?? "?"
            do {
                if let args = scene["launch"] as? [String] { try run(["launch": args]) }
                if let settle = scene["settle"] as? Double { Thread.sleep(forTimeInterval: settle) } else { Thread.sleep(forTimeInterval: 2.5) }
                for (i, step) in (scene["steps"] as? [[String: Any]] ?? []).enumerated() {
                    do { try run(step) } catch {
                        if step["optional"] as? Bool == true { note("optional step \(i) of \(name): \(error)"); continue }
                        throw Failure(description: "step \(i) \(step): \(error)")
                    }
                    Thread.sleep(forTimeInterval: step["after"] as? Double ?? 0.8)
                }
                if let shot = scene["shot"] as? String { try run(["shot": shot]) }
                note("ok \(name)")
            } catch {
                note("FAIL \(name): \(error)")
                if let dump = scene["dumpOnFail"] as? String { try? app.debugDescription.write(toFile: dump, atomically: true, encoding: .utf8) }
            }
        }
        log?.closeFile()
    }
}
