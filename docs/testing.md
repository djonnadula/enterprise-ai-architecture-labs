# Reproduce the dispatch lab

Start in the directory that contains `Cargo.toml`. Use a current stable Rust toolchain, Cargo and a system linker. These commands use a POSIX shell. The Cargo commands also work in PowerShell. The examples use synthetic data and require no model credentials.

## 1. Build and verify

```sh
rustc --version
cargo --version
cargo fetch --locked
cargo test --locked
cargo run --locked -- experiment --check
cargo run --locked -- export out/Dashboard.html
```

The first fetch normally needs access to crates.io. Once all locked dependencies are available, add `--offline` before the argument separator, as in `cargo run --locked --offline -- serve`. The compiled application embeds the fixtures and web assets. Rebuild after editing them.

Expect successful tests, a dispatch evidence report and a nonempty `out/Dashboard.html`. Open that file with the server stopped and switch between the six snapshots. If the page shows its heading but no order register, check whether the browser allows JavaScript for local files.

With Make installed, `make verify` runs the tests, report check and export. `make lint` runs the following optional development checks with rustfmt and Clippy.

```sh
cargo fmt --all -- --check
cargo clippy --locked --all-targets -- -D warnings
```

## 2. Test the service separately

Start the local HTTP service in one terminal.

```sh
cargo run --locked -- serve --host 127.0.0.1 --port 8787
```

Open [Dispatch Desk](http://127.0.0.1:8787/). In a second terminal in the project root, run the health probe and inspect three business answers.

```sh
cargo run --locked -- health
curl -fsS 'http://127.0.0.1:8787/api/assessment?scenario=recovered'
curl -fsS 'http://127.0.0.1:8787/api/order?scenario=replayed&order_id=P-104'
curl -fsS 'http://127.0.0.1:8787/api/claim?scenario=replayed&claim=all_followup_closed'
```

The probe should print `ok`. The three requests should show KEEP with P-104-B unconfirmed, a late order owned by Mira and an UNKNOWN verdict for follow-up closure. The probe targets 127.0.0.1 on port 8787. If that port is occupied, start the server with `--port 8788` and use `curl -fsS http://127.0.0.1:8788/health` instead.

Compare the dashboard and the assessment endpoint against all six cases. Change the `scenario` parameter for each request.

| Snapshot | Expected | Evidence to inspect |
| --- | --- | --- |
| `outage` | KEEP | The label service is unavailable. |
| `delayed` | WAIT | At 16:05 UTC the carrier feed covers only through 15:48. |
| `recovered` | KEEP | Ten messages cover nine parcels. CA-032 repeats and P-104-B lacks a receipt. |
| `late` | KEEP | CA-040 confirms P-104-B at 16:07. Its exception has no owner yet. |
| `replayed` | RELEASE | Mira accepts EX-104 at 16:09. Seven of eight orders met the deadline. |
| `drift` | WAIT | The publisher and approved contract versions differ. |

WAIT and KEEP both retain coverage. With WAIT, the evidence is insufficient to decide. With KEEP, the team has an identified problem to resolve. Press Ctrl+C in the first terminal when finished.

## 3. Verify the recorded experiment

```sh
cargo run --locked -- ask notes recovered
cargo run --locked -- trial graph
cargo run --locked -- trial contract
cargo run --locked -- experiment --check
```

The first command returns one case. Each `trial` command prints the prompt and three cases. The final command compares regenerated JSON values and report text with the files in [evidence](../evidence/). It reads the checked-in replies from the original exercise and scores the decision words without calling a model. Read the [method](experiment.md) before treating a match as a measure of quality.

A changed baseline deserves investigation. Check the working directory and inspect the changed fixtures, policy, expected decisions and recorded replies. Only use `cargo run --locked -- experiment --write` when intentionally replacing the files in `evidence/` with reviewed results. Inspect `git diff -- evidence` afterward. A changed policy needs a fresh trial if you want to draw conclusions about agents using that policy.

## 4. Check the optional container

Stop any service already bound to port 8787. Use Docker with a Compose v2 plugin that supports `--wait`. The build needs access to its base images and locked crates unless cached. The final image contains the compiled application on Debian. Run repository checks such as `experiment --check` from the source tree, where the saved evidence files are available.

```sh
docker compose config
docker compose up --build --wait --wait-timeout 60
docker compose ps
curl -fsS http://127.0.0.1:8787/health
docker compose exec -T dispatch id -u
```

Expect a healthy service, a JSON status of `ok` and user ID 65532. The process listens on all interfaces inside the container. [Compose](../compose.yaml) publishes the port only on the host loopback interface. The container has a read-only filesystem and drops Linux capabilities. No source directories are mounted. To inspect the logs and stop the container, run the following.

```sh
docker compose logs dispatch
docker compose down
```

The Make shortcuts are `make up` and `make down`.

## 5. Inspect automation

The [workflow](../.github/workflows/test.yml) runs on pushes, pull requests and manual dispatch. The Rust job checks formatting, Clippy, tests, saved evidence and HTML export. The separate Compose job checks the health probe, published dashboard, two JSON decisions and the non-root user. Review both job results to verify your environment.
