import XCTest
@testable import UrBudget

/// The Arabic String Catalogs as the app ships them: compiled into ar.lproj beside English.
final class LocalizationTests: XCTestCase {
    private func bundle(_ language: String) throws -> Bundle {
        let path = try XCTUnwrap(Bundle.main.path(forResource: language, ofType: "lproj"), "No \(language).lproj in the app")
        return try XCTUnwrap(Bundle(path: path))
    }

    func testArabicStringsResolve() throws {
        let arabic = try bundle("ar")
        let expected = [
            "Budget": "الميزانية",
            "Transactions": "المعاملات",
            "Save": "حفظ",
            "Cancel": "إلغاء",
            "Settings & data": "الإعدادات والبيانات",
            "Account & sync": "الحساب والمزامنة",
            "Language": "اللغة",
            "Assigned": "المخصَّص",
            "Available": "المتاح",
            "Unassigned": "غير المخصَّص",
            "Payee": "المستفيد",
        ]
        for (key, value) in expected {
            XCTAssertEqual(arabic.localizedString(forKey: key, value: "MISSING", table: nil), value, key)
        }
        // The sample's name uses the engine's Arabic words (a new budget's category names come from the engine itself).
        XCTAssertEqual(arabic.localizedString(forKey: "Sample budget", value: "MISSING", table: nil), "ميزانية تجريبية")
        // A named key carries its English in the catalog, and its Arabic here.
        XCTAssertEqual(arabic.localizedString(forKey: "state.open", value: "MISSING", table: nil), "مفتوحة")
        XCTAssertEqual(try bundle("en").localizedString(forKey: "state.open", value: "MISSING", table: nil), "Open")
        // Placeholders survive, isolated so names and amounts keep their own direction.
        XCTAssertEqual(arabic.localizedString(forKey: "Opened %@", value: "MISSING", table: nil), "فُتحت \u{2068}%@\u{2069}")
    }

    /// The engine's messages about codes name the app's own buttons and words (arabic.rs: «إضافة جهاز»,
    /// رمز الاسترداد), so Account & sync says them the same way.
    func testSyncsWordsAreTheEngines() throws {
        let arabic = try bundle("ar")
        let expected = [
            "Add a device": "إضافة جهاز",
            "New recovery code": "رمز استرداد جديد",
            "Save your recovery code": "احفظ رمز الاسترداد",
            "Reset sync": "إعادة ضبط المزامنة",
            "Unlock sync": "فتح قفل المزامنة",
        ]
        for (key, value) in expected {
            XCTAssertEqual(arabic.localizedString(forKey: key, value: "MISSING", table: nil), value, key)
        }
        // The time a shown code runs out keeps its own direction inside the Arabic sentence.
        let until = arabic.localizedString(forKey: "It works once, until %@. Use it only on a device you're holding: anyone with this code can read your budgets.", value: "MISSING", table: nil)
        XCTAssertTrue(until.contains("\u{2068}%@\u{2069}"), until)
    }

    func testInfoPlistAndShortcutsAreTranslated() throws {
        let arabic = try bundle("ar")
        XCTAssertEqual(arabic.localizedString(forKey: "CFBundleDisplayName", value: "MISSING", table: "InfoPlist"), "UrBudget")
        XCTAssertEqual(arabic.localizedString(forKey: "New transaction", value: "MISSING", table: "InfoPlist"), "معاملة جديدة")
        XCTAssertEqual(arabic.localizedString(forKey: "Bank statement", value: "MISSING", table: "InfoPlist"), "كشف حساب")
        // Why iOS asks for the camera, in both languages: Add a device and unlocking sync scan a code, and the assistant receipts.
        XCTAssertEqual(arabic.localizedString(forKey: "NSCameraUsageDescription", value: "MISSING", table: "InfoPlist"),
                       "يستخدم UrBudget الكاميرا لمسح الرمز الذي يضيف جهازًا إلى المزامنة، والإيصالات والأوراق الأخرى التي ترسلها إلى المساعد.")
        XCTAssertEqual(try bundle("en").localizedString(forKey: "NSCameraUsageDescription", value: "MISSING", table: "InfoPlist"),
                       "UrBudget uses the camera to scan the code that adds a device to sync, and receipts and other papers you send to the assistant.")
        XCTAssertEqual(try bundle("en").localizedString(forKey: "CFBundleDisplayName", value: "MISSING", table: "InfoPlist"), "UrBudget")
        XCTAssertNotEqual(arabic.localizedString(forKey: "Add a transaction in ${applicationName}", value: "MISSING", table: "AppShortcuts"), "MISSING")
    }

    /// Every count the app shows has all six Arabic plural forms, and English keeps its one and other.
    func testPluralVariationsExist() throws {
        let arabic = try XCTUnwrap(NSDictionary(contentsOf: try XCTUnwrap(try bundle("ar").url(forResource: "Localizable", withExtension: "stringsdict"))))
        let english = try XCTUnwrap(NSDictionary(contentsOf: try XCTUnwrap(try bundle("en").url(forResource: "Localizable", withExtension: "stringsdict"))))
        let keys = ["%lld transactions", "transactions.inSentence", "Updated %lld transactions.", "%lld budgets need review",
                    "Removed %lld backups", "Remove %lld older backups?", "%lld days", "%lld months", "%lld years", "%lld rows",
                    "%lld holdings", "Review %lld deposits"]
        for key in keys {
            let forms = try XCTUnwrap(pluralForms(arabic[key]), "No Arabic plural for \(key)")
            XCTAssertEqual(Set(forms), ["zero", "one", "two", "few", "many", "other"], key)
            let englishForms = try XCTUnwrap(pluralForms(english[key]), "No English plural for \(key)")
            XCTAssertTrue(Set(englishForms).isSuperset(of: ["one", "other"]), key)
        }
    }

    /// Arabic picks its plural form by number, with Western digits as budgets write them.
    func testArabicPluralFormsAndDigits() throws {
        let format = try bundle("ar").localizedString(forKey: "%lld transactions", value: nil, table: nil)
        let arabic = Locale(identifier: "ar@numbers=latn")
        XCTAssertEqual(String(format: format, locale: arabic, 1), "معاملة واحدة")
        XCTAssertEqual(String(format: format, locale: arabic, 2), "معاملتان")
        XCTAssertEqual(String(format: format, locale: arabic, 3), "3 معاملات")
        XCTAssertEqual(String(format: format, locale: arabic, 11), "11 معاملة")
        XCTAssertEqual(String(format: format, locale: arabic, 100), "100 معاملة")
    }

    /// English reads exactly as it did before the catalogs.
    func testEnglishIsUnchanged() {
        XCTAssertEqual(AppLanguage.code, "en")
        XCTAssertEqual(AppLanguage.leftToRight("-1,234.56 SAR"), "-1,234.56 SAR")
        XCTAssertEqual(transactionCount(1), "1 transaction")
        XCTAssertEqual(transactionCount(3), "3 transactions")
        XCTAssertEqual(String(localized: "Removed \(Int64(1)) backups", locale: .app), "Removed 1 backup")
        XCTAssertEqual(String(localized: "Removed \(Int64(4)) backups", locale: .app), "Removed 4 backups")
        // The engine writes the category templates; the first is the starter set the welcome screen had.
        let templates = BudgetTemplate.all()
        XCTAssertEqual(templates.first?.id, BudgetTemplate.defaultID)
        XCTAssertEqual(templates.first?.summary, "Bills, Needs, Wants, Savings · 16 categories")
        XCTAssertEqual(templates.last.map { [$0.id, String($0.hasCategories)] }, ["empty", "false"])
        XCTAssertEqual(Dates.ordinal(22), "22nd")
        XCTAssertEqual(Dates.monthLabel("2026-10"), "October 2026")
        XCTAssertEqual(Locale.app.numberingSystem.identifier, "latn")
    }

    /// V-ios-plural: a category delete's list of what uses it says "1 loan" (CategorySheet's usageText).
    func testOneLoanIsSingular() {
        let one = 1, two = 2
        XCTAssertEqual(String(localized: "\(one) loans", locale: .app), "1 loan")
        XCTAssertEqual(String(localized: "\(two) loans", locale: .app), "2 loans")
    }

    /// I-ios-catalog: counts that had no catalog entry or one English form now read in the
    /// singular for one, as the screens and widgets format them.
    func testCountsAreSingularForOne() {
        let one = 1, two = 2, five = 5
        let paymentsLeft: Int64 = 1
        // A category's subcategories in the picker (Pickers.swift) and the widgets' short bills (WidgetModel.swift).
        XCTAssertEqual(String(localized: "\(one) subcategories", locale: .app), "1 subcategory")
        XCTAssertEqual(String(localized: "\(two) subcategories", locale: .app), "2 subcategories")
        XCTAssertEqual(String(localized: "\(one) more bills short", locale: .app), "1 more bill short")
        // A category delete's subcategory counts (CategorySheet.swift), each of its two counts on its own.
        XCTAssertEqual(String(localized: "\(one) lines get the subcategory; \(one) can't have one and stay \("Food")'s own.", locale: .app),
                       "1 line gets the subcategory; 1 can't have one and stays Food's own.")
        XCTAssertEqual(String(localized: "\(two) lines get the subcategory; \(five) can't have one and stay \("Food")'s own.", locale: .app),
                       "2 lines get the subcategory; 5 can't have one and stay Food's own.")
        // A loan's payoff quote (LoanPayoffViews.swift), the count among other arguments.
        XCTAssertEqual(String(localized: "Paid off \("March 2029"): \(paymentsLeft) payments, the last \("$195.26"), with \("$5.00") of interest.", locale: .app),
                       "Paid off March 2029: 1 payment, the last $195.26, with $5.00 of interest.")
        // Existing entries given plural forms: a toast (SchedulesView.swift) and the guide's progress (GuideLearn.swift).
        XCTAssertEqual(String(localized: "Entered the \(one) schedules that were due.", locale: .app), "Entered the 1 schedule that was due.")
        XCTAssertEqual(String(localized: "\(one) of \(one) tasks done", locale: .app), "1 of 1 task done")
        XCTAssertEqual(String(localized: "\(two) of \(five) tasks done", locale: .app), "2 of 5 tasks done")
    }

    private func pluralForms(_ entry: Any?) -> [String]? {
        guard let entry = entry as? [String: Any] else { return nil }
        for case let (key, value as [String: Any]) in entry where key != "NSStringLocalizedFormatKey" {
            if value["NSStringFormatSpecTypeKey"] as? String == "NSStringPluralRuleType" {
                return value.keys.filter { !$0.hasPrefix("NSString") }
            }
        }
        return nil
    }
}
