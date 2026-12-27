//! Windows can update package byte counters while the aggregate fraction stays
//! at zero. Keep an independent high-water mark per package, and only expose
//! a total once every package has reported its size.
use std::collections::BTreeMap;

#[derive(Clone, Copy, Default, Debug, PartialEq, serde::Serialize)]
pub struct Transfer {
    pub progress: Option<f64>,
    pub bytes: u64,
    pub total: Option<u64>,
}

pub struct Meter {
    count: usize,
    seen: BTreeMap<String, (u64, u64)>,
    last: Transfer,
}

impl Meter {
    pub fn new(count: usize) -> Self {
        Self {
            count,
            seen: BTreeMap::new(),
            last: Transfer::default(),
        }
    }

    pub fn update(
        &mut self,
        name: String,
        sent: u64,
        size: u64,
        package: f64,
        overall: f64,
    ) -> Option<Transfer> {
        let known = self.seen.entry(name).or_default();
        known.0 = known.0.max(sent);
        known.1 = known.1.max(size);
        let bytes = self.seen.values().fold(0u64, |n, p| n.saturating_add(p.0));
        let total = (self.seen.len() == self.count && self.seen.values().all(|p| p.1 > 0))
            .then(|| self.seen.values().try_fold(0u64, |n, p| n.checked_add(p.1)))
            .flatten()
            .filter(|n| *n > 0 && *n >= bytes);
        let mut fraction = self.last.progress.unwrap_or_default();
        if overall.is_finite() {
            fraction = fraction.max(overall);
        }
        if self.count == 1 && package.is_finite() {
            fraction = fraction.max(package);
        }
        if let Some(n) = total {
            fraction = fraction.max(bytes as f64 / n as f64);
        }
        let next = Transfer {
            progress: (fraction > 0.0).then_some(fraction.min(1.0)),
            bytes,
            total,
        };
        if next == self.last {
            return None;
        }
        self.last = next;
        Some(next)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn uses_bytes_when_store_totals_are_flat_and_ignores_repeats() {
        let mut m = Meter::new(1);
        assert!(m.update("app".into(), 0, 0, 0.0, 0.0).is_none());
        assert_eq!(
            m.update("app".into(), 25, 100, 0.0, f64::NAN)
                .unwrap()
                .progress,
            Some(0.25)
        );
        assert!(m.update("app".into(), 15, 100, 0.0, 0.0).is_none());
        assert_eq!(
            m.update("app".into(), 100, 100, 0.0, 0.0).unwrap().progress,
            Some(1.0)
        );
        assert!(m.update("app".into(), 100, 100, 1.0, 1.0).is_none());
    }

    #[test]
    fn one_package_finishing_does_not_finish_the_bundle() {
        let mut m = Meter::new(2);
        let first = m.update("optional".into(), 30, 30, 1.0, 0.0).unwrap();
        assert_eq!((first.progress, first.total), (None, None));
        let next = m.update("app".into(), 5, 70, 0.07, 0.0).unwrap();
        assert_eq!(
            (next.progress, next.bytes, next.total),
            (Some(0.35), 35, Some(100))
        );
        assert_eq!(
            m.update("app".into(), 5, 70, 0.1, 0.5).unwrap().progress,
            Some(0.5)
        );
        assert_eq!(m.update("app".into(), 6, 70, 0.1, 0.5).unwrap().bytes, 36);
    }

    #[test]
    fn single_package_fraction_can_move_without_a_total_size() {
        let mut m = Meter::new(1);
        let next = m.update("app".into(), 0, 0, 0.42, 0.0).unwrap();
        assert_eq!((next.progress, next.total), (Some(0.42), None));
        assert!(m
            .update("app".into(), 0, 0, f64::NAN, f64::INFINITY)
            .is_none());
    }
}
