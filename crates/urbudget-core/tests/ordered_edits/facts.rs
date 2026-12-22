//! Reference model for the six release-review scenarios. This module belongs
//! to an integration test only. No app schema or production writer depends on it.
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::collections::{BTreeMap, BTreeSet};
use urbudget_core::domain::{self, Budget};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Leg {
    pub account: String,
    // Created once by the editor. Moving away and back MUST change this token.
    pub generation: String,
    pub manual: Option<bool>,
}

pub fn leg(account: &str, generation: &str) -> Leg {
    Leg {
        account: account.into(),
        generation: generation.into(),
        manual: None,
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum Purpose {
    Category(String),
    Transfer(Leg),
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Line {
    pub id: String,
    pub cents: i64,
    pub purpose: Purpose,
}

pub fn expense(id: &str, cents: i64, category: &str) -> Line {
    Line {
        id: id.into(),
        cents,
        purpose: Purpose::Category(category.into()),
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Post {
    pub source: Leg,
    pub memo: String,
    pub lines: Vec<Line>,
}

impl Post {
    pub fn total(&self) -> i64 {
        self.lines.iter().map(|l| l.cents).sum()
    }
    fn line(&mut self, id: &str) -> &mut Line {
        self.lines
            .iter_mut()
            .find(|l| l.id == id)
            .expect("fixture targets a surviving line")
    }
}

// The fixture uses exact amounts and one date. Keys stand for canonical,
// account-scoped bank identities after provider-specific alias resolution.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Claim {
    pub generation: String,
    pub account: String,
    pub cents: i64,
}

#[derive(Default, Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Facts {
    pub posts: BTreeMap<String, Post>,
    pub owners: BTreeMap<String, Claim>,
    // Simple monthly targets in the proof. Category -> effective month -> cents.
    pub targets: BTreeMap<String, BTreeMap<String, i64>>,
}

// No "save transaction", "replace budget", displayed status or computed total.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum Edit {
    Create(String, Post),
    Memo {
        post: String,
        seen: String,
        value: String,
    },
    Amount(String, String, i64),
    Classify(String, String, String),
    Append(String, Line),
    Move {
        post: String,
        split: Option<String>,
        account: String,
        generation: String,
    },
    Clear {
        generation: String,
        value: bool,
    },
    Assign(String, Claim),
    Target {
        category: String,
        from: String,
        amount: Option<i64>,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum Displaced {
    Memo(String, String),
    Claim(String, Claim),
    ExpiredClear(String, bool),
}

fn eligible(posts: &BTreeMap<String, Post>, claim: &Claim) -> bool {
    let matches = |leg: &Leg, cents: i64| {
        leg.generation == claim.generation && leg.account == claim.account && cents == claim.cents
    };
    posts.values().any(|p| {
        matches(&p.source, p.total())
            || p.lines
                .iter()
                .any(|l| matches!(&l.purpose, Purpose::Transfer(to) if matches(to, -l.cents)))
    })
}

impl Facts {
    pub fn cleared(&self, side: &Leg) -> bool {
        side.manual.unwrap_or_else(|| {
            self.owners
                .values()
                .any(|c| c.generation == side.generation)
        })
    }

    // One atomic authored edit can contain several operations. Establish the
    // final postings before assigning evidence. Never remove another owner's
    // valid claim to make room for an ineligible candidate.
    pub fn apply(&mut self, edits: &[Edit]) -> Vec<Displaced> {
        use Edit::*;
        let mut displaced = vec![];
        for edit in edits {
            match edit {
                Target {
                    category,
                    from,
                    amount,
                } => {
                    if let Some(n) = amount {
                        self.targets
                            .entry(category.clone())
                            .or_default()
                            .insert(from.clone(), *n);
                    } else if let Some(changes) = self.targets.get_mut(category) {
                        changes.remove(from);
                        if changes.is_empty() {
                            self.targets.remove(category);
                        }
                    }
                }
                Create(id, p) => assert!(self.posts.insert(id.clone(), p.clone()).is_none()),
                Memo { post, seen, value } => {
                    let old = &mut self.posts.get_mut(post).unwrap().memo;
                    if old != seen && old != value {
                        displaced.push(Displaced::Memo(post.clone(), old.clone()));
                    }
                    old.clone_from(value);
                }
                Amount(id, line, amount) => {
                    self.posts.get_mut(id).unwrap().line(line).cents = *amount
                }
                Classify(id, line, cat) => {
                    let Purpose::Category(old) =
                        &mut self.posts.get_mut(id).unwrap().line(line).purpose
                    else {
                        panic!("fixture classifies an expense")
                    };
                    old.clone_from(cat);
                }
                Append(id, l) => self.posts.get_mut(id).unwrap().lines.push(l.clone()),
                Move {
                    post,
                    split,
                    account,
                    generation,
                } => {
                    let p = self.posts.get_mut(post).unwrap();
                    let side = match split {
                        None => &mut p.source,
                        Some(id) => match &mut p.line(id).purpose {
                            Purpose::Transfer(to) => to,
                            _ => panic!("fixture moves a transfer destination"),
                        },
                    };
                    *side = leg(account, generation);
                }
                Clear { .. } | Assign(..) => {}
            }
        }
        self.owners.retain(|key, claim| {
            if eligible(&self.posts, claim) {
                return true;
            }
            displaced.push(Displaced::Claim(key.clone(), claim.clone()));
            false
        });
        for edit in edits {
            match edit {
                Clear { generation, value } => {
                    let mut applied = false;
                    for p in self.posts.values_mut() {
                        for side in std::iter::once(&mut p.source).chain(
                            p.lines.iter_mut().filter_map(|l| match &mut l.purpose {
                                Purpose::Transfer(to) => Some(to),
                                _ => None,
                            }),
                        ) {
                            if &side.generation == generation {
                                side.manual = Some(*value);
                                applied = true;
                            }
                        }
                    }
                    if !applied {
                        displaced.push(Displaced::ExpiredClear(generation.clone(), *value));
                    }
                }
                Assign(key, claim) => {
                    if !eligible(&self.posts, claim) {
                        displaced.push(Displaced::Claim(key.clone(), claim.clone()));
                    } else if let Some(old) = self.owners.insert(key.clone(), claim.clone()) {
                        if old != *claim {
                            displaced.push(Displaced::Claim(key.clone(), old));
                        }
                    }
                }
                _ => {}
            }
        }
        displaced
    }

    pub fn project(&self) -> Budget {
        let mut generations = BTreeSet::new();
        let status = |side: &Leg| {
            if self.cleared(side) {
                "cleared"
            } else {
                "uncleared"
            }
        };
        let mut transactions = vec![];
        for (id, p) in &self.posts {
            assert!(generations.insert(&p.source.generation));
            let mut ids = BTreeSet::new();
            let mut splits = vec![];
            for l in &p.lines {
                assert!(!l.id.is_empty() && ids.insert(&l.id));
                let mut s = json!({"legId":l.id,"amount":l.cents});
                match &l.purpose {
                    Purpose::Category(c) => s["categoryId"] = json!(c),
                    Purpose::Transfer(to) => {
                        assert!(generations.insert(&to.generation));
                        s["transferAccountId"] = json!(to.account);
                        s["transferStatus"] = json!(status(to));
                    }
                }
                splits.push(s);
            }
            transactions.push(json!({"id":id,"date":"2026-10-10","payee":"Shop","memo":p.memo,
                "accountId":p.source.account,"amount":p.total(),"status":status(&p.source),"splits":splits}));
        }
        assert!(self.owners.values().all(|c| eligible(&self.posts, c)));
        let mut b: Budget = serde_json::from_value(json!({
            "schemaVersion":4,"currency":"USD","name":"Proof",
            "accounts":(["checking","savings","house"].map(|id| json!({
                "id":id,"name":id,"kind":"cash","openingBalance":500000,"archived":false
            }))),
            "categories":(["food","dining","coffee"].map(|id| json!({
                "id":id,"name":id,"group":"Everyday","target":100
            }))),
            "transactions":transactions,"assignments":[]
        }))
        .unwrap();
        for (id, months) in &self.targets {
            let c = b.categories.iter_mut().find(|c| c.id == *id).unwrap();
            let changes = months
                .iter()
                .map(|(month, n)| json!({"from":month,"target":n}))
                .collect();
            c.extra.insert(
                urbudget_core::target_changes::KEY.into(),
                serde_json::Value::Array(changes),
            );
        }
        domain::validate(&b).unwrap();
        b
    }
}
