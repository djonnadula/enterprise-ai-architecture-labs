//! Five read-only operations. The same field definitions drive the schema
//! presented to a caller and the validation applied before any lookup.
use crate::engine::{
    arch, batch, reconcile, snapshot, trace_dependency, views, SCENARIOS, SERVICES,
};
use serde_json::{json, Map, Value};

struct Tool {
    name: &'static str,
    description: &'static str,
    // Every field is a required string. An empty slice means any string.
    fields: &'static [(&'static str, &'static [&'static str])],
}

const TOOLS: &[Tool] = &[
    Tool {
        name: "list_scenarios",
        description: "List the six independent synthetic snapshots.",
        fields: &[],
    },
    Tool {
        name: "assess_dispatch",
        description:
            "Evaluate backup desk release. WAIT means keep coverage pending reliable evidence.",
        fields: &[("scenario", &SCENARIOS)],
    },
    Tool {
        name: "explain_order",
        description:
            "Show the customer, expected parcel IDs, carrier evidence and exception owner.",
        fields: &[("scenario", &SCENARIOS), ("order_id", &[])],
    },
    Tool {
        name: "trace_dependency",
        description: "Trace one service to the objective, owner, interfaces, metrics and events.",
        fields: &[("service", &SERVICES)],
    },
    Tool {
        name: "compare_views",
        description: "Compare two deliberately naive baselines and the authorized business rule.",
        fields: &[("scenario", &SCENARIOS)],
    },
];

pub fn catalog() -> Vec<Value> {
    TOOLS
        .iter()
        .map(|tool| {
            let mut fields = Map::new();
            let mut required = Vec::new();
            for &(name, choices) in tool.fields {
                let mut field = json!({"type":"string"});
                if !choices.is_empty() {
                    field["enum"] = json!(choices);
                }
                fields.insert(name.to_owned(), field);
                required.push(name);
            }
            json!({
                "name": tool.name,
                "description": tool.description,
                "inputSchema": {
                    "type": "object", "properties": fields,
                    "required": required, "additionalProperties": false
                }
            })
        })
        .collect()
}

pub(crate) fn known(name: &str) -> bool {
    TOOLS.iter().any(|tool| tool.name == name)
}

pub fn invoke(name: &str, args: &Value) -> Result<Value, String> {
    let tool = TOOLS
        .iter()
        .find(|tool| tool.name == name)
        .ok_or("Unknown tool")?;
    let fields = args.as_object().ok_or("Expected object arguments")?;
    if fields.len() != tool.fields.len() {
        return Err("Missing or unexpected arguments".into());
    }
    let string = |key: &str| {
        fields
            .get(key)
            .and_then(Value::as_str)
            .ok_or_else(|| format!("Invalid {key}"))
    };
    for &(key, choices) in tool.fields {
        let value = string(key)?;
        if !choices.is_empty() && !choices.contains(&value) {
            return Err(format!("Invalid {key}"));
        }
    }
    match name {
        "list_scenarios" => {
            let scenarios =
                SCENARIOS.map(|id| json!({"id":id, "title":batch()["scenarios"][id]["title"]}));
            return Ok(json!({"scenarios":scenarios}));
        }
        "trace_dependency" => return trace_dependency(string("service")?),
        _ => {}
    }

    let scenario = string("scenario")?;
    let result = reconcile(&snapshot(scenario)?)?;
    match name {
        "assess_dispatch" => Ok(result),
        "compare_views" => Ok(json!({
            "scenario": scenario, "decisions": views(&result), "rule": arch()["policy"]["rule"]
        })),
        "explain_order" => {
            let id = string("order_id")?;
            let row = result["orders"]
                .as_array()
                .ok_or("Invalid assessment")?
                .iter()
                .find(|row| row["id"] == id)
                .ok_or("Unknown order")?;
            Ok(json!({
                "scenario":scenario, "decision":result["decision"], "manifest_id":result["manifest_id"],
                "order":row, "problems":result["problems"]
            }))
        }
        _ => Err("Unknown tool".into()),
    }
}
