# Multi-Language Glossaries & Style Guides

This companion to [LOCALIZATION.md](LOCALIZATION.md) defines the style rules and financial glossary for **Spanish (`es`)**, **German (`de`)**, **French (`fr`)**, **Portuguese (Brazil) (`pt-BR`)**, and **Japanese (`ja`)**. Every app (desktop, Android, iOS) and the shared Rust engine must use these exact terms so the four catalogs stay consistent.

## General rules across all languages

- **Never translate** product/brand names (`UrBudget`, `YNAB`, `SimpleFIN`, `ChatGPT`, `OpenAI`, `Anthropic`, `Microsoft Store`, `App Store`, `Google Play`, `Polar`, `Windows`, `macOS`, `iPhone`, `iPad`, `Android`, `Interactive Brokers`, `Client Portal`, `Flex Query`, `Flex Web Service`), keyboard keys (`Enter`, `Esc`, `Tab`, `Shift`, `Ctrl`, `⌘`), stored/synced file or API identifiers, or leading machine-readable codes in Rust messages (`CONFLICT: `, etc.).
- **Keep placeholders exact**: `{name}`, `%1$s`, `%@`, `%lld`, etc., moved wherever natural grammar requires.
- **Digits**: always Western `0–9`.
- **Full stop habit**: match English—if the English string ends with `.`, end with `.` (or `。` in Japanese); if not, leave it off.
- **Keep labels concise**: buttons, tabs, and budget columns have limited width.

## Per-language style

### Spanish (`es`)
- **Variant**: Neutral modern Spanish suitable across Latin America and Spain (avoid strongly regional idioms).
- **Register**: Direct informal *tú* for instructions and messages («Elige una cuenta», «Introduce el código» / «Ingresa el código» → use **Introduce** or **Ingresa** consistently: use **Ingresa** as neutral modern UI, or **Escribe** for typing).
- **Buttons & menu commands**: Infinitive (`Guardar`, `Cancelar`, `Eliminar`, `Editar`, `Añadir`, `Importar`).
- **Punctuation**: Standard Spanish (`¿…?`, `¡…!`, `,`, `.`).
- **Plurals**: `one` (n = 1) and `other` (0, 2+). Keep count placeholder in both forms.

### German (`de`)
- **Variant**: Standard German (`de-DE`, covering Germany, Austria, Switzerland).
- **Register**: Informal *du* (standard in modern consumer finance apps), capitalized nouns, concise compounds so UI labels stay compact.
- **Buttons & menu commands**: Infinitive (`Speichern`, `Abbrechen`, `Löschen`, `Bearbeiten`, `Hinzufügen`, `Importieren`).
- **Punctuation**: Standard German; German quotes `„…“` or plain `"` sparingly.
- **Plurals**: `one` (n = 1) and `other` (0, 2+). Keep count placeholder in both forms.

### French (`fr`)
- **Variant**: Standard international French (natural in France, Canada, Belgium, Switzerland).
- **Register**: Polite *vous* (standard in French banking/finance software and Apple/Google interfaces).
- **Buttons & menu commands**: Infinitive (`Enregistrer`, `Annuler`, `Supprimer`, `Modifier`, `Ajouter`, `Importer`).
- **Punctuation**: Standard French (non-breaking space `\u00A0` before `:`, `?`, `!`, `;` in prose where appropriate; guillemets `« … »` or plain quotes).
- **Plurals**: CLDR `one` covers **both 0 and 1** in French! Always include the count placeholder in `one` (e.g., `{count} transaction`, never `"1 transaction"` without `{count}`).

### Portuguese (Brazil) (`pt-BR`)
- **Variant**: Brazilian Portuguese (`pt-BR`).
- **Register**: Direct *você* / imperative («Escolha uma conta», «Digite o código»).
- **Buttons & menu commands**: Infinitive (`Salvar`, `Cancelar`, `Excluir`, `Editar`, `Adicionar`, `Importar`).
- **Punctuation**: Standard Portuguese.
- **Plurals**: CLDR `one` covers **both 0 and 1** in Brazilian Portuguese! Always include the count placeholder in `one` (e.g., `{count} transação`, never `"1 transação"` without `{count}`).

### Japanese (`ja`)
- **Variant**: Standard Japanese (`ja`).
- **Register**: Polite *desu/masu* (`です・ます`) for sentences, explanations, and errors; concise nouns or short verbs for buttons, labels, and column headers (`保存`, `キャンセル`, `削除`, `編集`, `追加`, `インポート`).
- **Punctuation**: Full-width `。` (matching English full stop habit), `、` for list commas, `「」` for quotes. No space around Japanese punctuation; keep spaces only where needed around Latin words/numbers if natural.
- **Plurals**: Single form (`other` only). Always include the count placeholder with appropriate counter (`{count}件の取引`, `{count}か月`, `{count}日`, `{count}個`).

---

## Core Financial Glossary

| English | Spanish (`es`) | German (`de`) | French (`fr`) | Portuguese BR (`pt-BR`) | Japanese (`ja`) |
| --- | --- | --- | --- | --- | --- |
| budget | presupuesto | Budget | budget | orçamento | 予算 |
| budget library | biblioteca de presupuestos | Budget-Bibliothek | bibliothèque de budgets | biblioteca de orçamentos | 予算ライブラリ |
| envelope budgeting | presupuesto por sobres | Umschlagmethode | budget par enveloppes | orçamento por envelopes | 封筒式予算管理 |
| category | categoría | Kategorie | catégorie | categoria | カテゴリ |
| category group / group | grupo de categorías / grupo | Kategoriegruppe / Gruppe | groupe de catégories / groupe | grupo de categorias / grupo | カテゴリグループ / グループ |
| assign (money) | asignar | zuweisen | affecter | alocar | 割り当てる |
| Assigned | Asignado | Zugewiesen | Affecté | Alocado | 割り当て済み |
| Unassigned | Sin asignar | Nicht zugewiesen | Non affecté | Não alocado | 未割り当て |
| Ready to Assign | Listo para asignar | Bereit zur Zuweisung | Prêt à affecter | Pronto para alocar | 割り当て可能 |
| Available | Disponible | Verfügbar | Disponible | Disponível | 残高 |
| Activity | Actividad | Aktivität | Activité | Atividade | 動き |
| spending / spent | gasto / gastado | Ausgaben / ausgegeben | dépenses / dépensé | gastos / gasto | 支出 / 支出済み |
| income | ingresos | Einkommen | revenus | receita | 収入 |
| inflow / outflow | entrada / salida | Eingang / Ausgang | entrée / sortie | entrada / saída | 入金 / 出金 |
| overspent / overspending | sobregasto | überzogen / Überziehung | dépassé / dépassement | estourado / gasto excedente | 予算超過 |
| underfunded / overfunded | con fondos insuficientes / sobrefinanciado | unterfinanziert / überfinanziert | sous-financé / surfinancé | subfinanciado / sobrefinanciado | 資金不足 / 資金超過 |
| cover overspending | cubrir sobregasto | Überziehung ausgleichen | couvrir le dépassement | cobrir excedente | 超過分を補填 |
| move money | mover dinero | Geld verschieben | déplacer de l'argent | mover dinheiro | 資金を移動 |
| quick assign | asignación rápida | Schnellzuweisung | affectation rapide | alocação rápida | クイック割り当て |
| target | objetivo | Ziel | objectif | meta | 目標 |
| needed | necesario | benötigt | nécessaire | necessário | 必要額 |
| snooze | posponer | pausieren | reporter | adiar | スヌーズ |
| hidden | oculta | ausgeblendet | masquée | oculta | 非表示 |
| fresh start | nuevo comienzo | Neustart | nouveau départ | recomeço | フレッシュスタート |
| account (money) | cuenta | Konto | compte | conta | 口座 |
| Account & sync | Cuenta y sincronización | Konto & Synchronisierung | Compte et synchronisation | Conta e sincronização | アカウントと同期 |
| cash and bank | efectivo y bancos | Bargeld & Bank | espèces et banque | dinheiro e bancos | 現金・銀行 |
| checking | cuenta corriente | Girokonto | compte courant | conta corrente | 普通預金 |
| savings | ahorros | Sparkonto | épargne | poupança | 貯蓄預金 |
| credit card | tarjeta de crédito | Kreditkarte | carte de crédit | cartão de crédito | クレジットカード |
| credit limit | límite de crédito | Kreditlimit | plafond de crédit | limite de crédito | 利用限度額 |
| credit left | crédito disponible | verfügbares Limit | crédit disponible | limite disponível | 利用可能額 |
| tracking account | cuenta de seguimiento | Tracking-Konto | compte de suivi | conta de acompanhamento | 追跡口座 |
| loan / debts | préstamo / deudas | Kredit / Schulden | prêt / dettes | empréstimo / dívidas | ローン / 負債 |
| margin loan | préstamo de margen | Wertpapierkredit | prêt sur marge | empréstimo de margem | 信用取引ローン |
| paid off | pagado | abbezahlt | remboursé | quitado | 完済 |
| net worth | patrimonio neto | Nettovermögen | patrimoine net | patrimônio líquido | 純資産 |
| assets / liabilities | activos / pasivos | Vermögen / Verbindlichkeiten | actifs / passifs | ativos / passivos | 資産 / 負債 |
| balance | saldo | Saldo | solde | saldo | 残高 |
| starting balance | saldo inicial | Anfangssaldo | solde initial | saldo inicial | 開始残高 |
| working balance | saldo operativo | aktueller Saldo | solde courant | saldo atual | 現在残高 |
| transaction | transacción | Buchung | transaction | transação | 取引 |
| register | registro | Kontobuch | registre | registro | 取引一覧 |
| payee | beneficiario | Empfänger | bénéficiaire | beneficiário | 支払先 |
| memo (transaction) | concepto | Verwendungszweck | mémo | descrição | メモ |
| note (category, month) | nota | Notiz | note | nota | ノート |
| flag | etiqueta | Markierung | drapeau | marcador | フラグ |
| approve / needs approval | aprobar / pendiente de aprobación | genehmigen / Genehmigung nötig | approuver / à approuver | aprovar / aguarda aprovação | 承認 / 要承認 |
| uncategorized / needs a category | sin categoría / necesita categoría | unkategorisiert / Kategorie fehlt | sans catégorie / catégorie requise | sem categoria / precisa de categoria | 未分類 / カテゴリ未設定 |
| cleared / uncleared | conciliado / sin conciliar | verbucht / unverbucht | pointé / non pointé | compensado / não compensado | 精算済み / 未精算 |
| reconcile / reconciled | reconciliar / reconciliado | abgleichen / abgeglichen | rapprocher / rapproché | conciliar / conciliado | 照合 / 照合済み |
| split / split transaction | dividir / transacción dividida | aufteilen / Splitbuchung | diviser / transaction divisée | dividir / transação dividida | 分割 / 分割取引 |
| transfer | transferencia | Umbuchung | virement | transferência | 振替 |
| scheduled transaction | transacción programada | geplante Buchung | transaction planifiée | transação agendada | 予定取引 |
| repeat | repetir | wiederholen | répéter | repetir | 繰り返し |
| enter (scheduled) | registrar | buchen | enregistrer | lançar | 記録 |
| skip | omitir | überspringen | ignorer | pular | スキップ |
| pause / resume | pausar / reanudar | pausieren / fortsetzen | mettre en pause / reprendre | pausar / retomar | 一時停止 / 再開 |
| payment / monthly payment | pago / cuota mensual | Zahlung / Monatsrate | paiement / mensualité | pagamento / parcela mensal | 支払い / 毎月の支払額 |
| interest rate | tasa de interés | Zinssatz | taux d'intérêt | taxa de juros | 金利 |
| principal / escrow / fees | capital / depósito en garantía / comisiones | Tilgung / Treuhandkonto / Gebühren | capital / séquestre / frais | principal / caução / taxas | 元金 / エスクロー / 手数料 |
| loan planner / payoff planner | planificador de préstamos / planificador de pagos | Kreditplaner / Tilgungsplaner | planificateur de prêt / planificateur de remboursement | planejador de empréstimos / planejador de quitação | ローンプランナー / 返済プランナー |
| forecast | proyección | Prognose | prévision | previsão | 予測 |
| report / reports | informe / informes | Bericht / Berichte | rapport / rapports | relatório / relatórios | レポート |
| cash age | edad del dinero | Alter des Geldes | âge de l'argent | idade do dinheiro | 資金の滞留日数 |
| budget surplus | superávit del presupuesto | Budgetüberschuss | excédent budgétaire | superávit do orçamento | 予算余剰 |
| money in / money out | dinero entrante / dinero saliente | Eingänge / Ausgänge | entrées d'argent / sorties d'argent | entrada de dinheiro / saída de dinheiro | 入金額 / 出金額 |
| sync | sincronización | Synchronisierung | synchronisation | sincronização | 同期 |
| sync passphrase | frase de acceso de sincronización | Sync-Passphrase | phrase secrète de synchronisation | frase secreta de sincronização | 同期パスフレーズ |
| end-to-end encrypted | cifrado de extremo a extremo | Ende-zu-Ende-verschlüsselt | chiffré de bout en bout | criptografado de ponta a ponta | エンドツーエンド暗号化 |
| sign in / sign out | iniciar sesión / cerrar sesión | anmelden / abmelden | se connecter / se déconnecter | entrar / sair | サインイン / サインアウト |
| subscription / subscribe | suscripción / suscribirse | Abo / abonnieren | abonnement / s'abonner | assinatura / assinar | サブスクリプション / 登録する |
| restore purchases | restaurar compras | Käufe wiederherstellen | restaurer les achats | restaurar compras | 購入を復元 |
| manage subscription | gestionar suscripción | Abo verwalten | gérer l'abonnement | gerenciar assinatura | サブスクリプションを管理 |
| backup / restore | copia de seguridad / restaurar | Backup / wiederherstellen | sauvegarde / restaurer | backup / restaurar | バックアップ / 復元 |
| import / export | importar / exportar | importieren / exportieren | importer / exporter | importar / exportar | インポート / エクスポート |
| bank file / statement | archivo bancario / extracto | Bankdatei / Kontoauszug | fichier bancaire / relevé | arquivo bancário / extrato | 銀行ファイル / 明細 |
| bank connection | conexión bancaria | Bankverbindung | connexion bancaire | conexão bancária | 銀行連携 |
| bank messages | mensajes bancarios | Bank-SMS | SMS bancaires | mensagens bancárias | 銀行メッセージ |
| assistant | asistente | Assistent | assistant | assistente | アシスタント |
| proposal | propuesta | Vorschlag | proposition | proposta | 提案 |
| settings | ajustes | Einstellungen | réglages | configurações | 設定 |
| update / install and restart | actualizar / instalar y reiniciar | aktualisieren / installieren und neu starten | mettre à jour / installer et redémarrer | atualizar / instalar e reiniciar | アップデート / インストールして再起動 |
| undo / redo | deshacer / rehacer | rückgängig / wiederholen | annuler / rétablir | desfazer / refazer | 元に戻す / やり直す |
| save / cancel / delete / edit / add | guardar / cancelar / eliminar / editar / añadir | speichern / abbrechen / löschen / bearbeiten / hinzufügen | enregistrer / annuler / supprimer / modifier / ajouter | salvar / cancelar / excluir / editar / adicionar | 保存 / キャンセル / 削除 / 編集 / 追加 |
| done / close / apply / change | listo / cerrar / aplicar / cambiar | fertig / schließen / anwenden / ändern | terminé / fermer / appliquer / changer | concluído / fechar / aplicar / alterar | 完了 / 閉じる / 適用 / 変更 |
| retry / continue / open / search | reintentar / continuar / abrir / buscar | erneut versuchen / fortfahren / öffnen / suchen | réessayer / continuer / ouvrir / rechercher | tentar novamente / continuar / abrir / buscar | 再試行 / 続行 / 開く / 検索 |
| set aside | reservar | zurücklegen | mettre de côté | reservar | 積み立てる |
| carried over | transferido del mes anterior | übertragen | reporté | transportado | 繰り越し |
| refill up to | rellenar hasta | auffüllen bis | compléter jusqu'à | completar até | 上限まで補充 |
| balance target | objetivo de saldo | Zielsaldo | objectif de solde | meta de saldo | 残高目標 |
| funded / fully spent | financiado / gastado por completo | finanziert / vollständig ausgegeben | financé / entièrement dépensé | financiado / totalmente gasto | 資金充足 / 全額支出済み |
| holding / holdings | posición / posiciones | Position / Positionen | position / positions | posição / posições | 保有銘柄 |
| reimburse / reimbursement / reimbursed | reembolsar / reembolso / reembolsado | erstatten / Erstattung / erstattet | rembourser / remboursement / remboursé | reembolsar / reembolso / reembolsado | 立て替え精算 / 返金 / 精算済み |
| refund | devolución | Rückerstattung | remboursement | estorno | 返金 |
| batch / entry | lote / asiento | Stapel / Eintrag | lot / écriture | lote / lançamento | バッチ / 仕訳 |
| language / System | idioma / Sistema | Sprache / System | langue / Système | idioma / Sistema | 言語 / システム |


---

## Tier 2 Per-Language Style (`ko`, `it`, `tr`, `pl`, `ru`, `zh-Hant`)

### Korean (`ko`)
- **Variant**: Standard South Korean (`ko-KR`).
- **Register**: Polite *haeyo-che* (`해요체`) or formal *hapsyo-che* (`합니다체`) consistently — use clear, concise modern app **해요체** (`계좌를 선택하세요`, `저장되었습니다`) for messages/descriptions and compact noun stems for buttons/headers (`저장`, `취소`, `삭제`, `편집`, `추가`, `가져오기`).
- **Punctuation**: Standard Korean with `.` matching English trailing full stop habit, `, ` for lists, Western digits `0–9`.
- **Plurals**: Single form (`other` only). Always include the count placeholder with appropriate counter (`{count}건의 거래`, `{count}개월`, `{count}일`).

### Italian (`it`)
- **Variant**: Standard Italian (`it-IT`).
- **Register**: Direct informal *tu* (standard in modern consumer finance apps like Apple/N26/Revolut), infinitive for button commands (`Salva`, `Annulla`, `Elimina`, `Modifica`, `Aggiungi`, `Importa`).
- **Punctuation**: Standard Italian, Western digits `0–9`.
- **Plurals**: `one` (n = 1) and `other` (0, 2+). Keep count placeholder in both forms.

### Turkish (`tr`)
- **Variant**: Standard Turkish (`tr-TR`).
- **Register**: Polite direct *siz* / imperative (`Bir hesap seçin`, `Kodu girin`), concise verbs/nouns for buttons (`Kaydet`, `İptal`, `Sil`, `Düzenle`, `Ekle`, `İçe aktar`). Watch dotted/dotless `İ/i` and `I/ı` carefully.
- **Punctuation**: Standard Turkish, Western digits `0–9`.
- **Plurals**: `one` (n = 1) and `other` (0, 2+). Note: in Turkish, nouns after a numeral are **not** pluralized (`{count} işlem`, not `işlemler`), even in `other`!

### Polish (`pl`)
- **Variant**: Standard Polish (`pl-PL`).
- **Register**: Direct informal *ty* for instructions (`Wybierz konto`, `Wpisz kod`), infinitive/imperative concise buttons (`Zapisz`, `Anuluj`, `Usuń`, `Edytuj`, `Dodaj`, `Importuj`).
- **Punctuation**: Standard Polish, Western digits `0–9`.
- **Plurals**: 4 CLDR forms — **`one`** (n = 1), **`few`** (2–4, 22–24, 32–34…), **`many`** (0, 5–21, 25–31…), **`other`** (decimals/fallback, same phrasing as `many` for integer counts). Always keep count placeholders in `few`, `many`, and `other` (and recommended in `one` too).

### Russian (`ru`)
- **Variant**: Standard Russian (`ru-RU`).
- **Register**: Polite *вы* (standard in Russian banking/finance software: `Выберите счёт`, `Введите код`), concise infinitive/imperative buttons (`Сохранить`, `Отмена`, `Удалить`, `Изменить`, `Добавить`, `Импорт`). Use `ё` naturally where standard (`счёт`, `отчёт`, `ещё`).
- **Punctuation**: Standard Russian (`«…»` or plain quotes), Western digits `0–9`.
- **Plurals**: 4 CLDR forms — **`one`** (1, 21, 31, 101… — **MUST ALWAYS keep the count placeholder!**), **`few`** (2–4, 22–24…), **`many`** (0, 5–20, 25–30…), **`other`** (decimals/fallback).

### Traditional Chinese (`zh-Hant`)
- **Variant**: Standard Traditional Chinese as used in Taiwan (`zh-TW` / `zh-Hant`, also natural in Hong Kong). Use Taiwanese financial/UI terms (`預算`, `帳戶`, `信用卡`, `匯入`, `備份`, `設定`, `檔案`, `同步`, `交易`).
- **Register**: Clear, polite, concise Traditional Chinese; short 2–4 character UI commands (`儲存`, `取消`, `刪除`, `編輯`, `新增`, `匯入`).
- **Punctuation**: Full-width `。` matching English trailing `.` habit, `、` for list commas, `「」` for quotes, Western digits `0–9`.
- **Plurals**: Single form (`other` only). Always include count placeholder with measure word (`{count} 筆交易`, `{count} 個月`, `{count} 天`).

---

## Tier 2 Financial Glossary

| English | Korean (`ko`) | Italian (`it`) | Turkish (`tr`) | Polish (`pl`) | Russian (`ru`) | Traditional Chinese (`zh-Hant`) |
| --- | --- | --- | --- | --- | --- | --- |
| budget | 예산 | budget | bütçe | budżet | бюджет | 預算 |
| budget library | 예산 보관함 | libreria budget | bütçe kitaplığı | biblioteka budżetów | библиотека бюджетов | 預算庫 |
| envelope budgeting | 봉투 예산 관리 | budget a buste | zarf bütçeleme | budżetowanie kopertowe | конвертный бюджет | 信封預算管理 |
| category | 카테고리 | categoria | kategori | kategoria | категория | 類別 |
| category group / group | 카테고리 그룹 / 그룹 | gruppo di categorie / gruppo | kategori grubu / grup | grupa kategorii / grupa | группа категорий / группа | 類別群組 / 群組 |
| assign (money) | 배정 | assegna | ayır / tahsis et | przypisz | распределить | 分配 |
| Assigned | 배정됨 | Assegnato | Ayrılan | Przypisano | Распределено | 已分配 |
| Unassigned | 미배정 | Non assegnato | Ayrılmamış | Nieprzypisane | Не распределено | 未分配 |
| Ready to Assign | 배정 가능 | Pronto da assegnare | Ayırmaya hazır | Do przypisania | К распределению | 可分配金額 |
| Available | 사용 가능 | Disponibile | Kullanılabilir | Dostępne | Доступно | 可用餘額 |
| Activity | 활동 | Attività | Hareket | Aktywność | Операции | 動態 |
| spending / spent | 지출 / 지출됨 | spese / speso | harcama / harcanan | wydatki / wydano | расходы / потрачено | 支出 / 已支出 |
| income | 수입 | entrate | gelir | przychód | доход | 收入 |
| inflow / outflow | 입금 / 출금 | entrata / uscita | giriş / çıkış | wpływ / wypływ | приход / расход | 流入 / 流出 |
| overspent / overspending | 초과 지출 | sforato / spesa eccessiva | bütçe aşımı | przekroczono / przekroczenie | перерасход | 超支 |
| underfunded / overfunded | 부족 배정 / 초과 배정 | sottofinanziato / sovrafinanziato | eksik fonlanmış / fazla fonlanmış | niedofinansowane / nadfinansowane | недофинансировано / перефинансировано | 資金不足 / 資金超額 |
| cover overspending | 초과 지출 보전 | copri sforamento | aşımı kapat | pokryj przekroczenie | покрыть перерасход | 補足超支 |
| move money | 자금 이동 | sposta denaro | para aktar | przenieś środki | переместить средства | 移動資金 |
| quick assign | 빠른 배정 | assegnazione rapida | hızlı ayırma | szybkie przypisanie | быстрое распределение | 快速分配 |
| target | 목표 | obiettivo | hedef | cel | цель | 目標 |
| needed | 필요 금액 | necessario | gereken | potrzebne | требуется | 尚需 |
| snooze | 일시 중지 | posticipa | ertele | odłóż | отложить | 暫停提醒 |
| hidden | 숨김 | nascosta | gizli | ukryta | скрытая | 已隱藏 |
| fresh start | 새로 시작 | nuovo inizio | yeni başlangıç | nowy start | начать заново | 重新開始 |
| account (money) | 계좌 | conto | hesap | konto | счёт | 帳戶 |
| Account & sync | 계정 및 동기화 | Account e sincronizzazione | Hesap ve eşitleme | Konto i synchronizacja | Аккаунт и синхронизация | 帳號與同步 |
| cash and bank | 현금 및 은행 | contanti e banca | nakit ve banka | gotówka i bank | наличные и банк | 現金與銀行 |
| checking | 입출금 계좌 | conto corrente | vadesiz hesap | konto osobiste | текущий счёт | 活期存款 |
| savings | 저축 계좌 | risparmio | tasarruf hesabı | konto oszczędnościowe | накопительный счёт | 儲蓄帳戶 |
| credit card | 신용카드 | carta di credito | kredi kartı | karta kredytowa | кредитная карта | 信用卡 |
| credit limit | 신용 한도 | limite di credito | kredi limiti | limit kredytowy | кредитный лимит | 信用額度 |
| credit left | 남은 한도 | credito residuo | kalan limit | dostępny limit | доступный лимит | 剩餘額度 |
| tracking account | 추적 계좌 | conto di monitoraggio | takip hesabı | konto śledzące | счёт отслеживания | 追蹤帳戶 |
| loan / debts | 대출 / 부채 | prestito / debiti | kredi / borçlar | pożyczka / długi | кредит / долги | 貸款 / 負債 |
| margin loan | 신용 융자 | prestito su margine | kredili işlem borcu | kredyt pod zastaw | маржинальный кредит | 融資貸款 |
| paid off | 완납됨 | estinto | ödendi | spłacono | погашено | 已還清 |
| net worth | 순자산 | patrimonio netto | net varlık | wartość netto | чистый капитал | 淨資產 |
| assets / liabilities | 자산 / 부채 | attività / passività | varlıklar / yükümlülükler | aktywa / pasywa | активы / обязательства | 資產 / 負債 |
| balance | 잔액 | saldo | bakiye | saldo | баланс | 餘額 |
| starting balance | 시작 잔액 | saldo iniziale | başlangıç bakiyesi | saldo początkowe | начальный баланс | 起始餘額 |
| working balance | 현재 잔액 | saldo effettivo | güncel bakiye | saldo bieżące | текущий баланс | 實際餘額 |
| transaction | 거래 | transazione | işlem | transakcja | транзакция | 交易 |
| register | 거래 내역 | registro | işlem defteri | rejestr | журнал операций | 交易明細 |
| payee | 거래처 | beneficiario | alıcı | odbiorca | получатель | 收款人 |
| memo (transaction) | 메모 | descrizione | açıklama | opis | примечание | 備註 |
| note (category, month) | 노트 | nota | not | notatka | заметка | 筆記 |
| flag | 플래그 | etichetta | bayrak | flaga | метка | 標記 |
| approve / needs approval | 승인 / 승인 필요 | approva / da approvare | onayla / onay bekliyor | zatwierdź / do zatwierdzenia | подтвердить / требует подтверждения | 核准 / 待核准 |
| uncategorized / needs a category | 미분류 / 카테고리 필요 | senza categoria / richiede categoria | kategorisiz / kategori gerekli | bez kategorii / wymaga kategorii | без категории / нужна категория | 未分類 / 需要類別 |
| cleared / uncleared | 정산됨 / 미정산 | contabilizzato / non contabilizzato | işlendi / işlenmedi | rozliczona / nierozliczona | проведено / не проведено | 已入帳 / 未入帳 |
| reconcile / reconciled | 대조 / 대조됨 | riconcilia / riconciliato | mutabakat yap / mutabık | uzgodnij / uzgodniona | сверить / сверено | 對帳 / 已對帳 |
| split / split transaction | 분할 / 분할 거래 | dividi / transazione divisa | böl / bölünmüş işlem | podziel / transakcja podzielona | разделить / составная транзакция | 拆分 / 拆分交易 |
| transfer | 이체 | trasferimento | transfer | przelew | перевод | 轉帳 |
| scheduled transaction | 예약 거래 | transazione pianificata | planlı işlem | zaplanowana transakcja | запланированная транзакция | 排程交易 |
| repeat | 반복 | ripeti | yinele | powtarzaj | повтор | 重複 |
| enter (scheduled) | 입력 | registra | kaydet | zaksięguj | внести | 記入 |
| skip | 건너뛰기 | salta | atla | pomiń | пропустить | 略過 |
| pause / resume | 일시 정지 / 재개 | metti in pausa / riprendi | duraklat / devam et | wstrzymaj / wznów | пауза / возобновить | 暫停 / 繼續 |
| payment / monthly payment | 납부 / 월 납부액 | pagamento / rata mensile | ödeme / aylık taksit | płatność / rata miesięczna | платёж / ежемесячный платёж | 還款 / 每月還款額 |
| interest rate | 이자율 | tasso di interesse | faiz oranı | oprocentowanie | процентная ставка | 利率 |
| principal / escrow / fees | 원금 / 에스크로 / 수수료 | capitale / deposito a garanzia / commissioni | anapara / emanet / ücretler | kapitał / rachunek powierniczy / opłaty | основной долг / эскроу / комиссии | 本金 / 託管帳戶 / 手續費 |
| loan planner / payoff planner | 대출 플래너 / 상환 플래너 | pianificatore prestiti / piano di rimborso | kredi planlayıcı / ödeme planlayıcı | planer pożyczek / planer spłaty | планировщик кредитов / план погашения | 貸款規劃器 / 還款規劃器 |
| forecast | 예측 | previsione | tahmin | prognoza | прогноз | 預測 |
| report / reports | 보고서 / 보고서 | report / report | rapor / raporlar | raport / raporty | отчёт / отчёты | 報表 / 報表 |
| cash age | 자금 체류 기간 | età del denaro | paranın yaşı | wiek gotówki | возраст денег | 資金留存天數 |
| budget surplus | 예산 흑자 | avanzo di budget | bütçe fazlası | nadwyżka budżetowa | профицит бюджета | 預算盈餘 |
| money in / money out | 유입 금액 / 유출 금액 | entrate / uscite | gelen para / giden para | wpływy / wypływy | поступления / списания | 資金流入 / 資金流出 |
| sync | 동기화 | sincronizzazione | eşitleme | synchronizacja | синхронизация | 同步 |
| sync passphrase | 동기화 암호 문구 | frase segreta di sincronizzazione | eşitleme parolası | hasło synchronizacji | парольная фраза синхронизации | 同步密碼短語 |
| end-to-end encrypted | 종단 간 암호화 | crittografia end-to-end | uçtan uca şifreli | szyfrowane end-to-end | сквозное шифрование | 端對端加密 |
| sign in / sign out | 로그인 / 로그아웃 | accedi / esci | oturum aç / oturumu kapat | zaloguj się / wyloguj się | войти / выйти | 登入 / 登出 |
| subscription / subscribe | 구독 / 구독하기 | abbonamento / abbonati | abonelik / abone ol | subskrypcja / subskrybuj | подписка / оформить подписку | 訂閱 / 訂閱 |
| restore purchases | 구매 복원 | ripristina acquisti | satın alımları geri yükle | przywróć zakupy | восстановить покупки | 回復購買 |
| manage subscription | 구독 관리 | gestisci abbonamento | aboneliği yönet | zarządzaj subskrypcją | управление подпиской | 管理訂閱 |
| backup / restore | 백업 / 복원 | backup / ripristina | yedekleme / geri yükle | kopia zapasowa / przywróć | резервная копия / восстановить | 備份 / 還原 |
| import / export | 가져오기 / 내보내기 | importa / esporta | içe aktar / dışa aktar | importuj / eksportuj | импорт / экспорт | 匯入 / 匯出 |
| bank file / statement | 은행 파일 / 명세서 | file bancario / estratto conto | banka dosyası / hesap özeti | plik bankowy / wyciąg | файл банка / выписка | 銀行檔案 / 對帳單 |
| bank connection | 은행 연결 | connessione bancaria | banka bağlantısı | połączenie z bankiem | подключение банка | 銀行連線 |
| bank messages | 은행 문자 | SMS bancari | banka mesajları | SMS-y bankowe | банковские SMS | 銀行簡訊 |
| assistant | 어시스턴트 | assistente | asistan | asystent | ассистент | 助理 |
| proposal | 제안 | proposta | öneri | propozycja | предложение | 建議 |
| settings | 설정 | impostazioni | ayarlar | ustawienia | настройки | 設定 |
| update / install and restart | 업데이트 / 설치 후 재시작 | aggiorna / installa e riavvia | güncelle / yükle ve yeniden başlat | aktualizuj / zainstaluj i uruchom ponownie | обновить / установить и перезапустить | 更新 / 安裝並重新啟動 |
| undo / redo | 실행 취소 / 다시 실행 | annulla / ripeti | geri al / yinele | cofnij / ponów | отменить / повторить | 復原 / 重做 |
| save / cancel / delete / edit / add | 저장 / 취소 / 삭제 / 편집 / 추가 | salva / annulla / elimina / modifica / aggiungi | kaydet / iptal / sil / düzenle / ekle | zapisz / anuluj / usuń / edytuj / dodaj | сохранить / отмена / удалить / изменить / добавить | 儲存 / 取消 / 刪除 / 編輯 / 新增 |
| done / close / apply / change | 완료 / 닫기 / 적용 / 변경 | fatto / chiudi / applica / cambia | bitti / kapat / uygula / değiştir | gotowe / zamknij / zastosuj / zmień | готово / закрыть / применить / изменить | 完成 / 關閉 / 套用 / 變更 |
| retry / continue / open / search | 다시 시도 / 계속 / 열기 / 검색 | riprova / continua / apri / cerca | yeniden dene / devam et / aç / ara | ponów / kontynuuj / otwórz / szukaj | повторить / продолжить / открыть / поиск | 重試 / 繼續 / 開啟 / 搜尋 |
| set aside | 적립 | accantona | kenara ayır | odłóż | отложить | 預留 |
| carried over | 이월됨 | riportato | devredilen | przeniesione | перенесено | 結轉 |
| refill up to | 한도까지 채우기 | ricarica fino a | şuna kadar doldur | uzupełnij do | пополнить до | 補滿至 |
| balance target | 잔액 목표 | obiettivo di saldo | bakiye hedefi | cel salda | целевой баланс | 餘額目標 |
| funded / fully spent | 배정 완료 / 전액 지출 | finanziato / interamente speso | fonlandı / tamamen harcandı | sfinansowane / w pełni wydane | профинансировано / полностью потрачено | 資金充足 / 已全額支出 |
| holding / holdings | 보유 종목 / 보유 종목 | posizione / posizioni | varlık / varlıklar | pozycja / pozycje | позиция / позиции | 持股 / 持有部位 |
| reimburse / reimbursement / reimbursed | 정산 / 정산금 / 정산됨 | rimborsa / rimborso / rimborsato | geri öde / geri ödeme / geri ödendi | zwróć / zwrot kosztów / zwrócono | возместить / возмещение / возмещено | 代墊歸還 / 報銷 / 已歸還 |
| refund | 환불 | rimborso | iade | zwrot | возврат | 退款 |
| batch / entry | 일괄 항목 / 항목 | lotto / voce | toplu işlem / kayıt | partia / wpis | пакет / запись | 批次 / 項目 |
| language / System | 언어 / 시스템 | lingua / Sistema | dil / Sistem | język / System | язык / Системный | 語言 / 系統 |

---

## December 2026 Terms — Tier 1 (`es`, `de`, `fr`, `pt-BR`, `ja`)

| English | Spanish (`es`) | German (`de`) | French (`fr`) | Portuguese BR (`pt-BR`) | Japanese (`ja`) |
| --- | --- | --- | --- | --- | --- |
| subcategory | subcategoría | Unterkategorie | sous-catégorie | subcategoria | サブカテゴリ |
| installment | cuota | Rate | échéance | parcela | 分割払い / 回次 |
| waive / waived | condonar / condonado | erlassen / erlassen | annuler / annulé | isentar / isento | 免除 / 免除済み |
| owed (still to pay) | adeudado / pendiente | offen / geschuldet | dû / restant dû | devido / em aberto | 残債 / 未払額 |
| estimated (interest & fees) | estimado | geschätzt | estimé | estimado | 見込み / 推定 |
| hide amounts / amount hidden | ocultar importes / importe oculto | Beträge ausblenden / Betrag ausgeblendet | masquer les montants / montant masqué | ocultar valores / valor oculto | 金額を隠す / 金額非表示 |
| saved view | vista guardada | gespeicherte Ansicht | vue enregistrée | visualização salva | 保存済みビュー |
| check-in / weekly check-in | revisión / revisión semanal | Check-in / Wochen-Check-in | point / point hebdomadaire | revisão / revisão semanal | チェックイン / 毎週のチェックイン |
| extra principal | abono adicional a capital | Sondertilgung | remboursement anticipé du capital | amortização extra | 追加元金返済 |
| minimum payment | pago mínimo | Mindestrate | paiement minimum | pagamento mínimo | 最低支払額 |
| shopping run | salida de compras | Einkauf | séance d'achats | ida às compras | 買い物モード |
| past due / overdue | vencido / atrasado | überfällig | en retard | em atraso / atrasada | 期限超過 |
| unpaid | impago / sin pagar | unbezahlt | impayé | não pago | 未払い |
| import rule | regla de importación | Importregel | règle d'importation | regra de importação | インポートルール |
| Search UrBudget | Buscar en UrBudget | UrBudget durchsuchen | Rechercher dans UrBudget | Pesquisar no UrBudget | UrBudgetを検索 |
| All / Go to (search tabs) | Todo / Ir a | Alle / Gehe zu | Tout / Aller à | Tudo / Ir para | すべて / 移動 |
| Related / Did you mean | Relacionado / ¿Quisiste decir | Verwandt / Meintest du | Associé / Vouliez-vous dire | Relacionado / Você quis dizer | 関連 / もしかして |
| Matched memo | Concepto coincidente | Passender Verwendungszweck | Mémo correspondant | Descrição correspondente | メモが一致 |
| Show amounts in this answer | Mostrar importes en esta respuesta | Beträge in dieser Antwort anzeigen | Afficher les montants dans cette réponse | Mostrar valores nesta resposta | この回答の金額を表示 |
| Overdue bills | Facturas vencidas | Überfällige Rechnungen | Factures en retard | Contas atrasadas | 期限超過の請求 |
| Underfunded categories | Categorías con fondos insuficientes | Unterfinanzierte Kategorien | Catégories sous-financées | Categorias subfinanciadas | 資金不足のカテゴリ |
| Bills to fund | Facturas por financiar | Zu finanzierende Rechnungen | Factures à financer | Contas a financiar | 資金が必要な請求 |
| Forecast gaps | Vacíos en la proyección | Prognoselücken | Écarts de prévision | Lacunas na previsão | 予測の空白 |
| Imports to review | Importaciones por revisar | Zu prüfende Importe | Importations à vérifier | Importações para revisar | 要確認のインポート |
| Saved views to repair | Vistas guardadas por reparar | Zu reparierende Ansichten | Vues enregistrées à réparer | Visualizações salvas a reparar | 要修復の保存済みビュー |
| needs attention | requiere atención | erfordert Aufmerksamkeit | requiert votre attention | requer atenção | 要確認 |
| change from a later month | cambiar desde un mes posterior | ab einem späteren Monat ändern | modifier à partir d'un mois ultérieur | alterar a partir de um mês posterior | 以降の月から変更 |
| changes ahead | cambios programados | geplante Änderungen | changements à venir | alterações futuras | 今後の変更 |

---

## December 2026 Terms — Tier 2 (`ko`, `it`, `tr`, `pl`, `ru`, `zh-Hant`)

| English | Korean (`ko`) | Italian (`it`) | Turkish (`tr`) | Polish (`pl`) | Russian (`ru`) | Traditional Chinese (`zh-Hant`) |
| --- | --- | --- | --- | --- | --- | --- |
| subcategory | 하위 카테고리 | sottocategoria | alt kategori | podkategoria | подкатегория | 子類別 |
| installment | 할부금 / 회차 | rata | taksit | rata | платёж / взнос | 分期付款 / 期數 |
| waive / waived | 면제 / 면제됨 | abbuona / abbuonato | muaf tut / muaf tutuldu | umórz / umorzone | списать / списано | 免除 / 已免除 |
| owed (still to pay) | 남은 부채 / 미납액 | dovuto | kalan borç | do spłaty | к оплате / долг | 尚欠金額 |
| estimated (interest & fees) | 예상 | stimato | tahmini | szacowane | расчётные | 預估 |
| hide amounts / amount hidden | 금액 숨기기 / 금액 숨김 | nascondi importi / importo nascosto | tutarları gizle / tutar gizli | ukryj kwoty / kwota ukryta | скрыть суммы / сумма скрыта | 隱藏金額 / 金額已隱藏 |
| saved view | 저장된 보기 | vista salvata | kayıtlı görünüm | zapisany widok | сохранённый вид | 已儲存檢視 |
| check-in / weekly check-in | 점검 / 주간 점검 | controllo / controllo settimanale | kontrol / haftalık kontrol | przegląd / tygodniowy przegląd | проверка / еженедельная проверка | 檢視 / 每週檢視 |
| extra principal | 추가 원금 상환 | capitale aggiuntivo | ek anapara | nadpłata kapitału | досрочное погашение | 額外本金 |
| minimum payment | 최소 납부액 | rata minima | asgari ödeme | płatność minimalna | минимальный платёж | 最低還款額 |
| shopping run | 쇼핑 모드 | sessione di spesa | alışveriş turu | wyjście na zakupy | покупки | 購物行程 |
| past due / overdue | 기한 초과 / 연체 | scaduta / in ritardo | gecikmiş | zaległe | просрочено | 已逾期 |
| unpaid | 미납 | non pagato | ödenmemiş | nieopłacone | не оплачено | 未付款 |
| import rule | 가져오기 규칙 | regola di importazione | içe aktarma kuralı | reguła importu | правило импорта | 匯入規則 |
| Search UrBudget | UrBudget 검색 | Cerca in UrBudget | UrBudget'ta ara | Szukaj w UrBudget | Поиск по UrBudget | 搜尋 UrBudget |
| All / Go to (search tabs) | 전체 / 이동 | Tutto / Vai a | Tümü / Git | Wszystko / Przejdź do | Все / Перейти | 全部 / 前往 |
| Related / Did you mean | 관련 항목 / 혹시 이것을 찾으셨나요 | Correlati / Forse cercavi | İlgili / Bunu mu demek istediniz | Powiązane / Czy chodziło o | Похожее / Возможно, вы имели в виду | 相關項目 / 您是不是要找 |
| Matched memo | 메모 일치 | Descrizione corrispondente | Eşleşen açıklama | Pasujący opis | Совпадение в примечании | 符合的備註 |
| Show amounts in this answer | 이 답변의 금액 표시 | Mostra importi in questa risposta | Bu yanıtta tutarları göster | Pokaż kwoty w tej odpowiedzi | Показать суммы в этом ответе | 在此回答中顯示金額 |
| Overdue bills | 연체된 청구서 | Scadenze in ritardo | Gecikmiş faturalar | Zaległe rachunki | Просроченные счета | 已逾期帳單 |
| Underfunded categories | 부족 배정 카테고리 | Categorie sottofinanziate | Eksik fonlanmış kategoriler | Niedofinansowane kategorie | Недофинансированные категории | 資金不足的類別 |
| Bills to fund | 배정이 필요한 청구서 | Scadenze da finanziare | Fonlanacak faturalar | Rachunki do opłacenia | Счета к оплате | 待撥款帳單 |
| Forecast gaps | 예측 공백 | Lacune nella previsione | Tahmin boşlukları | Luki w prognozie | Пробелы в прогнозе | 預測缺口 |
| Imports to review | 검토할 가져오기 | Importazioni da rivedere | İncelenecek içe aktarmalar | Importy do przejrzenia | Импорты на проверку | 待檢視的匯入 |
| Saved views to repair | 복구할 저장된 보기 | Viste salvate da riparare | Onarılacak kayıtlı görünümler | Zapisane widoki do naprawy | Сохранённые виды к исправлению | 待修復的已儲存檢視 |
| needs attention | 확인 필요 | richiede attenzione | dikkat gerektiriyor | wymaga uwagi | требует внимания | 需要留意 |
| change from a later month | 이후 달부터 변경 | modifica da un mese successivo | sonraki bir aydan itibaren değiştir | zmień od późniejszego miesiąca | изменить с более позднего месяца | 從較晚月份起變更 |
| changes ahead | 예정된 변경 | modifiche future | gelecek değişiklikler | planowane zmiany | предстоящие изменения | 後續變更 |

---

## Simplified Chinese (`zh-Hans`) Style & Financial Glossary

### Style (`zh-Hans`)
- **Variant**: Standard Mainland Simplified Chinese (`zh-CN` / `zh-Hans`). Use concise modern Mainland Chinese UI terms (`预算`, `账户`, `信用卡`, `导入`, `备份`, `设置`, `文件`, `同步`, `交易`, `分类`, `分组`, `计划交易`).
- **Register**: Clear, natural, polite Simplified Chinese; concise 2–4 character commands (`保存`, `取消`, `删除`, `编辑`, `添加`, `导入`).
- **Punctuation**: Full-width `。` matching English trailing `.` habit, `、` for list commas, `“”` for quotes, Western digits `0–9`.
- **Plurals**: Single form (`other` only). Always include the count placeholder with appropriate measure word (`{count} 笔交易`, `{count} 个月`, `{count} 天`, `{count} 个分类`).
- **Reimbursements**: Consistently use `报销` / `已报销` across all apps, the Reimburse sheet, and Search (never `归还`).

### Financial & December 2026 Glossary (`zh-Hans`)

| English | Simplified Chinese (`zh-Hans`) | Notes |
| --- | --- | --- |
| budget / budget library | 预算 / 预算库 | |
| envelope budgeting | 信封预算法 | |
| category / group | 分类 / 分组 | |
| subcategory | 子分类 | |
| assign / Assigned / Unassigned | 分配 / 已分配 / 未分配 | |
| Ready to Assign | 可分配金额 | YNAB comparisons only |
| Available / Activity | 可用余额 / 动态 | |
| spending / spent | 支出 / 已支出 | |
| income / inflow / outflow | 收入 / 流入 / 流出 | |
| overspent / overspending | 超支 | |
| underfunded / overfunded | 资金不足 / 资金超额 | |
| cover overspending / move money | 补足超支 / 转移资金 | |
| quick assign | 快速分配 | |
| target / needed / snooze | 目标 / 尚需 / 暂停提醒 | |
| set aside / carried over / refill up to | 预留 / 结转 / 补足至 | |
| funded / fully spent | 资金充足 / 已全额支出 | |
| account / checking / savings | 账户 / 活期账户 / 储蓄账户 | |
| credit card / tracking / loan / debts | 信用卡 / 追踪账户 / 贷款 / 负债 | |
| paid off / owed | 已还清 / 尚欠金额 | |
| installment / waive / estimated | 分期付款 / 免除 / 预估 | |
| extra principal / minimum payment | 额外本金 / 最低还款额 | |
| transaction / register / payee / memo | 交易 / 交易明细 / 收款人 / 备注 | |
| cleared / reconcile / split / transfer | 已入账 / 对账 / 拆分 / 转账 | |
| scheduled transaction / enter / skip | 计划交易 / 记入 / 跳过 | |
| forecast / report / cash age / surplus | 预测 / 报表 / 资金留存天数 / 预算盈余 | |
| reimburse / reimbursement / reimbursed | 报销 / 报销 / 已报销 | unified across sheet, rows & search |
| refund | 退款 | |
| import rule | 导入规则 | |
| hide amounts / amount hidden | 隐藏金额 / 金额已隐藏 | |
| saved view / weekly check-in / shopping run | 已保存视图 / 每周复盘 / 购物行程 | |
| past due / overdue / unpaid | 已逾期 / 已逾期 / 未付款 | |
| Search UrBudget / All / Go to | 搜索 UrBudget / 全部 / 前往 | |
| Related / Did you mean / Matched memo | 相关项 / 您是不是要找 / 匹配的备注 | |
| Show amounts in this answer | 在此回答中显示金额 | |
| Overdue bills / Bills to fund | 逾期账单 / 待拨款账单 | |
| Underfunded categories / Forecast gaps | 资金不足的分类 / 预测缺口 | |
| Imports to review / Saved views to repair | 待审核的导入 / 待修复的已保存视图 | |
| needs attention | 需要留意 | |
| change from a later month / changes ahead | 从之后月份起变更 / 后续变更 | |

---

## Reporting & Financial Metric Standards (US English, Title Case)

- **US English**: Always use American spelling (`Unrealized`, `Realized`, `Color`, `Canceled`, `Labeled`, `Categorized`, `Installment`).
- **Title Case**: Use Title Case for report names, sub-view tabs, section headings, KPI tile labels, table column headers, and matching Search report titles (`Income vs. Spending`, `Cash Flow`, `Net Worth`, `Balance Sheet`, `Projected Balances`, `Cash Age`, `Surplus Rate`, `Monthly Average`, `Total Assets`, `Total Debts`, `Unrealized Gain`, `Highest-Spending Weekday`). Keep sentences, subtitles, chart notes, and dialog messages in sentence case.
- **Disambiguated pairs** (never collapse into one word in any language):
  - **Income / Spending** (budget income & categorized spending) ≠ **Cash In / Cash Out / Net Cash Flow** (gross budget-boundary account movements).
  - **Surplus Rate** (`Budget Surplus` / `Income`, never bare `"Savings rate"`) & **Surplus Months** ≠ **Cash-Positive Months** (Cash Flow).
  - **By Asset Class** (broad class: Stocks, Funds, Bonds, Cash) ≠ **By Security Type** (instrument type: ETF, Stock, REIT, Bond, Option).
  - **Total Return** (Modified Dietz period return) ≠ **Return on Cost** (unrealized gain / cost) ≠ **Income Yield** (period dividends + interest / average value, non-annualized).
  - **Account Fees** (`ibkr_fees`, brokerage account fees) ≠ **Trade Commissions** (`ibkr_commissions`) ≠ **Fees** (`loan_fee_fees`, loan fees).
  - **Weight** (`holdings_weight`, portfolio allocation weight) ≠ **Share** (`reports_share`, spending/income share) ≠ **Share** (sharing action).
  - **Assets / Debts** (`Total Assets`, `Total Debts`, `Debts`) unified across Net Worth, Balance Sheet, Overview, and CSV (avoid mixing `Liabilities` and `Debts`).
  - **Highest-Spending Day** / **Highest-Spending Weekday** + **Weekday** column (amount-based, never frequency/"busiest" or calendar date).
  - **Cash Age** is UrBudget's metric name (keep `"Age of Money"` only when explicitly quoting YNAB's term).

### Standardized Reporting Metrics — Tier 1 (`es`, `de`, `fr`, `pt-BR`, `ja`)

| English | Spanish (`es`) | German (`de`) | French (`fr`) | Portuguese BR (`pt-BR`) | Japanese (`ja`) |
| --- | --- | --- | --- | --- | --- |
| Surplus Rate | Tasa de superávit | Überschussquote | Taux d’excédent | Taxa de superávit | 余剰率 |
| Cash Flow | Flujo de efectivo | Cashflow | Flux de trésorerie | Fluxo de caixa | キャッシュフロー |
| Cash In / Cash Out | Entradas de efectivo / Salidas de efectivo | Geldzufluss / Geldabfluss | Entrées de trésorerie / Sorties de trésorerie | Entradas de caixa / Saídas de caixa | 現金流入 / 現金流出 |
| Cash-Positive Months | Meses con flujo positivo | Monate mit positivem Cashflow | Mois à trésorerie positive | Meses com caixa positivo | 純キャッシュフロー黒字月 |
| By Asset Class | Por clase de activo | Nach Anlageklasse | Par classe d’actifs | Por classe de ativo | 資産クラス別 |
| By Security Type | Por tipo de valor | Nach Wertpapiertyp | Par type de titre | Por tipo de título | 証券種別 |
| Total Return | Rendimiento total | Gesamtrendite | Rendement total | Retorno total | トータルリターン |
| Income Yield | Rentabilidad por ingresos | Ertragsrendite | Rendement des revenus | Rendimento de proventos | インカム利回り |
| Weight | Peso | Gewichtung | Poids | Peso | 構成比 |
| Account Fees / Trade Commissions | Cargos de cuenta / Comisiones por operaciones | Kontogebühren / Handelsprovisionen | Frais de compte / Commissions sur les ordres | Taxas da conta / Corretagem em operações | 口座手数料 / 売買手数料 |
| Net Contributions | Aportes netos | Nettoeinzahlungen | Apports nets | Aportes líquidos | 純入金額 |

### Standardized Reporting Metrics — Tier 2 & Others (`ko`, `it`, `tr`, `pl`, `ru`, `ar`, `zh-Hans`, `zh-Hant`)

| English | Korean (`ko`) | Italian (`it`) | Turkish (`tr`) | Polish (`pl`) | Russian (`ru`) | Arabic (`ar`) | Simplified Chinese (`zh-Hans`) | Traditional Chinese (`zh-Hant`) |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| Surplus Rate | 흑자율 | Tasso di avanzo | Fazla oranı | Stopa nadwyżki | Норма профицита | نسبة الفائض | 盈余率 | 盈餘率 |
| Cash Flow | 현금 흐름 | Flusso di cassa | Nakit akışı | Przepływy gotówki | Денежный поток | التدفق النقدي | 现金流 | 現金流 |
| Cash In / Cash Out | 현금 유입 / 현금 유출 | Entrate di cassa / Uscite di cassa | Nakit girişi / Nakit çıkışı | Wpływy gotówki / Wypływy gotówki | Приток средств / Отток средств | النقد الوارد / النقد الصادر | 现金流入 / 现金流出 | 現金流入 / 現金流出 |
| Cash-Positive Months | 현금 흐름 흑자 월 | Mesi con flusso positivo | Pozitif nakit akışlı aylar | Miesiące z dodatnim przepływem | Месяцев с положительным потоком | أشهر التدفق النقدي الموجب | 正现金流月份 | 正現金流月份 |
| By Asset Class | 자산군별 | Per classe di attivo | Varlık sınıfına göre | Według klasy aktywów | По классу активов | حسب فئة الأصل | 按资产类别 | 依資產類別 |
| By Security Type | 증권 유형별 | Per tipo di titolo | Menkul kıymet türüne göre | Według typu instrumentu | По типу инструмента | حسب نوع الورقة المالية | 按证券类型 | 依證券類型 |
| Total Return | 총 수익률 | Rendimento totale | Toplam getiri | Całkowita stopa zwrotu | Общая доходность | إجمالي العائد | 总收益率 | 總報酬率 |
| Income Yield | 배당·이자 수익률 | Rendimento da proventi | Gelir verimi | Stopa dochodu | Доходность от выплат | عائد الدخل | 股息与利息收益率 | 收益殖利率 |
| Weight | 비중 | Peso | Ağırlık | Waga | Вес | الوزن | 权重 | 權重 |
| Account Fees / Trade Commissions | 계좌 수수료 / 거래 수수료 | Spese del conto / Commissioni sulle operazioni | Hesap ücretleri / İşlem komisyonları | Opłaty za konto / Prowizje od transakcji | Сборы по счёту / Комиссии по сделкам | رسوم الحساب / عمولات الصفقات | 账户费用 / 交易佣金 | 帳戶費用 / 交易手續費 |
| Net Contributions | 순 납입금 | Versamenti netti | Net katkılar | Wpłaty netto | Чистые пополнения | صافي المساهمات | 净投入 | 淨投入 |
