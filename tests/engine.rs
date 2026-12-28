//! Decision examples and perturbations of the synthetic records.
use dispatch_desk::engine::{reconcile, snapshot, trace_dependency, views, SCENARIOS};
use serde_json::{json, Value};

fn assess(name: &str) -> Value {
    reconcile(&snapshot(name).unwrap()).unwrap()
}

#[test]
fn six_dispatch_decisions_preserve_the_original_deadline() {
    let expected = [
        ("outage", "KEEP", json!(7), json!(7)),
        ("delayed", "WAIT", Value::Null, Value::Null),
        ("recovered", "KEEP", json!(7), json!(7)),
        ("late", "KEEP", json!(8), json!(7)),
        ("replayed", "RELEASE", json!(8), json!(7)),
        ("drift", "WAIT", Value::Null, Value::Null),
    ];
    assert_eq!(SCENARIOS, expected.each_ref().map(|row| row.0));
    for (name, decision, complete, on_time) in expected {
        let r = assess(name);
        assert_eq!(r["decision"], decision, "{name}");
        assert_eq!(r["complete"], complete, "{name}");
        assert_eq!(r["on_time"], on_time, "{name}");
        assert_eq!(r["expected"], 10);
        assert_eq!(r["total"], 8);
        if decision == "WAIT" {
            assert!(!r["problems"].as_array().unwrap().is_empty());
            assert!(r["orders"]
                .as_array()
                .unwrap()
                .iter()
                .all(|o| o["status"] == "unverified"));
        }
    }
}

#[test]
fn matched_counts_hide_a_missing_parcel() {
    let r = assess("recovered");
    assert_eq!(
        views(&r),
        json!({"health_only":"RELEASE","health_and_counts":"RELEASE","contract":"KEEP"})
    );
    assert_eq!(r["observed"], 10);
    assert_eq!(r["unique"], 9);
    assert_eq!(r["duplicates"], json!(["CA-032"]));
    assert_eq!(r["unconfirmed"], json!(["P-104-B"]));
}

#[test]
fn explain_the_late_handoff() {
    let r = assess("replayed");
    let row = &r["orders"][3];
    assert_eq!(row["id"], "P-104");
    assert_eq!(row["status"], "late");
    assert_eq!(row["receipts"][0]["id"], "CA-035");
    assert_eq!(row["receipts"][1]["id"], "CA-040");
    assert_eq!(row["owner"]["id"], "EX-104");
}

#[test]
fn duplicate_and_reordered_receipts_preserve_custody() {
    for name in ["recovered", "replayed"] {
        let mut s = snapshot(name).unwrap();
        let before = reconcile(&s).unwrap();
        let receipts = s["receipts"].as_array_mut().unwrap();
        receipts.extend(vec![receipts[0].clone(); 20]);
        receipts.reverse();
        let after = reconcile(&s).unwrap();
        for key in ["decision", "unique", "unconfirmed", "on_time", "orders"] {
            assert_eq!(after[key], before[key], "{key}");
        }
    }
}

#[test]
fn conflicting_receipt_id_blocks_release_in_both_orders() {
    let mut s = snapshot("replayed").unwrap();
    let mut event = s["receipts"][0].clone();
    event["parcel"] = json!("P-104-B");
    s["receipts"].as_array_mut().unwrap().push(event);
    for _ in 0..2 {
        assert_eq!(reconcile(&s).unwrap()["decision"], "WAIT");
        s["receipts"].as_array_mut().unwrap().reverse();
    }
}

#[test]
fn label_or_untrusted_source_cannot_prove_custody() {
    for (key, value) in [("type", "LabelPrinted"), ("source", "label-service")] {
        let mut s = snapshot("replayed").unwrap();
        s["receipts"].as_array_mut().unwrap().last_mut().unwrap()[key] = json!(value);
        let r = reconcile(&s).unwrap();
        assert_eq!(r["decision"], "KEEP");
        assert_eq!(r["unconfirmed"], json!(["P-104-B"]));
        assert_eq!(r["ignored"], json!(["CA-040"]));
    }
}

#[test]
fn deadline_is_inclusive_to_the_second() {
    for (second, decision, on_time) in [("00", "RELEASE", 8), ("01", "KEEP", 7)] {
        let mut s = snapshot("late").unwrap();
        s["receipts"].as_array_mut().unwrap().last_mut().unwrap()["time"] =
            json!(format!("2026-06-18T16:00:{second}Z"));
        let r = reconcile(&s).unwrap();
        assert_eq!(r["decision"], decision);
        assert_eq!(r["on_time"], on_time);
    }
}

#[test]
fn a_later_receipt_cannot_erase_earlier_custody() {
    let mut s = snapshot("replayed").unwrap();
    let mut later = s["receipts"][0].clone();
    later["id"] = json!("CA-050");
    later["time"] = s["at"].clone();
    s["receipts"].as_array_mut().unwrap().insert(0, later);
    let r = reconcile(&s).unwrap();
    assert_eq!(r["decision"], "RELEASE");
    assert_eq!(r["on_time"], 7);
    assert_eq!(r["unique"], 10);
}

#[test]
fn acknowledgment_must_match_source_order_owner_and_time() {
    for (key, value) in [
        ("order_id", "P-102"),
        ("owner", " "),
        ("source", "carrier-feed"),
        ("type", "CaseCreated"),
        ("time", "2026-06-18T16:06:00Z"),
        ("time", "2026-06-18T16:10:00Z"),
    ] {
        let mut s = snapshot("replayed").unwrap();
        s["acknowledgments"][0][key] = json!(value);
        assert_ne!(
            reconcile(&s).unwrap()["decision"],
            "RELEASE",
            "{key}={value}"
        );
    }
}

#[test]
fn missing_service_health_blocks_release() {
    let mut s = snapshot("replayed").unwrap();
    s["health"].as_object_mut().unwrap().remove("case-service");
    let r = reconcile(&s).unwrap();
    assert_eq!(r["unhealthy"], json!(["case-service"]));
    assert_eq!(r["decision"], "KEEP");
}

#[test]
fn impossible_watermark_or_malformed_timestamp_is_rejected() {
    for value in [
        "2026-06-18T16:10:00Z",
        "2026-06-18T16:09:00",
        "2026-06-18T16:09:00+01:00",
        "2026-02-29T16:09:00Z",
        "2026-06-18T16:09:60Z",
        "2026-06-18T24:09:00Z",
        "2026-06-18T16:09:💡Z",
        "",
    ] {
        let mut s = snapshot("replayed").unwrap();
        s["through"] = json!(value);
        assert!(reconcile(&s).is_err(), "{value}");
    }
    let mut s = snapshot("replayed").unwrap();
    s["through"] = Value::Null;
    assert!(reconcile(&s).is_err());
    s["through"] = json!("2026-06-18T16:09:00+00:00");
    assert_eq!(reconcile(&s).unwrap()["decision"], "RELEASE");
}

#[test]
fn a_parcel_cannot_belong_to_two_orders() {
    let mut s = snapshot("replayed").unwrap();
    s["orders"][0]["parcels"]
        .as_array_mut()
        .unwrap()
        .push(json!("P-104-B"));
    assert_eq!(reconcile(&s).unwrap()["decision"], "WAIT");
}

#[test]
fn evidence_must_be_within_the_sealed_batch() {
    for (key, value) in [
        ("time", "2026-06-18T15:29:59Z"),
        ("time", "2026-06-18T16:09:01Z"),
        ("parcel", "OTHER"),
        ("id", ""),
        ("id", " CA-031"),
    ] {
        let mut s = snapshot("replayed").unwrap();
        s["receipts"][0][key] = json!(value);
        assert_eq!(reconcile(&s).unwrap()["decision"], "WAIT", "{key}={value}");
    }
}

#[test]
fn unauthorized_manifest_and_blank_identities_block_release() {
    for (path, value) in [
        ("/manifest/source", "label-service"),
        ("/manifest/id", ""),
        ("/batch", "OTHER"),
        ("/orders/0/id", ""),
        ("/acknowledgments/0/id", "   "),
    ] {
        let mut s = snapshot("replayed").unwrap();
        *s.pointer_mut(path).unwrap() = json!(value);
        assert_eq!(reconcile(&s).unwrap()["decision"], "WAIT", "{path}");
    }
}

#[test]
fn sealed_manifest_ignores_ordering_but_detects_removed_parcels() {
    let mut s = snapshot("replayed").unwrap();
    s["orders"].as_array_mut().unwrap().reverse();
    for order in s["orders"].as_array_mut().unwrap() {
        order["parcels"].as_array_mut().unwrap().reverse();
    }
    assert_eq!(reconcile(&s).unwrap()["decision"], "RELEASE");
    let mut s = snapshot("recovered").unwrap();
    s["orders"][3]["parcels"].as_array_mut().unwrap().pop();
    assert_eq!(reconcile(&s).unwrap()["decision"], "WAIT");
}

#[test]
fn one_acknowledgment_id_cannot_serve_two_orders() {
    let mut s = snapshot("replayed").unwrap();
    s["receipts"][0]["time"] = json!("2026-06-18T16:07:00Z");
    let mut ack = s["acknowledgments"][0].clone();
    ack["order_id"] = json!("P-101");
    s["acknowledgments"].as_array_mut().unwrap().push(ack);
    assert_eq!(reconcile(&s).unwrap()["decision"], "WAIT");
}

#[test]
fn paths_trace_ownership_without_confusing_preparation_with_custody() {
    let carrier = trace_dependency("carrier-feed").unwrap();
    assert_eq!(
        carrier["paths"],
        json!([["same-day", "fulfilment", "handoff", "carrier-feed"]])
    );
    assert_eq!(carrier["owner"], json!(["Carrier integration"]));
    assert_eq!(carrier["is_custody_source"], true);
    assert_eq!(
        trace_dependency("label-service").unwrap()["is_custody_source"],
        false
    );
    assert!(trace_dependency("handoff").is_err());
    assert!(snapshot("unknown").is_err());
}
