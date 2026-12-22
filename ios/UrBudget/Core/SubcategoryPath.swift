import Foundation

// Shared by the app and its widgets (both targets compile this file), so a subcategory's path
// reads the same on a screen and on a widget.

/// Text isolated for right-to-left display: a name keeps its own direction inside a path.
func isolate(_ text: String) -> String { "\u{2068}\(text)\u{2069}" }

/// A path as the app shows it, "Food & Drinks › Coffee", each name isolated. The widgets pass the
/// app's language (`WidgetContext`'s bundle and locale), which their extension may not have as its own.
///
/// In a right-to-left language the path starts with a right-to-left mark (U+200F). The names are
/// isolated and the "›" between them is neutral, so without it nothing in the path is strong and
/// a view that takes its direction from the text lays it out left to right: the parent on the
/// left, read child first. With it the parent is on the right and the "›" turns to "‹", as
/// Android and the payee's pair names draw it.
func subcategoryPath(_ category: String, _ subcategory: String, bundle: Bundle? = nil, locale: Locale = .current,
                     rightToLeft: Bool? = nil) -> String {
    let parent = isolate(category), child = isolate(subcategory)
    let path = String(localized: "\(parent) › \(child)", bundle: bundle, locale: locale,
                      comment: "A line's category with its subcategory: \"Food & Drinks › Coffee\". Each name arrives already isolated for right-to-left text.")
    return (rightToLeft ?? pathIsRightToLeft(bundle: bundle, locale: locale)) ? "\u{200F}" + path : path
}

/// Whether a path is drawn right to left: in the app, its language (`Bundle.main`'s first
/// localization); on a widget, the app's language the widget was given.
func pathIsRightToLeft(bundle: Bundle?, locale: Locale) -> Bool {
    if bundle == nil {
        return (Bundle.main.preferredLocalizations.first ?? "en").lowercased().hasPrefix("ar")
    }
    return locale.language.characterDirection == .rightToLeft
}
