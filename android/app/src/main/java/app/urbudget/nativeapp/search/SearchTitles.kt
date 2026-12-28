package app.urbudget.nativeapp.search

import android.content.res.Resources
import app.urbudget.nativeapp.R

/**
 * Every destination's visible title on Android (Request 57), sent with the handlers so Go to reads
 * in the app's language and is matched by what it says. Each is the name the app already gives
 * that place: its screen's, section's or action's. A place the app names only inside a page is
 * that page's name, then its own, as the page shows them: "Spending › Over time" is the Spending
 * report on its Over time view.
 */
object SearchTitles {
    /** The strings each title joins, by handler key: exactly [SearchRoutes.HANDLERS]. */
    val PARTS: Map<String, List<Int>> = mapOf(
        // Reports
        "reports.overview" to listOf(R.string.tab_reports),
        "report.spending.categories" to listOf(R.string.reports_spending_by_category),
        "report.spending.payees" to listOf(R.string.chart_spending_by_payee),
        "report.spending.trends" to listOf(R.string.report_spending, R.string.reports_trends_short),
        "report.spending.calendar" to listOf(R.string.report_spending, R.string.reports_calendar_short),
        "report.income.incomeExpense" to listOf(R.string.reports_income_and_spending),
        "report.income.sources" to listOf(R.string.report_income, R.string.reports_sources),
        "report.income.cashflow" to listOf(R.string.reports_view_in_out),
        "report.networth.networth" to listOf(R.string.net_worth, R.string.reports_trends_short),
        "report.networth.balances" to listOf(R.string.net_worth, R.string.reports_by_account),
        "report.balance.balance" to listOf(R.string.reports_balance_sheet),
        "report.investments.performance" to listOf(R.string.section_investments, R.string.reports_performance),
        "report.investments.allocation" to listOf(R.string.section_investments, R.string.reports_allocation),
        "report.investments.earnings" to listOf(R.string.section_investments, R.string.ibkr_income_costs),
        "report.savings.balances" to listOf(R.string.savings_deposits, R.string.deposit_balances),
        "report.savings.liquidity" to listOf(R.string.savings_deposits, R.string.deposit_liquidity),
        "report.forecast.forecast" to listOf(R.string.report_forecast, R.string.reports_view_balances),
        "report.forecast.age" to listOf(R.string.report_cash_age),
        // Budget
        "budget.month" to listOf(R.string.tab_budget),
        "budget.unassigned" to listOf(R.string.category_unassigned),
        "budget.moves" to listOf(R.string.category_money_moves),
        "budget.moveMoney" to listOf(R.string.move_money),
        "budget.undo" to listOf(R.string.common_undo),
        "budget.redo" to listOf(R.string.common_redo),
        "budget.quickAssign" to listOf(R.string.quick_assign),
        "budget.reduceOverfunding" to listOf(R.string.quick_reduce_overfunding),
        "budget.onlyAvailable" to listOf(R.string.search_title_only_available),
        "budget.snooze" to listOf(R.string.target_snooze),
        "budget.newGroup" to listOf(R.string.group_new),
        "budget.newCategory" to listOf(R.string.category_new),
        "budget.subcategories" to listOf(R.string.subcategories_title),
        "budget.forecastTreatment" to listOf(R.string.forecast_treatment),
        "budget.category" to listOf(R.string.category_label),
        "budget.group" to listOf(R.string.group_label),
        "budget.categoryActivity" to listOf(R.string.budget_activity),
        "budget.explain" to listOf(R.string.guide_adds_up),
        "budget.target" to listOf(R.string.target_label),
        "budget.categoryNote" to listOf(R.string.category_label, R.string.note_label),
        // Accounts
        "accounts.add" to listOf(R.string.account_add),
        "accounts.closeReopen" to listOf(R.string.account_close),
        "accounts.edit" to listOf(R.string.account_edit),
        "accounts.reconciledConfirm" to listOf(R.string.account_protect_reconciled),
        "accounts.register" to listOf(R.string.account_label),
        "accounts.note" to listOf(R.string.account_label, R.string.note_label),
        "accounts.cardPayment" to listOf(R.string.search_related_card_payment),
        "accounts.payCard" to listOf(R.string.search_related_pay_card),
        "accounts.reconcile" to listOf(R.string.reconcile_action),
        // Transactions
        "transactions.add" to listOf(R.string.transaction_add),
        "transactions.addIncome" to listOf(R.string.transaction_add, R.string.report_money_in),
        "transactions.transfer" to listOf(R.string.transfer_label),
        "transactions.all" to listOf(R.string.tab_transactions),
        "transactions.focus" to listOf(R.string.transaction_add_short),
        "transactions.query" to listOf(R.string.search_see_all_transactions),
        "transactions.needsCategory" to listOf(R.string.category_needed),
        "transactions.unapproved" to listOf(R.string.status_needs_approval),
        "transactions.flagged" to listOf(R.string.flag_flagged),
        "transactions.splits" to listOf(R.string.tab_transactions, R.string.split_label),
        "transactions.inflow" to listOf(R.string.report_money_in),
        "transactions.outflow" to listOf(R.string.report_money_out),
        "transactions.transfers" to listOf(R.string.tab_transactions, R.string.transfer_label),
        "transactions.savedView" to listOf(R.string.search_group_saved_views),
        "transactions.savedViewRepair" to listOf(R.string.search_group_saved_views),
        "payees.history" to listOf(R.string.search_related_payee_history),
        // Scheduled and loans
        "schedules.list" to listOf(R.string.page_scheduled),
        "schedules.template" to listOf(R.string.schedule_unnamed),
        "schedules.occurrence" to listOf(R.string.schedule_unnamed),
        "loans.details" to listOf(R.string.loan_details),
        "loans.setup" to listOf(R.string.search_related_set_up_plan),
        "loans.editPlan" to listOf(R.string.target_edit_plan),
        "loans.recordPayment" to listOf(R.string.search_related_record_payment),
        "loans.changePayment" to listOf(R.string.loan_monthly_payment),
        "loans.scenario" to listOf(R.string.search_related_scenario),
        "loans.compare" to listOf(R.string.payoff_compare_debts),
        // Payees and investments
        "payees.rules" to listOf(R.string.page_payees),
        "payees.bankNames" to listOf(R.string.bank_names),
        "settings.flagNames" to listOf(R.string.settings_flag_names),
        "investments.holding" to listOf(R.string.ibkr_holding),
        "investments.currencies" to listOf(R.string.ibkr_kind_currencies),
        "investments.pending" to listOf(R.string.section_investments),
        // Imports and connections
        "imports.bankFile" to listOf(R.string.import_bank_file),
        "imports.bankSync" to listOf(R.string.page_banks),
        "imports.simplefin" to listOf(R.string.bank_setup_token),
        "imports.ibkr" to listOf(R.string.page_ibkr),
        "imports.ynab" to listOf(R.string.import_ynab),
        "imports.bankMessages" to listOf(R.string.sms_title),
        // Account & sync
        "account.settings" to listOf(R.string.page_account_sync),
        "account.devices" to listOf(R.string.cloud_devices),
        "account.recovery" to listOf(R.string.cloud_new_recovery_code),
        "account.moveSync" to listOf(R.string.cloud_move_action),
        "account.sync" to listOf(R.string.cloud_sync_title),
        "account.billing" to listOf(R.string.cloud_subscription),
        "account.delete" to listOf(R.string.cloud_delete_confirm),
        // Library and data
        "library.open" to listOf(R.string.page_library),
        "library.create" to listOf(R.string.library_new_budget),
        "library.practice" to listOf(R.string.guide_practice_budget),
        "library.freshStart" to listOf(R.string.library_fresh_start),
        "library.trash" to listOf(R.string.library_trash),
        "data.backups" to listOf(R.string.settings_backups),
        "data.backupRetention" to listOf(R.string.library_keep_backups),
        "export.register" to listOf(R.string.tab_transactions, R.string.common_export),
        "export.report" to listOf(R.string.tab_reports, R.string.reports_export_csv),
        "export.ynabPlan" to listOf(R.string.csv_exports, R.string.ynab_plan),
        "export.ynab" to listOf(R.string.csv_exports),
        "export.budget" to listOf(R.string.settings_export_backup),
        // Settings
        "settings.theme" to listOf(R.string.settings_appearance),
        "settings.language" to listOf(R.string.settings_language),
        "settings.currency" to listOf(R.string.budget_currency),
        "settings.numberFormat" to listOf(R.string.budget_number_format),
        "settings.dateFormat" to listOf(R.string.budget_date_format),
        "settings.hideAmounts" to listOf(R.string.settings_hide_amounts),
        "settings.feedback" to listOf(R.string.feedback_title),
        "settings.widgets" to listOf(R.string.widget_settings_title),
        "settings.dueWithin" to listOf(R.string.widget_set_bill_days),
        "assistant.open" to listOf(R.string.assistant_title),
        "assistant.settings" to listOf(R.string.assistant_settings),
        // Learn and help
        "learn.home" to listOf(R.string.guide_learn),
        "learn.startHere" to listOf(R.string.guide_start_here),
        "learn.item" to listOf(R.string.guide_learn),
        "learn.milestones" to listOf(R.string.guide_first_month),
        "learn.checkin" to listOf(R.string.guide_checkin),
        "learn.checkinReminder" to listOf(R.string.guide_reminder),
        "help.contextual" to listOf(R.string.guide_page_help),
        // What needs attention
        "attention.overview" to listOf(R.string.search_group_attention),
        "budget.overspent" to listOf(R.string.view_overspent),
        "budget.underfunded" to listOf(R.string.view_underfunded),
        "schedules.missed" to listOf(R.string.page_scheduled, R.string.widget_overdue),
        "loans.repairs" to listOf(R.string.section_loans, R.string.sync_state_conflict),
        "bills.funding" to listOf(R.string.widget_set_bills),
        "reports.forecast" to listOf(R.string.report_forecast),
        "sync.review" to listOf(R.string.cloud_sync_title, R.string.sync_state_conflict),
        "imports.review" to listOf(R.string.bank_review_title),
        "savedViews.repair" to listOf(R.string.search_group_saved_views),
        "bankMessages.pending" to listOf(R.string.widget_set_bank_texts),
    )

    /** The titles in [resources]' language, read once per configuration. */
    fun of(resources: Resources): Map<String, String> =
        PARTS.mapValues { (_, parts) -> parts.joinToString(" › ") { resources.getString(it) } }
}
