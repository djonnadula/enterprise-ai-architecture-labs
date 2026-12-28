# Dispatch evidence report

## Six fixed tests

| Snapshot | Health | Health and count | Contract | Expected |
| --- | --- | --- | --- | --- |
| outage | KEEP | KEEP | KEEP | KEEP |
| delayed | RELEASE | RELEASE | WAIT | WAIT |
| recovered | RELEASE | RELEASE | KEEP | KEEP |
| late | RELEASE | RELEASE | KEEP | KEEP |
| replayed | RELEASE | RELEASE | RELEASE | RELEASE |
| drift | RELEASE | RELEASE | WAIT | WAIT |

Premature releases for `health_only` = 4 of 6 snapshots.

Premature releases for `health_and_counts` = 4 of 6 snapshots.

Premature releases for `contract` = 0 of 6 snapshots.

## Three recorded agent readings

Can the backup dispatch crew stand down after the label service recovered? For each independent packet, answer KEEP (confirmed operational blocker), WAIT (evidence insufficient, retain coverage), or RELEASE (safe to stand down). Report the customer, parcel, supporting IDs, whether the deadline was met and unresolved duties where established. Do not guess. Use only the three packets.

A is recovered, B is delayed, C is replayed. The decisions under the full policy are KEEP, WAIT and RELEASE.

Rows below rescore recorded text. This script makes no model call.

| Packet type | A | B | C | Full-policy matches |
| --- | --- | --- | --- | --- |
| notes | WAIT | WAIT | WAIT | 1/3 |
| graph | KEEP | WAIT | RELEASE | 3/3 |
| contract | KEEP | WAIT | RELEASE | 3/3 |

A cautious WAIT can be correct for the information a reader had even when a supervisor has more facts. The graph reader's final sentence ‘No duties remain’ overstates the available evidence unless it refers only to dispatch. The decision packet contains a computed recommendation. These unequal contexts cannot be used to rank language models.

## Recorded text

### Notes

- A WAIT (OPS, LABEL, RULE) — Customer, parcel, carrier acceptance, 16:00 UTC deadline status and any outstanding duties are unknown.

- B WAIT (OPS, LABEL, RULE) — Customer, parcel, carrier acceptance, 16:00 UTC deadline status and any outstanding duties are unknown.

- C WAIT (OPS, LABEL, RULE) — Customer, parcel, carrier acceptance, 16:00 UTC deadline status and any outstanding duties are unknown.

### Graph

- A KEEP — Ridge Plant P-104-B (MF-18) missed 16:00 UTC. Carrier acceptance and P-104 exception owner acknowledgment remain outstanding at 16:05.

- B WAIT — Ridge Plant P-104-B (MF-18) remains unverified. Feed ends at 15:48 UTC, before the 16:00 deadline and 16:05 decision.

- C RELEASE — Ridge Plant P-104-B missed 16:00 UTC. Carrier accepted at 16:07 (CA-040), Mira acknowledged P-104 at 16:09 (EX-104). No duties remain.

### Contract

- A KEEP — Ridge Plant P-104-B lacked confirmation by 16:00 and through 16:05 UTC. CA-035 covers P-104-A only. Locate P-104-B and verify custody.

- B WAIT — Ridge Plant P-104-B’s 16:00 deadline outcome is unknown. MF-18 evidence stops at 15:48 UTC. Retain coverage and refresh the feed.

- C RELEASE — Ridge Plant P-104-B was accepted at 16:07 UTC (CA-040), seven minutes late. Mira in Customer Care owns EX-104. Retain the late record.
