//! The JSON fixtures here are also read by the Flutter app's tests
//! (apps/mobile/test/wire_test.dart). Both sides must accept them unchanged.
#![allow(clippy::unwrap_used)]

use retailos_core::sync::{Mutation, PullResponse, PushItem, VisitOutcome};

#[test]
fn push_items_fixture_matches_rust_types() {
    let text = include_str!("fixtures/push_items.json");
    let items: Vec<PushItem> = serde_json::from_str(text).unwrap();
    assert_eq!(items.len(), 2);
    match &items[0].mutation {
        Mutation::Payment(p) => assert_eq!(p.amount, 150_050),
        other => panic!("unexpected {other:?}"),
    }
    match &items[1].mutation {
        Mutation::Visit(v) => {
            assert_eq!(v.outcome, VisitOutcome::Promise);
            assert!(v.validate().is_ok());
        }
        other => panic!("unexpected {other:?}"),
    }
    // Re-serialising gives the same JSON (field names and formats are stable).
    let again: serde_json::Value = serde_json::to_value(&items).unwrap();
    let original: serde_json::Value = serde_json::from_str(text).unwrap();
    assert_eq!(again, original);
}

#[test]
fn pull_fixture_deltas_match_core_rules() {
    let pull: PullResponse =
        serde_json::from_str(include_str!("fixtures/pull_response.json")).unwrap();
    for change in &pull.changes {
        let mutation: Mutation = serde_json::from_value(change.payload.clone()).unwrap();
        assert_eq!(
            Some(mutation.receivable_delta().unwrap().get()),
            change.delta,
            "seq {}",
            change.seq
        );
    }
    let again = serde_json::to_value(&pull).unwrap();
    let original: serde_json::Value =
        serde_json::from_str(include_str!("fixtures/pull_response.json")).unwrap();
    assert_eq!(again, original);
}
