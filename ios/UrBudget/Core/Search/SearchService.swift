import Foundation

/// The engine's search calls (contract section 1), as the session uses them. Phones call them
/// through `urbudget_service`; every `search_*` method is in the dispatcher's independent branch,
/// so none waits for the edit queue. Each blocks until done: call off the main thread.
protocol SearchService: Sendable {
    func open(context: SearchContextWire, sources: SearchClientSources?, expectedToken: String?) throws -> SearchOpened
    func query(context: SearchContextWire, request: SearchRequestWire) throws -> SearchPageWire
    func refresh(session: String, context: SearchContextWire, expectedToken: String?) throws -> SearchOpened
    func sources(session: String, sources: SearchClientSources) throws -> String
    func resolve(session: String, context: SearchContextWire, destination: SearchDestinationWire) throws -> SearchResolved
    func close(session: String) throws
}

/// The Rust engine's search (crates/urbudget-services, `search_*`).
struct EngineSearchService: SearchService {
    func open(context: SearchContextWire, sources: SearchClientSources?, expectedToken: String?) throws -> SearchOpened {
        var params: JSON = ["contract": .int(Int64(SearchContract.version)), "context": try JSON(encoding: context)]
        if let sources { params["sources"] = try JSON(encoding: sources) }
        if let expectedToken, !expectedToken.isEmpty { params["expectedToken"] = .string(expectedToken) }
        return try NativeCore.service("search_open", params).decoded(SearchOpened.self)
    }

    func query(context: SearchContextWire, request: SearchRequestWire) throws -> SearchPageWire {
        try NativeCore.service("search_query", ["context": try JSON(encoding: context), "request": try JSON(encoding: request)])
            .decoded(SearchPageWire.self)
    }

    func refresh(session: String, context: SearchContextWire, expectedToken: String?) throws -> SearchOpened {
        var params: JSON = ["session": .string(session), "context": try JSON(encoding: context)]
        if let expectedToken, !expectedToken.isEmpty { params["expectedToken"] = .string(expectedToken) }
        return try NativeCore.service("search_refresh", params).decoded(SearchOpened.self)
    }

    func sources(session: String, sources: SearchClientSources) throws -> String {
        try NativeCore.service("search_sources", ["session": .string(session), "sources": try JSON(encoding: sources)]).text("contextKey")
    }

    func resolve(session: String, context: SearchContextWire, destination: SearchDestinationWire) throws -> SearchResolved {
        try NativeCore.service("search_resolve", ["session": .string(session), "context": try JSON(encoding: context),
                                                  "destination": try JSON(encoding: destination)]).decoded(SearchResolved.self)
    }

    func close(session: String) throws {
        _ = try NativeCore.service("search_close", ["session": .string(session)])
    }
}
