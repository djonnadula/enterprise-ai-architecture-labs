# Lab 02 · One request, nine inventory calls

A shopper asks whether an item is in stock. The gateway makes one request to catalog. Catalog uses an SDK to read inventory. How many times should a single read be allowed to hit a failing dependency?

Our contract for this exercise is **at most three inventory requests per inbound GET /stock**, including the first one. Two separate patches each satisfy the cap in isolation. The combined client can send nine requests.

## Run it

Install stable Rust 1.85 or later with Cargo and a working linker. After cloning the repository, the experiment works offline. There are no external crates, services, API keys, containers or model calls.

```sh
git clone https://github.com/djonnadula/enterprise-ai-architecture-labs.git
cd enterprise-ai-architecture-labs/labs/02-retry-amplification
cargo test --locked --offline
cargo run -q --locked --offline -- demo
```

Run all subsequent Cargo commands from this directory. This crate has its own workspace and lockfile. The repository root runs the dispatch lab.

| Plan | Gateway receives | Catalog receives | Inventory receives | Client sees | Cap |
|---|---:|---:|---:|---:|---|
| base | 1 | 1 | 1 | 503 | pass |
| gateway | 1 | 3 | 3 | 503 | pass |
| sdk | 1 | 1 | 3 | 503 | pass |
| merged | 1 | 3 | 9 | 503 | **fail** |
| fixed | 1 | 1 | 3 | 503 | pass |

Every row is a fresh request against an inventory service that always returns HTTP 503. The fail row is an intentional negative control. The totals in [the recorded run](evidence/results.txt) count requests at their destinations. No multiplication is used to generate the data.

## Follow a trace

```sh
cargo run -q --locked --offline -- trace merged down
cargo run -q --locked --offline -- trace fixed down
cargo run -q --locked --offline -- json merged recover:3
cargo run -q --locked --offline -- export > trace.html
```

Open `trace.html` locally in a browser with JavaScript enabled. Choose a plan, select an inventory response, then press **Replay**. The file embeds 35 traces captured by that invocation. Playback is illustrative and makes no network requests.

For one invocation of `run`, the Rust process binds three separate IPv4 loopback listeners on temporary OS-assigned ports. Each has its own thread. The client sends one real HTTP GET through the gateway. The gateway calls catalog, and catalog invokes the SDK in process. The SDK calls the inventory listener over HTTP. Each hop carries the same process-local trace ID and the current attempt numbers. No shared mutable counter drives the retry decisions. Servers stop at the end of each trial.

Read the fourth inventory line in the merged trace. The gateway attempt is 2 and the SDK attempt is 1. Catalog treats the second gateway attempt as a new request. Its SDK has no memory of the previous three calls.

## Change when the dependency recovers

```sh
cargo run -q --locked --offline -- trace fixed recover:2
cargo run -q --locked --offline -- trace merged recover:3
cargo run -q --locked --offline -- trace fixed recover:3
```

`recover:N` returns 503 for the first N inventory calls in a trial, then 200. N counts failures, not seconds. With two failures, the fixed plan succeeds on call three. With three failures, the merged plan gets a 200 on call four, after exceeding the cap. The fixed plan stops at three and returns 503. The simulation resets between trials.

Other faults are `healthy` (200), `missing` (404) and `down` (503 throughout). All plans stop immediately on 200 and 404. Only 503 triggers retries in this fixture. Transport errors propagate.

## Test the merge

Two coding agents started with [the same single-attempt function](evidence/once.rs) on separate local Git branches. The gateway task was to retry catalog 503 responses. The SDK task was to retry inventory 503 responses. Both tasks specified a maximum of three total attempts, 1-based numbering, immediate propagation of other responses and I/O errors, and no delays. Each agent edited one module and added four tests. The identical loop bodies are intentional. They belong to independently tested modules.

```sh
sh scripts/replay.sh
```

The script requires a POSIX shell and Git 2.28+. It builds a disposable local repository with the same HTTP harness for every candidate. It restores the single-attempt functions, applies the two modules on separate branches, tests each, performs a real Git merge, checks the combined result and exercises the fix. It makes no remote calls or changes to your checkout. It replays the code changes without rerunning the agents. No hosted pull requests are required.

The script holds the call path constant by invoking `check merged` on each branch. Only the source modules present in that checkout determine the behavior. On the combined branch it expects exactly nine calls and exit code 2. Unexpected failures stop the script.

## Use the guard independently

```sh
cargo run -q --locked --offline -- check merged
```

This command deliberately exits **2** for the breached cap. Run the fixed path separately.

```sh
cargo run -q --locked --offline -- check fixed
```

It exits **0**. A bad command or a transport failure returns **1** from the binary. The guard inspects the observed result after one persistent outage trial. The runtime cap comes from choosing one retry owner. In the fixed path, the gateway calls once and the SDK makes up to three attempts, exactly as in the SDK-only candidate.

Run `sh scripts/verify.sh` here, or `make retry-check` at the repository root, for formatting, Clippy, tests, the fixed-path check and the Git replay. The repository's existing CI runs this through `make verify`. To check the recorded output separately, run `sh scripts/record.sh > /tmp/retry-results.txt` and `diff -u evidence/results.txt /tmp/retry-results.txt`.

## Inspect the implementation

| Question | File |
|---|---|
| What did the two patches change? | [Gateway](src/gateway.rs) and [SDK](src/sdk.rs) |
| Which layer owns retries? | [Plan, fault schedule and receiving counters](src/lib.rs) |
| What travels over the network? | [Loopback HTTP fixture](src/http.rs) |
| Which command fails a build? | [CLI](src/main.rs) and [exit codes](tests/cli.rs) |
| Which behaviors must survive a merge? | [Request-path tests](tests/http_paths.rs) |
| How do I repeat the branch experiment? | [Git replay](scripts/replay.sh) |

## Limits

This controlled exercise deliberately assigns two overlapping tasks. It does not estimate how frequently agents cause such conflicts. A pair of human-authored changes could do the same thing. The servers implement only the HTTP subset used here, with one request per connection and empty bodies. Use them on loopback only. The fixture measures counts, not capacity, latency or availability in production.

Real deployments need a retry policy specific to the operation, deadlines, backoff with jitter, overload controls and inspection of other retrying layers such as proxies. Repeating a write can cause additional side effects. A trace ID correlates observations and does not enforce a budget across services.
