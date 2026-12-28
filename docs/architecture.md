# What a dispatch decision proves

At 16:09, Mira accepts the late case. The supervisor can release the backup team. The order still missed its deadline, and the record says nothing about whether anyone contacted the customer. This lab keeps those three questions separate.

## From a business promise to an event

The [map](../data/architecture.json) names the objective, capability, processes, services, interfaces, events, owners and measure. An edge has a direction and a specific meaning. For example, the handoff process **uses** the carrier feed. That service **exposes** the acceptance interface, which **emits** a ParcelAccepted event.

| Process | Service | Evidence | What the evidence establishes |
| --- | --- | --- | --- |
| Freeze the priority batch | Order register and packing manifest | OrderAccepted and ManifestSealed | The expected order and parcel identities |
| Prepare parcels | Label service | LabelPrinted | A label exists |
| Confirm custody | Carrier feed | ParcelAccepted | A named parcel reached the carrier at a particular time |
| Assign late cases | Exception desk | OwnerAccepted | A named person accepted responsibility for an order |

[The engine](../src/engine.rs) traverses `requires` and `uses` links from the objective. It follows `exposes`, `emits` and `owned_by` links to explain a service. It checks the policy’s named authorities before trusting custody and assignment records. The dispatch API is itself a required service. Its response summarizes the source evidence.

A dependency identifies where to investigate. It cannot tell us whether the label outage caused a late handoff. Carrier integration maintains the carrier interface, dispatch operations owns the staffing decision and customer care owns an accepted exception.

## From a snapshot to an action

```mermaid
flowchart TD
  A["Snapshot and approved policy"] --> B{"Input valid?"}
  B -->|No| E["Return an error"]
  B -->|Yes| C["Reconcile orders and events"]
  D["Sealed manifest"] --> C
  C --> F{"Evidence usable?"}
  F -->|No| W["WAIT"]
  F -->|Yes| G{"All services healthy?"}
  G -->|No| K["KEEP"]
  G -->|Yes| H{"Every parcel accepted?"}
  H -->|No| K
  H -->|Yes| I{"Every late order assigned?"}
  I -->|No| K
  I -->|Yes| R["RELEASE"]
```

The diagram shows decision priority. The engine can report several operational blockers in one result.

1. **Load one observation.** Each [fixture](../data/dispatch.json) represents an independent view of batch EAST-0618 on 18 June 2026. The lab assumes a single sealed batch and a post-cutoff decision. Serde reads the snapshot into Rust types. Invalid timestamps or an observation before the cutoff return an error.
2. **Check the scope.** The working order list must match the [sealed manifest](../data/manifest.json) for batch, seal, source, order IDs and parcel membership. Missing or ambiguous identities undermine the whole count.
3. **Check the clock and contract.** The carrier source declares how far its data is complete in `through`. A recent event alone cannot prove completeness. If coverage stops before `at`, or the producer uses a different version from the approved one, the supervisor must wait.
4. **Reconcile custody.** Take only ParcelAccepted receipts from the carrier feed within the trusted interval. Index deliveries by event ID. An identical repeat is harmless. A conflicting repeat makes the evidence unreliable. Separately index accepted parcels by parcel ID and retain the earliest valid receipt for each.
5. **Measure the promise.** The handoff time for a complete order is the latest of its parcels’ first acceptance times. The order meets the commitment only if every parcel has arrived by 16:00 UTC, including exactly 16:00.
6. **Assign late work.** Require a valid OwnerAccepted event from the exception desk for each late order. The acknowledgment must fall between that order’s final handoff and the observation time, inclusive.

`Decision::Wait` keeps coverage in place until someone fixes the evidence. `Decision::Keep` retains coverage while the team handles a known operational problem. `Decision::Release` permits the backup team to leave. Only a supervisor can act on the recommendation.

## Follow one order

Ridge Plant needs both P-104-A and P-104-B. CA-035 establishes custody of the first parcel at 15:40. CA-032 belongs to another order, P-102, so receiving that message twice adds no evidence for P-104-B. At 16:07, CA-040 supplies the second handoff. The later of 15:40 and 16:07 is 16:07. The order missed its deadline by seven minutes.

EX-104 arrives at 16:09. The [claim checker](../src/claims.rs) answers four precise questions for this snapshot.

| Claim key | Result | Reason |
| --- | --- | --- |
| `release_desk` | SUPPORTED | Services are healthy, all parcels are accounted for and the late case has an owner. |
| `all_on_time` | CONTRADICTED | Only seven of eight orders were on time. |
| `late_owner` | SUPPORTED | Mira accepted EX-104 after the handoff. |
| `all_followup_closed` | UNKNOWN | The lab has no closure event. |

The four checks operate on predefined propositions. They cannot determine the intended meaning of arbitrary agent prose. The [experiment](experiment.md) explains why that distinction matters.

## Try a counterexample in Rust

What if the acknowledgment carried a time before the final handoff? In a working copy, save this test as `tests/early_ack.rs`. It changes one in-memory snapshot and leaves the fixtures untouched.

```rust
use dispatch_desk::engine::{reconcile, snapshot};
use serde_json::json;

#[test]
fn ownership_must_follow_the_handoff() {
    let mut sample = snapshot("replayed").unwrap();
    let before = reconcile(&sample).unwrap();
    assert_eq!(before["decision"], "RELEASE");

    sample["acknowledgments"][0]["time"] = json!("2026-06-18T16:06:00Z");
    let after = reconcile(&sample).unwrap();
    assert_eq!(after["decision"], "KEEP");
    assert_eq!(after["unowned"], json!(["P-104"]));
    assert_eq!(after["on_time"], before["on_time"]);
}
```

Run `cargo test --locked --test early_ack`. Now try 16:07. The time matches the final handoff, so the assertions about staffing and ownership need to expect RELEASE and an empty list. The on-time count remains seven.

## Where the simulation ends

The fixtures stand in for six services. There are no cancellations, cross-day shipments or live event subscriptions. Source identity, the separate manifest and the coverage declaration are trusted inputs. Anyone with write access can edit the fixtures and compile a different binary.

For a second exercise, define a CustomerContacted event with an authorized source, order ID and timestamp. First write a failing test for a late case with an owner and no contact. Decide how the rule handles stale contact data and duplicate events. Preserve the original deadline count in every branch.
