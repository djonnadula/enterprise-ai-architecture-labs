use dispatch_desk::{context, experiment, http, mcp};
use std::{env, fs, path::Path, process::ExitCode};

const HELP: &str = "Dispatch Desk • synthetic operational evidence
  dispatch-desk [serve] [--host 127.0.0.1] [--port 8787]
  dispatch-desk export FILE
  dispatch-desk ask notes|graph|contract SCENARIO
  dispatch-desk trial notes|graph|contract
  dispatch-desk experiment [--check|--write]
  dispatch-desk mcp
  dispatch-desk health
Scenarios: outage, delayed, recovered, late, replayed, drift";

fn run() -> Result<(), Box<dyn std::error::Error>> {
    let argv: Vec<_> = env::args().skip(1).collect();
    let args: Vec<_> = argv.iter().map(String::as_str).collect();
    match args.as_slice() {
        [] => http::serve("127.0.0.1", 8787)?,
        ["serve", rest @ ..] => {
            let mut host = "127.0.0.1";
            let mut port = 8787;
            for pair in rest.chunks(2) {
                match pair {
                    ["--host", v] => host = v,
                    ["--port", v] => port = v.parse()?,
                    _ => return Err(HELP.into()),
                }
            }
            http::serve(host, port)?;
        }
        ["export", file] => {
            let path = Path::new(file);
            if let Some(parent) = path.parent() {
                fs::create_dir_all(parent)?
            }
            fs::write(path, http::page()?)?;
            println!("Wrote {file}");
        }
        ["ask", view, scenario] => println!(
            "{}",
            serde_json::to_string_pretty(&context::evidence(scenario, view)?)?
        ),
        ["trial", view] => println!("{}\n{}", experiment::PROMPT, experiment::trial(view)?),
        ["experiment"] | ["experiment", "--check" | "--write"] => print!(
            "{}",
            experiment::run(args.get(1).copied().unwrap_or(""), Path::new("evidence"))?
        ),
        ["mcp"] => mcp::serve()?,
        ["health"] => http::health()?,
        ["--help" | "-h" | "help"] => println!("{HELP}"),
        _ => return Err(HELP.into()),
    }
    Ok(())
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("{error}");
            ExitCode::FAILURE
        }
    }
}
