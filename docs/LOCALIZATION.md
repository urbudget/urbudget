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
The keypad, stored hundredths, imports and exports keep their existing scale.

Where the catalogs are:

- desktop: `desktop/src/i18n/{ar,es,de,fr,pt-BR,ja,ko,it,tr,pl,ru,zh-Hant,zh-Hans}.ts`, with `t()` and `tn()` in `desktop/src/i18n/index.ts`;
- Android: `android/app/src/main/res/values-{ar,es,de,fr,pt-rBR,ja,ko,it,tr,pl,ru,b+zh+Hant,b+zh+Hans}/strings.xml`;
- iOS: `ios/UrBudget/Localizable.xcstrings`, `InfoPlist.xcstrings` and `AppShortcuts.xcstrings`,
  checked by `ios/scripts/check-translations.mjs`, and against the code by
  `ios/scripts/check-catalog-coverage.mjs` after a build (every string the compiler extracts
  has an entry);
- engine: `crates/urbudget-core/src/i18n/{arabic,spanish,german,french,portuguese_br,japanese,korean,italian,turkish,polish,russian,chinese_hant,chinese_hans}.rs`,
  which also covers `desktop/src-tauri`.

Each has a test that fails when an English string lacks a translation, placeholders differ, or a
plural misses one of that language's forms.

## The shared engine

The Rust engine (`crates/`) writes some messages people see: errors, sync and import status.
It has its own copy of the strings and a process-wide language:

- `urbudget_services::i18n::set_language(code)` with `"en"`, `"ar"`, `"es"`, `"de"`, `"fr"`,
  `"pt-BR"`, `"ja"`, `"ko"`, `"it"`, `"tr"`, `"pl"`, `"ru"`, `"zh-Hant"` or `"zh-Hans"` (anything else is
  English; `"pt"`/`"pt_BR"` map to `"pt-BR"`, `"zh-TW"`/`"zh-HK"`/`"zh-MO"`/`"zh-Hant"` map to
  `"zh-Hant"`, and `"zh-CN"`/`"zh-SG"`/`"zh-Hans"`/`"zh"` map to `"zh-Hans"`);
- mobile apps call the service method `set_language` with `{ "language": code }`, and the
  desktop app the Tauri command `set_language` with `{ language }`;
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
