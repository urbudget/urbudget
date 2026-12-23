//! Bridge from authenticated opaque pages to the shared engine. Only a
//! verified suffix advances the budget and its writer checkpoint together.
use super::*;
use std::borrow::Cow;

/// What a device already has of a budget's stream, as the server's own pages would build it.
pub(super) struct Verified<'a> {
    pub(super) version: &'a str,
    pub(super) budget: Cow<'a, Budget>,
    pub(super) writers: Cow<'a, Writers>,
}
impl<'a> From<&'a Binding> for Verified<'a> {
    fn from(binding: &'a Binding) -> Self {
        Self { version: &binding.remote_version, budget: Cow::Borrowed(&binding.base), writers: Cow::Borrowed(&binding.writers.confirmed) }
    }
}
impl<'a> Verified<'a> {
    /// The stream of a shared budget has only what everyone in it may see.
    pub(super) fn shared(binding: &'a Binding, own: &OwnRecord) -> Self {
        Self {
            version: &binding.remote_version,
            budget: own.view.shared(&binding.base),
            writers: Cow::Owned(own.view.shared_writers(&binding.writers.confirmed)),
        }
    }
}
/// A budget as this person has it: in a shared one, with their own fields put back.
pub(super) struct Received {
    pub(super) budget: Budget,
    pub(super) writers: Writers,
    /// Set for a shared budget, and saved once the budget is.
    pub(super) own: Option<OwnRecord>,
}

pub(super) type Downloaded = std::collections::VecDeque<(Payload, Vec<u8>)>;

fn effects_page(
    key: &crypto::Key,
    account: &str,
    head: &Head,
    bytes: &[u8],
    cursor: u64,
) -> Result<Value> {
    let mut envelope = open_page(key, account, head, bytes)?;
    let parent = cursor
        .checked_sub(1)
        .ok_or("Invalid effect version")?
        .to_string();
    if envelope["format"] != 10
        || !head
            .payload
            .as_ref()
            .is_some_and(|p| p.context["parentVersion"] == parent)
    {
        return Err("Invalid effect page or parent.".into());
    }
    Ok(envelope["saves"].take())
}

/// A whole copy: the budget and who wrote what in it.
fn whole(key: &crypto::Key, account: &str, head: &Head, bytes: &[u8]) -> Result<(Budget, Writers)> {
    let (budget, state) = decrypt(key, account, head, bytes)?;
    Ok((budget, if state.is_null() { Writers::new() } else { serde_json::from_value(state).map_err(|e| e.to_string())? }))
}
/// The state after a page of saves.
fn installed(budget: Budget, saves: Value, writers: Writers) -> Result<(Budget, Writers)> {
    let next = Store::install_page(budget, saves, writers)?;
    crate::format::check_checkpoint(&next.0, 6)?;
    Ok(next)
}

impl Transport<'_> {
    // Hold no store lock during I/O. Keep a bounded set of ciphertexts to
    // reuse on a concurrent local write, structural effect or checkpoint.
    pub(super) async fn receive_register(
        &self,
        bootstrap: &Value,
        key: &crypto::Key,
        account: &str,
        head: &Head,
        db: &Database,
        library: &Library,
        entry: &budgets::Listing,
        desired: &RemoteIdentity,
        downloaded: &mut Downloaded,
    ) -> Result<bool> {
        let cursor = library_api::with_store(db, library, &entry.id, |store| {
            store.register_parent(
                desired,
                &head.version,
                head.access.as_ref().map(|a| a.personal),
            )
        })?;
        let Some(cursor) = cursor else {
            return Ok(false);
        };
        let secret = sharing::content(key, bootstrap, head)?;
        let upper = urbudget_core::sync_storage::decimal(&head.version)?;
        let lower = urbudget_core::sync_storage::decimal(cursor.version())?;
        let mut pages = Vec::new();
        let mut size = 0;
        for n in (lower + 1..=upper).rev() {
            let version = n.to_string();
            let pair = self
                .page(bootstrap, head, (n != upper).then_some(version.as_str()))
                .await?;
            size += pair.1.len();
            downloaded.push_back(pair);
            let (payload, bytes) = downloaded.back().unwrap();
            if payload.context["writer"] != "effects-1" || size > 8 * 1024 * 1024 {
                return Ok(false);
            }
            let page = Head {
                version,
                payload: Some(payload.clone()),
                ..head.clone()
            };
            match effects_page(&secret, account, &page, bytes, n) {
                Ok(saves) => pages.push(saves),
                // The full read says what is wrong with it.
                Err(_) if head.access.is_some() => return Ok(false),
                Err(error) => return Err(error),
            }
        }
        pages.reverse();
        let received = library_api::with_store(db, library, &entry.id, |store| {
            let committed = store.receive_register(&cursor, &head.version, pages)?;
            if committed {
                self.auth.cloud.live.editor_blocked(store.folder(), false);
            }
            Ok(committed)
        });
        match received {
            Err(_) if head.access.is_some() => Ok(false),
            received => received,
        }
    }

    // Read only the missing suffix. The authenticated installation and
    // current head are checked on every read, including during compaction.
    pub(super) async fn read_stream(
        &self,
        bootstrap: &Value,
        key: &crypto::Key,
        account: &str,
        head: &Head,
        base: Option<Verified<'_>>,
    ) -> Result<(Budget, Writers)> {
        self.read_downloaded(bootstrap, key, account, head, base, Downloaded::new()).await
    }

    async fn read_downloaded(
        &self,
        bootstrap: &Value,
        key: &crypto::Key,
        account: &str,
        head: &Head,
        base: Option<Verified<'_>>,
        mut downloaded: Downloaded,
    ) -> Result<(Budget, Writers)> {
        let secret=sharing::content(key,bootstrap,head)?;
        let key=&*secret;
        let broken = |error| sharing::restore::unreadable(head, error);
        let mut cursor = head.version.parse::<u64>().map_err(|e| e.to_string())?;
        if head.state == "trashed" {
            cursor = cursor.checked_sub(1).ok_or("Invalid trash version")?;
        }
        let mut pages = Vec::new();
        let (mut confirmed, mut writers) = loop {
            let version = cursor.to_string();
            if base.as_ref().is_some_and(|b| b.version == version) {
                break base.map(|b| (b.budget.into_owned(), b.writers.into_owned())).unwrap_or_default();
            }
            let at = (!pages.is_empty()).then_some(version.as_str());
            let (payload, bytes) = match downloaded.pop_front() {
                Some(pair) => pair,
                None => self.page(bootstrap, head, at).await?,
            };
            let effects = payload.context["writer"] == "effects-1";
            let delta = effects || payload.context["writer"] == "actions-1";
            let page = Head {
                version,
                payload: Some(payload),
                ..head.clone()
            };
            if !delta {
                break whole(key, account, &page, &bytes).map_err(broken)?;
            }
            if effects {
                pages.push((true, effects_page(key, account, &page, &bytes, cursor).map_err(broken)?));
                cursor -= 1;
                continue;
            }
            let mut envelope = open_page(key, account, &page, &bytes)?;
            if !matches!(envelope["format"].as_u64(), Some(6..=9))
                || !envelope["actions"].is_array()
            {
                return Err("UPDATE_REQUIRED: Unknown action page.".into());
            }
            if matches!(envelope["format"].as_u64(), Some(8 | 9))
                && page.payload.as_ref().unwrap().context["parentVersion"]
                    != cursor
                        .checked_sub(1)
                        .ok_or("Invalid action version")?
                        .to_string()
            {
                return Err("Invalid atomic page ancestry.".into());
            }
            pages.push((false,envelope["actions"].take()));
            cursor = cursor.checked_sub(1).ok_or("Broken action stream")?;
        };
        while let Some((effects,actions)) = pages.pop() {
            (confirmed, writers) = if effects {
                installed(confirmed, actions, writers).map_err(broken)?
            } else {
                let next = Store::execute_page(confirmed,actions,writers)?;
                crate::format::check_checkpoint(&next.0, 6)?;
                next
            };
        }
        Ok((confirmed, writers))
    }

    /// The latest state of a shared budget that opens, when its latest save doesn't: from the
    /// server's pages as far as they go, and from what this device has (`own`) where a whole
    /// copy nobody can open took their place.
    pub(super) async fn read_sound(
        &self,
        bootstrap: &Value,
        key: &crypto::Key,
        account: &str,
        head: &Head,
        mut own: Option<Verified<'_>>,
    ) -> Result<(Budget, Writers)> {
        let secret = sharing::content(key, bootstrap, head)?;
        let top = urbudget_core::sync_storage::decimal(&head.version)?;
        let mut pages = Vec::new();
        let mut cursor = top;
        let mut sound = loop {
            let version = cursor.to_string();
            if let Some(own) = own.take_if(|own| own.version == version) {
                break (own.budget.into_owned(), own.writers.into_owned());
            }
            let (payload, bytes) = self.page(bootstrap, head, (cursor != top).then_some(version.as_str())).await?;
            let delta = payload.context["writer"] == "effects-1";
            let page = Head { version, payload: Some(payload), ..head.clone() };
            if delta {
                match effects_page(&secret, account, &page, &bytes, cursor) {
                    Ok(saves) => pages.push(saves),
                    // Whatever came after was made from it.
                    Err(_) => pages.clear(),
                }
                cursor = cursor.checked_sub(1).ok_or("Broken action stream")?;
                continue;
            }
            match (whole(&secret, account, &page, &bytes), own.take()) {
                (Ok(state), _) => break state,
                // The server keeps nothing from before a whole copy.
                (Err(_), Some(own)) => {
                    pages.clear();
                    break (own.budget.into_owned(), own.writers.into_owned());
                }
                (Err(error), None) => return Err(sharing::restore::unreadable(head, error)),
            }
        };
        while let Some(saves) = pages.pop() {
            match installed(sound.0.clone(), saves, sound.1.clone()) {
                Ok(next) => sound = next,
                Err(_) => break,
            }
        }
        Ok(sound)
    }

    /// The budget as `head` has it, from what this copy has (`base` and its own record).
    pub(super) async fn receive(
        &self,
        bootstrap: &Value,
        key: &crypto::Key,
        account: &str,
        head: &Head,
        base: Option<&Binding>,
        own: OwnRecord,
        library: &Library,
        entry: &budgets::Listing,
        downloaded: Downloaded,
    ) -> Result<Received> {
        let from = base.map(|b| match head.access {
            Some(_) => Verified::shared(b, &own),
            None => b.into(),
        });
        let received = self.read_downloaded(bootstrap, key, account, head, from, downloaded).await;
        match &received {
            Ok(_) => forget_newer_cloud_copy(library, &entry.id)?,
            Err(e) if crate::format::is_update_required(e) => {
                library.lock().set_update_required(&entry.id, true)?
            }
            _ => {}
        }
        sharing::restore::note(self.auth.cloud, library, account, head, received.as_ref().err().map(String::as_str))?;
        let (budget, writers) = received?;
        let Some(access) = &head.access else {
            return Ok(Received { budget, writers, own: None });
        };
        let mut own = own;
        if access.personal > own.stamp {
            let uid = head.budget_uid.as_deref().ok_or("Missing resource UID")?;
            own = sharing::personal::pull(self, bootstrap, key, uid, own).await?;
        }
        own.view.learn(&budget);
        // Nobody else can put something in a field that is this person's alone.
        let shared = match own.view.shared(&budget) {
            std::borrow::Cow::Borrowed(_) => budget,
            std::borrow::Cow::Owned(filtered) => filtered,
        };
        let budget = urbudget_core::audience::join(shared, &own.known);
        let previous = base.map(|b| b.writers.confirmed.clone()).unwrap_or_default();
        let writers = own.view.join_writers(writers, &previous);
        Ok(Received { budget, writers, own: Some(own) })
    }
}
