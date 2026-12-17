import Foundation

// Shared by the app and its widgets (both targets compile this file), so a subcategory's path
// reads the same on a screen and on a widget.

/// Text isolated for right-to-left display: a name keeps its own direction inside a path.
func isolate(_ text: String) -> String { "\u{2068}\(text)\u{2069}" }

/// A path as the app shows it, "Food & Drinks › Coffee", each name isolated. The widgets pass the
/// app's language (`WidgetContext`'s bundle and locale), which their extension may not have as its own.
func subcategoryPath(_ category: String, _ subcategory: String, bundle: Bundle? = nil, locale: Locale = .current) -> String {
    let parent = isolate(category), child = isolate(subcategory)
    return String(localized: "\(parent) › \(child)", bundle: bundle, locale: locale,
                  comment: "A line's category with its subcategory: \"Food & Drinks › Coffee\". Each name arrives already isolated for right-to-left text.")
}
