# An optional Codex investigation

The web demo and the local rules work without a model. An MCP client can also ask
the same questions through five read-only tools. The adapter only reads local
synthetic scenarios and returns evidence over standard input and output. It
doesn't change dispatch records, initiate a recovery, or listen on a network
port. A connected AI client may send prompts and tool results to its model
provider, consume credits and require sign-in. Use the synthetic data as supplied.

## 1. Build the binary and test the adapter

Run these commands in the repository root. Cargo fetches the locked crates on
the first build if they are missing from the local cache.

```sh
cargo build --locked --release
cargo test --locked --offline --test mcp
```

The tests start the compiled Rust program as a child process, send MCP requests
over its standard input and inspect its replies. They cover malformed requests,
the initialization handshake, per-request discovery and every scenario. Once
the crates are available, you can run them without a model, API key or server.

To inspect one exchange directly from a POSIX shell, use this command.

```sh
printf '%s\n' '{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"_meta":{"io.modelcontextprotocol/protocolVersion":"2026-07-28","io.modelcontextprotocol/clientCapabilities":{}},"name":"explain_order","arguments":{"scenario":"recovered","order_id":"P-104"}}}' | ./target/release/dispatch-desk mcp
```

Find `result.structuredContent.order.missing`. It should contain `P-104-B`.
The process exits when its input pipe closes. If you launch it manually and
see an empty terminal, it is waiting for the client to write a JSON line.

## 2. Connect the Codex CLI

Run `codex mcp list` first. If `architecture-lab` is already taken, use a
different name throughout. Register the compiled binary using its absolute path
so the CLI can launch it from another directory.

```sh
codex mcp add architecture-lab -- "$PWD/target/release/dispatch-desk" mcp
codex mcp get architecture-lab
codex mcp list
```

For Windows PowerShell, use this registration command.

```powershell
codex mcp add architecture-lab -- "$PWD\target\release\dispatch-desk.exe" mcp
```

If you customized Cargo's target directory, substitute the actual release
binary path. Look for an enabled server using `stdio`. Registration checks
configuration only. Start a new Codex session and inspect the available tools
with `/mcp`. Rebuild and restart the client after changing any fixture since the
data is compiled into the binary.

## 3. Ask a question that spans systems

Start a fresh session in an empty working directory to keep repository source
and expected answers out of the prompt. Ask the following.

> Use only the architecture-lab MCP tools. Can the backup dispatch team stand
> down after the label service recovered? Inspect scenario recovered. Show the
> dependency path, the evidence for the decision and any outstanding commitment.
> Look at the history for P-104. Compare delayed, late and replayed. Distinguish
> when something happened from when a system learned about it. Cite the tool
> calls and identifiers that support your answer. State what remains unknown.
> Do not read repository files or issue any operational commands.

A reproducible investigation can use the following tool arguments.

| Tool | JSON arguments | Question |
| --- | --- | --- |
| `list_scenarios` | `{}` | Which snapshots are available? |
| `trace_dependency` | `{"service":"label-service"}` | Which business process depends on this service? |
| `compare_views` | `{"scenario":"recovered"}` | Where do the available views disagree? |
| `assess_dispatch` | `{"scenario":"recovered"}` | What should the backup team do? |
| `explain_order` | `{"scenario":"recovered","order_id":"P-104"}` | Which parcel evidence is missing? |

Repeat `assess_dispatch` and `explain_order` with the other scenario names.
These are independent snapshots. Selecting `replayed` reads a recorded recovery
state. It doesn't execute a replay.

## 4. Check the agent's reasoning

- In `outage`, keep the backup team on duty. In `recovered`, a working label
  service still leaves P-104-B unaccounted for. A repeated CA-032 for P-102-A
  makes ten rows look like ten parcels. The manifest calls for ten distinct
  handoffs, and the feed proves only nine.
- In `delayed`, the evidence needed to make a decision is incomplete. In
  `drift`, a changed contract also prevents a reliable decision.
- Compare `late` and `replayed`. Look for the late handoff, its visibility to
  dispatch and the named owner of the exception. CA-040 records acceptance
  at 16:07 UTC. EX-104 records a handoff to Mira in Customer care at 16:09.
  At that point all eight orders are accounted for, seven met the 16:00
  deadline and the backup team can leave. A replay cannot move the late
  acceptance back in time. EX-104 proves that Mira owns the follow-up. The
  lab includes no evidence of case closure.

For a real model evaluation, record the prompt, model version, actual tool
arguments, outputs and unsupported claims for each run. A passing adapter test
says nothing about a model's ability to choose the right tools on its own.

## 5. Remove the optional integration

```sh
codex mcp remove architecture-lab
```

Remove just the registration you created. Register the new absolute path if
the checkout moves.

## Scope and references

The adapter implements a small synchronous subset for one trusted local client.
Requests are newline-delimited UTF-8 JSON, limited to one MiB. There is no
remote authentication, general JSON Schema validator, subscription service,
or long-running background job. Argument validation is handled by the local
tools. For networked or multi-tenant deployments use a maintained SDK with
access controls, quotas and request cancellation.

- [Codex MCP setup](https://developers.openai.com/codex/mcp)
- [MCP stdio transport](https://modelcontextprotocol.io/specification/2026-07-28/basic/transports/stdio)
- [Discovery and per-request metadata](https://modelcontextprotocol.io/specification/2026-07-28/server/discover)
- [Tool listing and invocation](https://modelcontextprotocol.io/specification/2026-07-28/server/tools)
- [Earlier clients using initialize](https://modelcontextprotocol.io/specification/2025-11-25/basic/lifecycle)
