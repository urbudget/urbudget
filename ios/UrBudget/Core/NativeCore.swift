import Foundation

/// The versioned JSON boundary to the Rust engine and services (crates/urbudget-ios), the same
/// requests Android sends over JNI. All financial rules are implemented in urbudget-core.
enum NativeCore {
    private static let version: JSON = 1

    /// Pure engine requests (calculate, workflows, imports). Callable from any thread.
    static func engine(_ method: String, budget: JSON? = nil, params: JSON = [:]) throws -> JSON {
        var request: JSON = ["version": version, "method": .string(method), "params": params]
        if let budget { request["budget"] = budget }
        return try decode(send(urbudget_invoke, request.serialized()))
    }

    static func reportingSignal(_ name: String) {
        Task.detached(priority: .utility) {
            _ = try? NativeCore.service("reporting", ["action":"signal", "name":.string(name)])
        }
    }

    /// Opens the budget library and the sealed credential vault in `directory`.
    static func initialize(directory: URL) throws {
        _ = try decode(send(urbudget_initialize, directory.path))
        // Keep optional credentials and pending reports off device backups.
        // The financial database and recovery settings have their own policy.
        var reports = directory.appendingPathComponent("OptionalReports", isDirectory: true)
        try? FileManager.default.createDirectory(at: reports, withIntermediateDirectories: true)
        var flags = URLResourceValues()
        flags.isExcludedFromBackup = true
        try? reports.setResourceValues(flags)
    }

    #if DEBUG
    /// Tests answer a service request themselves, as a mocked engine would: nil sends it on.
    nonisolated(unsafe) static var answering: ((String, JSON) throws -> JSON?)?
    #endif

    /// The open budget after a service call, as the reply's envelope says: its id and revision
    /// (nil with none open), whether the call changed it, and whether it's another budget now or
    /// this one replaced whole (a restore, a YNAB import, Fresh Start).
    struct Budget: Equatable, Sendable {
        var id: String?
        var token: String?
        var changed: Bool
        var replaced: Bool
    }

    /// Storage, account, sync, bank and assistant services. Blocks until done: call off the main thread.
    static func service(_ method: String, _ params: JSON = [:]) throws -> JSON { try call(method, params).value }

    /// A service's reply and what it did to the open budget: nil when the request never reached
    /// the runtime, or a test answered it. A refusal throws `AppError` with its code.
    static func call(_ method: String, _ params: JSON = [:]) throws -> (value: JSON, budget: Budget?) {
        #if DEBUG
        if let answering, let reply = try answering(method, params) { return (reply, nil) }
        #endif
        let request: JSON = ["version": version, "method": .string(method), "params": params]
        let bytes = request.serialized()
        let keyed = ["edit_budget", "undo_budget", "redo_budget", "restore_recovery"].contains(method)
            && !params.text("requestId").isEmpty
        let reply = try serviceReply(keyed: keyed) { send(urbudget_service, bytes) }
        let open = reply["budget"]
        let budget = open.isObject ? Budget(id: open["id"].isNull ? nil : open.text("id"), token: open["token"].isNull ? nil : open.text("token"),
                                            changed: open["changed"].bool, replaced: open["replaced"].bool) : nil
        let error = reply["error"]
        // `ok` can be null: the key is the answer.
        if reply.has("ok") && !reply.has("error") { return (reply["ok"], budget) }
        let unknown = String(localized: "The service could not complete this request.")
        if case .string(let message) = error { throw AppError(message) }
        throw AppError(error.text("message", unknown), code: error["code"].isNull ? nil : error.text("code"))
    }

    /// A missing reply can follow a successful commit. The retry uses exactly
    /// the same bytes, including the original request ID and expected token.
    static func serviceReply(keyed: Bool, send: () -> String) throws -> JSON {
        let first = send()
        if !keyed { return try JSON.parse(first) }
        if let reply = try? JSON.parse(first), reply.has("ok") != reply.has("error") {
            return reply
        }
        return try JSON.parse(send())
    }

    private static func send(_ function: (UnsafePointer<CChar>?) -> UnsafeMutablePointer<CChar>?, _ text: String) -> String {
        text.withCString { pointer in
            guard let reply = function(pointer) else {
                let nothing: JSON = ["ok": false, "error": .string(String(localized: "The engine returned nothing."))]
                return nothing.serialized()
            }
            defer { urbudget_free(reply) }
            return String(cString: reply)
        }
    }

    /// The engine's and the initializer's replies: `{ok, value}` or `{ok: false, error}`.
    private static func decode(_ text: String) throws -> JSON {
        let reply = try JSON.parse(text)
        guard reply["ok"].bool else {
            throw AppError(reply.text("error", String(localized: "The service could not complete this request.")))
        }
        return reply["value"]
    }
}
