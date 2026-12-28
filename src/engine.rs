//! A read-only decision over a sealed dispatch. None of these functions calls a model,
//! reads a live clock or performs the action it recommends.

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::OnceLock;

pub const SERVICES: [&str; 6] = [
    "order-service",
    "manifest-service",
    "label-service",
    "carrier-feed",
    "case-service",
    "dispatch-api",
];
pub const SCENARIOS: [&str; 6] = [
    "outage",
    "delayed",
    "recovered",
    "late",
    "replayed",
    "drift",
];

pub fn arch() -> &'static Value {
    static ARCH: OnceLock<Value> = OnceLock::new();
    ARCH.get_or_init(|| {
        serde_json::from_str(include_str!("../data/architecture.json")).expect("architecture.json")
    })
}

pub fn batch() -> &'static Value {
    static BATCH: OnceLock<Value> = OnceLock::new();
    BATCH.get_or_init(|| {
        serde_json::from_str(include_str!("../data/dispatch.json")).expect("dispatch.json")
    })
}

#[derive(Deserialize)]
struct Policy {
    authority: String,
    acceptance_event: String,
    exception_authority: String,
    exception_event: String,
    deadline: String,
}

#[derive(Deserialize)]
struct Graph {
    version: String,
    objective: String,
    nodes: BTreeMap<String, (String, String)>,
    edges: Vec<[String; 3]>,
    policy: Policy,
}

fn graph() -> &'static Graph {
    static GRAPH: OnceLock<Graph> = OnceLock::new();
    GRAPH.get_or_init(|| serde_json::from_value(arch().clone()).expect("architecture schema"))
}

impl Graph {
    fn targets<'a>(&'a self, node: &str, relation: &str) -> Vec<&'a str> {
        self.edges
            .iter()
            .filter(|[from, kind, _]| from == node && kind == relation)
            .map(|[_, _, to]| to.as_str())
            .collect()
    }

    // A path describes exposure. It cannot identify the cause of a failure.
    // Check each path separately so converging branches remain visible.
    fn walk<'a>(&'a self, service: &str, path: &mut Vec<&'a str>, paths: &mut Vec<Vec<&'a str>>) {
        let node = *path.last().expect("path starts at objective");
        if node == service {
            paths.push(path.clone());
            return;
        }
        for relation in ["requires", "uses"] {
            for target in self.targets(node, relation) {
                if !path.contains(&target) {
                    path.push(target);
                    self.walk(service, path, paths);
                    path.pop();
                }
            }
        }
    }

    fn paths(&self, service: &str) -> Vec<Vec<&str>> {
        let mut paths = Vec::new();
        self.walk(service, &mut vec![self.objective.as_str()], &mut paths);
        paths
    }

    fn events(&self, service: &str) -> Vec<&str> {
        self.targets(service, "exposes")
            .into_iter()
            .flat_map(|api| self.targets(api, "emits"))
            .collect()
    }

    fn trace(&self, service: &str) -> Result<Value, String> {
        if !self
            .nodes
            .get(service)
            .is_some_and(|(kind, _)| kind == "service")
        {
            return Err("Unknown service".into());
        }
        let names = |ids: &[&str]| -> Result<Vec<&str>, String> {
            ids.iter()
                .map(|id| {
                    self.nodes
                        .get(*id)
                        .map(|(_, label)| label.as_str())
                        .ok_or_else(|| format!("Missing graph node {id}"))
                })
                .collect()
        };
        let paths = self.paths(service);
        let labels = paths
            .iter()
            .map(|path| names(path))
            .collect::<Result<Vec<_>, _>>()?;
        let events = self.events(service);
        Ok(json!({
            "service": service, "paths": paths, "labels": labels,
            "owner": names(&self.targets(service, "owned_by"))?,
            "interfaces": names(&self.targets(service, "exposes"))?,
            "events": events,
            "is_custody_source": service == self.policy.authority
                && events.contains(&self.policy.acceptance_event.as_str()),
            "metrics": names(&self.targets(&self.objective, "measured_by"))?,
        }))
    }
}

pub fn trace_dependency(service: &str) -> Result<Value, String> {
    graph().trace(service)
}

/// Build one independent snapshot from the lab fixture.
pub fn snapshot(scenario: &str) -> Result<Value, String> {
    if !SCENARIOS.contains(&scenario) {
        return Err("Unknown scenario".into());
    }
    let data = batch();
    let spec = &data["scenarios"][scenario];
    let date = &data["manifest"]["sealed_at"].as_str().expect("seal time")[..10];
    let stamp = |hm: &Value| format!("{date}T{}:00Z", hm.as_str().expect("fixture time"));
    let mut health = BTreeMap::new();
    for service in SERVICES {
        let down = spec["unhealthy"]
            .as_array()
            .is_some_and(|list| list.iter().any(|s| s == service));
        health.insert(service, !down);
    }
    let mut evidence: Vec<_> = data["evidence"]
        .as_array()
        .expect("evidence")
        .iter()
        .collect();
    if spec["add_receipt"] == true {
        evidence.push(&data["recovery"]);
    }
    let receipts: Vec<_> = evidence
        .into_iter()
        .map(|e| {
            json!({
                "id": e[0], "type": "ParcelAccepted", "source": "carrier-feed",
                "parcel": e[1], "time": stamp(&e[2]),
            })
        })
        .collect();
    let mut acknowledgments = Vec::new();
    if spec["add_ack"] == true {
        let mut ack = data["acknowledgment"].clone();
        ack["type"] = json!("OwnerAccepted");
        ack["source"] = json!("case-service");
        ack["time"] = json!(stamp(&ack["time"]));
        acknowledgments.push(ack);
    }
    Ok(json!({
        "scenario": scenario, "batch": data["batch"], "manifest": data["manifest"],
        "orders": data["orders"], "health": health,
        "version": spec["producer_version"].as_str().unwrap_or("dispatch-1.0"),
        "at": stamp(&spec["at"]), "through": stamp(&spec["through"]),
        "receipts": receipts, "acknowledgments": acknowledgments,
    }))
}

#[derive(Deserialize, PartialEq)]
struct Manifest {
    id: String,
    source: String,
    sealed_at: String,
}

#[derive(Deserialize)]
struct Seal {
    #[serde(flatten)]
    manifest: Manifest,
    batch: String,
    membership: BTreeMap<String, Vec<String>>,
}

fn sealed_manifest() -> &'static Seal {
    static SEAL: OnceLock<Seal> = OnceLock::new();
    SEAL.get_or_init(|| {
        serde_json::from_str(include_str!("../data/manifest.json")).expect("manifest.json")
    })
}

#[derive(Deserialize, Serialize)]
struct Order {
    id: String,
    customer: String,
    parcels: Vec<String>,
}

#[derive(Deserialize, Serialize, PartialEq)]
#[serde(deny_unknown_fields)]
struct Receipt {
    id: String,
    #[serde(rename = "type")]
    kind: String,
    source: String,
    parcel: String,
    time: String,
}

#[derive(Deserialize, Serialize, PartialEq)]
#[serde(deny_unknown_fields)]
struct Acknowledgment {
    id: String,
    #[serde(rename = "type")]
    kind: String,
    source: String,
    order_id: String,
    owner: String,
    time: String,
}

#[derive(Deserialize)]
struct Snapshot {
    scenario: String,
    batch: String,
    manifest: Manifest,
    orders: Vec<Order>,
    health: BTreeMap<String, bool>,
    version: String,
    at: String,
    through: String,
    receipts: Vec<Receipt>,
    acknowledgments: Vec<Acknowledgment>,
}

#[derive(Serialize, PartialEq, Eq, Copy, Clone, Debug)]
#[serde(rename_all = "UPPERCASE")]
pub enum Decision {
    Keep,
    Wait,
    Release,
}

#[derive(Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
enum Status {
    Missing,
    Late,
    OnTime,
    Unverified,
}

#[derive(Serialize)]
struct OrderRow<'a> {
    #[serde(flatten)]
    order: &'a Order,
    status: Status,
    missing: Vec<&'a str>,
    receipts: Vec<&'a Receipt>,
    owner: Option<&'a Acknowledgment>,
}

// Accept only the lab's fixed-width UTC timestamps at second precision. Once
// checked, their lexical order is also chronological, even across midnight.
fn clock(stamp: &str) -> Result<&str, String> {
    const BAD: &str = "Expected a UTC timestamp (YYYY-MM-DDTHH:MM:SSZ)";
    let time = stamp
        .strip_suffix('Z')
        .or_else(|| stamp.strip_suffix("+00:00"))
        .ok_or(BAD)?;
    let shape = b"0000-00-00T00:00:00";
    if time.len() != shape.len()
        || !time.bytes().zip(shape).all(|(a, &b)| {
            if b == b'0' {
                a.is_ascii_digit()
            } else {
                a == b
            }
        })
    {
        return Err(BAD.into());
    }
    let year: i32 = time[..4].parse().map_err(|_| BAD)?;
    let leap = year % 4 == 0 && (year % 100 != 0 || year % 400 == 0);
    let days = match &time[5..7] {
        "01" | "03" | "05" | "07" | "08" | "10" | "12" => "31",
        "04" | "06" | "09" | "11" => "30",
        "02" if leap => "29",
        "02" => "28",
        _ => return Err(BAD.into()),
    };
    if year == 0
        || &time[8..10] == "00"
        || &time[8..10] > days
        || &time[11..13] > "23"
        || &time[14..16] > "59"
        || &time[17..19] > "59"
    {
        return Err(BAD.into());
    }
    Ok(time)
}

fn valid_id(id: &str) -> bool {
    !id.is_empty() && id == id.trim()
}

#[derive(Default)]
struct Problems(Vec<&'static str>);

impl Problems {
    fn flag(&mut self, reason: &'static str) {
        if !self.0.contains(&reason) {
            self.0.push(reason);
        }
    }
    fn any(&self) -> bool {
        !self.0.is_empty()
    }
}

struct Scope<'a> {
    orders: BTreeSet<&'a str>,
    parcels: BTreeSet<&'a str>,
    required: Vec<&'a str>,
}

fn verify_scope<'a>(snap: &'a Snapshot, graph: &'a Graph, problems: &mut Problems) -> Scope<'a> {
    let policy = &graph.policy;
    let seal = sealed_manifest();
    let mut membership = BTreeMap::new();
    let mut orders = BTreeSet::new();
    let mut parcels = BTreeSet::new();
    let mut ambiguous = false;
    for order in &snap.orders {
        let mut ids = order.parcels.clone();
        ids.sort_unstable();
        membership.insert(order.id.clone(), ids);
        ambiguous |= !orders.insert(order.id.as_str()) || order.parcels.is_empty();
        for id in &order.parcels {
            ambiguous |= !parcels.insert(id.as_str());
        }
    }
    if snap.manifest != seal.manifest || snap.batch != seal.batch || membership != seal.membership {
        problems.flag("Order membership or identity differs from the sealed manifest.");
    }
    if graph.version != snap.version {
        problems.flag("Publisher version differs from the approved contract.");
    }
    if snap.orders.is_empty() || snap.manifest.id.is_empty() {
        problems.flag("No sealed demand to reconcile.");
    }
    if policy.authority != "carrier-feed"
        || policy.exception_authority != "case-service"
        || policy.exception_event != "OwnerAccepted"
    {
        problems.flag("Unexpected evidence authority for this contract.");
    }
    if policy.acceptance_event != "ParcelAccepted"
        || !graph
            .events(&policy.authority)
            .contains(&policy.acceptance_event.as_str())
    {
        problems.flag("The graph and custody policy disagree.");
    }
    if !graph
        .events(&policy.exception_authority)
        .contains(&policy.exception_event.as_str())
    {
        problems.flag("The exception authority does not publish the required event.");
    }
    let mut required: Vec<_> = graph
        .nodes
        .iter()
        .filter(|(service, (kind, _))| kind == "service" && !graph.paths(service).is_empty())
        .map(|(service, _)| service.as_str())
        .collect();
    required.sort_by_key(|s| SERVICES.iter().position(|id| id == s));
    if required != SERVICES {
        problems.flag("The dependency map is incomplete or has changed.");
    }
    if ambiguous {
        problems.flag("Manifest identities are missing or ambiguous.");
    }
    Scope {
        orders,
        parcels,
        required,
    }
}

#[derive(Default)]
struct Custody<'a> {
    // One receipt per parcel, keyed independently of the broker's delivery count.
    accepted: BTreeMap<&'a str, (&'a str, &'a Receipt)>,
    duplicates: Vec<&'a str>,
    ignored: Vec<&'a str>,
}

fn verify_custody<'a>(
    snap: &'a Snapshot,
    policy: &Policy,
    scope: &Scope<'_>,
    problems: &mut Problems,
) -> Result<Custody<'a>, String> {
    let sealed = clock(&snap.manifest.sealed_at)?;
    let through = clock(&snap.through)?;
    let mut custody = Custody::default();
    let mut by_id = BTreeMap::new();
    for event in &snap.receipts {
        if event.kind != policy.acceptance_event || event.source != policy.authority {
            custody.ignored.push(&event.id);
            continue;
        }
        let time = clock(&event.time)?;
        if !valid_id(&event.id) || time < sealed || time > through {
            problems.flag("Receipt outside the trusted snapshot or missing an ID.");
            continue;
        }
        if let Some(previous) = by_id.insert(&event.id, event) {
            if previous == event {
                custody.duplicates.push(&event.id);
            } else {
                problems.flag("One receipt ID has conflicting contents.");
            }
            continue;
        }
        if !scope.parcels.contains(event.parcel.as_str()) {
            problems.flag("A carrier receipt is outside the sealed batch.");
            continue;
        }
        // Later scans never erase earlier custody, regardless of arrival order.
        let entry = custody
            .accepted
            .entry(&event.parcel)
            .or_insert((time, event));
        if time < entry.0 {
            *entry = (time, event);
        }
    }
    Ok(custody)
}

fn verify_cases<'a>(
    snap: &'a Snapshot,
    scope: &Scope<'_>,
    problems: &mut Problems,
) -> Result<Vec<(&'a str, &'a Acknowledgment)>, String> {
    let mut by_id = BTreeMap::new();
    let mut cases = Vec::new();
    for ack in &snap.acknowledgments {
        if !valid_id(&ack.id)
            || !scope.orders.contains(ack.order_id.as_str())
            || ack.owner.trim().is_empty()
            || by_id.get(&ack.id).is_some_and(|old| *old != ack)
        {
            problems.flag("An exception has a missing or conflicting identity.");
            continue;
        }
        if by_id.insert(&ack.id, ack).is_none() {
            cases.push((clock(&ack.time)?, ack));
        }
    }
    Ok(cases)
}

fn assess(snap: &Snapshot, graph: &Graph) -> Result<Value, String> {
    let policy = &graph.policy;
    let cutoff = clock(&policy.deadline)?;
    let now = clock(&snap.at)?;
    let through = clock(&snap.through)?;
    if clock(&snap.manifest.sealed_at)? > cutoff || through > now || now < cutoff {
        return Err("Expected a post-cutoff observation and valid source times".into());
    }
    let mut problems = Problems::default();
    let scope = verify_scope(snap, graph, &mut problems);
    if through < now {
        problems.flag("Carrier evidence stops before the decision time.");
    }
    let unhealthy: Vec<_> = scope
        .required
        .iter()
        .copied()
        .filter(|service| snap.health.get(*service) != Some(&true))
        .collect();
    let custody = verify_custody(snap, policy, &scope, &mut problems)?;
    let cases = verify_cases(snap, &scope, &mut problems)?;
    let mut rows = Vec::new();
    for order in &snap.orders {
        let mut missing = Vec::new();
        let mut receipts = Vec::new();
        let mut last = "";
        for parcel in &order.parcels {
            if let Some(&(time, receipt)) = custody.accepted.get(parcel.as_str()) {
                last = last.max(time);
                receipts.push(receipt);
            } else {
                missing.push(parcel.as_str());
            }
        }
        let mut owner = None;
        let status = if !missing.is_empty() {
            Status::Missing
        } else if last > cutoff {
            owner = cases.iter().find_map(|&(time, ack)| {
                (ack.source == policy.exception_authority
                    && ack.kind == policy.exception_event
                    && ack.order_id == order.id
                    && last <= time
                    && time <= now)
                    .then_some(ack)
            });
            Status::Late
        } else {
            Status::OnTime
        };
        rows.push(OrderRow {
            order,
            missing,
            receipts,
            owner,
            status: if problems.any() {
                Status::Unverified
            } else {
                status
            },
        });
    }
    let unconfirmed: Vec<_> = rows
        .iter()
        .flat_map(|row| row.missing.iter().copied())
        .collect();
    let unowned: Vec<_> = rows
        .iter()
        .filter(|row| row.status == Status::Late && row.owner.is_none())
        .map(|row| row.order.id.as_str())
        .collect();
    let complete = rows.iter().filter(|row| row.missing.is_empty()).count();
    let on_time = rows
        .iter()
        .filter(|row| row.status == Status::OnTime)
        .count();
    let (decision, action) = if problems.any() {
        let action = if graph.version != snap.version {
            "Reconcile the policy versions. Keep coverage in place."
        } else {
            "Refresh and validate the evidence. Keep coverage in place."
        };
        (Decision::Wait, action.to_owned())
    } else if !unhealthy.is_empty() || !unconfirmed.is_empty() || !unowned.is_empty() {
        let mut actions = Vec::new();
        if !unhealthy.is_empty() {
            actions.push(format!("Restore {}.", unhealthy.join(", ")));
        }
        if !unconfirmed.is_empty() {
            actions.push(format!(
                "Locate {} and verify carrier custody.",
                unconfirmed.join(", ")
            ));
        }
        if !unowned.is_empty() {
            actions.push(format!("Obtain an owner for {}.", unowned.join(", ")));
        }
        (Decision::Keep, actions.join(" "))
    } else {
        let action = if on_time < rows.len() {
            "Release the backup desk. Keep the late handoff in the performance record."
        } else {
            "Release the backup desk. All orders met the deadline."
        };
        (Decision::Release, action.to_owned())
    };
    let services = scope.required.len();
    Ok(json!({
        "scenario": snap.scenario, "batch": snap.batch, "manifest_id": snap.manifest.id,
        "decision": decision, "action": action, "problems": problems.0,
        "contract": graph.version, "publisher": snap.version, "through": snap.through,
        "deadline": policy.deadline, "at": snap.at, "orders": rows,
        "unhealthy": unhealthy, "healthy": services - unhealthy.len(),
        "services": services, "expected": snap.orders.iter().map(|o| o.parcels.len()).sum::<usize>(),
        "observed": snap.receipts.len(), "unique": custody.accepted.len(),
        "duplicates": custody.duplicates, "ignored": custody.ignored,
        "unconfirmed": unconfirmed, "unowned": unowned,
        "complete": (!problems.any()).then_some(complete),
        "on_time": (!problems.any()).then_some(on_time), "total": rows.len(),
    }))
}

/// Reject malformed snapshots. Use WAIT for well-formed but untrustworthy evidence.
pub fn reconcile(snap: &Value) -> Result<Value, String> {
    let parsed: Snapshot = serde_json::from_value(snap.clone())
        .map_err(|error| format!("Invalid snapshot: {error}"))?;
    assess(&parsed, graph())
}

/// Two deliberately weak baselines next to the actual decision.
pub fn views(result: &Value) -> Value {
    let healthy = result["unhealthy"].as_array().is_some_and(Vec::is_empty);
    let enough = matches!((result["observed"].as_u64(), result["expected"].as_u64()),
        (Some(observed), Some(expected)) if observed >= expected);
    json!({
        "health_only": if healthy { Decision::Release } else { Decision::Keep },
        "health_and_counts": if healthy && enough { Decision::Release } else { Decision::Keep },
        "contract": result["decision"],
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cycles_do_not_add_paths() {
        let mut graph: Graph = serde_json::from_value(arch().clone()).unwrap();
        graph
            .edges
            .push(["handoff".into(), "requires".into(), "fulfilment".into()]);
        assert_eq!(
            graph.trace("carrier-feed"),
            trace_dependency("carrier-feed")
        );
    }

    #[test]
    fn broken_dependencies_block_release() {
        let snap = serde_json::from_value(snapshot("replayed").unwrap()).unwrap();
        for edge in [
            ["handoff", "uses", "carrier-feed"],
            ["cases-api", "emits", "OwnerAccepted"],
            ["acceptance-api", "emits", "ParcelAccepted"],
        ] {
            let mut graph: Graph = serde_json::from_value(arch().clone()).unwrap();
            graph.edges.retain(|candidate| candidate != &edge);
            assert_eq!(assess(&snap, &graph).unwrap()["decision"], "WAIT");
        }
    }
}
