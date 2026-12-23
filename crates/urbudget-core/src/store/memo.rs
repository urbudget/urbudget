//! The disposable delivery writer reuses the open register. It keeps
//! ownership, usage, row offsets and one touched row across a local save.
use super::*;
use crate::{
    ordered_edits::{effects::verified_usage, through},
    sync_storage::{self as sync, confirmed, Writers},
};

use sync::journal::history::visibility::trial::Stable;

pub(crate) struct Window {
    rows: register::Window,
    pub(crate) writers: Writers,
    pub(crate) shared: Option<Stable>,
    pub(crate) usage: Usage,
    pub(crate) original: Option<(Budget, Patch)>,
}
impl Window {
    pub(super) fn take(
        slot: &mut Option<Box<Self>>,
        tx: &Connection,
        b: &Budget,
        revision: i64,
    ) -> Result<Option<Box<Self>>> {
        if !confirmed::active(tx)?
            || !confirmed::writer::authorized(tx)?
            || sync::has_local_work(tx)?
        {
            return Ok(None);
        }
        if let Some(w) = slot.take() {
            if w.original.is_none()
                && w.proof().head.revision == revision
                && w.proof().current(tx)?
            {
                return Ok(Some(w));
            }
        }
        let (binding, proof) = confirmed::read(tx)?;
        if proof.head.revision != revision || binding.base != *b || binding.writers.gap.is_some() {
            return Ok(None);
        }
        Ok(Some(Box::new(Self {
            rows: register::Window::new(proof, b),
            writers: binding.writers.confirmed,
            shared: Stable::check(tx, b)?,
            usage: verified_usage(b)?,
            original: None,
        })))
    }
    pub(super) fn capture(
        &mut self,
        tx: &Connection,
        b: &Budget,
        patch: &Patch,
        revision: i64,
    ) -> Result<bool> {
        if self.proof().head.revision.checked_add(1) != Some(revision) {
            return Ok(false);
        }
        let queue = through(tx, revision)?;
        let [action] = queue.as_slice() else {
            return Ok(false);
        };
        let Some(row) = crate::ordered_edits::effects::posting::target(patch) else {
            return Ok(false);
        };
        let Some(index) = self.rows.index(b, &row.id) else {
            return Ok(false);
        };
        let before = crate::ordered_edits::effects::posting::project(b, index);
        if crate::ordered_edits::effects::posting::classify(
            &before,
            patch,
            action,
            &self.writers,
            self.shared.is_some(),
        )?
        .is_none()
        {
            return Ok(false);
        }
        self.original = Some((before, patch.clone()));
        self.refresh(tx, self.proof().head.clone())?;
        Ok(true)
    }
    pub(crate) fn proof(&self) -> &confirmed::Proof {
        &self.rows.proof
    }
    pub(crate) fn install(&mut self, proof: confirmed::Proof) {
        self.rows.proof = proof;
    }
    pub(crate) fn refresh(&mut self, c: &Connection, h: confirmed::Head) -> Result<()> {
        self.rows.proof = confirmed::Proof::capture(c, h)?;
        Ok(())
    }
}

pub(crate) fn file_identity(path: &Path) -> Option<(u64, u64)> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        let m = std::fs::metadata(path).ok()?;
        Some((m.dev(), m.ino()))
    }
    #[cfg(not(unix))]
    {
        let _ = path;
        None
    }
}
