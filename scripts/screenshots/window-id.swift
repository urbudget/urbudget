// Lists the on-screen windows of a process named "urbudget" (the desktop debug build):
// "<window id> <pid> <width> <height> <layer>". visual-desktop.mjs compiles it into build/.
import CoreGraphics
import Foundation
let list = CGWindowListCopyWindowInfo([.optionOnScreenOnly], kCGNullWindowID) as? [[String: Any]] ?? []
for w in list where (w[kCGWindowOwnerName as String] as? String) == "urbudget" {
    let b = w[kCGWindowBounds as String] as? [String: Any] ?? [:]
    print(w[kCGWindowNumber as String]!, w[kCGWindowOwnerPID as String]!, b["Width"]!, b["Height"]!, w[kCGWindowLayer as String]!)
}
