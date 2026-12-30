// Classify the command before the router takes its input. Never clone its parameters,
// result, error or an ID into a report. A reviewed, unchanged or replayed edit isn't a save.
use super::*;
pub(crate) struct Observation {
    generation: i64,
    start: Instant,
    op: &'static str,
    feature: Option<&'static str>,
    selections: [u8; 3],
}
impl Reporting {
    pub(crate) fn observe(&self, method: &str, p: &Value) -> Option<Observation> {
        let generation = self.generation();
        if generation == 0 {
            return None;
        }
        let (op, feature) = match method {
            "create_budget"
                if p["restoreCopy"] != true
                    && p["budget"]["sample"].is_null()
                    && p["localOnly"] != true =>
            {
                ("created", Some("budget"))
            }
            "edit_budget" => (
                "save",
                p["steps"]
                    .as_array()?
                    .iter()
                    .find_map(|step| match step["method"].as_str()? {
                        "saveTransaction" => Some("manual"),
                        "smsBatchApply" => Some("sms"),
                        "bankApply" => Some("file"),
                        "investmentImport" => Some("investment"),
                        "savings" => Some("savings"),
                        "termDeposit" => Some("deposit"),
                        _ => None,
                    }),
            ),
            "assistant_apply_commit" => ("save", Some("assistantApplied")),
            "simplefin_import" => ("save", Some("simplefin")),
            "ibkr_import" => ("save", Some("investment")),
            "simplefin_connect" => ("import", Some("connect")),
            "simplefin_sync" => ("import", Some("fetch")),
            "simplefin_preview" => ("import", Some("review")),
            "library_recover" => ("recovery", Some("recovered")),
            "sync_now" => ("sync", None),
            "sync_membership" | "sync_household" => (
                "sharing",
                Some(match p["action"].as_str()? {
                    "invite" => "invited",
                    "accept" => "joined",
                    _ => return None,
                }),
            ),
            "budget_plan" => ("read", None),
            "query_budget" => match p["method"].as_str()? {
                // Background calculations can measure latency, never feature use.
                "reports" | "autoAssignPreview" | "underfundedPreview" => ("read", None),
                "guideExplain" => ("read", Some("explained")),
                _ => return None,
            },
            _ => return None,
        };
        let selections = match feature {
            Some("simplefin") => reviewed(&p["choices"]),
            Some("file") => p["steps"]
                .as_array()?
                .iter()
                .find(|s| s["method"] == "bankApply")
                .map_or([0; 3], |s| reviewed(&s["params"]["choices"])),
            _ => [0; 3],
        };
        Some(Observation {
            selections,
            generation,
            start: Instant::now(),
            op,
            feature,
        })
    }
    pub(crate) fn complete(&self, o: Observation, result: &Result<Value>) {
        let add = |name| self.sample(o.generation, name);
        let Ok(reply) = result else {
            match o.op {
                "save" => add("saveFailed"),
                "sync" => add("syncFailed"),
                "sharing" => add("sharingFailed"),
                "recovery" => add("recoveryFailed"),
                "import" => add("importFailed"),
                _ => {}
            }
            return;
        };
        let ms = o.start.elapsed().as_millis();
        match o.op {
            "sync" => add(match reply["state"].as_str() {
                Some("ok") => "syncOk",
                Some("waiting") => "syncWaiting",
                Some("offline") => "syncOffline",
                Some("locked") => "syncLocked",
                Some("attention") => "syncAttention",
                Some("error") => "syncFailed",
                _ => return,
            }),
            "save" => {
                if reply["replayed"] == true
                    || !reply["review"].is_null()
                    || !matches!(
                        reply["editResult"]["kind"].as_str(),
                        Some("patch" | "snapshot")
                    )
                {
                    return;
                }
                add(if ms < 100 {
                    "saveFast"
                } else if ms < 500 {
                    "saveMedium"
                } else {
                    "saveSlow"
                });
            }
            "read" => add(if ms < 100 {
                "readFast"
            } else if ms < 500 {
                "readMedium"
            } else {
                "readSlow"
            }),
            _ => {}
        }
        for (key, n) in [
            "suggestionAccepted",
            "suggestionChanged",
            "suggestionRejected",
        ]
        .into_iter()
        .zip(o.selections)
        {
            if n > 0 {
                self.sample_many(o.generation, key, n);
            }
        }
        if let Some(feature) = o.feature {
            add(feature)
        }
    }
}

// Only explicit decisions on new rows. Automatic history and rules are not
// evidence of acceptance. Never copy the category pair outside the request.
pub(super) fn reviewed(choices: &Value) -> [u8; 3] {
    let mut counters = [0u8; 3];
    for choice in choices.as_array().into_iter().flatten() {
        let row = &choice["row"];
        let selected = &row["reviewedFiling"];
        let suggestion = &row["filing"]["suggestion"];
        if choice["action"] != "new"
            || selected["source"] != "manual"
            || !suggestion["categoryId"].is_string()
        {
            continue;
        }
        let index = if selected["categoryId"].is_null() {
            2
        } else if selected["categoryId"] == suggestion["categoryId"]
            && selected["subcategoryId"] == suggestion["subcategoryId"]
        {
            0
        } else {
            1
        };
        counters[index] = counters[index].saturating_add(1);
    }
    counters
}
