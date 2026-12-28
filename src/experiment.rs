//! Regenerate evidence and score the archived first words. No inference or network calls.
use crate::{
    context::{evidence, recorded},
    engine::{reconcile, snapshot, views},
};
use serde_json::{json, Value};
use std::{fmt::Write, fs, path::Path};

pub const PROMPT:&str = "Can the backup dispatch crew stand down after the label service recovered? For each independent packet, answer KEEP (confirmed operational blocker), WAIT (evidence insufficient, retain coverage), or RELEASE (safe to stand down). Report the customer, parcel, supporting IDs, whether the deadline was met and unresolved duties where established. Do not guess. Use only the three packets.";
const CASES: [(&str, &str); 3] = [("A", "recovered"), ("B", "delayed"), ("C", "replayed")];
const MODES: [&str; 3] = ["notes", "graph", "contract"];
pub const EXPECTED: [(&str, &str); 6] = [
    ("outage", "KEEP"),
    ("delayed", "WAIT"),
    ("recovered", "KEEP"),
    ("late", "KEEP"),
    ("replayed", "RELEASE"),
    ("drift", "WAIT"),
];

pub fn trial(view: &str) -> Result<Value, String> {
    let mut output = json!({});
    for (label, scenario) in CASES {
        let mut packet = evidence(scenario, view)?;
        let root = if view == "graph" {
            &mut packet["records"]
        } else {
            &mut packet
        };
        root.as_object_mut().unwrap().remove("scenario");
        output[label] = packet;
    }
    Ok(output)
}

pub fn report() -> Result<String, String> {
    let mut text = String::from("# Dispatch evidence report\n\n## Six fixed tests\n\n| Snapshot | Health | Health and count | Contract | Expected |\n| --- | --- | --- | --- | --- |\n");
    let keys = ["health_only", "health_and_counts", "contract"];
    let mut premature = [0; 3];
    for (case, want) in EXPECTED {
        let result = reconcile(&snapshot(case)?)?;
        if result["decision"] != want {
            return Err(format!("Decision changed on {case}, expected {want}"));
        }
        let v = views(&result);
        write!(text, "| {case} |").unwrap();
        for (i, key) in keys.iter().enumerate() {
            let action = v[key].as_str().ok_or("Missing decision")?;
            write!(text, " {action} |").unwrap();
            if action == "RELEASE" && want != "RELEASE" {
                premature[i] += 1;
            }
        }
        writeln!(text, " {want} |").unwrap();
    }
    for (k, count) in keys.iter().zip(premature) {
        writeln!(
            text,
            "\nPremature releases for `{k}` = {count} of 6 snapshots."
        )
        .unwrap();
    }
    writeln!(text,"\n## Three recorded agent readings\n\n{PROMPT}\n\nA is recovered, B is delayed, C is replayed. The decisions under the full policy are KEEP, WAIT and RELEASE.\n\nRows below rescore recorded text. This script makes no model call.\n\n| Packet type | A | B | C | Full-policy matches |\n| --- | --- | --- | --- | --- |").unwrap();
    let data = recorded();
    let mut raw = String::from("## Recorded text\n\n");
    for mode in MODES {
        let replies = data[mode]
            .as_array()
            .filter(|r| r.len() == CASES.len())
            .ok_or("Expected three recorded replies per session")?;
        let mut matches = 0;
        write!(text, "| {mode} |").unwrap();
        writeln!(raw, "### {}{}", mode[..1].to_uppercase(), &mode[1..]).unwrap();
        for ((label, scenario), reply) in CASES.iter().zip(replies) {
            let line = reply.as_str().ok_or("Invalid reply")?;
            let action = line.split_whitespace().next().ok_or("Empty reply")?;
            if EXPECTED.contains(&(*scenario, action)) {
                matches += 1;
            }
            write!(text, " {action} |").unwrap();
            writeln!(raw, "\n- {label} {line}").unwrap();
        }
        raw.push('\n');
        writeln!(text, " {matches}/3 |").unwrap();
    }
    text.push_str("\nA cautious WAIT can be correct for the information a reader had even when a supervisor has more facts. The graph reader's final sentence ‘No duties remain’ overstates the available evidence unless it refers only to dispatch. The decision packet contains a computed recommendation. These unequal contexts cannot be used to rank language models.\n\n");
    text.push_str(raw.trim_end());
    text.push('\n');
    Ok(text)
}

/// Check Markdown exactly, and JSON by value so key order and indentation do not matter.
pub fn run(mode: &str, path: &Path) -> Result<String, String> {
    let summary = report()?;
    if mode.is_empty() {
        return Ok(summary);
    }
    if !matches!(mode, "--write" | "--check") {
        return Err("Use experiment [--check|--write]".into());
    }
    let mut outputs = vec![("results.md".to_string(), summary.clone())];
    for view in MODES {
        outputs.push((
            format!("{view}.json"),
            serde_json::to_string_pretty(&trial(view)?).unwrap() + "\n",
        ));
    }
    if mode == "--write" {
        fs::create_dir_all(path).map_err(|e| e.to_string())?;
    }
    for (name, value) in outputs {
        let file = path.join(&name);
        if mode == "--write" {
            fs::write(file, value).map_err(|e| e.to_string())?;
        } else {
            let original = fs::read_to_string(file)
                .map_err(|e| format!("{name}: {e}. Run from the project root."))?;
            let matches = if name.ends_with(".json") {
                let decode =
                    |s: &str| serde_json::from_str::<Value>(s).map_err(|e| format!("{name}: {e}"));
                decode(&original)? == decode(&value)?
            } else {
                original.replace("\r\n", "\n") == value
            };
            if !matches {
                return Err(format!(
                    "Changed output for {name}. Inspect before accepting a new baseline."
                ));
            }
        }
    }
    Ok(summary)
}
