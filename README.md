# Enterprise AI Architecture Labs

Also in this repository · [Lab 02 · One request, nine inventory calls](labs/02-retry-amplification/)

## 01 · Can the backup dispatch team stand down?

At 16:05 UTC, all six service indicators are green. Ten carrier messages have arrived for ten expected parcels. The warehouse supervisor wants to send the backup crew home.

Open the register and count parcel IDs. The same receipt, CA-032, arrived twice. One parcel for Ridge Plant still has no proof of handoff.

This Rust lab lets you investigate that decision as a supervisor, trace it to the business rules as an engineer and compare three recorded agent responses. It runs on synthetic data. The dashboard, local API and optional agent tools share one decision engine.

![Dispatch desk showing a recovered service and one incomplete order](docs/img/desk.png)

### Run the desk

From the folder containing `Cargo.toml`, use a current stable Rust toolchain with Cargo and a system linker. The first build uses the network to fetch the versions in [Cargo.lock](Cargo.lock) unless the dependencies are already available locally.

```sh
cargo run --locked -- serve
```

Open [the local desk](http://127.0.0.1:8787/). Press Ctrl+C to stop. The application embeds its fixtures and web assets in the executable. The local exercise requires no database, model account or API key.

For an offline page, run the following from the same folder and open `out/Dashboard.html` in a browser with JavaScript enabled.

```sh
cargo run --locked -- export out/Dashboard.html
```

Both pages contain the six computed snapshots. Changing the selection in a browser only switches views. The running server also answers independent JSON requests. For Docker, use `docker compose up --build` and stop with `docker compose down`. See [testing and setup](docs/testing.md) for checks and troubleshooting.

### Five minutes at the desk

1. In **Decision**, choose **Service restored** and select **P-104**. One receipt covers P-104-A. Expand the carrier messages below the register to find the duplicate and identify the missing parcel.
2. Switch to **Feed delayed**. The same ten rows now come from a source complete only through 15:48. Which conclusion can you still defend at 16:05?
3. Select **Parcel accepted** and then **Owner confirmed**. Watch the recommendation change when Mira accepts EX-104. The on-time count stays at seven of eight orders.
4. Choose **Policy mismatch**. Compare the policy and publisher versions.
5. In **Business map**, compare **Label service** and **Carrier feed**. Which event can establish physical custody? Who owns its interface?
6. In **Agent trial**, select **Owner confirmed**. Read the graph reader’s final sentence alongside the four claim checks. What proof would you need to say that all customer follow-up is complete?

![The repeated receipt hides an unconfirmed parcel](docs/img/receipts.gif)

### Inspect the experiment

```sh
cargo test --locked
cargo run --locked -- experiment --check
cargo run --locked -- ask graph recovered
cargo run --locked -- ask contract replayed
cargo run --locked -- trial notes
```

`ask` shows one snapshot. `trial` presents three cases in a single view. Both support `notes`, `graph` and `contract`. The notes reader gets three retrieved documents. The graph reader gets raw records and dependencies. The contract reader gets a computed recommendation and supporting evidence.

Three coding-agent sessions read packets from an earlier Python prototype. Rust now regenerates the structured packets and scores the [recorded replies](data/trial.json). Running the commands above makes no new model calls. The readers had different evidence and only three cases each, so the scores cannot rank models. Read the [method](docs/experiment.md) and [results](evidence/results.md).

To ask a new question, follow the [Codex and MCP guide](docs/agent.md). It connects an agent to five read-only tools over standard input and output. An external agent client may require its own credentials and incur inference charges.

### Query the running service

All examples use GET on the default loopback address. Click a route with the server running or pass the URL in quotes to `curl`.

| Route | Inspect |
| --- | --- |
| [/health](http://127.0.0.1:8787/health) | Server availability |
| [/api/scenarios](http://127.0.0.1:8787/api/scenarios) | Snapshot identifiers |
| [/api/assessment?scenario=recovered](http://127.0.0.1:8787/api/assessment?scenario=recovered) | Recommendation, source coverage, unresolved work and receipt IDs |
| [/api/order?scenario=replayed&order_id=P-104](http://127.0.0.1:8787/api/order?scenario=replayed&order_id=P-104) | Parcel and case records for one order |
| [/api/dependency?service=carrier-feed](http://127.0.0.1:8787/api/dependency?service=carrier-feed) | Paths, interface, owner and accepted evidence |
| [/api/compare?scenario=late](http://127.0.0.1:8787/api/compare?scenario=late) | Two simplified rules and the full decision |
| [/api/evidence?scenario=delayed&view=notes](http://127.0.0.1:8787/api/evidence?scenario=delayed&view=notes) | Evidence in one of the three views |
| [/api/claim?scenario=replayed&claim=all_followup_closed](http://127.0.0.1:8787/api/claim?scenario=replayed&claim=all_followup_closed) | Verdict and reason for one of four predefined claims |

### Read the code

| Question | Start here |
| --- | --- |
| Who owns each dependency? | [Business map and policy](data/architecture.json) |
| Which parcels were promised and which were observed? | [Sealed manifest](data/manifest.json) and [dispatch fixtures](data/dispatch.json) |
| What makes a handoff valid? | [Reconciliation](src/engine.rs) and [claim checks](src/claims.rs) |
| What did each reader see? | [Evidence views](src/context.rs) and [experiment](src/experiment.rs) |
| How do clients reach the engine? | [Tool definitions](src/tools.rs), [HTTP](src/http.rs) and [MCP](src/mcp.rs) |
| How would a new rule change the outcome? | [Architecture and exercises](docs/architecture.md) |

### Scope and credit

The six services are simulated. The application has no persistent state, user authentication or integration with a warehouse. Keep it on a local machine with fictional data. The manifest is a separate reference file that an editor can change. Source authenticity and completeness are assumptions.

Devaraj Jonnadula built this teaching lab with AI assistance. Gary Stafford’s [When AI Agents Need an Ontology and a Semantic Layer](https://blog.latentthoughts.com/when-ai-agents-need-an-ontology-and-a-semantic-layer) inspired the comparison of evidence and decision rules.

## 02 · One request, nine inventory calls

Two coding agents added retries to separate clients. Each change passed in isolation. Run the [Rust retry lab](labs/02-retry-amplification/) to see the merged trace, compare the single-owner fix and try a recovery on call four.

```sh
cd labs/02-retry-amplification
cargo run --offline --locked -- demo
```

Lab 02 is an independent crate with no external dependencies. From the repository root, `make retry-check` runs its tests and local Git replay. The existing `make verify` target now checks both labs.
