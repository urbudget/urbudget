import XCTest
@testable import UrBudget

/// A form with something typed in it asks before it closes; one as it opened doesn't.
@MainActor
final class FormEditsTests: XCTestCase {
    func testAFormAsItOpenedClosesAtOnce() {
        let edits = FormEdits()
        var closed = 0
        edits.leave { closed += 1 }
        XCTAssertEqual(closed, 1, "Before anything is noted")
        edits.note(["name": "Rent"])
        XCTAssertFalse(edits.dirty, "The first is how it opened")
        edits.leave { closed += 1 }
        XCTAssertEqual(closed, 2)
        XCTAssertFalse(edits.asking)
    }

    func testAChangedFormAsksAndClosesOnlyOnDiscard() {
        let edits = FormEdits()
        var closed = 0
        edits.note(["name": "Rent"])
        edits.note(["name": "Rent and bills"])
        XCTAssertTrue(edits.dirty)
        edits.leave { closed += 1 }
        XCTAssertTrue(edits.asking)
        XCTAssertEqual(closed, 0, "Not until the person says so")
        // Kept editing: the question goes away and nothing closed. Asked again, Discard closes it once.
        edits.asking = false
        edits.leave { closed += 1 }
        edits.discard()
        edits.discard()
        XCTAssertEqual(closed, 1)
    }

    func testTypingBackWhatWasThereIsNoChange() {
        let edits = FormEdits()
        edits.note(["name": "Rent"])
        edits.note(["name": "Ren"])
        edits.note(["name": "Rent"])
        XCTAssertFalse(edits.dirty)
        edits.mark(true)
        XCTAssertTrue(edits.dirty, "A form that compares itself says so")
    }
}
