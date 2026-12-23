//! The local execution carries a reference to the verified audience, never
//! personal values, envelopes or keys. A reference alone cannot authorize a send.
use super::*;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Permission {
    pub uid: String,
    pub grant: String,
    pub role: String,
    pub write_revision: u64,
    pub epoch: u64,
    pub roster: u64,
    pub personal: u64,
    pub owner_key_id: String,
    pub member_key_id: String,
}

impl Permission {
    pub(crate) fn resource(&self) -> Value {
        serde_json::json!({"uid":self.uid,"grant":self.grant,"epoch":self.epoch,
            "writeRevision":self.write_revision,"roster":self.roster})
    }
    fn writable(&self) -> bool {
        matches!(self.role.as_str(), "owner" | "editor")
            && !self.uid.is_empty()
            && !self.grant.is_empty()
            && self.epoch > 0
            && self.roster > 0
            && !self.owner_key_id.is_empty()
            && !self.member_key_id.is_empty()
            && (self.role == "owner") == (self.owner_key_id == self.member_key_id)
    }
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Scope {
    permission: Permission,
    personal: [u8; 32],
}

pub(super) fn matches(
    scope: Option<&Scope>,
    id: &RemoteIdentity,
    manifest: &Value,
    context: &Value,
) -> bool {
    match scope {
        None => {
            manifest.get("resource").is_none()
                && context["accountId"] == id.account_id
                && context["budgetId"] == id.budget_id
                && context["keyGeneration"] == id.key_generation
        }
        Some(scope) => {
            let p = &scope.permission;
            p.writable()
                && manifest["resource"] == p.resource()
                && context["accountId"] == "resource"
                && context["budgetId"] == p.uid
                && context["keyGeneration"] == p.epoch.to_string()
        }
    }
}

#[cfg(any(test, feature = "history-qa"))]
pub(crate) mod trial {
    use super::*;
    use crate::audience::{self, View};
    use crate::test_support::sync_metrics::span;

    // Only the service can supply a fresh, authenticated binding. In core
    // tests an independent fixture models that service boundary. Never
    // reconstruct the authorization from the prepared operation on restart.
    #[derive(Clone)]
    pub struct Authority {
        pub identity: RemoteIdentity,
        pub version: String,
        pub observed: Permission,
        pub verified: Option<Permission>,
        pub rotating: bool,
        pub paused: bool,
    }

    impl Authority {
        fn check(&self, c: &Connection, head: &Head) -> Result<()> {
            let p = &self.observed;
            require(
                !self.rotating
                    && !self.paused
                    && p.writable()
                    && self.verified.as_ref() == Some(p)
                    && self.identity == head.identity
                    && self.version == head.version,
            )?;
            let path = std::path::Path::new(c.path().ok_or(BROKEN)?);
            check_access(c, path.parent().ok_or(BROKEN)?)?;
            let (account, grant, revision, role) = crate::store::access_stamp(c)?.ok_or(BROKEN)?;
            require(
                self.identity.account_id == account
                    && grant == p.grant
                    && role == p.role
                    && u64::try_from(revision).ok() == Some(p.write_revision)
                    && own_stamp(c)? == p.personal,
            )
        }
    }

    fn fingerprint(own: &OwnRecord) -> Result<[u8; 32]> {
        let mut h = Sha256::new();
        serde_json::to_writer(&mut h, &(own.stamp, &own.view.learned, &own.known)).map_err(err)?;
        Ok(h.finalize().into())
    }

    pub(crate) struct Stable {
        pub view: View,
        digest: [u8; 32],
    }

    impl Stable {
        pub(crate) fn check(c: &Connection, b: &Budget) -> Result<Option<Self>> {
            let Some((_, _, _, role)) = crate::store::access_stamp(c)? else {
                return Ok(None);
            };
            if !matches!(role.as_str(), "owner" | "editor") || !has_personal(c)? {
                return Ok(None);
            }
            let own = Store::stored_own_record(c)?;
            let _time = span("posting_personal_baseline");
            // A stamp cannot prove that a local private edit was sent.
            // Require exact coverage, including learned fields and orphans.
            if own.view.personal(b) != own.known
                || audience::settle(&own.view, &own.known, b, b) != own.known
            {
                return Ok(None);
            }
            let visible = own.view.shared(b);
            let mut learned = own.view.clone();
            learned.learn_shared(&visible, &own.known);
            if learned != own.view || audience::join(visible.into_owned(), &own.known) != *b {
                return Ok(None);
            }
            Ok(Some(Self {
                digest: fingerprint(&own)?,
                view: own.view,
            }))
        }
    }

    fn has_personal(c: &Connection) -> Result<bool> {
        c.query_row(
            "SELECT EXISTS(SELECT 1 FROM own_record WHERE id=1)",
            [],
            |r| r.get(0),
        )
        .map_err(err)
    }

    pub(in crate::sync_storage::journal::history) fn full(
        c: &Connection,
        head: &Head,
        authority: Option<&Authority>,
        base: &Budget,
        publication: &Publication<'_>,
    ) -> Result<Option<Scope>> {
        let Some(a) = authority else {
            return bind(c, head, None, None);
        };
        a.check(c, head)?;
        require(has_personal(c)?)?;
        let own = Store::stored_own_record(c)?;
        let (visible, public_writers) = publication.wire();
        require(
            own.view.shared(publication.budget()).as_ref() == visible
                && own.view.shared_writers(publication.writers()) == *public_writers
                && audience::settle(&own.view, &own.known, base, publication.budget()) == own.known,
        )?;
        Ok(Some(Scope {
            permission: a.observed.clone(),
            personal: fingerprint(&own)?,
        }))
    }

    pub(in crate::sync_storage::journal::history) fn bind(
        c: &Connection,
        head: &Head,
        authority: Option<&Authority>,
        stable: Option<&Stable>,
    ) -> Result<Option<Scope>> {
        match (authority, stable) {
            (None, None) => {
                require(crate::store::access_stamp(c)?.is_none() && !has_personal(c)?)?;
                Ok(None)
            }
            (Some(a), Some(stable)) => {
                a.check(c, head)?;
                Ok(Some(Scope {
                    permission: a.observed.clone(),
                    personal: stable.digest,
                }))
            }
            _ => Err(BROKEN.into()),
        }
    }

    pub(in crate::sync_storage::journal::history) fn recheck(
        c: &Connection,
        journal: &History,
        authority: Option<&Authority>,
        warm: bool,
    ) -> Result<()> {
        match (&journal.scope, authority) {
            (Some(scope), Some(a)) => {
                a.check(c, &journal.parent)?;
                require(scope.permission == a.observed && has_personal(c)?)?;
                if !warm {
                    require(fingerprint(&Store::stored_own_record(c)?)? == scope.personal)?;
                }
                Ok(())
            }
            (None, None) => require(crate::store::access_stamp(c)?.is_none() && !has_personal(c)?),
            _ => Err(BROKEN.into()),
        }
    }
}
