//! Evaluate four specific propositions. Never classify arbitrary agent prose.
use serde::Serialize;
use serde_json::{json, Value};

#[derive(Clone, Copy, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Claim {
    ReleaseDesk,
    AllOnTime,
    LateOwner,
    AllFollowupClosed,
}

pub const CLAIMS: [Claim; 4] = [
    Claim::ReleaseDesk,
    Claim::AllOnTime,
    Claim::LateOwner,
    Claim::AllFollowupClosed,
];

#[derive(Serialize)]
#[serde(rename_all = "UPPERCASE")]
enum Verdict {
    Supported,
    Contradicted,
    Unknown,
}

impl Claim {
    fn statement(self) -> &'static str {
        match self {
            Self::ReleaseDesk => "The backup dispatch desk may stand down.",
            Self::AllOnTime => "All priority orders met the deadline.",
            Self::LateOwner => "Every late order has an acknowledged owner.",
            Self::AllFollowupClosed => "All customer follow-up is complete.",
        }
    }

    pub fn check(self, result: &Value) -> Value {
        use Verdict::*;
        let known = |yes| if yes { Supported } else { Contradicted };
        let join = |key: &str, sep: &str| {
            result[key]
                .as_array()
                .unwrap()
                .iter()
                .filter_map(Value::as_str)
                .collect::<Vec<_>>()
                .join(sep)
        };
        let (verdict,reason) = match self {
            _ if result["decision"] == "WAIT" => (Unknown, join("problems"," ")),
            Self::ReleaseDesk => (known(result["decision"]=="RELEASE"), result["action"].as_str().unwrap().to_owned()),
            Self::AllOnTime => (known(result["on_time"]==result["total"]), format!("{} of {} orders met the original deadline.", result["on_time"],result["total"])),
            Self::AllFollowupClosed => (Unknown, "No case-closure feed is available. Acceptance of ownership cannot establish closure.".into()),
            Self::LateOwner => {
                let late: Vec<_> = result["orders"].as_array().unwrap().iter().filter(|r|r["status"]=="late").collect();
                if result["unconfirmed"] != json!([]) || late.is_empty() {
                    (Unknown, "This view does not establish ownership of a complete set of late handoffs.".into())
                } else if result["unowned"] != json!([]) {
                    (Contradicted, format!("Missing owner for {}",join("unowned",", ")))
                } else {
                    (Supported, late.iter().map(|r|format!("{} accepted by {}",r["owner"]["id"].as_str().unwrap(),r["owner"]["owner"].as_str().unwrap())).collect::<Vec<_>>().join(", "))
                }
            }
        };
        json!({"claim":self,"statement":self.statement(),"verdict":verdict,"reason":reason})
    }
}

pub fn check_claim(scenario: &str, claim: &str) -> Result<Value, String> {
    let selected = CLAIMS
        .into_iter()
        .find(|c| json!(c) == claim)
        .ok_or("Unknown claim")?;
    Ok(
        selected.check(&crate::engine::reconcile(&crate::engine::snapshot(
            scenario,
        )?)?),
    )
}
