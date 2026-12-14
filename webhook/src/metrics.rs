use std::sync::atomic::{AtomicU64, Ordering::Relaxed};

#[derive(Default)]
pub(super) struct Metrics {
    warnings: AtomicU64,
    blocks: AtomicU64,
    overrides: AtomicU64,
}

impl Metrics {
    pub(super) fn record(&self, warned: bool, blocked: bool, overridden: bool) {
        self.warnings.fetch_add(u64::from(warned), Relaxed);
        self.blocks.fetch_add(u64::from(blocked), Relaxed);
        self.overrides.fetch_add(u64::from(overridden), Relaxed);
    }

    pub(super) fn render(&self, age: Option<f64>) -> String {
        format!(
            concat!(
                "# HELP deletesense_admission_warnings_total Admission reviews with warnings.\n",
                "# TYPE deletesense_admission_warnings_total counter\n",
                "deletesense_admission_warnings_total {}\n",
                "# HELP deletesense_admission_blocks_total Deletions denied by DeleteSense.\n",
                "# TYPE deletesense_admission_blocks_total counter\n",
                "deletesense_admission_blocks_total {}\n",
                "# HELP deletesense_admission_overrides_total Deletions allowed by an audited override.\n",
                "# TYPE deletesense_admission_overrides_total counter\n",
                "deletesense_admission_overrides_total {}\n",
                "# HELP deletesense_graph_age_seconds Seconds since the graph snapshot was published.\n",
                "# TYPE deletesense_graph_age_seconds gauge\n",
                "deletesense_graph_age_seconds {}\n",
            ),
            self.warnings.load(Relaxed),
            self.blocks.load(Relaxed),
            self.overrides.load(Relaxed),
            age.unwrap_or(f64::NAN)
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn metrics_count_decisions_and_show_unavailable_snapshot_age() {
        let metrics = Metrics::default();
        metrics.record(true, true, false);
        metrics.record(true, false, true);
        metrics.record(false, false, false);
        let text = metrics.render(None);
        assert!(text.contains("deletesense_admission_warnings_total 2\n"));
        assert!(text.contains("deletesense_admission_blocks_total 1\n"));
        assert!(text.contains("deletesense_admission_overrides_total 1\n"));
        assert!(text.contains("deletesense_graph_age_seconds NaN\n"));
        assert!(
            metrics
                .render(Some(0.25))
                .contains("deletesense_graph_age_seconds 0.25\n")
        );
    }
}
