// Localized marketing headlines, accent phrases, and subtitles for all 13 languages.
// Android Play Store high-converting order:
//   1-bank-messages  -> Auto-log bank SMS, zero passwords (top SMS expanded)
//   2-budget         -> Envelope budget (realistic Unassigned + amber Coffee + Guilt-Free Fun)
//   3-track-spending -> Transactions (Scheduled collapsed + tasteful relatable memos)
//   4-accounts-dark  -> Dark Mode Accounts & Net Worth (carousel contrast break)
//   5-reports        -> Reports (downward spending trend & growing savings)
//   6-scheduled      -> Scheduled bills & paychecks
// Use [[...]] around the phrase rendered in the purple accent color.

export const LANGUAGES = [
  'en', 'ar', 'es', 'de', 'fr', 'pt-BR', 'ja',
  'ko', 'it', 'tr', 'pl', 'ru', 'zh-Hant', 'zh-Hans',
];

const RAW_CAPTIONS = {
  en: {
    dir: 'ltr',
    slides: {
      '1-bank-messages': {
        headline: 'Auto-log bank SMS,\n[[zero passwords]]',
        subtitle: 'Reads bank alerts on your phone. Never share a bank login.',
      },
      '2-budget': {
        headline: 'Budget the\nmoney [[you have]]',
        subtitle: 'Plan each month’s money before you spend it.',
      },
      '2-bank-import': {
        headline: 'Import bank files,\n[[zero passwords]]',
        subtitle: 'CSV, Excel, OFX, CAMT.053 & MT940—never share a bank login.',
      },
      '3-track-spending': {
        headline: 'Every coffee, bill\n[[& impulse buy]]',
        subtitle: 'Categorized, cleared, and easy to search in seconds.',
      },
      '4-accounts-dark': {
        headline: 'Your whole picture,\n[[day or night]]',
        subtitle: 'Every account and your net worth, in a crisp dark theme.',
        dark: true,
      },
      '5-reports': {
        headline: 'See where it goes,\n[[keep more of it]]',
        subtitle: 'Clear trends for spending, income, and net worth over time.',
      },
      '6-scheduled': {
        headline: 'Never get surprised\n[[by a bill]]',
        subtitle: 'Upcoming bills, paychecks, and repeating items in one place.',
      },
    },
    feature: {
      headline: 'Budget the\nmoney [[you have]]',
      subtitle: 'Auto-log bank SMS. Zero bank passwords.',
    },
    appStoreEvent: {
      badge: 'ENVELOPE BUDGETING',
      headline: 'Budget every dollar.\n[[Keep your privacy.]]',
      subtitle: 'Zero bank logins. Built for iPhone, iPhone Duo & iPad.',
    },
  },

  ar: {
    dir: 'rtl',
    slides: {
      '1-bank-messages': {
        headline: 'سجّل رسائل بنكك تلقائيًا\n[[بلا كلمات مرور]]',
        subtitle: 'يقرأ إشعارات البنك على جهازك دون مشاركة بيانات دخولك.',
      },
      '2-budget': {
        headline: 'خطّط للمال\n[[الذي تملكه]]',
        subtitle: 'وزّع أموال كل شهر على أظرفك قبل أن تنفقها.',
      },
      '2-bank-import': {
        headline: 'استورد كشوف بنكك\n[[بلا كلمات مرور]]',
        subtitle: 'CSV وExcel وOFX وCAMT.053 وMT940 دون مشاركة دخولك البنكي.',
      },
      '3-track-spending': {
        headline: 'كل قهوة وفاتورة\n[[وكل مصروف يومي]]',
        subtitle: 'معاملاتك مصنّفة وواضحة وسهلة البحث في ثوانٍ.',
      },
      '4-accounts-dark': {
        headline: 'الصورة الكاملة،\n[[ليلًا ونهارًا]]',
        subtitle: 'جميع حساباتك وصافي ثروتك، مع سمة داكنة مريحة.',
        dark: true,
      },
      '5-reports': {
        headline: 'اعرف أين يذهب مالك،\n[[وادّخر منه أكثر]]',
        subtitle: 'تقارير واضحة لاتجاهات الإنفاق والدخل وصافي الثروة.',
      },
      '6-scheduled': {
        headline: 'لا تفاجئك\n[[أي فاتورة بعد اليوم]]',
        subtitle: 'الفواتير القادمة والرواتب والمدفوعات المتكررة في مكان واحد.',
      },
    },
    feature: {
      headline: 'خطّط للمال\n[[الذي تملكه]]',
      subtitle: 'تسجيل تلقائي لرسائل البنك. بلا كلمات مرور.',
    },
    appStoreEvent: {
      badge: 'ميزانية الأظرف',
      headline: 'خطّط لكل ريال.\n[[واحفظ خصوصيتك.]]',
      subtitle: 'بلا كلمات مرور بنكية. مصمّم لأجهزة iPhone و iPhone Duo و iPad.',
    },
  },

  es: {
    dir: 'ltr',
    slides: {
      '1-bank-messages': {
        headline: 'SMS del banco al instante,\n[[sin dar tus claves]]',
        subtitle: 'Lee tus alertas en el móvil. Nunca compartes tu contraseña.',
      },
      '2-budget': {
        headline: 'Presupuesta el dinero\n[[que tienes]]',
        subtitle: 'Asigna un destino a tu dinero antes de gastarlo.',
      },
      '2-bank-import': {
        headline: 'Importa tus extractos,\n[[sin dar tus claves]]',
        subtitle: 'CSV, Excel, OFX, CAMT.053 y MT940 sin acceso a tu banco.',
      },
      '3-track-spending': {
        headline: 'Cada café, factura\n[[y pequeño capricho]]',
        subtitle: 'Todo categorizado, conciliado y fácil de buscar al instante.',
      },
      '4-accounts-dark': {
        headline: 'Tu panorama completo,\n[[de día o de noche]]',
        subtitle: 'Todas tus cuentas y tu patrimonio neto, en modo oscuro.',
        dark: true,
      },
      '5-reports': {
        headline: 'Mira adónde va,\n[[ahorra cada vez más]]',
        subtitle: 'Tendencias claras de gastos, ingresos y patrimonio mes a mes.',
      },
      '6-scheduled': {
        headline: 'Que ninguna factura\n[[te tome por sorpresa]]',
        subtitle: 'Recibos, nóminas y pagos recurrentes en un solo lugar.',
      },
    },
    feature: {
      headline: 'Presupuesta el\ndinero [[que tienes]]',
      subtitle: 'Registra tus SMS bancarios. Sin contraseñas.',
    },
    appStoreEvent: {
      badge: 'PRESUPUESTO POR SOBRES',
      headline: 'Planifica cada euro.\n[[Cuida tu privacidad.]]',
      subtitle: 'Sin claves bancarias. Diseñado para iPhone, iPhone Duo y iPad.',
    },
  },

  de: {
    dir: 'ltr',
    slides: {
      '1-bank-messages': {
        headline: 'Bank-SMS automatisch,\n[[ohne Bank-Login]]',
        subtitle: 'Liest Hinweise lokal auf dem Handy. Kein Passwort nötig.',
      },
      '2-budget': {
        headline: 'Plane mit dem Geld,\n[[das du hast]]',
        subtitle: 'Gib jedem Euro eine Aufgabe, bevor du ihn ausgibst.',
      },
      '2-bank-import': {
        headline: 'Kontoauszüge importieren,\n[[ohne Bank-Login]]',
        subtitle: 'CSV, Excel, OFX, CAMT.053 & MT940 – ganz ohne Passwort.',
      },
      '3-track-spending': {
        headline: 'Jeder Kaffee, jede\n[[Rechnung im Blick]]',
        subtitle: 'Kategorisiert, geprüft und in Sekunden durchsuchbar.',
      },
      '4-accounts-dark': {
        headline: 'Dein Gesamtüberblick,\n[[Tag und Nacht]]',
        subtitle: 'Alle Konten und dein Nettovermögen – im edlen Dunkelmodus.',
        dark: true,
      },
      '5-reports': {
        headline: 'Sieh, wohin es fließt,\n[[behalte mehr davon]]',
        subtitle: 'Klare Trends für Ausgaben, Einnahmen und Nettovermögen.',
      },
      '6-scheduled': {
        headline: 'Nie wieder überrascht\n[[von einer Rechnung]]',
        subtitle: 'Fällige Rechnungen, Gehalt und Daueraufträge an einem Ort.',
      },
    },
    feature: {
      headline: 'Plane das Geld,\n[[das du hast]]',
      subtitle: 'Bank-SMS automatisch erfassen. Ohne Bank-Login.',
    },
    appStoreEvent: {
      badge: 'UMSCHLAG-BUDGET',
      headline: 'Plane jeden Euro.\n[[Schütze deine Daten.]]',
      subtitle: 'Ohne Bank-Login. Entwickelt für iPhone, iPhone Duo & iPad.',
    },
  },

  fr: {
    dir: 'ltr',
    slides: {
      '1-bank-messages': {
        headline: 'SMS bancaires saisis,\n[[zéro mot de passe]]',
        subtitle: 'Lit vos alertes sur votre téléphone. Aucun accès bancaire requis.',
      },
      '2-budget': {
        headline: 'Budgétisez l’argent\n[[que vous avez]]',
        subtitle: 'Donnez un rôle à chaque euro avant de le dépenser.',
      },
      '2-bank-import': {
        headline: 'Importez vos relevés,\n[[zéro mot de passe]]',
        subtitle: 'CSV, Excel, OFX, CAMT.053 et MT940 sans accès bancaire.',
      },
      '3-track-spending': {
        headline: 'Chaque café, facture\n[[et petit plaisir]]',
        subtitle: 'Catégorisés, pointés et retrouvés en quelques secondes.',
      },
      '4-accounts-dark': {
        headline: 'Votre vue d’ensemble,\n[[jour et nuit]]',
        subtitle: 'Tous vos comptes et votre patrimoine net, en thème sombre.',
        dark: true,
      },
      '5-reports': {
        headline: 'Voyez où part l’argent,\n[[gardez-en davantage]]',
        subtitle: 'Des tendances claires sur vos dépenses, revenus et patrimoine.',
      },
      '6-scheduled': {
        headline: 'Plus jamais surpris\n[[par une facture]]',
        subtitle: 'Factures à venir, salaires et échéances au même endroit.',
      },
    },
    feature: {
      headline: 'Budgétisez l’argent\n[[que vous avez]]',
      subtitle: 'SMS bancaires automatiques. Zéro mot de passe.',
    },
    appStoreEvent: {
      badge: 'BUDGET PAR ENVELOPPES',
      headline: 'Planifiez chaque euro.\n[[Gardez le contrôle.]]',
      subtitle: 'Zéro mot de passe bancaire. Conçu pour iPhone, iPhone Duo et iPad.',
    },
  },

  'pt-BR': {
    dir: 'ltr',
    slides: {
      '1-bank-messages': {
        headline: 'SMS do banco no app,\n[[sem senha bancária]]',
        subtitle: 'Lê alertas no seu celular. Você nunca informa sua senha.',
      },
      '2-budget': {
        headline: 'Planeje o dinheiro\n[[que você tem]]',
        subtitle: 'Dê um destino para cada real antes de gastar.',
      },
      '2-bank-import': {
        headline: 'Importe seus extratos,\n[[sem senha bancária]]',
        subtitle: 'CSV, Excel, OFX, CAMT.053 e MT940 sem compartilhar login.',
      },
      '3-track-spending': {
        headline: 'Cada café, conta\n[[e gasto por impulso]]',
        subtitle: 'Tudo categorizado, conferido e fácil de buscar na hora.',
      },
      '4-accounts-dark': {
        headline: 'Sua visão completa,\n[[de dia ou à noite]]',
        subtitle: 'Todas as suas contas e seu patrimônio líquido no tema escuro.',
        dark: true,
      },
      '5-reports': {
        headline: 'Veja para onde vai,\n[[guarde mais todo mês]]',
        subtitle: 'Tendências claras de gastos, receitas e patrimônio líquido.',
      },
      '6-scheduled': {
        headline: 'Nunca seja pego\n[[por uma conta surpresa]]',
        subtitle: 'Contas a vencer, salário e lançamentos recorrentes juntos.',
      },
    },
    feature: {
      headline: 'Planeje o dinheiro\n[[que você tem]]',
      subtitle: 'SMS bancários automáticos. Zero senha do banco.',
    },
    appStoreEvent: {
      badge: 'ORÇAMENTO POR ENVELOPES',
      headline: 'Planeje cada real.\n[[Proteja sua privacidade.]]',
      subtitle: 'Zero senhas bancárias. Feito para iPhone, iPhone Duo e iPad.',
    },
  },

  ja: {
    dir: 'ltr',
    slides: {
      '1-bank-messages': {
        headline: '銀行SMSを自動取込、\n[[ログイン不要]]',
        subtitle: '端末内でSMSを読み取り。銀行パスワードは一切不要です。',
      },
      '2-budget': {
        headline: '手元にあるお金で\n[[予算を組む]]',
        subtitle: '使う前に、今月のお金をカテゴリへしっかり割り当て。',
      },
      '2-bank-import': {
        headline: '銀行明細を取り込み、\n[[ログイン不要]]',
        subtitle: 'CSV・Excel・OFX・MT940を銀行パスワードなしで安全に確認。',
      },
      '3-track-spending': {
        headline: '毎日のコーヒーも\n[[ちょっとしたご褒美も]]',
        subtitle: 'カテゴリ別に整理され、検索もすぐに見つかります。',
      },
      '4-accounts-dark': {
        headline: '資産の全体像を\n[[昼も夜も快適に]]',
        subtitle: 'すべての口座と純資産を落ち着いたダークテーマで確認。',
        dark: true,
      },
      '5-reports': {
        headline: '支出の流れを見て、\n[[もっと手元に残す]]',
        subtitle: '月ごとの支出・収入・純資産の推移がひと目でわかります。',
      },
      '6-scheduled': {
        headline: 'これからの引き落としも\n[[もう慌てない]]',
        subtitle: '請求・給与・定期的な取引をまとめて先読み管理。',
      },
    },
    feature: {
      headline: '手元のお金で\n[[予算を組む]]',
      subtitle: '銀行SMSを自動記録。銀行ログイン不要。',
    },
    appStoreEvent: {
      badge: '袋分け家計簿',
      headline: '手元のお金を計画。\n[[プライバシーも守る。]]',
      subtitle: '銀行ログイン不要。iPhone・iPhone Duo・iPad対応。',
    },
  },

  ko: {
    dir: 'ltr',
    slides: {
      '1-bank-messages': {
        headline: '결제 문자 자동 정리,\n[[은행 로그인 없이]]',
        subtitle: '기기 안에서 은행 문자를 읽어요. 비밀번호는 절대 묻지 않아요.',
      },
      '2-budget': {
        headline: '가진 돈으로\n[[예산 세우기]]',
        subtitle: '쓰기 전에 이번 달의 모든 돈에 역할을 정해주세요.',
      },
      '2-bank-import': {
        headline: '은행 명세서 가져오기,\n[[은행 로그인 없이]]',
        subtitle: 'CSV·Excel·OFX·MT940 파일을 비밀번호 없이 안전하게 검토.',
      },
      '3-track-spending': {
        headline: '커피 한 잔부터\n[[소소한 소비까지]]',
        subtitle: '카테고리별 정리와 빠른 검색으로 한눈에 깔끔하게.',
      },
      '4-accounts-dark': {
        headline: '내 자산 전체를\n[[낮에도 밤에도]]',
        subtitle: '모든 계좌와 순자산을 편안한 다크 테마로 확인하세요.',
        dark: true,
      },
      '5-reports': {
        headline: '지출 흐름을 보고\n[[더 많이 남기세요]]',
        subtitle: '월별 지출·수입·순자산 변화를 명쾌한 차트로.',
      },
      '6-scheduled': {
        headline: '갑작스러운 청구서,\n[[이제 놀라지 마세요]]',
        subtitle: '다가오는 공과금, 월급, 반복 일정을 한곳에서 관리해요.',
      },
    },
    feature: {
      headline: '가진 돈으로\n[[예산 세우기]]',
      subtitle: '결제 문자 자동 기록. 은행 비밀번호 불필요.',
    },
    appStoreEvent: {
      badge: '봉투 예산 관리',
      headline: '모든 돈에 역할을.\n[[프라이버시는 그대로.]]',
      subtitle: '은행 비밀번호 불필요. iPhone·iPhone Duo·iPad 완벽 지원.',
    },
  },

  it: {
    dir: 'ltr',
    slides: {
      '1-bank-messages': {
        headline: 'SMS bancari in automatico,\n[[senza password]]',
        subtitle: 'Legge gli avvisi sul telefono. Non condividi mai l’accesso.',
      },
      '2-budget': {
        headline: 'Pianifica i soldi\n[[che hai davvero]]',
        subtitle: 'Assegna un ruolo a ogni euro prima di spenderlo.',
      },
      '2-bank-import': {
        headline: 'Importa gli estratti,\n[[senza password]]',
        subtitle: 'CSV, Excel, OFX, CAMT.053 e MT940 senza condividere credenziali.',
      },
      '3-track-spending': {
        headline: 'Ogni caffè, bolletta\n[[e piccolo sfizio]]',
        subtitle: 'Categorizzati, verificati e facili da cercare in un attimo.',
      },
      '4-accounts-dark': {
        headline: 'Il quadro completo,\n[[giorno e notte]]',
        subtitle: 'Tutti i conti e il tuo patrimonio netto, in tema scuro.',
        dark: true,
      },
      '5-reports': {
        headline: 'Vedi dove va il denaro,\n[[risparmia di più]]',
        subtitle: 'Andamenti chiari di spese, entrate e patrimonio nel tempo.',
      },
      '6-scheduled': {
        headline: 'Mai più sorpreso\n[[da una bolletta]]',
        subtitle: 'Scadenze, stipendi e pagamenti ricorrenti in un solo posto.',
      },
    },
    feature: {
      headline: 'Pianifica i soldi\n[[che hai davvero]]',
      subtitle: 'SMS bancari automatici. Zero password bancarie.',
    },
    appStoreEvent: {
      badge: 'BUDGET A BUSTE',
      headline: 'Pianifica ogni euro.\n[[Proteggi la privacy.]]',
      subtitle: 'Zero password bancarie. Pensata per iPhone, iPhone Duo e iPad.',
    },
  },

  tr: {
    dir: 'ltr',
    slides: {
      '1-bank-messages': {
        headline: 'Banka SMS’leri otomatik,\n[[şifre paylaşmadan]]',
        subtitle: 'Uyarıları telefonunuzda okur. Banka girişi asla istenmez.',
      },
      '2-budget': {
        headline: 'Elinizdeki parayla\n[[bütçe yapın]]',
        subtitle: 'Her ayın parasını harcamadan önce planlayın.',
      },
      '2-bank-import': {
        headline: 'Banka ekstrelerini aktar,\n[[şifre paylaşmadan]]',
        subtitle: 'CSV, Excel, OFX, CAMT.053 ve MT940 dosyalarını güvenle inceleyin.',
      },
      '3-track-spending': {
        headline: 'Her kahve, fatura\n[[ve küçük kaçamak]]',
        subtitle: 'Kategorilere ayrılmış, onaylı ve saniyeler içinde aranabilir.',
      },
      '4-accounts-dark': {
        headline: 'Tüm resminiz,\n[[gece ve gündüz]]',
        subtitle: 'Tüm hesaplarınız ve net varlığınız, şık koyu tema ile.',
        dark: true,
      },
      '5-reports': {
        headline: 'Nereye gittiğini görün,\n[[daha fazla biriktirin]]',
        subtitle: 'Harcama, gelir ve net varlık eğilimleri tek bakışta.',
      },
      '6-scheduled': {
        headline: 'Hiçbir fatura artık\n[[sürpriz olmasın]]',
        subtitle: 'Yaklaşan faturalar, maaşlar ve yinelenen işlemler tek yerde.',
      },
    },
    feature: {
      headline: 'Elinizdeki parayla\n[[bütçe yapın]]',
      subtitle: 'Banka SMS’lerini otomatik kaydedin. Şifre gerekmez.',
    },
    appStoreEvent: {
      badge: 'ZARF BÜTÇESİ',
      headline: 'Her kuruşu planlayın.\n[[Gizliliğinizi koruyun.]]',
      subtitle: 'Banka şifresi yok. iPhone, iPhone Duo ve iPad için tasarlandı.',
    },
  },

  pl: {
    dir: 'ltr',
    slides: {
      '1-bank-messages': {
        headline: 'SMS-y z banku same,\n[[bez haseł do banku]]',
        subtitle: 'Odczytuje alerty lokalnie na telefonie. Zero logowania do banku.',
      },
      '2-budget': {
        headline: 'Planuj pieniądze,\n[[które masz]]',
        subtitle: 'Rozdziel miesięczny budżet, zanim zaczniesz wydawać.',
      },
      '2-bank-import': {
        headline: 'Importuj wyciągi,\n[[bez haseł do banku]]',
        subtitle: 'CSV, Excel, OFX, CAMT.053 i MT940 bez podawania loginu.',
      },
      '3-track-spending': {
        headline: 'Każda kawa, rachunek\n[[i mała przyjemność]]',
        subtitle: 'Skategoryzowane, rozliczone i błyskawicznie wyszukiwane.',
      },
      '4-accounts-dark': {
        headline: 'Pełny obraz finansów,\n[[w dzień i w nocy]]',
        subtitle: 'Wszystkie konta i wartość netto, także w ciemnym motywie.',
        dark: true,
      },
      '5-reports': {
        headline: 'Widzisz, gdzie znikają,\n[[zatrzymujesz więcej]]',
        subtitle: 'Czytelne trendy wydatków, przychodów i wartości netto.',
      },
      '6-scheduled': {
        headline: 'Żaden rachunek już\n[[Cię nie zaskoczy]]',
        subtitle: 'Nadchodzące opłaty, wypłaty i stałe przelewy w jednym miejscu.',
      },
    },
    feature: {
      headline: 'Planuj pieniądze,\n[[które masz]]',
      subtitle: 'Automatyczne SMS-y bankowe. Bez haseł do banku.',
    },
    appStoreEvent: {
      badge: 'BUDŻET KOPERTOWY',
      headline: 'Zaplanuj każdą złotówkę.\n[[Zachowaj prywatność.]]',
      subtitle: 'Bez haseł do banku. Dla iPhone’a, iPhone’a Duo i iPada.',
    },
  },

  ru: {
    dir: 'ltr',
    slides: {
      '1-bank-messages': {
        headline: 'SMS из банка сами,\n[[без пароля от банка]]',
        subtitle: 'Читает уведомления на телефоне. Логин и пароль не нужны.',
      },
      '2-budget': {
        headline: 'Планируйте деньги,\n[[которые у вас есть]]',
        subtitle: 'Распределяйте бюджет на месяц до того, как начнёте тратить.',
      },
      '2-bank-import': {
        headline: 'Импорт выписок,\n[[без пароля от банка]]',
        subtitle: 'CSV, Excel, OFX, CAMT.053 и MT940 без входа в онлайн-банк.',
      },
      '3-track-spending': {
        headline: 'Каждый кофе, счёт\n[[и маленькая радость]]',
        subtitle: 'По категориям, с заметками и мгновенным поиском.',
      },
      '4-accounts-dark': {
        headline: 'Полная картина,\n[[днём и ночью]]',
        subtitle: 'Все счета и ваш чистый капитал — в чёткой тёмной теме.',
        dark: true,
      },
      '5-reports': {
        headline: 'Видите траты ясно —\n[[сберегаете больше]]',
        subtitle: 'Наглядная динамика расходов, доходов и чистого капитала.',
      },
      '6-scheduled': {
        headline: 'Ни один платёж\n[[не застанет врасплох]]',
        subtitle: 'Предстоящие счета, зарплата и регулярные платежи вместе.',
      },
    },
    feature: {
      headline: 'Планируйте деньги,\n[[которые есть]]',
      subtitle: 'Автоучёт банковских SMS. Без пароля от банка.',
    },
    appStoreEvent: {
      badge: 'БЮДЖЕТ ПО КОНВЕРТАМ',
      headline: 'План для каждого рубля.\n[[Полная приватность.]]',
      subtitle: 'Без паролей от банка. Для iPhone, iPhone Duo и iPad.',
    },
  },

  'zh-Hant': {
    dir: 'ltr',
    slides: {
      '1-bank-messages': {
        headline: '銀行簡訊自動記帳，\n[[免登入網銀]]',
        subtitle: '於手機本機讀取銀行通知，絕不索取網銀帳密。',
      },
      '2-budget': {
        headline: '用手邊擁有的錢\n[[規劃預算]]',
        subtitle: '消費前先安排好每個月的每一分錢。',
      },
      '2-bank-import': {
        headline: '匯入銀行對帳單，\n[[免登入網銀]]',
        subtitle: '支援 CSV、Excel、OFX、CAMT.053 與 MT940，絕不索取密碼。',
      },
      '3-track-spending': {
        headline: '每杯咖啡、每筆帳單\n[[與每次小確幸]]',
        subtitle: '分類清晰、對帳輕鬆，隨時一鍵搜尋。',
      },
      '4-accounts-dark': {
        headline: '財務全貌，\n[[日夜皆清晰]]',
        subtitle: '所有帳戶與淨資產一覽無遺，支援俐落深色主題。',
        dark: true,
      },
      '5-reports': {
        headline: '看懂花費趨勢，\n[[替自己多留一點]]',
        subtitle: '支出、收入與淨資產走勢一目了然。',
      },
      '6-scheduled': {
        headline: '再也不怕\n[[突然冒出的帳單]]',
        subtitle: '即將到期帳單、薪資與固定支出集中掌握。',
      },
    },
    feature: {
      headline: '用手邊的錢\n[[規劃預算]]',
      subtitle: '銀行簡訊自動記帳・免網銀密碼。',
    },
    appStoreEvent: {
      badge: '信封預算理財',
      headline: '規劃手邊每一分錢，\n[[守護財務隱私。]]',
      subtitle: '免網銀帳密・專為 iPhone、iPhone Duo 與 iPad 打造。',
    },
  },

  'zh-Hans': {
    dir: 'ltr',
    slides: {
      '1-bank-messages': {
        headline: '银行短信自动记账，\n[[无需网银密码]]',
        subtitle: '在手机本地读取银行通知，绝不索取网银账号密码。',
      },
      '2-budget': {
        headline: '用手头现有的钱\n[[做好预算]]',
        subtitle: '花钱之前，先为这个月的每一分钱安排去向。',
      },
      '2-bank-import': {
        headline: '导入银行账单，\n[[无需网银密码]]',
        subtitle: '支持 CSV、Excel、OFX、CAMT.053 与 MT940，安全离线核对。',
      },
      '3-track-spending': {
        headline: '每杯咖啡、每笔账单\n[[与每次小确幸]]',
        subtitle: '自动分类、清晰对账，随时一秒搜索。',
      },
      '4-accounts-dark': {
        headline: '资产全貌，\n[[日夜皆清晰]]',
        subtitle: '所有账户与净资产一目了然，搭配舒适深色主题。',
        dark: true,
      },
      '5-reports': {
        headline: '看懂消费趋势，\n[[为自己多留一点]]',
        subtitle: '支出、收入与净资产变化一目了然。',
      },
      '6-scheduled': {
        headline: '再也不怕\n[[突然到期的账单]]',
        subtitle: '待缴账单、工资入账与周期性支出集中掌握。',
      },
    },
    feature: {
      headline: '用手头的钱\n[[做好预算]]',
      subtitle: '银行短信自动记账・无需网银密码。',
    },
    appStoreEvent: {
      badge: '信封预算记账',
      headline: '规划手头每一分钱，\n[[守护财务隐私。]]',
      subtitle: '无需网银密码・专为 iPhone、iPhone Duo 与 iPad 打造。',
    },
  },
};

// Expose `1-budget` alias alongside `2-budget` so iOS devices (which lead with Budget) stay 100% compatible.
export const CAPTIONS = Object.fromEntries(
  Object.entries(RAW_CAPTIONS).map(([lang, cfg]) => [
    lang,
    {
      ...cfg,
      slides: {
        '1-budget': cfg.slides['2-budget'],
        ...cfg.slides,
      },
    },
  ])
);
