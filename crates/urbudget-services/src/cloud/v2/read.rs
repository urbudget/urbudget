//! Bridge from authenticated opaque pages to the shared engine. Only a
//! verified suffix advances the budget and its writer checkpoint together.
use super::*;

impl Transport<'_> {
    // Read only the missing suffix. The authenticated installation and
    // current head are checked on every read, including during compaction.
    pub(super) async fn read_stream(
        &self,
        bootstrap: &Value,
        key: &crypto::Key,
        account: &str,
        head: &Head,
        base: Option<&Binding>,
    ) -> Result<(Budget, Writers)> {
        let secret=sharing::content(key,bootstrap,head)?;
        let key=&*secret;
        let mut cursor = head.version.parse::<u64>().map_err(|e| e.to_string())?;
        if head.state == "trashed" {
            cursor = cursor.checked_sub(1).ok_or("Invalid trash version")?;
        }
        let mut pages = Vec::new();
        let (mut confirmed, mut writers) = loop {
            let version = cursor.to_string();
            if let Some(verified) = base.filter(|b| b.remote_version == version) {
                if head.access.is_some() {
                    let view=urbudget_core::audience::View::default();
                    break (view.shared(&verified.base).into_owned(),view.shared_writers(&verified.writers.confirmed))
                }
                break (verified.base.clone(), verified.writers.confirmed.clone());
            }
            let at = (!pages.is_empty()).then_some(version.as_str());
            let (payload, bytes) = self.page(bootstrap, head, at).await?;
            let effects = payload.context["writer"] == "effects-1";
            let delta = effects || payload.context["writer"] == "actions-1";
            let page = Head {
                version,
                payload: Some(payload),
                ..head.clone()
            };
            if !delta {
                let (budget, state) = decrypt(key, account, &page, &bytes)?;
                let owners = if !state.is_null() {
                    serde_json::from_value(state).map_err(|e| e.to_string())?
                } else {
                    Writers::new()
                };
                break (budget, owners);
            }
            let mut envelope = open_page(key, account, &page, &bytes)?;
            if effects {
                if envelope["format"] != 10 || page.payload.as_ref().unwrap().context["parentVersion"]
                    != cursor.checked_sub(1).ok_or("Invalid effect version")?.to_string() {
                    return Err("Invalid effect page or parent.".into());
                }
                pages.push((true,envelope["saves"].take()));
                cursor -= 1;
                continue;
            }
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
                Store::install_page(confirmed,actions,writers)?
            } else {
                Store::execute_page(confirmed,actions,writers)?
            };
            crate::format::check_checkpoint(&confirmed, 6)?;
        }
        if head.access.is_some() {
            // Reattach only this account's confirmed personal data. Pending local
            // edits replay afterwards against that base, including local deletions.
            let view=urbudget_core::audience::View::default();
            if let std::borrow::Cow::Owned(filtered)=view.shared(&confirmed){confirmed=filtered}
            writers=view.shared_writers(&writers);
            if let Some(previous)=base{
                confirmed=urbudget_core::audience::join(confirmed,&view.personal(&previous.base));
                writers=view.join_writers(writers,&previous.writers.confirmed);
            }
        }
        Ok((confirmed, writers))
    }

    pub(super) async fn receive(
        &self,
        bootstrap: &Value,
        key: &crypto::Key,
        account: &str,
        head: &Head,
        base: Option<&Binding>,
        library: &Library,
        entry: &budgets::Listing,
    ) -> Result<(Budget, Writers)> {
        let received = self.read_stream(bootstrap, key, account, head, base).await
            .and_then(|(budget, writers)| {
                if head.access.is_some() && base.is_none() {
                    let uid = head.budget_uid.as_deref().ok_or("Missing resource")?;
                    Ok((sharing::reattach(library, account, key, uid, budget)?, writers))
                } else { Ok((budget, writers)) }
            });
        match &received {
            Ok(_) => forget_newer_cloud_copy(library, &entry.id)?,
            Err(e) if crate::format::is_update_required(e) => {
                library.lock().set_update_required(&entry.id, true)?
            }
            _ => {}
        }
        received
    }
}
