use retry_lab::{run, Fault, Plan, Trace, BUDGET, PLANS};
use std::{env, io, process::ExitCode};

const HELP: &str = "retry-lab [demo | trace PLAN FAULT | json PLAN FAULT | check PLAN | export]
  PLAN    base, gateway, sdk, merged, fixed
  FAULT   down, healthy, missing, recover:N (N initial 503s, 0..255)
  check   exit 0 within budget, 2 for a breach, 1 on errors
  export  write a self-contained HTML replay of 35 requests to stdout";

fn bad() -> io::Error {
    io::Error::new(io::ErrorKind::InvalidInput, HELP)
}
fn plan(s: &str) -> io::Result<Plan> {
    PLANS.into_iter().find(|p| p.name() == s).ok_or_else(bad)
}
fn fault(s: &str) -> io::Result<Fault> {
    match s {
        "down" => Ok(Fault::Down),
        "healthy" => Ok(Fault::Healthy),
        "missing" => Ok(Fault::Missing),
        _ => s
            .strip_prefix("recover:")
            .and_then(|n| n.parse().ok())
            .map(Fault::RecoverAfter)
            .ok_or_else(bad),
    }
}
fn line(t: &Trace) {
    println!(
        "{:8} {:>7} {:>7} {:>9} {:>5}   {}",
        t.plan.name(),
        t.gateway,
        t.catalog,
        t.calls.len(),
        t.status,
        if t.within_budget() { "PASS" } else { "FAIL" }
    );
}
fn trace(t: &Trace) {
    println!(
        "GET /stock   trace={}   plan={}   fault={}",
        t.id,
        t.plan.name(),
        t.fault.label()
    );
    println!("call   gateway attempt   SDK attempt   inventory");
    for (n, c) in t.calls.iter().enumerate() {
        println!(
            "{:>4} {:>17} {:>13} {:>11}",
            n + 1,
            c.gateway,
            c.sdk,
            c.status
        );
    }
    println!(
        "gateway={} catalog={} inventory={} final={} budget={}/{} {}",
        t.gateway,
        t.catalog,
        t.calls.len(),
        t.status,
        t.calls.len(),
        BUDGET,
        if t.within_budget() { "PASS" } else { "FAIL" }
    );
}
fn export() -> io::Result<()> {
    let mut rows = Vec::new();
    for p in PLANS {
        for f in [
            Fault::Down,
            Fault::Healthy,
            Fault::Missing,
            Fault::RecoverAfter(1),
            Fault::RecoverAfter(2),
            Fault::RecoverAfter(3),
            Fault::RecoverAfter(8),
        ] {
            rows.push(run(p, f)?.json());
        }
    }
    print!(
        "{}",
        include_str!("trace.html").replace("__TRACE_DATA__", &format!("[{}]", rows.join(",")))
    );
    Ok(())
}
fn command(args: &[String]) -> io::Result<ExitCode> {
    match args {
        [] => return command(&["demo".into()]),
        [op] if op == "demo" => {
            println!("One GET /stock per row. Inventory always returns 503. Cap = {BUDGET} calls.");
            println!("plan     gateway catalog inventory final   cap");
            for p in PLANS {
                line(&run(p, Fault::Down)?);
            }
        }
        [op] if op == "export" => export()?,
        [op] if op == "--help" || op == "-h" => println!("{HELP}"),
        [op, p, f] if op == "trace" || op == "json" => {
            let t = run(plan(p)?, fault(f)?)?;
            if op == "trace" {
                trace(&t);
            } else {
                println!("{}", t.json());
            }
        }
        [op, p] if op == "check" => {
            let t = run(plan(p)?, Fault::Down)?;
            trace(&t);
            if t.status != 503 {
                return Err(io::Error::other("unexpected outage response"));
            }
            if !t.within_budget() {
                return Ok(ExitCode::from(2));
            }
        }
        _ => return Err(bad()),
    }
    Ok(ExitCode::SUCCESS)
}
fn main() -> ExitCode {
    match command(&env::args().skip(1).collect::<Vec<_>>()) {
        Ok(code) => code,
        Err(e) => {
            eprintln!("{e}");
            ExitCode::FAILURE
        }
    }
}
