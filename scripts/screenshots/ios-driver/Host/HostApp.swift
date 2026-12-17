import SwiftUI

/// The UI-test runner's required host: the tests drive app.urbudget.native, not this.
@main
struct HostApp: App {
    var body: some Scene {
        WindowGroup { Text("UrBudget visual driver") }
    }
}
