//! Exercise the compiled binary outside its project root, over real stdio.
use dispatch_desk::{engine::SCENARIOS, tools};
use serde_json::{json, Value};
use std::io::Write;
use std::process::{Command, Stdio};

fn run(lines: Vec<String>) -> Vec<Value> {
    let mut child = Command::new(env!("CARGO_BIN_EXE_dispatch-desk"))
        .arg("mcp")
        .current_dir(env!("CARGO_MANIFEST_DIR").to_owned() + "/tests")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    // Read responses concurrently so a full pipe can never block a long transcript.
    let mut input = child.stdin.take().unwrap();
    let writer = std::thread::spawn(move || {
        for line in lines {
            writeln!(input, "{line}").unwrap();
        }
    });
    let output = child.wait_with_output().unwrap();
    writer.join().unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    std::str::from_utf8(&output.stdout)
        .unwrap()
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect()
}

fn req(id: impl Into<Value>, method: &str, params: Value) -> String {
    json!({"jsonrpc":"2.0", "id":id.into(), "method":method, "params":params}).to_string()
}

fn metadata() -> Value {
    json!({
        "io.modelcontextprotocol/protocolVersion":"2026-07-28",
        "io.modelcontextprotocol/clientCapabilities":{}
    })
}

fn call(id: usize, name: &str, args: Value) -> String {
    req(
        id,
        "tools/call",
        json!({"_meta":metadata(),"name":name,"arguments":args}),
    )
}

fn initialize(version: &str) -> String {
    req(
        1,
        "initialize",
        json!({"protocolVersion":version, "capabilities":{},
        "clientInfo":{"name":"dispatch-test","version":"1"}}),
    )
}

fn initialized() -> String {
    json!({"jsonrpc":"2.0", "method":"notifications/initialized"}).to_string()
}

#[test]
fn initialize_list_call_and_ping() {
    let answers = run(vec![
        initialize("2025-11-25"),
        initialized(),
        req("catalog", "tools/list", json!({})),
        json!({"jsonrpc":"2.0","method":"notifications/cancelled","params":{"requestId":5}})
            .to_string(),
        req(2, "tools/call", json!({"name":"list_scenarios"})),
        req(3, "ping", json!({})),
    ]);
    assert_eq!(answers.len(), 4);
    assert_eq!(answers[0]["result"]["protocolVersion"], "2025-11-25");
    assert_eq!(answers[1]["id"], "catalog");
    let tools = answers[1]["result"]["tools"].as_array().unwrap();
    assert_eq!(tools.len(), 5);
    for tool in tools {
        assert_eq!(tool["annotations"]["readOnlyHint"], true);
        assert_eq!(tool["annotations"]["openWorldHint"], false);
        assert_eq!(tool["inputSchema"]["additionalProperties"], false);
    }
    let result = &answers[2]["result"];
    let parsed: Value =
        serde_json::from_str(result["content"][0]["text"].as_str().unwrap()).unwrap();
    assert_eq!(result["isError"], false);
    assert_eq!(parsed, result["structuredContent"]);
    assert_eq!(parsed["scenarios"].as_array().unwrap().len(), 6);
    assert_eq!(answers[3]["result"], json!({}));
}

#[test]
fn old_client_gets_text_only_after_handshake() {
    let answers = run(vec![
        initialize("2024-11-05"),
        req(2, "tools/list", json!({})),
        initialized(),
        req(3, "tools/list", json!({})),
        req(4, "tools/call", json!({"name":"list_scenarios"})),
        initialize("2025-11-25"),
    ]);
    assert_eq!(answers[1]["error"]["code"], -32602);
    assert!(answers[2]["result"]["tools"][0]
        .get("annotations")
        .is_none());
    assert!(answers[3]["result"].get("structuredContent").is_none());
    assert!(answers[3]["result"]["content"][0]["text"].is_string());
    assert_eq!(answers[4]["error"]["code"], -32600);
}

#[test]
fn discovery_does_not_initialize_state() {
    let answers = run(vec![
        req(0, "server/discover", json!({"_meta":metadata()})),
        call(1, "list_scenarios", json!({})),
        req(2, "tools/list", json!({})),
    ]);
    assert_eq!(
        answers[0]["result"]["supportedVersions"],
        json!(["2026-07-28"])
    );
    assert_eq!(answers[1]["result"]["resultType"], "complete");
    assert_eq!(
        answers[1]["result"]["_meta"]["io.modelcontextprotocol/serverInfo"]["name"],
        "architecture-lab"
    );
    assert_eq!(answers[2]["error"]["code"], -32602);
}

#[test]
fn rpc_errors_preserve_stream() {
    let mut bad_meta = metadata();
    bad_meta["io.modelcontextprotocol/protocolVersion"] = json!("1970-01-01");
    let answers = run(vec![
        "{bad-json".into(),
        "[]".into(),
        "NaN".into(),
        "x".repeat(1024 * 1024 + 64),
        req(1, "server/discover", json!({"_meta":bad_meta})),
        call(2, "run_command", json!({})),
        call(3, "list_scenarios", json!([])),
        req(4, "invalid/method", json!({"_meta":metadata()})),
        req(false, "ping", json!({})),
        req(5, "server/discover", json!({})),
        req(6, "ping", json!({"_meta":metadata()})),
    ]);
    let codes = [
        -32700, -32600, -32700, -32600, -32022, -32602, -32602, -32601, -32600, -32602,
    ];
    assert_eq!(answers.len(), codes.len() + 1);
    for (answer, code) in answers.iter().zip(codes) {
        assert_eq!(answer["error"]["code"], code);
    }
    assert_eq!(answers.last().unwrap()["result"]["resultType"], "complete");
}

#[test]
fn tools_match_the_local_engine() {
    let mut calls = vec![
        ("trace_dependency", json!({"service":"label-service"})),
        ("compare_views", json!({"scenario":"recovered"})),
        (
            "explain_order",
            json!({"scenario":"recovered","order_id":"P-104"}),
        ),
    ];
    calls.extend(SCENARIOS.map(|s| ("assess_dispatch", json!({"scenario":s}))));
    let answers = run(calls
        .iter()
        .enumerate()
        .map(|(i, (name, args))| call(i, name, args.clone()))
        .collect());
    assert_eq!(answers.len(), calls.len());
    assert_eq!(
        answers[0]["result"]["structuredContent"]["events"],
        json!(["LabelPrinted"])
    );
    assert_eq!(
        answers[1]["result"]["structuredContent"]["decisions"]["contract"],
        "KEEP"
    );
    assert_eq!(
        answers[2]["result"]["structuredContent"]["order"]["missing"],
        json!(["P-104-B"])
    );
    for (i, ((name, args), answer)) in calls.iter().zip(answers).enumerate() {
        assert_eq!(answer["id"], i);
        assert_eq!(answer["result"]["isError"], false);
        assert_eq!(
            answer["result"]["structuredContent"],
            tools::invoke(name, args).unwrap()
        );
    }
}

#[test]
fn reject_unknown_fields_bad_values_and_missing_orders() {
    let answers = run(vec![
        call(1, "list_scenarios", json!({"scenario":"outage"})),
        call(2, "assess_dispatch", json!({"scenario":"unknown-case"})),
        call(3, "assess_dispatch", json!({"other":"outage"})),
        call(
            4,
            "explain_order",
            json!({"scenario":"recovered","order_id":"missing"}),
        ),
        call(5, "explain_order", json!({"scenario":"late","order_id":1})),
        call(6, "trace_dependency", json!({"service":"pack"})),
        call(7, "list_scenarios", json!({})),
    ]);
    assert_eq!(answers.len(), 7);
    for answer in &answers[..6] {
        assert_eq!(answer["result"]["isError"], true);
        assert!(answer["result"].get("structuredContent").is_none());
    }
    assert_eq!(answers[6]["result"]["isError"], false);
}
