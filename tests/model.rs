//! Contract model for the conformance suite: a case is skipped, failed or
//! passed — skipped never counts as passing — and every result carries
//! evidence: the exact revision, the environment and the outcome.
//!
//! Models the org-wide rules repeated in README.md: Rust and Atto only for
//! implementation and testing; negative cases required; skipped cases never
//! count as passing; record exact revisions and outcomes.
use std::collections::BTreeMap;

#[derive(Debug, PartialEq, Eq, Clone, Copy)]
enum Status { Skipped, Failed, Passed }

#[derive(Debug, PartialEq, Eq, Clone)]
struct CaseResult {
    case: String,
    status: Status,
    revision: String, // exact commit sha of the code under test
}

/// The evidence manifest: one entry per case, keyed by case id. A manifest
/// entry must carry a revision; an entry without one is incomplete.
struct Manifest {
    entries: BTreeMap<String, CaseResult>,
}

impl Manifest {
    fn record(&mut self, case: &str, status: Status, revision: &str) -> Result<(), String> {
        if revision.is_empty() {
            return Err(format!("case {case}: missing revision"));
        }
        self.entries.insert(
            case.to_string(),
            CaseResult { case: case.to_string(), status, revision: revision.to_string() },
        );
        Ok(())
    }
    fn status(&self, case: &str) -> Option<Status> { self.entries.get(case).map(|r| r.status) }
}

/// Suite verdict: passes only when every recorded case passed. Skipped cases
/// are reported separately and never contribute to the pass count.
#[derive(Debug, PartialEq, Eq)]
struct Verdict { passed: usize, failed: usize, skipped: usize }

fn verdict(manifest: &Manifest) -> Verdict {
    let mut v = Verdict { passed: 0, failed: 0, skipped: 0 };
    for r in manifest.entries.values() {
        match r.status {
            Status::Passed => v.passed += 1,
            Status::Failed => v.failed += 1,
            Status::Skipped => v.skipped += 1,
        }
    }
    v
}

fn suite_is_green(v: &Verdict) -> bool { v.failed == 0 && v.passed > 0 }

/// Negative cases are mandatory: a suite with only positive cases is
/// incomplete regardless of its verdict.
fn has_negative_case(manifest: &Manifest) -> bool {
    manifest.entries.values().any(|r| r.case.starts_with("negative/"))
}

/// A case may be skipped only with a reason; the skip is recorded, not
/// silently dropped.
fn skip_reason_ok(reason: Option<&str>) -> bool { reason.map(|r| !r.is_empty()).unwrap_or(false) }

struct Lcg(u64);
impl Lcg {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        self.0 >> 33
    }
    fn pick(&mut self, n: u64) -> u64 { self.next() % n.max(1) }
}

#[test]
fn skipped_never_counts_as_passing() {
    let mut m = Manifest { entries: BTreeMap::new() };
    m.record("positive/hello", Status::Passed, "abc123").unwrap();
    m.record("negative/timeout", Status::Skipped, "abc123").unwrap();
    let v = verdict(&m);
    assert_eq!(v, Verdict { passed: 1, failed: 0, skipped: 1 });
    // Green requires at least one pass and no failures; a skip does not block
    // green, but it also never counts toward it.
    assert!(suite_is_green(&v));
    assert_eq!(v.passed, 1); // not 2
}

#[test]
fn a_failure_blocks_the_suite_even_among_passes() {
    let mut m = Manifest { entries: BTreeMap::new() };
    m.record("positive/a", Status::Passed, "abc123").unwrap();
    m.record("negative/b", Status::Failed, "abc123").unwrap();
    let v = verdict(&m);
    assert_eq!(v.failed, 1);
    assert!(!suite_is_green(&v));
}

#[test]
fn evidence_requires_an_exact_revision() {
    let mut m = Manifest { entries: BTreeMap::new() };
    assert!(m.record("positive/x", Status::Passed, "").is_err());
    assert!(m.record("positive/x", Status::Passed, "deadbeef").is_ok());
    assert_eq!(m.status("positive/x"), Some(Status::Passed));
    // Unknown case reports absence, not a default status.
    assert_eq!(m.status("missing"), None);
}

#[test]
fn suite_requires_a_negative_case() {
    let mut positive_only = Manifest { entries: BTreeMap::new() };
    positive_only.record("positive/a", Status::Passed, "r1").unwrap();
    assert!(!has_negative_case(&positive_only));
    let mut complete = Manifest { entries: BTreeMap::new() };
    complete.record("positive/a", Status::Passed, "r1").unwrap();
    complete.record("negative/a", Status::Passed, "r1").unwrap();
    assert!(has_negative_case(&complete));
}

#[test]
fn skips_carry_a_reason() {
    assert!(skip_reason_ok(Some("backend not verified")));
    assert!(!skip_reason_ok(Some("")));
    assert!(!skip_reason_ok(None));
}

#[test]
fn seeded_manifests_always_tally_exactly() {
    for run in 0..30u64 {
        let mut rng = Lcg(run.wrapping_mul(0x9e3779b97f4a7c15).wrapping_add(5));
        let mut m = Manifest { entries: BTreeMap::new() };
        let count = 1 + rng.pick(10);
        for i in 0..count {
            let status = match rng.pick(3) {
                0 => Status::Passed,
                1 => Status::Failed,
                _ => Status::Skipped,
            };
            m.record(&format!("case/{i}"), status, "rev").unwrap();
        }
        let v = verdict(&m);
        // The tally is exact: every case lands in exactly one bucket.
        assert_eq!(v.passed + v.failed + v.skipped, count as usize);
        assert_eq!(v.passed + v.failed + v.skipped, m.entries.len());
    }
}