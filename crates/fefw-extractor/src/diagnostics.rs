//! Structured diagnostics for recoverable and fatal extraction field issues.

use std::collections::BTreeMap;
use std::fmt::Debug;

use tracing::{debug, error, info, trace, warn};

const SAMPLE_LIMIT: usize = 12;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Severity {
    Trace,
    Debug,
    Warn,
    Error,
}

impl Severity {
    const fn as_str(self) -> &'static str {
        match self {
            Self::Trace => "trace",
            Self::Debug => "debug",
            Self::Warn => "warn",
            Self::Error => "error",
        }
    }
}

#[derive(Debug, Clone)]
struct DiagnosticSample {
    severity: Severity,
    stage: &'static str,
    reason: &'static str,
    action: &'static str,
    occurrences: u64,
    detail: String,
}

#[derive(Debug, Default)]
pub(crate) struct ExtractionReport {
    counts: BTreeMap<(Severity, &'static str, &'static str), u64>,
    samples: BTreeMap<(Severity, &'static str, &'static str), Vec<DiagnosticSample>>,
    ignored: u64,
    failed: u64,
    fallback: u64,
    fatal_reported: bool,
}

impl ExtractionReport {
    pub(crate) fn ignored(
        &mut self,
        stage: &'static str,
        reason: &'static str,
        action: &'static str,
        detail: impl Into<String>,
    ) {
        self.ignored += 1;
        self.record(Severity::Debug, stage, reason, action, 1, detail.into());
    }

    pub(crate) fn ignored_verbose(
        &mut self,
        stage: &'static str,
        reason: &'static str,
        action: &'static str,
        detail: impl Into<String>,
    ) {
        self.ignored += 1;
        self.record(Severity::Trace, stage, reason, action, 1, detail.into());
    }

    pub(crate) fn ignored_verbose_many(
        &mut self,
        stage: &'static str,
        reason: &'static str,
        action: &'static str,
        occurrences: u64,
        detail: impl Into<String>,
    ) {
        if occurrences == 0 {
            return;
        }
        self.ignored += occurrences;
        self.record(
            Severity::Trace,
            stage,
            reason,
            action,
            occurrences,
            detail.into(),
        );
    }

    pub(crate) fn ignored_many(
        &mut self,
        stage: &'static str,
        reason: &'static str,
        action: &'static str,
        occurrences: u64,
        detail: impl Into<String>,
    ) {
        if occurrences == 0 {
            return;
        }
        self.ignored += occurrences;
        self.record(
            Severity::Debug,
            stage,
            reason,
            action,
            occurrences,
            detail.into(),
        );
    }

    pub(crate) fn failed(
        &mut self,
        stage: &'static str,
        reason: &'static str,
        action: &'static str,
        detail: impl Into<String>,
    ) {
        self.failed += 1;
        self.record(Severity::Warn, stage, reason, action, 1, detail.into());
    }

    pub(crate) fn failed_many(
        &mut self,
        stage: &'static str,
        reason: &'static str,
        action: &'static str,
        occurrences: u64,
        detail: impl Into<String>,
    ) {
        if occurrences == 0 {
            return;
        }
        self.failed += occurrences;
        self.record(
            Severity::Warn,
            stage,
            reason,
            action,
            occurrences,
            detail.into(),
        );
    }

    pub(crate) fn fallback(
        &mut self,
        stage: &'static str,
        reason: &'static str,
        action: &'static str,
        detail: impl Into<String>,
    ) {
        self.fallback += 1;
        self.record(Severity::Debug, stage, reason, action, 1, detail.into());
    }

    pub(crate) fn fatal(
        &mut self,
        stage: &'static str,
        reason: &'static str,
        action: &'static str,
        detail: impl Into<String>,
    ) {
        self.failed += 1;
        self.fatal_reported = true;
        self.record(Severity::Error, stage, reason, action, 1, detail.into());
    }

    pub(crate) fn has_fatal(&self) -> bool {
        self.fatal_reported
    }

    pub(crate) fn log_summary(&self) {
        info!(
            ignored = self.ignored,
            failed = self.failed,
            fallback = self.fallback,
            "extraction diagnostics summary"
        );
        if self.failed > 0 || self.fallback > 0 {
            if self.fatal_reported {
                warn!(
                    ignored = self.ignored,
                    failed = self.failed,
                    fallback = self.fallback,
                    "extraction aborted with fatal diagnostics; inspect diagnostic counts and examples"
                );
            } else {
                warn!(
                    ignored = self.ignored,
                    failed = self.failed,
                    fallback = self.fallback,
                    "extraction completed with degraded fields; inspect diagnostic counts and examples"
                );
            }
        }

        for ((severity, stage, reason), count) in &self.counts {
            info!(
                level = severity.as_str(),
                stage, reason, count, "extraction diagnostic count"
            );
        }
        for samples in self.samples.values() {
            for sample in samples {
                info!(
                    level = sample.severity.as_str(),
                    stage = sample.stage,
                    reason = sample.reason,
                    action = sample.action,
                    occurrences = sample.occurrences,
                    detail = %sample.detail,
                    "extraction diagnostic example"
                );
            }
        }
    }

    #[cfg(test)]
    pub(crate) fn ignored_count(&self) -> u64 {
        self.ignored
    }

    #[cfg(test)]
    pub(crate) fn failed_count(&self) -> u64 {
        self.failed
    }

    #[cfg(test)]
    pub(crate) fn fallback_count(&self) -> u64 {
        self.fallback
    }

    #[cfg(test)]
    pub(crate) fn count_for(&self, stage: &'static str, reason: &'static str) -> u64 {
        self.counts
            .iter()
            .filter(|((_, entry_stage, entry_reason), _)| {
                *entry_stage == stage && *entry_reason == reason
            })
            .map(|(_, count)| *count)
            .sum()
    }

    fn record(
        &mut self,
        severity: Severity,
        stage: &'static str,
        reason: &'static str,
        action: &'static str,
        occurrences: u64,
        detail: String,
    ) {
        *self.counts.entry((severity, stage, reason)).or_default() += occurrences;
        match severity {
            Severity::Trace => trace!(
                stage,
                reason,
                action,
                occurrences,
                detail = %detail,
                "extraction diagnostic"
            ),
            Severity::Debug => debug!(
                stage,
                reason,
                action,
                occurrences,
                detail = %detail,
                "extraction diagnostic"
            ),
            Severity::Warn => warn!(
                stage,
                reason,
                action,
                occurrences,
                detail = %detail,
                "extraction field failed"
            ),
            Severity::Error => error!(
                stage,
                reason,
                action,
                occurrences,
                detail = %detail,
                "extraction field failed"
            ),
        }

        let key = (severity, stage, reason);
        let samples = self.samples.entry(key).or_default();
        if samples.len() < SAMPLE_LIMIT {
            samples.push(DiagnosticSample {
                severity,
                stage,
                reason,
                action,
                occurrences,
                detail,
            });
        }
    }
}

pub(crate) fn preview(value: &str) -> String {
    const MAX_CHARS: usize = 96;
    let Some((cut, _)) = value.char_indices().nth(MAX_CHARS) else {
        return value.to_string();
    };
    format!("{}…", &value[..cut])
}

pub(crate) fn sample_debug<T: Debug>(values: &[T]) -> String {
    format!("{:?}", values.iter().take(4).collect::<Vec<_>>())
}

pub(crate) fn is_safe_path_component(value: &str) -> bool {
    !value.is_empty()
        && !value.eq_ignore_ascii_case("common")
        && !value.contains('/')
        && !value.contains('\\')
        && matches!(
            std::path::Path::new(value).components().next(),
            Some(std::path::Component::Normal(_))
        )
        && std::path::Path::new(value).components().count() == 1
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_report_tracks_counts_and_examples() {
        let mut report = ExtractionReport::default();
        report.ignored("stage", "ignored", "skipped", "first");
        report.ignored_many("stage", "bulk", "skipped", 3, "three entries");
        report.failed("stage", "failed", "skipped", "bad field");
        report.fallback("stage", "fallback", "used default", "default value");
        assert!(!report.has_fatal());
        report.fatal("stage", "fatal", "aborted", "fatal error");

        assert_eq!(report.ignored_count(), 4);
        assert_eq!(report.failed_count(), 2);
        assert_eq!(report.fallback_count(), 1);
        assert_eq!(report.count_for("stage", "ignored"), 1);
        assert_eq!(report.count_for("stage", "bulk"), 3);
        assert_eq!(report.count_for("stage", "fatal"), 1);
        assert!(report.has_fatal());
        assert_eq!(report.samples.len(), 5);
        assert_eq!(report.samples.values().map(Vec::len).sum::<usize>(), 5);
    }

    #[test]
    fn test_report_keeps_examples_for_every_reason() {
        let mut report = ExtractionReport::default();
        for index in 0..(SAMPLE_LIMIT * 2) {
            report.ignored("stage", "high_volume", "skipped", format!("entry {index}"));
        }
        report.failed("stage", "later_failure", "skipped", "later field");

        assert_eq!(
            report.samples[&(Severity::Debug, "stage", "high_volume")].len(),
            SAMPLE_LIMIT
        );
        assert_eq!(
            report.samples[&(Severity::Warn, "stage", "later_failure")].len(),
            1
        );
    }

    #[test]
    fn test_preview_preserves_utf8_boundaries() {
        let value = "あ".repeat(100);
        assert!(preview(&value).ends_with('…'));
        assert!(preview("short").eq("short"));
    }

    #[test]
    fn test_safe_path_component_rejects_traversal() {
        assert!(is_safe_path_component("zh-TW"));
        assert!(!is_safe_path_component(""));
        assert!(!is_safe_path_component("common"));
        assert!(!is_safe_path_component("COMMON"));
        assert!(!is_safe_path_component("."));
        assert!(!is_safe_path_component(".."));
        assert!(!is_safe_path_component("../escaped"));
        assert!(!is_safe_path_component("nested/pack"));
    }
}
