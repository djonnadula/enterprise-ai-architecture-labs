//! A deliberately small local HTTP adapter for the embedded fixtures.
use crate::{
    claims::check_claim,
    context::{dashboard, evidence},
    tools::invoke,
};
use serde_json::{json, Value};
use std::{
    io::{Read, Write},
    net::TcpStream,
    time::Duration,
};
use tiny_http::{Header, Method, Request, Response, Server};

pub fn page() -> Result<String, String> {
    // Prevent embedded strings from terminating the inline script.
    let data = dashboard()?.to_string().replace('<', "\\u003c");
    Ok(include_str!("../web/index.html")
        .replace("/* STYLE */", include_str!("../web/style.css"))
        .replace("/* SCRIPT */", include_str!("../web/app.js"))
        .replace("/* DATA */", &data))
}

fn args(query: &str) -> Result<Value, String> {
    // This API takes only literal ASCII identifiers, never free text or paths.
    let mut values = json!({});
    if query.is_empty() {
        return Ok(values);
    }
    for field in query.split('&') {
        let (k, v) = field.split_once('=').ok_or("Expected key=value")?;
        if k.is_empty()
            || v.is_empty()
            || !k
                .bytes()
                .chain(v.bytes())
                .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
        {
            return Err("Expected literal identifiers".into());
        }
        if values.get(k).is_some() {
            return Err("Duplicate query argument".into());
        }
        if values.as_object().unwrap().len() >= 5 {
            return Err("Too many fields".into());
        }
        values[k] = json!(v);
    }
    Ok(values)
}

fn api(path: &str, query: &str) -> Result<Option<Value>, String> {
    let args = args(query)?;
    let arg = |key: &str| args[key].as_str().ok_or_else(|| format!("Missing {key}"));
    let fields = args.as_object().unwrap().len();
    let payload = match path {
        "/health" if fields == 0 => json!({"status":"ok"}),
        "/api/scenarios" => invoke("list_scenarios", &args)?,
        "/api/assessment" => invoke("assess_dispatch", &args)?,
        "/api/order" => invoke("explain_order", &args)?,
        "/api/dependency" => invoke("trace_dependency", &args)?,
        "/api/compare" => invoke("compare_views", &args)?,
        "/api/claim" if fields == 2 => check_claim(arg("scenario")?, arg("claim")?)?,
        "/api/evidence" if fields == 2 => evidence(arg("scenario")?, arg("view")?)?,
        "/api/claim" | "/api/evidence" | "/health" => return Err("Unexpected arguments".into()),
        _ => return Ok(None),
    };
    Ok(Some(payload))
}

fn header(name: &str, value: &str) -> Header {
    Header::from_bytes(name, value).expect("constant header")
}

pub fn handle(req: Request, html: &str) -> std::io::Result<()> {
    let (path, query) = req.url().split_once('?').unwrap_or((req.url(), ""));
    let mut kind = "application/json; charset=utf-8";
    let (status, body) = if req.method() != &Method::Get {
        (405, json!({"error":"GET only"}).to_string())
    } else if path == "/" && query.is_empty() {
        kind = "text/html; charset=utf-8";
        (200, html.to_owned())
    } else {
        match api(path, query) {
            Ok(Some(v)) => (200, v.to_string()),
            Ok(None) => (404, json!({"error":"Unknown route or query"}).to_string()),
            Err(e) => (400, json!({"error":e}).to_string()),
        }
    };
    let mut response=Response::from_data(body.into_bytes()).with_status_code(status).with_chunked_threshold(usize::MAX)
        .with_header(header("Content-Type",kind))
        .with_header(header("Cache-Control","no-store"))
        .with_header(header("X-Content-Type-Options","nosniff"))
        .with_header(header("Content-Security-Policy","default-src 'none'; style-src 'unsafe-inline'; script-src 'unsafe-inline'; img-src data:; frame-ancestors 'none'; base-uri 'none'"));
    if status == 405 {
        response.add_header(header("Allow", "GET"))
    }
    req.respond(response)
}

pub fn serve(host: &str, port: u16) -> Result<(), String> {
    let html = page()?;
    let server = Server::http((host, port)).map_err(|e| e.to_string())?;
    println!("Dispatch lab at http://{}/", server.server_addr());
    for req in server.incoming_requests() {
        if let Err(e) = handle(req, &html) {
            eprintln!("Response error: {e}")
        }
    }
    Ok(())
}

/// Container health probe. No curl or shell is needed in the runtime image.
pub fn health() -> std::io::Result<()> {
    let timeout = Duration::from_secs(3);
    let mut conn = TcpStream::connect_timeout(&([127, 0, 0, 1], 8787).into(), timeout)?;
    conn.set_read_timeout(Some(timeout))?;
    conn.set_write_timeout(Some(timeout))?;
    conn.write_all(b"GET /health HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n")?;
    let mut response = String::new();
    conn.take(8192).read_to_string(&mut response)?;
    if response.starts_with("HTTP/1.1 200 ") && response.ends_with(r#"{"status":"ok"}"#) {
        println!("ok");
        Ok(())
    } else {
        Err(std::io::Error::other("Unexpected health response"))
    }
}
