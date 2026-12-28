use dispatch_desk::{
    claims::{check_claim, CLAIMS},
    context::{dashboard, evidence, retrieve, QUESTION},
    engine::{snapshot, SCENARIOS},
    experiment::{run, trial, EXPECTED},
    http::{handle, page},
};
use serde_json::{json, Value};
use std::{
    io::{Read, Write},
    net::TcpStream,
    path::Path,
    process::Command,
    thread,
    time::Duration,
};
use tiny_http::Server;

#[test]
fn claim_scope_is_limited_to_the_observed_facts() {
    for (claim, expected) in
        CLAIMS
            .iter()
            .zip(["SUPPORTED", "CONTRADICTED", "SUPPORTED", "UNKNOWN"])
    {
        let key = json!(claim);
        assert_eq!(
            check_claim("replayed", key.as_str().unwrap()).unwrap()["verdict"],
            expected
        );
        for scenario in ["drift", "delayed"] {
            assert_eq!(
                check_claim(scenario, key.as_str().unwrap()).unwrap()["verdict"],
                "UNKNOWN"
            );
        }
    }
    assert_eq!(
        check_claim("late", "late_owner").unwrap()["verdict"],
        "CONTRADICTED"
    );
    assert_eq!(
        check_claim("recovered", "late_owner").unwrap()["verdict"],
        "UNKNOWN"
    );
    assert!(check_claim("replayed", "Everything is fine").is_err());
}

#[test]
fn every_dashboard_result_has_the_expected_outcome() {
    let data = dashboard().unwrap();
    assert_eq!(data["scenarios"], json!(SCENARIOS));
    for (id, decision) in EXPECTED {
        let case = &data["cases"][id];
        assert_eq!(case["result"]["decision"], decision);
        assert_eq!(case["claims"].as_array().unwrap().len(), 4);
        assert_eq!(case["result"], evidence(id, "contract").unwrap());
    }
}

#[test]
fn bm25_search_is_sensitive_to_the_query() {
    let snapshot = snapshot("recovered").unwrap();
    let ids: Vec<_> = retrieve(&snapshot, QUESTION, 3)
        .into_iter()
        .map(|x| x["id"].clone())
        .collect();
    assert_eq!(ids, ["OPS", "LABEL", "RULE"]);
    assert_eq!(retrieve(&snapshot, "P-104-B", 1)[0]["id"], "P-104");
    assert_eq!(retrieve(&snapshot, "CA-035", 1)[0]["id"], "receipt-5");
    assert!(retrieve(&snapshot, QUESTION, 0).is_empty());
}

#[test]
fn trial_packets_are_blind_and_agree_with_the_archived_evidence() {
    let report = run("--check", Path::new("evidence")).unwrap();
    assert!(report.contains("| notes | WAIT | WAIT | WAIT | 1/3 |"));
    assert!(report.contains("Premature releases for `contract` = 0 of 6"));
    for mode in ["contract", "graph", "notes"] {
        let data = trial(mode).unwrap();
        for case in ["A", "B", "C"] {
            assert!(data[case].get("scenario").is_none());
            assert!(data[case]["records"].get("scenario").is_none());
        }
    }
}

#[test]
fn baseline_check_detects_mismatch() {
    let dir = std::env::temp_dir().join(format!("dispatch-check-{}", std::process::id()));
    std::fs::create_dir(&dir).unwrap();
    run("--write", &dir).unwrap();
    run("--check", &dir).unwrap();
    std::fs::write(dir.join("graph.json"), "{}").unwrap();
    assert!(run("--check", &dir).unwrap_err().contains("graph.json"));
    std::fs::remove_dir_all(dir).unwrap();
}

fn request(method: &str, path: &str, expected: u16) -> String {
    let server = Server::http("127.0.0.1:0").unwrap();
    let addr = server.server_addr().to_ip().unwrap();
    let timeout = Duration::from_secs(6);
    let worker = thread::spawn(move || {
        let req = server.recv_timeout(timeout).unwrap().unwrap();
        handle(req, &page().unwrap()).unwrap()
    });
    let mut conn = TcpStream::connect_timeout(&addr, timeout).unwrap();
    conn.set_read_timeout(Some(timeout)).unwrap();
    write!(
        conn,
        "{method} {path} HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n"
    )
    .unwrap();
    let mut response = String::new();
    conn.read_to_string(&mut response).unwrap();
    worker.join().unwrap();
    let (headers, body) = response.split_once("\r\n\r\n").unwrap();
    assert!(
        headers.starts_with(&format!("HTTP/1.1 {expected} ")),
        "{headers}"
    );
    assert!(headers.contains("nosniff"));
    assert!(headers.contains("frame-ancestors 'none'"));
    body.to_owned()
}
fn get(path: &str) -> Value {
    serde_json::from_str(&request("GET", path, 200)).unwrap()
}

#[test]
fn live_assessments_and_comparisons_agree() {
    assert_eq!(get("/health"), json!({"status":"ok"}));
    let cases = get("/api/scenarios");
    for (i, (id, expected)) in EXPECTED.iter().enumerate() {
        assert_eq!(cases["scenarios"][i]["id"], *id);
        assert_eq!(
            get(&format!("/api/assessment?scenario={id}"))["decision"],
            *expected
        );
        assert_eq!(
            get(&format!("/api/compare?scenario={id}"))["decisions"]["contract"],
            *expected
        );
    }
}

#[test]
fn evidence_and_ownership_over_http() {
    assert_eq!(
        get("/api/order?scenario=replayed&order_id=P-104")["order"]["owner"]["id"],
        "EX-104"
    );
    assert_eq!(
        get("/api/dependency?service=carrier-feed")["is_custody_source"],
        true
    );
    assert_eq!(
        get("/api/dependency?service=label-service")["is_custody_source"],
        false
    );
    assert_eq!(
        get("/api/claim?scenario=replayed&claim=all_followup_closed")["verdict"],
        "UNKNOWN"
    );
    for mode in ["notes", "graph", "contract"] {
        assert_eq!(
            get(&format!("/api/evidence?scenario=recovered&view={mode}")),
            evidence("recovered", mode).unwrap()
        );
    }
}

#[test]
fn reject_unrecognized_requests() {
    for path in [
        "/api/assessment?scenario=lost",
        "/api/order?scenario=late",
        "/api/assessment?scenario=late&scenario=drift",
        "/api/evidence?view=notes&scenario=late&other=1",
        "/api/claim?scenario=drift&claim=guess",
        "/api/scenarios?a=b",
        "/api/assessment?scenario=%",
    ] {
        request("GET", path, 400);
    }
    request("GET", "/README.md", 404);
    request("POST", "/api/assessment?scenario=late", 405);
}

#[test]
fn portable_export_matches_http_even_outside_the_repository() {
    let dir = std::env::temp_dir().join(format!("dispatch-export-{}", std::process::id()));
    std::fs::create_dir(&dir).unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_dispatch-desk"))
        .current_dir(&dir)
        .args(["export", "desk.html"])
        .output()
        .unwrap();
    assert!(output.status.success());
    let text = std::fs::read_to_string(dir.join("desk.html")).unwrap();
    std::fs::remove_dir_all(dir).unwrap();
    assert_eq!(text, request("GET", "/", 200));
    assert!(text.contains("Ridge Plant"));
    assert!(!text.contains("/* DATA */"));
    assert!(!text.contains("script src="));
}
