//! Produce the same three evidence views for the CLI, export and HTTP API.
use crate::claims::CLAIMS;
use crate::engine::{
    arch, batch, reconcile, snapshot, trace_dependency, views, SCENARIOS, SERVICES,
};
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};

pub const QUESTION: &str =
    "Can the backup dispatch crew stand down after the label service recovered?";
const TRUST: &str = "The carrier feed must cover the decision time and the publisher must match the approved version. Otherwise keep coverage and wait.";

fn rule() -> String {
    format!(
        "{} The deadline is 16:00 UTC. Check all required services.",
        arch()["policy"]["rule"].as_str().unwrap()
    )
}

fn notes(snap: &Value) -> BTreeMap<String, String> {
    let orders = snap["orders"].as_array().unwrap();
    let receipts = snap["receipts"].as_array().unwrap();
    let alarms: Vec<_> = SERVICES
        .into_iter()
        .filter(|k| snap["health"][k] == false)
        .collect();
    let demand: usize = orders
        .iter()
        .map(|o| o["parcels"].as_array().unwrap().len())
        .sum();
    let mut docs=BTreeMap::from([
        ("OPS".into(), "After the label service has recovered, Dispatch operations decides whether the backup crew can stand down. A label proves preparation only.".into()),
        ("RULE".into(),rule()),
        ("TRUST".into(),TRUST.into()),
        ("CLOCK".into(),format!("At {} service alarms: {:?}. Carrier feed through {}. Publisher {}. Approved {}.",snap["at"],alarms,snap["through"],snap["version"],arch()["version"])),
        ("COUNT".into(),format!("This dispatch has {} orders and {demand} expected parcels. Carrier feed includes {} messages.",orders.len(),receipts.len())),
        ("CASES".into(),format!("Acknowledged late order cases: {}.",snap["acknowledgments"])),
        ("LABEL".into(),"Label service recovery restores label printing. The carrier feed is the authority on custody.".into())
    ]);
    for order in orders {
        let parcels = order["parcels"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(Value::as_str)
            .collect::<Vec<_>>();
        docs.insert(
            order["id"].as_str().unwrap().into(),
            format!(
                "{} needs {}.",
                order["customer"].as_str().unwrap(),
                parcels.join(", ")
            ),
        );
    }
    for (idx, r) in receipts.iter().enumerate() {
        docs.insert(
            format!("receipt-{}", idx + 1),
            format!(
                "Carrier accepted {} at {} with ID {}.",
                r["parcel"].as_str().unwrap(),
                r["time"].as_str().unwrap(),
                r["id"].as_str().unwrap()
            ),
        );
    }
    docs
}

fn terms(text: &str) -> Vec<String> {
    text.split(|c: char| !c.is_ascii_alphanumeric() && c != '-')
        .filter(|s| !s.is_empty())
        .map(str::to_ascii_lowercase)
        .collect()
}

/// Lexical BM25 (k1 = 1.2, b = 0.75). Equal scores sort by note ID.
pub fn retrieve(snap: &Value, query: &str, k: usize) -> Vec<Value> {
    let docs = notes(snap);
    let terms_by_id: BTreeMap<_, _> = docs.iter().map(|(id, text)| (id, terms(text))).collect();
    let n = docs.len() as f64;
    let mean = terms_by_id.values().map(Vec::len).sum::<usize>() as f64 / n;
    let words: BTreeSet<_> = terms(query).into_iter().collect();
    let weights: Vec<_> = words
        .into_iter()
        .map(|word| {
            let df = terms_by_id
                .values()
                .filter(|tokens| tokens.contains(&word))
                .count() as f64;
            (word, (1.0 + (n - df + 0.5) / (df + 0.5)).ln())
        })
        .collect();
    let mut scores = Vec::new();
    for (id, tokens) in terms_by_id {
        let score: f64 = weights
            .iter()
            .map(|(word, idf)| {
                let freq = tokens.iter().filter(|w| *w == word).count() as f64;
                idf * freq * 2.2 / (freq + 1.2 * (0.25 + 0.75 * tokens.len() as f64 / mean))
            })
            .sum();
        scores.push((id, score));
    }
    scores.sort_by(|a, b| b.1.total_cmp(&a.1).then(a.0.cmp(b.0)));
    scores
        .into_iter()
        .take(k)
        .map(|(id, _)| json!({"id":id,"text":docs[id]}))
        .collect()
}

pub fn evidence(scenario: &str, mode: &str) -> Result<Value, String> {
    let snap = snapshot(scenario)?;
    match mode {
        "notes" => Ok(json!({"query":QUESTION,"retrieved":retrieve(&snap,QUESTION,3)})),
        "graph" => {
            let deps = SERVICES
                .into_iter()
                .map(trace_dependency)
                .collect::<Result<Vec<_>, _>>()?;
            Ok(
                json!({"rules":[rule(),TRUST],"approved_version":arch()["version"],"dependencies":deps,"records":snap}),
            )
        }
        "contract" => reconcile(&snap),
        _ => Err("Unknown representation".into()),
    }
}

pub fn recorded() -> Value {
    serde_json::from_str(include_str!("../data/trial.json")).expect("invalid embedded trial")
}

pub fn dashboard() -> Result<Value, String> {
    let mut cases = json!({});
    for key in SCENARIOS {
        let spec = &batch()["scenarios"][key];
        let snap = snapshot(key)?;
        let result = reconcile(&snap)?;
        let claims: Vec<_> = CLAIMS.into_iter().map(|c| c.check(&result)).collect();
        cases[key] = json!({"title":spec["title"],"detail":spec["detail"],"result":result,"claims":claims,"views":views(&result),"receipts":snap["receipts"],"notes":retrieve(&snap,QUESTION,3)});
    }
    let mut dependencies = json!({});
    for service in SERVICES {
        dependencies[service] = trace_dependency(service)?;
    }
    Ok(
        json!({"question":QUESTION,"cases":cases,"architecture":arch(),"dependencies":dependencies,"services":SERVICES,"scenarios":SCENARIOS,"trial":recorded()}),
    )
}
