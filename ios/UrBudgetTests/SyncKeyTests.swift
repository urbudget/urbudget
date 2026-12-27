import CoreImage
import XCTest
@testable import UrBudget

/// Account & sync's reading of what the engine says about the sync key
/// (docs/plans/2026-11-24-sync-device-approval.md): the status fields, which rows the screen
/// shows, a recovery code to show, where a shown device code stands, and the QR code's squares.
final class SyncKeyTests: XCTestCase {
    #if targetEnvironment(simulator) && DEBUG
    // Run in a separate test process, because the native service opens one library per process.
    func testLocalHouseholdExchange() async throws {
        let env = ProcessInfo.processInfo.environment
        guard let key = env["SYNC_QA_PEER"], UUID(uuidString: key) != nil,
              let port = UInt16(env["SYNC_QA_PEER_PORT"] ?? ""), port > 0,
              let site = env["URBUDGET_API"], site == "http://127.0.0.1:8792" else {
            throw XCTSkip("Opt in with sync-v2-ios-peer.mjs")
        }
        let call = NativeCore.service
        try NativeCore.initialize(directory: TestLibrary.folder)
        guard try call("cloud_status", [:]).text("site") == site else { return XCTFail("Expected a local debug service") }
        let email = "owner-ios@example.test"
        let login = try call("account_start", ["email": .string(email)])
        _ = try call("account_verify", ["email": .string(email), "code":login["devCode"]])
        _ = try call("sync_setup", ["passphrase":"local simulator test passphrase"])
        func sync() throws {
            for _ in 0..<3 { _ = try call("sync_now", [:]) }
        }
        func row() throws -> JSON {
            try XCTUnwrap(call("sync_household", ["forEmail": .string(email)]).rows("rows").first)
        }
        @discardableResult
        func perform(_ item: JSON, _ name: String, role: String? = nil) throws -> JSON {
            let request = try XCTUnwrap(item.rows("actions").map { $0["request"] }.first {
                $0.text("action") == name && (role == nil || $0.text("role") == role)
            })
            return try call("sync_membership", householdRequest(request, account: email, recipient: "guest@example.test", code: ""))
        }
        func peer(_ step: String, _ body: String = "") async throws {
            let base = "http://127.0.0.1:" + String(port)
            var request = URLRequest(url: try XCTUnwrap(URL(string: base + "/" + step)))
            request.setValue("Bearer " + key, forHTTPHeaderField: "Authorization")
            request.httpMethod = "POST"
            request.httpBody = Data(body.utf8)
            let (_, response) = try await URLSession(configuration: .ephemeral).data(for: request)
            XCTAssertEqual((response as? HTTPURLResponse)?.statusCode, 204, step)
        }
        try sync()
        // App samples deliberately stay local. Use a normal private budget as the starting point.
        let budget: JSON = [
            "schemaVersion": 2, "name":"iOS local save", "currency":"USD",
            "accounts":[["id":"checking", "name":"Checking", "kind":"cash", "openingBalance":100000, "archived":false]],
            "categories":[["id":"food", "name":"Food", "group":"Daily", "target":0]],
            "transactions":[], "assignments":[], "smsImportedMessageIds":["simulator-only"]
        ]
        let id = try call("create_budget", ["budget":budget])
        _ = try call("library_open", ["id":id])
        try sync()
        try perform(row(), "promote")
        try sync()
        let code = try perform(row(), "invite", role:"editor").text("invitation")
        XCTAssertFalse(code.isEmpty)
        try await peer("accept", code)
        try sync()
        try await peer("edit")
        try sync()
        let result = try call("load_budget", [:])["budget"]
        XCTAssertEqual(result.text("name"), "Edited on desktop")
        XCTAssertEqual(result["smsImportedMessageIds"], ["simulator-only"])
        let repository = BudgetRepository(folder: TestLibrary.folder)
        let before = try await repository.load()
        let from = before.revision
        try await peer("transaction")
        let report = try call("sync_now", [:])
        let to = try XCTUnwrap(syncRefreshRevision(report, library: call("library_snapshot", [:]), from: from))
        let delta = try call("load_budget", ["light":true, "sinceToken":.string(from)])
        XCTAssertNotNil(BudgetRepository.receive(delta, from: from, to: to))
        let refreshed = try await repository.loadAfterSync(from: from, to: to)
        XCTAssertEqual(refreshed.revision, to)
        XCTAssertEqual(refreshed.budget?.row("transactions", id: "desktop-row")?.text("payee"), "Added on desktop")
        XCTAssertEqual(refreshed.budget, try call("load_budget", ["light":true])["budget"])
        try perform(XCTUnwrap(row().rows("people").first), "remove")
        try sync()
        try await peer("removed")
        XCTAssertTrue(try row().rows("people").isEmpty)
        _ = try call("account_sign_out", [:])
    }
    #endif

    func testHouseholdConfirmationPreservesScopeAndSendsOnlyTheRequiredInput() {
        let remove: JSON = ["action":"remove", "grant":"g", "roster":3, "mine":"owner"]
        let request = householdRequest(remove, account: "me", recipient: "them", code: "code")
        XCTAssertEqual(request, ["action":"remove", "grant":"g", "roster":3, "mine":"owner", "forEmail":"me"])
        XCTAssertEqual(householdRequest(["action":"accept"], account: "me", recipient: "them", code: " code "),
                       ["action":"accept", "forEmail":"me", "invitation":"code"])
    }

    /// The sharing page sorts the engine's flat actions into the controls that carry them, by what
    /// each one asks for and never by its words, which are in the person's language.
    func testSharingActionsGoToTheControlsThatCarryThem() throws {
        let panel = try JSON.parse(#"""
        {"join":"sam","setup":false,"rows":[
          {"uid":"u1","id":"e1","title":"Home","shared":true,"role":"owner","info":"Owner","about":"","summary":"Shared with 1 person","note":"",
           "actions":[{"label":"Viewer","detail":"Can see everything","request":{"action":"invite","role":"viewer","budgetUid":"u1"}},{"label":"Editor","detail":"Can change everything","request":{"action":"invite","role":"editor","budgetUid":"u1"}}],
           "people":[{"title":"lina@example.test","role":"viewer","info":"Viewer","about":"Can see everything","tag":"","note":"","actions":[
              {"label":"Editor","detail":"Can change everything","request":{"action":"role","role":"editor"}},
              {"label":"Show invitation","request":{"action":"code"}},
              {"label":"Remove access","confirm":"Remove lina?","detail":"They lose access.","destructive":true,"request":{"action":"remove"}}]}]},
          {"uid":null,"id":"e2","title":"Trip","shared":false,"role":"owner","info":"","summary":"","note":"Kept only on this device.","actions":[],"people":[]}]}
        """#)
        let rows = panel["rows"].array.map(SharedBudget.init)
        XCTAssertEqual(rows.map(\.id), ["u1", "e2"], "a budget sync hasn't named yet goes by its library entry")
        XCTAssertEqual(rows[0].invites.map(\.role), ["viewer", "editor"])
        XCTAssertNil(rows[0].share)
        XCTAssertTrue(rows[0].others.isEmpty)
        XCTAssertEqual(rows[0].summary, "Owner · Shared with 1 person")
        let person = try XCTUnwrap(rows[0].people.first)
        XCTAssertEqual(person.changeRole?.role, "editor")
        XCTAssertEqual(person.changeRole?.question, "", "a role changes at once")
        XCTAssertNotNil(person.show)
        XCTAssertEqual(person.others.map(\.name), ["remove"])
        XCTAssertTrue(person.others[0].destructive)
        XCTAssertEqual(person.others[0].question, "Remove lina?")
        XCTAssertNil(rows[1].share, "a budget that can't be shared says why instead")
        XCTAssertEqual(rows[1].note, "Kept only on this device.")
    }

    func testOnlyAReplyThatCarriesAnInvitationIsShownAsOne() {
        XCTAssertNil(SharingInvitation(["grant": "g"]))
        let made = SharingInvitation(["invitation": "secret", "person": "lina@example.test", "message": "Join me", "notice": "Send it privately."])
        XCTAssertEqual(made?.person, "lina@example.test")
        XCTAssertEqual(made?.message, "Join me")
        XCTAssertNil(made?.qr)
    }

    func testRoleOnlyUpdatesAreScopedToTheSharedBudget() {
        for (index, role) in ["viewer", "editor", "viewer"].enumerated() {
            let access: JSON = ["canWrite": .bool(role == "editor"), "role": .string(role),
                                "accessRevision": .string(String(index)), "canManage": false]
            let library: JSON = ["entries": [["id": "mine", "path": "/personal"],
                                             ["id": "guest", "path": "/family", "access": access]]]
            let entries = SharedEntry.all(library)
            XCTAssertNil(entries.open("/personal"))
            XCTAssertEqual(entries.open("/family")?.canManage, false)
            XCTAssertEqual(entries.open("/family")?.canWrite, role == "editor")
            XCTAssertEqual(entries.open("/family")?.accessRevision, String(index))
        }
    }

    /// Only the open budget's own access decides, found by the file it's open from: its library id
    /// is another name for it.
    func testABudgetSharedForViewingIsKnownWhileItIsOpen() throws {
        let library = try JSON.parse(#"{"entries":[{"id":"e1","path":"/b/1"},{"id":"e2","path":"/b/2","access":{"role":"viewer","canWrite":false}},{"id":"e3","path":"/b/3","access":{"role":"editor","canWrite":true}}]}"#)
        let shared = SharedEntry.all(library)
        XCTAssertEqual(shared.map(\.id), ["e2", "e3"])
        XCTAssertEqual(shared.open("/b/2")?.canWrite, false)
        XCTAssertEqual(shared.open("/b/3")?.canWrite, true)
        XCTAssertNil(shared.open("/b/1"), "another one shared for viewing leaves this one alone")
        XCTAssertNil(shared.open("e2"))
        XCTAssertNil(shared.open(nil))
    }

    /// An invitation is answered; a code from another device unlocks. Neither is taken for the other.
    func testAnInvitationIsToldFromASyncCode() {
        XCTAssertTrue(SyncKey.isInvitation(" urbudget://join/1/abc "))
        XCTAssertTrue(SyncKey.isInvitation("URBUDGET://JOIN/1/abc"))
        XCTAssertFalse(SyncKey.isInvitation("urbudget://ask/1/abc"))
        XCTAssertFalse(SyncKey.isInvitation("urbudget://open/budget"))
        XCTAssertFalse(SyncKey.isRequest("urbudget://join/1/abc"))
    }

    @MainActor func testAutomaticSyncRespectsBatchingAndShowsQueuedRetriesWithoutAReview() async throws {
        let store = BudgetStore()
        let coordinator = SyncCoordinator()
        coordinator.attach(store)
        let defaults = UserDefaults.standard
        let previous = defaults.object(forKey: SyncCoordinator.automaticKey)
        let answering = NativeCore.answering
        defer {
            NativeCore.answering = answering
            defaults.set(previous, forKey: SyncCoordinator.automaticKey)
        }
        defaults.set(true, forKey: SyncCoordinator.automaticKey)
        let report = try JSON.parse(#"{"state":"waiting","budgets":[{"id":"a","state":"queued","message":"Saved changes will retry."}]}"#)
        let account: JSON = ["email":"qa@example.test", "sync":["enabled":true, "protocol":2, "unlocked":true, "last":report]]
        let attempted = expectation(description: "An automatic pass reaches the engine")
        NativeCore.answering = { @Sendable method, params in
            switch method {
            case "cloud_status": return account
            case "library_snapshot": return ["entries":[]]
            case "sync_now":
                XCTAssertEqual(params["automatic"], .bool(true))
                attempted.fulfill()
                return report
            default: return nil
            }
        }
        await coordinator.syncAutomatically()
        await fulfillment(of: [attempted], timeout: 2)
        XCTAssertEqual(coordinator.standing, .waiting)
        XCTAssertFalse(coordinator.needsYou)
        XCTAssertEqual(SyncBudgets.waitingForPerson(coordinator.lastReport), 0)
        XCTAssertTrue(SyncBudgets.needing(coordinator.lastReport).isEmpty)
    }

    /// Leaving the app during a pass keeps it running until that pass is over, and then sends what
    /// was saved meanwhile. The grant used to be given back at once, with the pass half done.
    @MainActor func testLeavingTheAppWaitsForThePassUnderWay() async {
        for (saved, expected) in [(true, ["pass over", "sync"]), (false, ["pass over"])] {
            let passes = SyncPasses()
            var log: [String] = []
            passes.begin()
            let leaving = Task { @MainActor in
                await passes.finish(pending: { saved }, sync: { log.append("sync") })
                log.append("grant back")
            }
            for _ in 0..<20 { await Task.yield() }
            XCTAssertEqual(log, [], "nothing ends while the pass runs")
            log.append("pass over")
            passes.end()
            await leaving.value
            XCTAssertEqual(log, expected + ["grant back"])
        }
        // With no pass under way, leaving makes one, as before.
        var synced = 0
        await SyncPasses().finish(pending: { false }, sync: { synced += 1 })
        XCTAssertEqual(synced, 1)
        // The OS took the grant back during the pass: nothing new starts.
        let passes = SyncPasses()
        passes.begin()
        let ended = Task { @MainActor in await passes.finish(pending: { true }, sync: { synced += 1 }) }
        for _ in 0..<20 { await Task.yield() }
        ended.cancel()
        passes.end()
        await ended.value
        XCTAssertEqual(synced, 1)
    }

    /// The coordinator's own flag follows its passes: `syncNow` while one runs starts no other.
    @MainActor func testTheCoordinatorSaysItIsSyncingOnlyDuringAPass() async throws {
        let store = BudgetStore()
        let coordinator = SyncCoordinator()
        coordinator.attach(store)
        let answering = NativeCore.answering
        defer { NativeCore.answering = answering }
        let asked = expectation(description: "One pass reaches the engine")
        let release = DispatchSemaphore(value: 0)
        NativeCore.answering = { @Sendable method, _ in
            switch method {
            case "cloud_status": return ["email":"qa@example.test", "sync":["enabled":true, "protocol":2, "unlocked":true]]
            case "library_snapshot": return ["entries":[]]
            case "sync_now":
                asked.fulfill()
                release.wait()
                return ["state":"ok", "budgets":[]]
            default: return nil
            }
        }
        let pass = Task { @MainActor in try await coordinator.syncNow() }
        await fulfillment(of: [asked], timeout: 2)
        XCTAssertTrue(coordinator.syncing)
        try await coordinator.syncNow()
        XCTAssertTrue(coordinator.syncing)
        release.signal()
        _ = try await pass.value
        XCTAssertFalse(coordinator.syncing)
    }

    /// An account still on protocol 1 syncs nothing (sync.rs `held_back`), but its passes still
    /// run (one after a move made on another device syncs): this one says to move, which the
    /// status line says and the move row offers.
    @MainActor func testAnAccountOnProtocol1IsToldToMove() async throws {
        let store = BudgetStore()
        let coordinator = SyncCoordinator()
        coordinator.attach(store)
        let defaults = UserDefaults.standard
        let previous = defaults.object(forKey: SyncCoordinator.automaticKey)
        let answering = NativeCore.answering
        defer {
            NativeCore.answering = answering
            defaults.set(previous, forKey: SyncCoordinator.automaticKey)
        }
        defaults.set(true, forKey: SyncCoordinator.automaticKey)
        let move = "Move to the new sync in Sync settings to keep syncing. Your budgets are saved on this device."
        let report: JSON = ["state": "attention", "message": .string(move), "budgets": []]
        let account: JSON = ["email": "qa@example.test", "sync": ["protocol": 1, "unlocked": true, "upgradeAvailable": true, "last": report]]
        let attempted = expectation(description: "A pass for an account on protocol 1 reaches the engine")
        NativeCore.answering = { @Sendable method, _ in
            switch method {
            case "cloud_status": return account
            case "library_snapshot": return ["entries": []]
            case "sync_now":
                attempted.fulfill()
                return report
            default: return nil
            }
        }
        await coordinator.syncAutomatically()
        await fulfillment(of: [attempted], timeout: 2)
        XCTAssertEqual(coordinator.standing, .attention)
        XCTAssertTrue(coordinator.needsYou)
        XCTAssertEqual(SyncLine.line(syncing: false, pending: false, report: coordinator.lastReport), .failed(move))
        XCTAssertTrue(SyncMove.offered(try XCTUnwrap(coordinator.status)))
    }

    func testFundingNotesStayVisibleWithoutAskingForAttention() throws {
        let report = try JSON.parse(#"{"state":"ok","budgets":[{"id":"a","state":"synced","notes":["Check February"]},{"id":"b","state":"merged","notes":[]}]}"#)
        XCTAssertEqual(SyncBudgets.needing(report).map { $0.text("id") }, ["a"])
        XCTAssertEqual(SyncBudgets.syncingCount(report), 2)
        XCTAssertEqual(SyncBudgets.waitingForPerson(report), 0)
        XCTAssertEqual(SyncCoordinator.standing(unlocked: true, enabled: true, syncing: false, pending: false, report: report), .synced)
    }

    private func status(_ sync: String) throws -> JSON {
        try JSON.parse(#"{"email":"qa@example.test","sync":\#(sync)}"#)
    }

    /// sync.rs `Status` as it's serialized, with the fields this work added.
    func testStatusSaysWhatTheKeyIsMadeFromAndWhetherACodeIsUnsaved() throws {
        let made = try status(#"{"unlocked":true,"protocol":2,"enabled":true,"upgradeAvailable":false,"upgradeNeedsPassphrase":false,"secret":"code","recovery":true,"recoveryUnsaved":true,"last":null}"#)
        XCTAssertEqual(SyncKey.secret(made), "code")
        XCTAssertTrue(SyncKey.hasRecoveryCopy(made))
        XCTAssertTrue(SyncKey.recoveryUnsaved(made))
        XCTAssertTrue(SyncKey.canReplaceRecoveryCode(made))

        let chosen = try status(#"{"unlocked":true,"protocol":1,"enabled":true,"secret":"passphrase","recovery":false,"recoveryUnsaved":false}"#)
        XCTAssertEqual(SyncKey.secret(chosen), "passphrase")
        XCTAssertFalse(SyncKey.hasRecoveryCopy(chosen))
        XCTAssertFalse(SyncKey.recoveryUnsaved(chosen))
        XCTAssertFalse(SyncKey.canReplaceRecoveryCode(chosen), "a replacement code needs the new sync")

        // No key, or nothing heard yet: the engine says null. An older engine says nothing.
        for quiet in [try status(#"{"unlocked":false,"protocol":1,"secret":null,"recovery":false,"recoveryUnsaved":false}"#),
                      try status(#"{"unlocked":false,"protocol":1}"#), JSON.object([:])] {
            XCTAssertEqual(SyncKey.secret(quiet), "")
            XCTAssertFalse(SyncKey.hasRecoveryCopy(quiet))
            XCTAssertFalse(SyncKey.recoveryUnsaved(quiet))
            XCTAssertFalse(SyncKey.canReplaceRecoveryCode(quiet))
        }
        XCTAssertFalse(SyncKey.canReplaceRecoveryCode(try status(#"{"unlocked":false,"protocol":2,"secret":"code"}"#)), "locked")
    }

    /// Turn on sync, the unlock rows or the unlocked ones: `sync_key_info` decides, asked fresh.
    func testTheKeyDecidesWhichRowsShow() throws {
        let locked = try status(#"{"unlocked":false,"protocol":2,"secret":"code","recovery":false}"#)
        let unheard = try status(#"{"unlocked":false,"protocol":1,"secret":null}"#)
        let unlocked = try status(#"{"unlocked":true,"protocol":2,"secret":"code"}"#)
        let none = try JSON.parse(#"{"exists":false,"secret":null,"recovery":false,"protocol":2}"#)
        let code = try JSON.parse(#"{"exists":true,"secret":"code","recovery":false,"protocol":2}"#)
        let passphrase = try JSON.parse(#"{"exists":true,"secret":"passphrase","recovery":true,"protocol":1}"#)

        XCTAssertEqual(SyncKey.stage(unheard, info: nil), .asking)
        XCTAssertEqual(SyncKey.stage(unheard, info: none), .none)
        XCTAssertEqual(SyncKey.stage(unheard, info: code), .locked)
        // Offline before the answer: the last sync heard of a key, so unlocking is offered.
        XCTAssertEqual(SyncKey.stage(locked, info: nil), .locked)
        // A reset elsewhere since: the fresh answer wins over what the last sync saved.
        XCTAssertEqual(SyncKey.stage(locked, info: none), .none)
        XCTAssertEqual(SyncKey.stage(unlocked, info: nil), .unlocked)
        XCTAssertEqual(SyncKey.stage(unlocked, info: none), .unlocked, "this device holds the key whatever was asked before")
        XCTAssertEqual(SyncKey.stage([:], info: nil), .asking)

        // What the box is labelled for: the fresh answer first, then the last sync's word.
        XCTAssertEqual(SyncKey.secret(unheard, info: code), "code")
        XCTAssertEqual(SyncKey.secret(locked, info: passphrase), "passphrase")
        XCTAssertEqual(SyncKey.secret(locked, info: nil), "code")
        XCTAssertEqual(SyncKey.secret(unheard, info: none), "")
        XCTAssertTrue(SyncKey.hasRecoveryCopy(locked, info: passphrase))
        XCTAssertFalse(SyncKey.hasRecoveryCopy(try status(#"{"recovery":true}"#), info: code))
    }

    /// `sync_setup`, `sync_reset`, `sync_recovery_create` and `sync_recovery_unsaved` answer with
    /// a code to show, or without one.
    func testARecoveryCodeIsShownOnlyWhenTheAnswerCarriesOne() throws {
        let made = try JSON.parse(#"{"created":true,"protocol":2,"recoveryCode":"0123-4567-89AB-CDEF-GHJK-MNPQ"}"#)
        XCTAssertEqual(RecoveryCode(made)?.code, "0123-4567-89AB-CDEF-GHJK-MNPQ")
        XCTAssertEqual(RecoveryCode(made)?.id, "0123-4567-89AB-CDEF-GHJK-MNPQ")
        XCTAssertNil(RecoveryCode(try JSON.parse(#"{"created":false,"protocol":2}"#)), "unlocked with a passphrase")
        XCTAssertNil(RecoveryCode(.null), "sync_recovery_unsaved with nothing kept")
        XCTAssertNil(RecoveryCode(["recoveryCode": ""]))
        XCTAssertNil(RecoveryCode(["recoveryCode": .null]))
    }

    /// The real engine, signed out: the status has the new fields, there's no code to show, and
    /// a device code can't be asked for.
    func testTheEngineSignedOutHasNoKeyAndNoCode() async throws {
        _ = try await TestLibrary.repository()
        let status = try NativeCore.service("cloud_status")
        for field in ["secret", "recovery", "recoveryUnsaved"] { XCTAssertTrue(status["sync"].has(field), field) }
        XCTAssertEqual(SyncKey.secret(status), "")
        XCTAssertFalse(SyncKey.hasRecoveryCopy(status))
        XCTAssertFalse(SyncKey.recoveryUnsaved(status))
        XCTAssertEqual(SyncKey.stage(status, info: nil), .asking)
        XCTAssertNil(RecoveryCode(try NativeCore.service("sync_recovery_unsaved")))
        XCTAssertEqual(try NativeCore.service("sync_recovery_saved"), .null)
    }

    /// `sync_pair_offer`'s answer, and what `sync_pair_state` then says of it: a device is added
    /// only when the server says the key was collected, never by the clock.
    func testAShownCodeIsCollectedOrRunsOut() throws {
        let now = try XCTUnwrap(SyncKey.date("2026-11-24T10:00:00.000Z"))
        let answer = try JSON.parse(#"{"id":"82a4d067d9aa39431ee15f1626c663e9","code":"0123-4567-89AB-CDEF-GHJK-MNPQ","qr":{"size":21,"modules":"\#(String(repeating: "10", count: 220))1"},"expiresAt":"2026-11-24T10:05:00.000Z"}"#)
        let offer = try XCTUnwrap(PairingOffer(answer, now: now))
        XCTAssertEqual(offer.id, "82a4d067d9aa39431ee15f1626c663e9")
        XCTAssertEqual(offer.code, "0123-4567-89AB-CDEF-GHJK-MNPQ")
        XCTAssertEqual(offer.qr?.size, 21)
        XCTAssertEqual(offer.expiresAt.timeIntervalSince(now), 300)

        let waiting: JSON = ["waiting": true, "collected": false]
        let collected: JSON = ["waiting": false, "collected": true]
        let gone: JSON = ["waiting": false, "collected": false]
        XCTAssertEqual(offer.standing(waiting, now: now), .waiting)
        XCTAssertEqual(offer.standing(collected, now: now.addingTimeInterval(3)), .collected)
        // Ran out, or taken back: a second after it was shown or at the end, it's never a device added.
        XCTAssertEqual(offer.standing(gone, now: now.addingTimeInterval(1)), .expired)
        XCTAssertEqual(offer.standing(gone, now: now.addingTimeInterval(300)), .expired)
        // The server decides while it answers, whatever this device's clock says.
        XCTAssertEqual(offer.standing(waiting, now: now.addingTimeInterval(900)), .waiting)
        XCTAssertEqual(offer.standing(collected, now: now.addingTimeInterval(900)), .collected)
        // No answer (offline): the code stands until its time is up.
        XCTAssertEqual(offer.standing(nil, now: now.addingTimeInterval(299)), .waiting)
        XCTAssertEqual(offer.standing(nil, now: now.addingTimeInterval(300)), .expired)
        // An engine from before `collected` never calls a device added.
        XCTAssertEqual(offer.standing(["waiting": false], now: now.addingTimeInterval(3)), .expired)

        // Times without fractions read too; without one at all, a code lasts five minutes.
        XCTAssertEqual(SyncKey.date("2026-11-24T10:05:00Z"), offer.expiresAt)
        var undated = answer
        undated.remove("expiresAt")
        XCTAssertEqual(PairingOffer(undated, now: now)?.expiresAt, offer.expiresAt)
        // A code with no picture can still be typed.
        var unpictured = answer
        unpictured["qr"] = .null
        XCTAssertNil(try XCTUnwrap(PairingOffer(unpictured, now: now)).qr)
        XCTAssertNil(PairingOffer(["code": "0123-4567-89AB-CDEF-GHJK-MNPQ"], now: now))
        XCTAssertNil(PairingOffer(["id": "82a4d067d9aa39431ee15f1626c663e9"], now: now))
    }

    /// `sync_devices`' answer (v2.rs `devices`): what each row is called and what it says under that.
    func testADeviceRowSaysWhichDeviceItIsAndWhenItLastSynced() throws {
        let now = try XCTUnwrap(SyncKey.date("2026-11-24T10:00:00.000Z"))
        let answer = try JSON.parse(#"""
        {"devices":[
          {"id":"b","name":"Ahmad's MacBook","updateNote":"Open UrBudget.","addedAt":"2026-11-01T08:00:00.000Z","lastSyncedAt":"2026-11-24T09:55:00.000Z","current":false},
          {"id":"a","name":"iPhone","deviceInfo":"iOS · UrBudget 1.2.0","contactNote":"Last contact 2026-11-24","pending":true,"pendingNote":"Sync in progress","addedAt":"2026-10-01T08:00:00.000Z","lastSeenAt":"2026-11-24T09:59:50.000Z","current":true},
          {"id":"c","name":null,"addedAt":"2026-11-03T08:00:00Z","lastSeenAt":null,"current":false},
          {"id":"d","name":"  ","addedAt":null,"lastSyncedAt":"2026-11-24T09:59:30.000Z","current":false},
          {"name":"no id"}, "not a device"
        ]}
        """#)
        let devices = SyncDevice.list(answer)
        XCTAssertEqual(devices.map(\.id), ["a", "b", "c", "d"], "this device first, the engine's order after it")

        XCTAssertTrue(devices[0].updateNote.isEmpty)
        XCTAssertEqual(devices[1].updateNote, "Open UrBudget.")
        XCTAssertEqual(devices[0].title, .named("iPhone"))
        XCTAssertEqual(devices[0].deviceInfo, "iOS · UrBudget 1.2.0")
        XCTAssertEqual(devices[0].detail(now: now), .contact("Last contact 2026-11-24"))
        XCTAssertTrue(devices[0].pending)
        XCTAssertEqual(devices[0].pendingNote, "Sync in progress")
        XCTAssertEqual(devices[1].title, .named("Ahmad's MacBook"))
        XCTAssertEqual(devices[1].detail(now: now), .lastSynced(try XCTUnwrap(SyncKey.date("2026-11-24T09:55:00.000Z"))))
        // Registered before names were kept: called by the day it was added, and not seen since.
        XCTAssertEqual(devices[2].title, .added(try XCTUnwrap(SyncKey.date("2026-11-03T08:00:00Z"))))
        XCTAssertEqual(devices[2].detail(now: now), .notYet)
        XCTAssertEqual(devices[3].title, .unnamed, "a blank name is no name")
        XCTAssertEqual(devices[3].detail(now: now), .syncedJustNow)

        // The device in hand with no name yet is "This iPhone" once, not twice.
        let unnamed = try XCTUnwrap(SyncDevice(["id": "a", "name": .null, "current": true]))
        XCTAssertEqual(unnamed.title, .thisDevice)
        XCTAssertEqual(unnamed.detail(now: now), .notYet)

        XCTAssertEqual(SyncDevice.list(.null), [])
        XCTAssertEqual(SyncDevice.list(["devices": []]), [])
        XCTAssertNil(SyncDevice(["name": "no id"]))
    }

    func testTimesReadAsHowLongAgo() throws {
        let now = try XCTUnwrap(SyncKey.date("2026-11-24T10:00:00.000Z"))
        let english = Locale(identifier: "en_US")
        XCTAssertTrue(SyncKey.isJustNow(now.addingTimeInterval(-59), now: now))
        XCTAssertFalse(SyncKey.isJustNow(now.addingTimeInterval(-60), now: now))
        XCTAssertTrue(SyncKey.isJustNow(now.addingTimeInterval(30), now: now), "a clock that runs ahead")
        XCTAssertEqual(SyncKey.ago(now.addingTimeInterval(-120), now: now, locale: english), "2 minutes ago")
        XCTAssertEqual(SyncKey.ago(now.addingTimeInterval(-5 * 3600), now: now, locale: english), "5 hours ago")
        // Never "in 30 seconds": a time ahead of this device's clock reads as now.
        XCTAssertEqual(SyncKey.ago(now.addingTimeInterval(30), now: now, locale: english), "1 second ago")
        XCTAssertFalse(SyncKey.ago(now.addingTimeInterval(-300), now: now, locale: Locale(identifier: "ar")).isEmpty)
    }

    /// The one status line while sync is on: what needs the person comes first.
    func testTheStatusLineSaysWhatNeedsThePersonFirst() throws {
        func report(_ state: String, _ budgets: String = "", message: String = "") throws -> JSON {
            try JSON.parse(#"{"state":"\#(state)","message":"\#(message)","at":"2026-11-24T09:58:00.000Z","budgets":[\#(budgets)]}"#)
        }
        let at = try XCTUnwrap(SyncKey.date("2026-11-24T09:58:00.000Z"))
        let synced = #"{"id":"1","name":"Home","state":"synced"}"#
        let queued = #"{"id":"2","name":"Trip","state":"queued"}"#
        let kept = #"{"id":"3","name":"Old","state":"recovery"}"#
        let deviceOnly = #"{"id":"4","name":"Private","state":"local_only"}"#

        XCTAssertEqual(SyncLine.line(syncing: false, pending: false, report: nil), .on(nil), "on, and not synced yet")
        XCTAssertEqual(SyncLine.line(syncing: false, pending: false, report: try report("ok", synced)), .on(at))
        XCTAssertEqual(SyncLine.line(syncing: true, pending: false, report: try report("ok", queued)), .syncing)
        XCTAssertEqual(SyncLine.line(syncing: false, pending: false, report: try report("ok", [synced, queued, kept].joined(separator: ","))), .needsYou(1))
        // A budget kept only on this device is a choice, not something sync waits for.
        XCTAssertEqual(SyncLine.line(syncing: false, pending: false, report: try report("ok", [synced, deviceOnly].joined(separator: ","))), .on(at))
        XCTAssertEqual(SyncLine.line(syncing: false, pending: false, report: try report("offline", synced)), .offline)
        XCTAssertEqual(SyncLine.line(syncing: false, pending: false, report: try report("offline", queued)), .offline)
        XCTAssertEqual(SyncLine.line(syncing: false, pending: true, report: try report("ok", synced)), .waiting)
        XCTAssertEqual(SyncLine.line(syncing: false, pending: false, report: try report("ok", #"{"id":"1","state":"queued"}"#)), .waiting)
        XCTAssertEqual(SyncLine.line(syncing: false, pending: false, report: try report("waiting")), .waiting)
        XCTAssertEqual(SyncLine.line(syncing: false, pending: false, report: try report("error", synced, message: "The server didn't answer.")), .failed("The server didn't answer."))
        XCTAssertEqual(SyncLine.line(syncing: false, pending: false, report: try report("error")), .failed(""))
    }

    /// Budgets lists only what needs something; the rest are counted.
    func testOnlyBudgetsThatNeedSomethingAreListed() throws {
        let report = try JSON.parse(#"""
        {"state":"ok","budgets":[
          {"id":"1","name":"Home","state":"synced"},
          {"id":"3","name":"Old","state":"recovery"},
          {"id":"4","name":"Private","state":"local_only"},
          {"id":"5","name":"Shop","state":"uploaded"},
          {"id":"6","name":"Broken","state":"error","message":"Couldn't read the cloud copy."},
          {"id":"7","name":"Elsewhere","state":"cloud_only"},
          {"id":"8","name":"Gone","state":"trashed"},
          {"id":"9","name":"Later","state":"something_new","message":"Said by a newer engine."},
          {"id":"10","name":"Silent","state":"something_new"},
          {"id":"11","name":"Queued","state":"queued"}
        ]}
        """#)
        XCTAssertEqual(SyncBudgets.needing(report).map { $0.text("id") }, ["3", "4", "6", "9"])
        XCTAssertEqual(SyncBudgets.syncingCount(report), 3)
        XCTAssertEqual(SyncBudgets.waitingForPerson(report), 2)
        XCTAssertEqual(SyncBudgets.needing(nil), [])
        XCTAssertEqual(SyncBudgets.syncingCount(nil), 0)

        let rows = Dictionary(uniqueKeysWithValues: report.rows("budgets").map { ($0.text("id"), $0) })
        func row(_ id: String) throws -> JSON { try XCTUnwrap(rows[id]) }
        // One action a row.
        XCTAssertEqual(SyncBudgets.action(try row("3")), .library)
        XCTAssertEqual(SyncBudgets.action(try row("4")), .startSyncing)
        XCTAssertEqual(SyncBudgets.action(try row("6")), SyncBudgets.Action.none)
        // A budget in the account that isn't on this device opens from the budget library.
        XCTAssertEqual(SyncBudgets.action(try row("7")), SyncBudgets.Action.none)
        // One sentence: the engine's words where it has some.
        XCTAssertEqual(SyncBudgets.sentence(try row("3")), .keptCopy)
        XCTAssertEqual(SyncBudgets.sentence(try row("4")), .deviceOnly)
        XCTAssertEqual(SyncBudgets.sentence(["state": "update_app"]), .state("update_app"))
    }

    /// The plan sits beside the account only while there is something to do or to know.
    func testThePlanShowsOnlyWhenItNeedsSomething() throws {
        func overview(_ sync: String, _ subscription: String) throws -> JSON {
            try JSON.parse(#"{"sync":\#(sync),"subscription":\#(subscription)}"#)
        }
        let renewing = try overview(#"{"active":true}"#, #"{"provider":"apple","status":"active","renewsAt":"2026-12-24T10:00:00.000Z"}"#)
        XCTAssertFalse(SyncPlan.needsAttention(renewing), "a plan in good standing takes no room")
        XCTAssertFalse(SyncPlan.offered(renewing))
        let elsewhere = try overview(#"{"active":true}"#, #"{"provider":"stripe","status":"active","renewsAt":"2026-12-24T10:00:00.000Z"}"#)
        XCTAssertFalse(SyncPlan.needsAttention(elsewhere))

        let none = try overview(#"{"active":false}"#, "null")
        XCTAssertTrue(SyncPlan.needsAttention(none))
        XCTAssertTrue(SyncPlan.offered(none))
        XCTAssertTrue(SyncPlan.showStatus(none), "older servers still require a subscription")
        let joining = try overview(#"{"active":false,"available":false,"household":true}"#, "null")
        XCTAssertTrue(SyncPlan.offered(joining))
        XCTAssertFalse(SyncPlan.showStatus(joining), "joining a shared budget does not require a plan")
        let paymentDue = try overview(#"{"active":false,"household":true}"#, #"{"provider":"apple","status":"unpaid"}"#)
        XCTAssertTrue(SyncPlan.showStatus(paymentDue))
        XCTAssertTrue(SyncPlan.showStatus(renewing))
        // In a budget someone else shares: it syncs on its owner's plan.
        let guest = try overview(#"{"active":false,"available":true}"#, "null")
        XCTAssertFalse(SyncPlan.needsAttention(guest))
        XCTAssertEqual([guest, none].map { SyncPlan.canSync($0) }, [true, false])
        XCTAssertNil(SyncPlan.canSync(nil))
        let ending = try overview(#"{"active":true}"#, #"{"provider":"apple","status":"active","renewsAt":null,"endsAt":"2026-12-24T10:00:00.000Z"}"#)
        XCTAssertTrue(SyncPlan.ending(ending))
        XCTAssertTrue(SyncPlan.needsAttention(ending))
        XCTAssertFalse(SyncPlan.offered(ending), "still paid for: nothing to buy yet")
        let ended = try overview(#"{"active":false}"#, #"{"provider":"apple","status":"expired","endsAt":"2026-11-01T10:00:00.000Z"}"#)
        XCTAssertFalse(SyncPlan.ending(ended))
        XCTAssertTrue(SyncPlan.offered(ended))
        let unpaid = try overview(#"{"active":true}"#, #"{"provider":"apple","status":"unpaid","renewsAt":"2026-11-20T10:00:00.000Z"}"#)
        XCTAssertTrue(SyncPlan.unpaid(unpaid))
        XCTAssertTrue(SyncPlan.needsAttention(unpaid))
        // Sync given by UrBudget (the App Review account's) can still be bought.
        let given = try overview(#"{"active":true}"#, #"{"provider":"comp","status":"active"}"#)
        XCTAssertTrue(SyncPlan.offered(given))
        XCTAssertTrue(SyncPlan.needsAttention(given))
        // Nothing is said while the overview loads, or when it has no word on sync.
        XCTAssertFalse(SyncPlan.needsAttention(nil))
        XCTAssertFalse(SyncPlan.offered(nil))
        XCTAssertFalse(SyncPlan.needsAttention(["subscription": .null]))
    }

    /// The real engine, signed out: there is no account whose devices to list.
    func testTheEngineSignedOutListsNoDevices() async throws {
        _ = try await TestLibrary.repository()
        XCTAssertThrowsError(try NativeCore.service("sync_devices")) { error in
            XCTAssertTrue(error.localizedDescription.contains("Sign in"), error.localizedDescription)
        }
    }

    /// The camera passes over QR codes that aren't UrBudget's.
    func testOnlyUrBudgetsCodesAreScanned() {
        XCTAssertTrue(SyncKey.scannable("urbudget://pair/1/0123456789ABCDEFGHJKMNPQ"))
        XCTAssertTrue(SyncKey.scannable("URBUDGET://ASK/1/0123456789ABCDEFGHJKMNPQ"), "as a phone may hand a link on")
        XCTAssertTrue(SyncKey.isRequest("urbudget://ask/1/0123456789ABCDEFGHJKMNPQ"))
        XCTAssertTrue(SyncKey.isRequest("URBUDGET-ASK:1:0123456789ABCDEFGHJKMNPQ"))
        XCTAssertFalse(SyncKey.isRequest("urbudget://pair/1/0123456789ABCDEFGHJKMNPQ"))
        XCTAssertTrue(SyncKey.scannable("URBUDGET-PAIR:1:0123456789ABCDEFGHJKMNPQ"))
        XCTAssertTrue(SyncKey.scannable("URBUDGET-ASK:1:0123456789ABCDEFGHJKMNPQ"))
        XCTAssertTrue(SyncKey.scannable(" URBUDGET-NEXT:2:whatever a later version shows\n"), "the engine says to update")
        XCTAssertFalse(SyncKey.scannable("https://urbudget.app/"))
        XCTAssertFalse(SyncKey.scannable("0123-4567-89AB-CDEF-GHJK-MNPQ"), "typed, never scanned")
        XCTAssertFalse(SyncKey.scannable(""))
    }

    /// codes.rs `qr`: rows end to end, "1" for dark.
    func testQRSquaresReadRowByRow() throws {
        var rows = [String](repeating: String(repeating: "0", count: 21), count: 21)
        rows[0] = "1" + String(repeating: "0", count: 20)
        rows[2] = String(repeating: "0", count: 5) + "1" + String(repeating: "0", count: 15)
        rows[20] = String(repeating: "0", count: 20) + "1"
        let qr = try XCTUnwrap(QRModules(["size": 21, "modules": .string(rows.joined())]))
        XCTAssertEqual(qr.size, 21)
        XCTAssertTrue(qr.isDark(row: 0, column: 0))
        XCTAssertTrue(qr.isDark(row: 2, column: 5))
        XCTAssertFalse(qr.isDark(row: 5, column: 2), "rows first")
        XCTAssertTrue(qr.isDark(row: 20, column: 20))
        XCTAssertFalse(qr.isDark(row: 20, column: 19))
        XCTAssertFalse(qr.isDark(row: -1, column: 0))
        XCTAssertFalse(qr.isDark(row: 0, column: 21))

        // Anything that isn't a whole code draws nothing, and its characters can still be typed.
        XCTAssertNil(QRModules(["size": 21, "modules": .string(String(rows.joined().dropLast()))]))
        XCTAssertNil(QRModules(["size": 21, "modules": .string("2" + String(rows.joined().dropFirst()))]))
        XCTAssertNil(QRModules(["size": 3, "modules": "101010101"]))
        XCTAssertNil(QRModules(["size": 0, "modules": ""]))
        XCTAssertNil(QRModules(.null))
    }

    /// One pixel a square, black on white, inside the quiet zone.
    func testQRImageIsDarkOnWhiteWithAQuietZone() throws {
        var rows = [String](repeating: String(repeating: "0", count: 21), count: 21)
        rows[0] = "1" + String(repeating: "0", count: 20)
        rows[2] = String(repeating: "0", count: 5) + "1" + String(repeating: "0", count: 15)
        let image = try XCTUnwrap(try XCTUnwrap(QRModules(["size": 21, "modules": .string(rows.joined())])).image())
        XCTAssertEqual(image.width, 29)
        XCTAssertEqual(image.height, 29)
        let pixels = try gray(image, scale: 1)
        XCTAssertEqual(pixels.count, 29 * 29)
        XCTAssertEqual(pixels[4 * 29 + 4], 0, "the first square, after the quiet zone")
        XCTAssertEqual(pixels[6 * 29 + 9], 0, "row 2, column 5")
        XCTAssertEqual(pixels[9 * 29 + 6], 255)
        XCTAssertEqual(pixels.filter { $0 == 0 }.count, 2)
        XCTAssertEqual(pixels.filter { $0 == 255 }.count, 29 * 29 - 2)
    }

    /// A real QR code, taken apart into the engine's squares and drawn by the app, reads back as
    /// what it holds: nothing is mirrored, turned or cropped on the way to the screen.
    func testADrawnCodeReadsBack() throws {
        let payload = "URBUDGET-PAIR:1:0123456789ABCDEFGHJKMNPQ"
        let generator = try XCTUnwrap(CIFilter(name: "CIQRCodeGenerator"))
        generator.setValue(Data(payload.utf8), forKey: "inputMessage")
        generator.setValue("M", forKey: "inputCorrectionLevel")
        let output = try XCTUnwrap(generator.outputImage)
        let context = CIContext()
        let source = try XCTUnwrap(context.createCGImage(output, from: output.extent))
        let all = try gray(source, scale: 1)
        // The generator's own margin is left out: the engine sends the squares alone.
        var top = source.height, left = source.width, bottom = -1, right = -1
        for row in 0..<source.height {
            for column in 0..<source.width where all[row * source.width + column] < 128 {
                top = min(top, row)
                bottom = max(bottom, row)
                left = min(left, column)
                right = max(right, column)
            }
        }
        let size = bottom - top + 1
        XCTAssertEqual(right - left + 1, size)
        var modules = ""
        for row in 0..<size {
            for column in 0..<size { modules += all[(top + row) * source.width + left + column] < 128 ? "1" : "0" }
        }
        let qr = try XCTUnwrap(QRModules(["size": .int(Int64(size)), "modules": .string(modules)]))

        let scale = 8
        let drawn = try XCTUnwrap(qr.image())
        let side = drawn.width * scale
        let provider = try XCTUnwrap(CGDataProvider(data: Data(try gray(drawn, scale: scale)) as CFData))
        let enlarged = try XCTUnwrap(CGImage(width: side, height: side, bitsPerComponent: 8, bitsPerPixel: 8, bytesPerRow: side,
                                             space: CGColorSpaceCreateDeviceGray(), bitmapInfo: CGBitmapInfo(rawValue: CGImageAlphaInfo.none.rawValue),
                                             provider: provider, decode: nil, shouldInterpolate: false, intent: .defaultIntent))
        let detector = try XCTUnwrap(CIDetector(ofType: CIDetectorTypeQRCode, context: context, options: [CIDetectorAccuracy: CIDetectorAccuracyHigh]))
        let read = detector.features(in: CIImage(cgImage: enlarged)).compactMap { ($0 as? CIQRCodeFeature)?.messageString }
        XCTAssertEqual(read, [payload])
    }

    /// An image's pixels as 8-bit grey, top row first, each drawn `scale` pixels wide without smoothing.
    private func gray(_ image: CGImage, scale: Int) throws -> [UInt8] {
        let width = image.width * scale, height = image.height * scale
        var pixels = [UInt8](repeating: 0, count: width * height)
        try pixels.withUnsafeMutableBytes { buffer in
            let canvas = try XCTUnwrap(CGContext(data: buffer.baseAddress, width: width, height: height, bitsPerComponent: 8, bytesPerRow: width,
                                                 space: CGColorSpaceCreateDeviceGray(), bitmapInfo: CGImageAlphaInfo.none.rawValue))
            canvas.interpolationQuality = .none
            canvas.draw(image, in: CGRect(x: 0, y: 0, width: width, height: height))
        }
        return pixels
    }
}
