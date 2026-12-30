# Languages

The apps (desktop, Android and iOS) speak **English**, **Arabic**, **Spanish**, **German**,
**French**, **Portuguese (Brazil)**, **Japanese**, **Korean**, **Italian**, **Turkish**,
**Polish**, **Russian**, **Traditional Chinese** and **Simplified Chinese**. English is the source: every string is written
in English first, and each translation follows this guide and its glossary
([LOCALIZATION-GLOSSARY.md](LOCALIZATION-GLOSSARY.md) for Tier 1 and Tier 2 languages, and the
Arabic glossary below) so the three apps and shared engine use the same words for the same things.

## The language setting

Each app offers **System** (the default), **English**, **العربية**, **Español**, **Deutsch**,
**Français**, **Português (Brasil)**, **日本語**, **한국어**, **Italiano**, **Türkçe**,
**Polski**, **Русский**, **繁體中文** and **简体中文**. System follows the device's first preferred language
(`ar`, `es`, `de`, `fr`, `pt-BR`/`pt`, `ja`, `ko`, `it`, `tr`, `pl`, `ru`, `zh-Hant`/`zh-TW`/`zh-HK`/`zh-MO`, `zh-Hans`/`zh-CN`/`zh-SG`/`zh`),
falling back to English otherwise. Language names are always shown in their own language, whatever
the app's language is. Changing the language takes effect without losing anything open; a restart
is acceptable only where the platform requires one.

- **Desktop** keeps the choice with its other app settings and switches in place.
- **Android** uses per-app languages (`locales_config.xml`, `AppCompatDelegate` /
  `LocaleManager`), so the choice also appears in Android's own app-language settings. System
  is the empty locale list.
- **iOS** uses the system's per-app language (Settings → UrBudget → Language), which appears
  once the app has more than one localization. The app's Settings shows the current language
  and opens that page.

Arabic lays the whole interface out right to left. Amounts, dates, account numbers, emails, URLs
and user-entered names keep their own direction inside it (bidi isolation), so `-1,234.56`
or `john@example.com` never come out scrambled. The three apps also agree on these:

- **Digits:** always Western 0–9, including counts the interface formats itself (on Android, an
  `ar` locale with the `latn` numbering system).
- **Month and weekday names:** shown in Arabic in the app's own headers, pickers and sentences.
  The budget's chosen date format (`dd/MM/yyyy`, `15 Oct 2026`…) stays as configured, because it
  is a setting that is also read back when typed.
- **Charts:** report and loan charts, the spending calendar and small bars run left to right,
  time included. Amount columns stay right-aligned so decimals line up.
- **Keypad and icons:** the amount keypad keeps its 7-8-9 order. Directional icons (chevrons,
  arrows, back, undo/redo) mirror.
- **Unknown counts:** where a number arrives already formatted and can't pick a plural form,
  write "label: number" («المعاملات: 1,005»), never a noun after the number.

The apps and home screen widgets omit the decimal mark and both zeros on whole budget amounts
in the 16 currencies listed in `investment_stats::NO_DECIMALS`, including VND, JPY and KRW.
For example, a VND budget with dot grouping and a trailing symbol shows `25.000 ₫`.
If a split or calculation produces a fraction, the full amount stays visible as `25.000,50 ₫`.
For these currencies, typing `120056` in a desktop or mobile field, on a phone keypad or on
a keypad widget enters 120,056 whole units. Other currencies keep the phone keypad's
hundredths-first entry. Rates keep their precision. Amounts in storage, drafts, widget links,
imports and exports keep their existing scale.

Where the catalogs are:

- every app's words: `shared/strings/`, one catalog for the desktop, Android and iOS (below). The
  desktop reads it itself, in `desktop/src/i18n/index.ts` (`t()`, `tn()`); Android's
  `android/app/src/main/res/values*/strings.xml` and iOS's `ios/UrBudget/Localizable.xcstrings`
  are written from it;
- iOS also has `InfoPlist.xcstrings` (the app's name, why it asks for access) and
  `AppShortcuts.xcstrings` (Siri's phrases), edited where they are. `ios/scripts/check-translations.mjs`
  checks all three String Catalogs, and `ios/scripts/check-catalog-coverage.mjs` checks them against
  the code after a build (every string the compiler extracts has an entry, and every entry is used);
- engine: `crates/urbudget-core/src/i18n/{arabic,spanish,german,french,portuguese_br,japanese,korean,italian,turkish,polish,russian,chinese_hant,chinese_hans}.rs`,
  which also covers `desktop/src-tauri`.

Each has a test that fails when an English string lacks a translation, placeholders differ, or a
plural misses one of that language's forms.

## One catalog for every app

Every string the desktop, Android or iOS shows is in `shared/strings/`. `en.json` holds one line
per string: its id, the English and the key of each app that shows it (`"transfer_to": {"en":
"Transfer to {account}", "desktop": "Transfer to {account}", "android": "transfer_to", "ios":
"Transfer to %@"}`; a string one app shows names only that app). `<language>.json` has the same ids
with that language's text.

- **Keys:** the desktop's is the English the code passes to `t()` (with ` (context)` after it for
  `tc()`); Android's is the resource name (several names may share one entry); iOS's is the String
  Catalog key, the English the code writes or an identifier such as `reports.shareOfGroup`.
- **Placeholders** are `{name}`, as on desktop. Each app's English decides which argument a name is
  there, by order of appearance, so `%2$s` and `%lld` keep working; `{name}` is also an App Intents
  parameter, `${name}`, in an iOS parameter summary.
- **Counts** are their plural forms (`{"one": …, "other": …}`), each language with its own. An iOS
  string with plural substitutions (`%lld of %lld payees`) is `{"text": "{arg1} of {payees}",
  "plurals": {"payees": {"one": "{count} payee", "other": "{count} payees"}}}`: each substitution's
  forms, with `{count}` for its number.
- **Ids** are an Android name, an iOS identifier or the English in a few words; they only have to be
  unique. Two apps' strings share an entry when they mean the same and say it the same way in every
  language.

**To add a string,** write the code with its key, add its line to `en.json` with the key of each app
that shows it, and its text to every language file, then run `node scripts/strings.mjs write`. It
writes Android's and iOS's files, in every language (Arabic isolates, `%1$s` and `%@` included), and
puts the source's files back in their order: one line per string, sorted by id. The desktop needs
nothing more.

**To change one,** edit its text in `shared/strings/` and run `write`. **To remove one,** take the
app's key off its entry (the whole entry, in every file, when no other app shows it) and run
`node scripts/strings.mjs write --prune`, which takes it out of Android's and iOS's files and prints
each string it removes. `desktop/src/i18n/catalog.test.ts` fails on a desktop key no code uses,
`ios/scripts/check-catalog-coverage.mjs` on an iOS key, and Android lint (UnusedResources) warns on
an Android name.

Plain `write` never removes anything: when an app's files hold a string the source lacks (one added
straight to `strings.xml`, or a key Xcode has just extracted from the code into
`Localizable.xcstrings`), it lists them and writes nothing, so that work isn't lost. Add each one to
`shared/strings/`, or run `write --prune` if it should go.

Never edit a string in an app's files: `node scripts/strings.mjs check`, which
`desktop/src/i18n/shared-strings.test.ts` runs in CI, fails when they hold a string the source lacks
or a different text, and applies each app's own placeholder, plural and Arabic rules to the source.
`write` leaves the rest of those files as they are: comments, order, iOS's translator comments,
Android's `translatable="false"` strings (names, written the same in every language) and
`language_code`, and the plural forms Android keeps beyond a language's own (a Spanish, French,
Italian or Portuguese `many`, «1 millón de …»), which follow `other` when they only repeat it.
`node --test scripts/strings.test.mjs` tests the script.

## The shared engine

The Rust engine (`crates/`) writes some messages people see: errors, sync and import status.
It has its own copy of the strings and a process-wide language:

- `urbudget_services::i18n::set_language(code)` with `"en"`, `"ar"`, `"es"`, `"de"`, `"fr"`,
  `"pt-BR"`, `"ja"`, `"ko"`, `"it"`, `"tr"`, `"pl"`, `"ru"`, `"zh-Hant"` or `"zh-Hans"` (anything else is
  English; `"pt"`/`"pt_BR"` map to `"pt-BR"`, `"zh-TW"`/`"zh-HK"`/`"zh-MO"`/`"zh-Hant"` map to
  `"zh-Hant"`, and `"zh-CN"`/`"zh-SG"`/`"zh-Hans"`/`"zh"` map to `"zh-Hans"`);
- every app calls the runtime method `set_language` with `{ "language": code }`: the phones
  directly, the desktop through its host's `engine_call` (`desktop/src/i18n/index.ts`);
- each app calls it at startup and whenever its resolved language changes, with the resolved
  code (never `"system"`), and ignores a failure.

## What is never translated

- **People's data:** budget, category, group, account, payee and memo text, including names the
  engine created once and stored (a new budget's starter categories may be created in the
  language in use; after that they're the person's data).
- **Stored or exchanged formats:** file formats, CSV and JSON column names, backup contents, API
  fields, identifiers, and anything another device reads during sync.
- **Number, currency and date formats:** these follow the budget's own format settings, not
  the app language. Arabic text uses the same Western digits (0–9) as the budget.
- **Names:** UrBudget, YNAB, SimpleFIN, ChatGPT, OpenAI, Anthropic, Microsoft Store, App
  Store, Google Play, Polar, Windows, macOS, iPhone, iPad, Android.
- **Keyboard keys:** Enter, Esc, Tab, Shift, Ctrl, ⌘ and the like, as printed on keyboards.
- Developer-only text: logs, crash details, debug screens.

## Arabic style

- **Modern Standard Arabic**, plain and short, as in well-made Arabic software. Translate the
  meaning, never word for word; rewrite a sentence when the English order reads badly in Arabic.
- **Commands** (buttons, menu items, toolbar actions) use the verbal noun: حفظ، إلغاء، حذف،
  تعديل، إضافة، استيراد. **Instructions** in sentences address the reader directly with the
  imperative: «اختر حسابًا»، «أدخل الرمز المرسل إلى بريدك».
- Avoid gendered forms where a neutral phrasing exists; otherwise use the masculine form, as
  Apple's and Microsoft's Arabic do.
- **Punctuation:** Arabic comma «،», semicolon «؛» and question mark «؟»; quotation marks «».
  No space before punctuation. Keep the English full stop habits of each string: a label without
  a full stop stays without one.
- **Plurals** use all of Arabic's forms (zero, one, two, few, many, other), never a single
  "(s)"-style form: لا معاملات، معاملة واحدة، معاملتان، 3 معاملات، 11 معاملة، 100 معاملة.
- **Placeholders** (`{name}`, `%s`, `%1$d`, `\(value)`) stay exactly as in English, moved to
  wherever the Arabic sentence needs them.
- Keep labels about as short as the English; buttons and tabs have little room.
- Use tashkeel only where a word is otherwise ambiguous: المخصَّص، مُسدَّد.

## Glossary

Use these everywhere. If a term you need isn't here, choose one, use it consistently, and add it.

| English | Arabic | Notes |
| --- | --- | --- |
| budget | الميزانية | budgets: الميزانيات |
| budget library | مكتبة الميزانيات | |
| envelope budgeting | الميزانية بالأظرف | |
| category | الفئة | categories: الفئات |
| group, category group | المجموعة، مجموعة الفئات | |
| assign (money) | تخصيص؛ خصِّص | |
| Assigned | المخصَّص | column and amount |
| Unassigned (money left to assign) | غير المخصَّص | «مال غير مخصَّص» in sentences |
| Available | المتاح | |
| Activity | النشاط | |
| spending; spent | الإنفاق؛ المُنفَق | |
| income | الدخل | |
| inflow; outflow | وارد؛ صادر | transaction amount columns |
| overspent, overspending | تجاوز الإنفاق | «إنفاق زائد» for the amount |
| underfunded; overfunded | ناقص التمويل؛ زائد التمويل | |
| cover overspending | تغطية الإنفاق الزائد | |
| move money | نقل المال | |
| quick assign | التخصيص السريع | |
| target | الهدف | targets: الأهداف |
| needed | المطلوب | |
| snooze | تأجيل | |
| hidden | مخفية | الفئات المخفية |
| fresh start | بداية جديدة | |
| account (money) | الحساب | accounts: الحسابات |
| UrBudget account (sign-in) | حسابك في UrBudget | only where it could be mistaken for a money account |
| Account & sync | الحساب والمزامنة | |
| cash and bank | النقد والبنوك | |
| checking | حساب جارٍ | |
| savings | حساب توفير | |
| credit card | بطاقة ائتمان | |
| credit limit | الحد الائتماني | a card's limit |
| credit left | الحد المتبقي | what a card's texts call available credit or available limit |
| tracking account | حساب تتبُّع | |
| loan; debts | قرض؛ الديون | |
| margin loan | قرض بالهامش | money borrowed from a broker against the holdings |
| paid off | مُسدَّد | |
| net worth | صافي الثروة | |
| assets; liabilities | الأصول؛ الالتزامات | |
| balance | الرصيد | |
| starting balance | الرصيد الافتتاحي | |
| transaction | المعاملة | transactions: المعاملات |
| register | سجل المعاملات | |
| payee | المستفيد | payees: المستفيدون |
| memo (transaction) | البيان | as on bank statements |
| note (category, month) | ملاحظة | |
| flag | علامة | |
| approve; needs approval | اعتماد؛ بانتظار الاعتماد | |
| needs a category; uncategorized | تحتاج إلى فئة؛ بلا فئة | |
| cleared; uncleared | مُقيَّدة؛ غير مُقيَّدة | the bank has (not yet) processed it |
| reconcile; reconciled | تسوية؛ مُسوّاة | |
| split | تقسيم | split transaction: معاملة مقسَّمة |
| transfer | تحويل | |
| scheduled transaction | معاملة مجدولة | |
| repeat | تكرار | |
| enter (a scheduled transaction) | إدخال | |
| skip | تخطٍّ | button: تخطي |
| pause; resume | إيقاف مؤقت؛ استئناف | |
| payment; monthly payment | دفعة؛ الدفعة الشهرية | |
| interest rate | سعر الفائدة | |
| forecast | التوقعات | |
| report; reports | تقرير؛ التقارير | |
| cash age (age of money) | عمر المال | |
| budget surplus | فائض الميزانية | |
| money in; money out | الأموال الواردة؛ الأموال الصادرة | |
| sync | المزامنة | |
| sync passphrase | عبارة مرور المزامنة | |
| end-to-end encrypted | مشفَّرة تشفيرًا تامًّا بين الطرفين | |
| sign in; sign out | تسجيل الدخول؛ تسجيل الخروج | |
| subscription; subscribe | الاشتراك؛ اشترك | |
| restore purchases | استعادة المشتريات | |
| manage subscription | إدارة الاشتراك | |
| backup; restore | نسخة احتياطية؛ استعادة | |
| import; export | استيراد؛ تصدير | |
| bank file, statement | كشف حساب | |
| bank connection | ربط البنك | |
| assistant | المساعد | |
| settings | الإعدادات | |
| update; install and restart | تحديث؛ تثبيت وإعادة التشغيل | |
| undo; redo | تراجع؛ إعادة | |
| save; cancel; delete; edit; add | حفظ؛ إلغاء؛ حذف؛ تعديل؛ إضافة | |
| done; close; apply; change | تم؛ إغلاق؛ تطبيق؛ تغيير | |
| retry; continue; open; search | إعادة المحاولة؛ متابعة؛ فتح؛ بحث | |
| month; previous month; next month | الشهر؛ الشهر السابق؛ الشهر التالي | |
| language; System | اللغة؛ لغة النظام | |

### Terms the apps settled on

| English | Arabic | Notes |
| --- | --- | --- |
| set aside | تجنيب؛ المُجنَّب | |
| carried over | المُرحَّل | |
| refill up to | إعادة التعبئة حتى | target type |
| balance target | الرصيد المستهدف | |
| funded; fully spent | مموَّلة؛ أُنفقت بالكامل | |
| expected income | الدخل المتوقع | |
| month note | ملاحظة الشهر | |
| money move | عملية نقل | the log: حركات المال |
| views (budget filters) | طرق العرض | |
| getting started | البدء | |
| sample budget; starter categories | ميزانية تجريبية؛ فئات جاهزة | |
| calculation; calculate | الاحتساب؛ احتساب | never حساب, which is an account |
| conflict | تعارض | |
| holding; holdings (investments) | حيازة؛ الحيازات | what an investment account holds |
| statement (a broker's) | كشف الحساب | «الكشف» after the first mention |
| deposit; withdrawal | إيداع؛ سحب | deposits: إيداعات, withdrawals: سحوبات |
| gain (on investments) | الربح | |
| exchange rate | سعر الصرف | |
| token (a service's access token) | الرمز | setup token: رمز الإعداد |
| Interactive Brokers, Client Portal, Flex Query, Flex Web Service | as written | the names Interactive Brokers shows, in Latin letters |
| recovery draft | مسودة الاستعادة | |
| cloud copy | النسخة السحابية | |
| sync states | في السحابة، هذا الجهاز فقط، بحاجة إلى مراجعة، متزامنة، رُفعت، نُزّلت، دُمجت | |
| due; paused; finished (schedules) | مستحقة؛ متوقفة مؤقتًا؛ منتهية | |
| owed (still to pay) | المتبقي | |
| principal; escrow; fees | أصل الدين؛ حساب الضمان؛ الرسوم | |
| loan planner; payoff planner | مخطط القروض؛ مخطط السداد | |
| line of credit; mortgage; receivable | خط ائتمان؛ رهن عقاري؛ مستحقات | |
| working balance | الرصيد الإجمالي | |
| duplicate | إنشاء نسخة | |
| filters | عوامل التصفية | |
| import rule | قاعدة استيراد | |
| split line | بند | |
| balance sheet; statement (report view) | المركز المالي؛ القائمة المالية | |
| net flow; running total; trend | صافي التدفق؛ المجموع التراكمي؛ الاتجاه | |
| cash on hand | النقد المتاح | |
| custom range | فترة مخصّصة | |
| match; preview; row | مطابقة؛ معاينة؛ صف | |
| YNAB plan | خطة | |
| setup token; access token | رمز الإعداد؛ رمز الوصول | |
| credential store; Keychain | مخزن بيانات الاعتماد؛ سلسلة المفاتيح | |
| proposal; conversation; attachment | الاقتراح؛ المحادثة؛ المرفق | assistant |
| provider; model; API key | المزوّد؛ النموذج؛ مفتاح API | |
| report a reply | الإبلاغ | |
| theme; light; dark; System (theme) | السمة؛ فاتح؛ داكن؛ النظام | |
| inspector | لوحة التفاصيل | desktop |
| line (of a bank file); header row; sheet | سطر، أسطر؛ صف العناوين؛ ورقة | bank import |
| fix (the assistant's, an import's) | تصحيح، تصحيحات | |
| include; leave out | تضمين، مُضمَّن؛ استبعاد، مستبعَد | |
| needs attention | بحاجة إلى انتباه | |
| refund; pair (transfers) | عملية استرداد؛ إقران | |
| reimburse; reimbursement; reimbursed | استرداد؛ استرداد؛ مُسترَد | money paid back for an expense: «استُرد {amount}», «مُسترَد بالكامل» |
| batch; entry (a booked line) | حزمة؛ قيد | never مجموعة, which is a category group |
| subcategory; subcategories | فئة فرعية؛ فئات فرعية | |
| installment; installments | قسط؛ أقساط | |
| waive; waived | إعفاء؛ مُعفى | loan charge or installment waiver |
| estimated (interest and fees) | تقديري؛ تقديرية | calculated by the app, not yet lender-confirmed |
| hide amounts; amount hidden | إخفاء المبالغ؛ المبلغ مخفي | |
| saved view; saved views | عرض محفوظ؛ العروض المحفوظة | |
| check-in; weekly check-in | المراجعة؛ المراجعة الأسبوعية | |
| extra principal | سداد إضافي لأصل الدين | |
| minimum payment | الحد الأدنى للدفعة | |
| shopping run | جولة تسوّق | |
| past due; overdue | متأخر؛ متأخرة | |
| unpaid | غير مسدَّد | |
| Search UrBudget | البحث في UrBudget | |
| All (search scope); Go to (search scope) | الكل؛ الانتقال إلى | |
| Related; Did you mean | ذو صلة؛ هل تقصد | |
| Matched memo | تطابق في البيان | shown when amounts are hidden |
| Show amounts in this answer | إظهار المبالغ في هذه الإجابة | |
| Overdue bills; Bills to fund | فواتير متأخرة؛ فواتير تحتاج إلى تمويل | attention groups |
| Underfunded categories; Forecast gaps | فئات ناقصة التمويل؛ فجوات في التوقعات | attention groups |
| Imports to review; Saved views to repair | عمليات استيراد للمراجعة؛ عروض محفوظة تحتاج إلى إصلاح | attention groups |
| change from a later month; changes ahead | تغيير من شهر لاحق؛ تغييرات قادمة | target changes |
