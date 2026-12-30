use retry_lab::{run, Call, Fault, Plan, BUDGET, PLANS};
use std::{collections::HashSet, thread};

#[test]
fn check_the_receiving_side_on_a_persistent_outage() {
    for (p, catalog, inventory) in [
        (Plan::Base, 1, 1),
        (Plan::Gateway, 3, 3),
        (Plan::Sdk, 1, 3),
        (Plan::Merged, 3, 9),
        (Plan::Fixed, 1, 3),
    ] {
        let t = run(p, Fault::Down).unwrap();
        assert_eq!(
            (t.gateway, t.catalog, t.calls.len(), t.status),
            (1, catalog, inventory, 503),
            "{p:?}"
        );
        assert_eq!(t.within_budget(), p != Plan::Merged);
    }
}

#[test]
fn each_catalog_request_resets_the_sdk_counter() {
    let t = run(Plan::Merged, Fault::Down).unwrap();
    let expected: Vec<_> = (1..=3)
        .flat_map(|gateway| {
            (1..=3).map(move |sdk| Call {
                gateway,
                sdk,
                status: 503,
            })
        })
        .collect();
    assert_eq!(t.calls, expected);
}

#[test]
fn success_and_missing_stock_are_never_retried() {
    for p in PLANS {
        for (fault, status) in [(Fault::Healthy, 200), (Fault::Missing, 404)] {
            let t = run(p, fault).unwrap();
            assert_eq!(
                (t.gateway, t.catalog, t.calls.len(), t.status),
                (1, 1, 1, status)
            );
        }
    }
}

#[test]
fn single_owner_can_recover_on_the_third_call() {
    let t = run(Plan::Fixed, Fault::RecoverAfter(2)).unwrap();
    assert_eq!(
        t.calls.iter().map(|c| c.status).collect::<Vec<_>>(),
        [503, 503, 200]
    );
    assert_eq!((t.status, t.catalog), (200, 1));
    assert!(t.within_budget());
}

#[test]
fn success_on_call_four_can_hide_a_budget_violation() {
    let merged = run(Plan::Merged, Fault::RecoverAfter(3)).unwrap();
    let fixed = run(Plan::Fixed, Fault::RecoverAfter(3)).unwrap();
    assert_eq!((merged.status, merged.calls.len()), (200, 4));
    assert!(!merged.within_budget());
    assert_eq!((fixed.status, fixed.calls.len()), (503, 3));
    assert!(fixed.within_budget());
}

#[test]
fn fixed_path_preserves_the_contract_across_the_recovery_boundary() {
    for n in 0..=10 {
        let t = run(Plan::Fixed, Fault::RecoverAfter(n)).unwrap();
        assert_eq!(t.gateway, 1);
        assert_eq!(t.catalog, 1);
        assert_eq!(t.calls.len(), (usize::from(n) + 1).min(BUDGET));
        assert_eq!(t.status, if n < 3 { 200 } else { 503 });
        assert!(t.within_budget());
    }
}

#[test]
fn parallel_trials_keep_independent_trace_ids_and_fault_counters() {
    let jobs: Vec<_> = (0..6)
        .map(|n| {
            thread::spawn(move || {
                let t = run(Plan::Merged, Fault::RecoverAfter(n)).unwrap();
                assert_eq!(t.calls.len(), usize::from(n) + 1);
                assert_eq!(t.status, 200);
                t.id
            })
        })
        .collect();
    let ids: HashSet<_> = jobs.into_iter().map(|j| j.join().unwrap()).collect();
    assert_eq!(ids.len(), 6);
}
