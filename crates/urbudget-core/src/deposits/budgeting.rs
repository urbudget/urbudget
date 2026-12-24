use super::views::{choice, field, l, option};
use super::*;
pub(super) const STALE: &str = "The deposit or budget changed. Review the change again.";
pub(super) fn included(b: &Budget, id: &str) -> bool {
    b.accounts
        .iter()
        .any(|a| a.id == id && is_account(a) && a.on_budget())
}
#[derive(Debug, Clone, Serialize, Deserialize)]
pub(super) struct Link {
    pub id: String,
    pub amount: i64,
}
pub(super) fn validate_links(t: &Term) -> Result<(), String> {
    let mut ids = HashSet::new();
    let mut total = 0i128;
    for x in &t.links {
        total += i128::from(x.amount);
        if x.amount <= 0
            || !valid_id(&x.id)
            || !ids.insert(&x.id)
            || total
                > i128::from(if t.pending() {
                    t.remaining()
                } else {
                    t.principal
                })
        {
            return Err(
                "Link each category once and keep the total within the outstanding principal."
                    .into(),
            );
        }
    }
    Ok(())
}
// Use unlinked principal first. Scale any excess across links in integer
// cents with cumulative rounding so no cent is lost or created.
pub(super) fn resize(t: &mut Term) {
    let cap = t.remaining();
    let total = t.links.iter().map(|l| l.amount).sum::<i64>();
    if total <= cap {
        return;
    }
    let (mut old, mut new) = (0i64, 0i64);
    for x in &mut t.links {
        old += x.amount;
        let next = ((i128::from(old) * i128::from(cap) + i128::from(total / 2)) / i128::from(total))
            as i64;
        x.amount = next - new;
        new = next;
    }
    t.links.retain(|x| x.amount > 0)
}
pub(super) fn link(b: &Budget, t: &mut Term, p: &Value) -> Result<(), String> {
    let id = text(p, "categoryId");
    if !included(b, &t.account_id) || p["revision"] != revision(t) {
        return Err(STALE.into());
    }
    let index = t.links.iter().position(|x| x.id == id);
    if text(p, "mode") == "unlink" {
        t.links.remove(index.ok_or(STALE)?);
    } else {
        if !b
            .categories
            .iter()
            .any(|c| c.id == id && c.payment_account().is_none() && c.eligible_for_attention())
        {
            return Err("Choose an active budget category.".into());
        }
        let amount = money(p, "amount")?
            .filter(|n| *n > 0)
            .ok_or("Enter the amount of principal to link.")?;
        if let Some(i) = index {
            t.links[i].amount = amount
        } else {
            t.links.push(Link {
                id: id.into(),
                amount,
            })
        }
        validate_links(t)?;
    }
    Ok(())
}
pub(super) fn link_form(b: &Budget, t: &Term, p: &Value) -> Result<Value, String> {
    if !included(b, &t.account_id) {
        return Err(STALE.into());
    }
    let unlink = text(p, "mode") == "unlink";
    let id = text(p, "categoryId");
    let active = t.links.iter().find(|x| x.id == id);
    let name = b
        .categories
        .iter()
        .find(|c| c.id == id)
        .map_or(id, |c| &c.name);
    let mut params = json!({"accountId":t.account_id,"id":t.id,"mode":p["mode"],"revision":revision(t),"budgetStatus":"on"});
    let mut fields = vec![];
    let mut title = l("Link category", "ربط فئة").to_string();
    let message = if unlink {
        if active.is_none() {
            return Err(STALE.into());
        }
        params["categoryId"] = json!(id);
        title = format!("{} · {name}", l("Unlink category", "إلغاء ربط الفئة"));
        l(
            "The category keeps its funds. This removes its link to this certificate.",
            "تبقى أموال الفئة في الميزانية. يزول ربطها بهذه الشهادة فقط.",
        )
    } else {
        let opts: Vec<_> = b
            .categories
            .iter()
            .filter(|c| {
                c.payment_account().is_none()
                    && c.eligible_for_attention()
                    && (if id.is_empty() {
                        !t.links.iter().any(|x| x.id == c.id)
                    } else {
                        c.id == id
                    })
            })
            .map(|c| option(&c.id, &format!("{} · {}", c.group, c.name)))
            .collect();
        let selected = text(
            opts.first().ok_or(l(
                "No available category to link.",
                "لا توجد فئة متاحة للربط.",
            ))?,
            "id",
        )
        .to_owned();
        let left = t.remaining() - t.links.iter().map(|x| x.amount).sum::<i64>();
        fields.push(choice(
            "categoryId",
            l("Budget category", "فئة الميزانية"),
            &selected,
            opts,
        ));
        fields.push(field(
            "amount",
            l("Locked amount", "المبلغ المربوط"),
            &decimal(active.map_or(left, |x| x.amount)),
            "money",
        ));
        l("This identifies locked funds without assigning money. Withdrawals use unlinked principal first, then reduce links proportionally.","يحدد هذا المبلغ المربوط دون تخصيص المال. يخصم السحب من الأصل غير المرتبط أولًا ثم يخفض المبالغ المرتبطة بالتناسب.")
    };
    Ok(
        json!({"title":title,"message":message,"fields":fields,"params":params,"save":l("Save","حفظ"),"cancel":l("Cancel","إلغاء")}),
    )
}
fn set(b: &mut Budget, id: &str, enabled: bool) -> Result<(), String> {
    let a = b
        .accounts
        .iter_mut()
        .find(|a| a.id == id && is_account(a) && !a.archived)
        .ok_or(STALE)?;
    if a.on_budget() == enabled {
        return Err(STALE.into());
    }
    a.extra.insert("onBudget".into(), json!(enabled));
    // User-entered internal transfers can have no splits. A transfer crossing
    // the boundary must have one, including when switching back off budget.
    let opposite: HashSet<_> = b
        .accounts
        .iter()
        .filter(|a| a.on_budget() != enabled)
        .map(|a| a.id.as_str())
        .collect();
    let retained: HashSet<_> = terms(b)?
        .into_iter()
        .filter(|t| t.account_id == id)
        .flat_map(|t| t.payments)
        .filter(|p| p.mode == "renewAll" && p.fee > 0)
        .filter_map(|p| p.transaction_id)
        .collect();
    for x in &mut b.transactions {
        if x.splits.is_empty() {
            if let Some(peer) = x.transfer_account_id.as_deref() {
                if (x.account_id == id && opposite.contains(peer))
                    || (peer == id && opposite.contains(x.account_id.as_str()))
                {
                    let seed = crate::financial::operation_id(&json!([id, x.id]));
                    x.splits
                        .push(split(&seed, x.amount, None, None, "Principal"));
                }
            }
        }
        // Older reinvestments had no fee category. Preserve gross interest
        // and show that fee as spending needing a category.
        if enabled && retained.contains(&x.id) {
            for s in x
                .splits
                .iter_mut()
                .filter(|s| s.amount < 0 && s.category_id.is_none())
            {
                s.extra.insert("unassigned".into(), json!(false));
            }
        }
    }
    crate::domain::validate(b)
}
pub(super) fn membership_form(b: &Budget, p: &Value) -> Result<Value, String> {
    let id = text(p, "accountId");
    let enabled = text(p, "mode") == "includeBudget";
    let on = report::today(p)?;
    let month = &on[..7];
    let mut after = b.clone();
    set(&mut after, id, enabled)?;
    let context = crate::calendar::CalculationContext::new(month, &on)?;
    let calculate = |b: &Budget| crate::engine::calculate_in(b, month, &context);
    let before = calculate(b)?;
    let next = calculate(&after)?;
    let mut details = vec![];
    let mut add = |label: &str, left: i64, right: i64| {
        details.push(json!({"label":label,"before":left,"after":right}));
    };
    add(
        l("Unassigned", "غير معيّن"),
        before.ready_to_assign,
        next.ready_to_assign,
    );
    add(
        l("Available in categories", "المتاح في الفئات"),
        before.available,
        next.available,
    );
    add(
        l("Budget income this month", "دخل الميزانية هذا الشهر"),
        before.income,
        next.income,
    );
    for (old, new) in before.categories.iter().zip(&next.categories) {
        if old.available != new.available {
            let name = b
                .categories
                .iter()
                .find(|c| c.id == old.id)
                .map_or(&old.id, |c| &c.name);
            add(name, old.available, new.available)
        }
    }
    let entries = ledger::transactions(b)
        .into_iter()
        .filter(|x| x.account_id == id || x.transfer_account_id.as_deref() == Some(id))
        .collect::<Vec<_>>();
    let history = entries.len();
    let a = b.accounts.iter().find(|a| a.id == id).ok_or(STALE)?;
    let revision = crate::financial::operation_id(&json!([
        id,
        enabled,
        a.opening_balance,
        month,
        details,
        entries,
        b.extra.get(KEY)
    ]));
    let title = if enabled {
        l("Include in budget", "تضمين في الميزانية")
    } else {
        l("Exclude from budget", "استبعاد من الميزانية")
    };
    let message = if enabled {
        l("Applies to the full account history. Principal transfers become internal, previous category deductions are reversed, and reinvested profit counts as budget income. The balance stays locked.","يسري على سجل الحساب بالكامل. تصبح تحويلات الأصل داخلية وتُعكس خصومات الفئات السابقة وتُحتسب الأرباح المعاد استثمارها دخلًا للميزانية. يبقى الرصيد مربوطًا.")
    } else {
        l("Applies to the full account history. Principal leaves the budget, original transfer categories apply again, and reinvested profit leaves budget income. Category links become inactive.","يسري على سجل الحساب بالكامل. يخرج الأصل من الميزانية وتسري فئات التحويل الأصلية مجددًا وتُستبعد الأرباح المعاد استثمارها من الدخل. تصبح روابط الفئات غير نشطة.")
    };
    Ok(
        json!({"title":title,"message":format!("{} · {} {} · {month}",message,l("Entries reviewed","المعاملات المراجعة"),history),
        "review":details,"fields":[],"params":{"accountId":id,"mode":p["mode"],"revision":revision,"today":on},
        "save":title,"cancel":l("Cancel","إلغاء")}),
    )
}
pub(super) fn change(b: &mut Budget, p: &Value) -> Result<(), String> {
    let preview = membership_form(b, p)?;
    if preview["params"]["revision"] != p["revision"] {
        return Err(STALE.into());
    }
    set(b, text(p, "accountId"), text(p, "mode") == "includeBudget")
}

/// Include dormant links so that re-enabling a CD never resurrects a deleted category.
pub(crate) fn category_usage(b: &Budget, id: &str) -> usize {
    b.extra
        .get(KEY)
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter(|t| {
            t["closed"].is_null()
                && (t["categoryId"] == id
                    || t["links"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .any(|link| link["id"] == id))
        })
        .count()
}

pub(crate) fn replace_category(
    b: &mut Budget,
    id: &str,
    replacement: Option<&str>,
) -> Result<(), String> {
    let mut rows = terms(b)?;
    for t in rows.iter_mut().filter(|t| t.pending()) {
        if t.category_id.as_deref() == Some(id) {
            t.category_id = replacement.map(str::to_owned);
        }
        let Some(index) = t.links.iter().position(|link| link.id == id) else {
            continue;
        };
        let old = t.links.remove(index);
        if let Some(dest) = replacement {
            if let Some(other) = t.links.iter_mut().find(|link| link.id == dest) {
                other.amount = other.amount.checked_add(old.amount).ok_or(LINK_ERROR)?;
            } else {
                t.links.insert(
                    index,
                    Link {
                        id: dest.into(),
                        amount: old.amount,
                    },
                );
            }
        }
        validate_links(t)?;
    }
    save(b, &rows);
    Ok(())
}
