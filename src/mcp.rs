//! Local MCP tools over newline-delimited JSON-RPC. A client can send
//! per-request metadata or complete the earlier initialize handshake.
use crate::tools;
use serde_json::{json, Value};
use std::io::{self, BufRead, Read, Write};

const MODERN: &str = "2026-07-28";
const HANDSHAKE: [&str; 4] = ["2025-11-25", "2025-06-18", "2025-03-26", "2024-11-05"];
const VERSION: &str = "io.modelcontextprotocol/protocolVersion";
const CAPABILITIES: &str = "io.modelcontextprotocol/clientCapabilities";
const MAX_FRAME: usize = 1024 * 1024;

#[derive(Default)]
struct Server {
    version: Option<&'static str>,
    initialized: bool,
}

fn info() -> Value {
    json!({"name":"architecture-lab", "version":env!("CARGO_PKG_VERSION")})
}

fn failure(id: &Value, code: i32, message: &str) -> Value {
    json!({"jsonrpc":"2.0", "id":id, "error":{"code":code, "message":message}})
}

impl Server {
    fn dispatch(&mut self, request: &Value) -> Option<Value> {
        let Some(method) = request["method"]
            .as_str()
            .filter(|_| request["jsonrpc"] == "2.0")
        else {
            return Some(failure(&Value::Null, -32600, "Invalid request"));
        };
        let Some(id) = request.get("id") else {
            // Notifications have no response and can never invoke a tool.
            if method == "notifications/initialized" && self.version.is_some() {
                self.initialized = true;
            }
            return None;
        };
        if !id.is_string() && !id.is_i64() && !id.is_u64() {
            return Some(failure(&Value::Null, -32600, "Invalid request ID"));
        }
        let empty = json!({});
        let params = request.get("params").unwrap_or(&empty);
        let meta = params.get("_meta").unwrap_or(&empty);
        if !params.is_object() || !meta.is_object() {
            return Some(failure(id, -32602, "Expected object parameters"));
        }

        let modern = method == "server/discover"
            || meta.get(VERSION).is_some()
            || meta.get(CAPABILITIES).is_some();
        if modern {
            if !meta[VERSION].is_string() || !meta[CAPABILITIES].is_object() {
                return Some(failure(
                    id,
                    -32602,
                    "Missing protocol version or client capabilities",
                ));
            }
            if meta[VERSION] != MODERN {
                let mut error = failure(id, -32022, "Unsupported protocol version");
                error["error"]["data"] = json!({"requested":meta[VERSION], "supported":[MODERN]});
                return Some(error);
            }
        }
        let reply = |mut result: Value| {
            if modern {
                result["resultType"] = json!("complete");
                result["_meta"] = json!({"io.modelcontextprotocol/serverInfo":info()});
            }
            Some(json!({"jsonrpc":"2.0", "id":id, "result":result}))
        };

        match method {
            "server/discover" => {
                reply(json!({"supportedVersions":[MODERN],"capabilities":{"tools":{}}}))
            }
            "initialize" if !modern => {
                let Some(proposed) = params["protocolVersion"].as_str() else {
                    return Some(failure(id, -32602, "Missing protocolVersion"));
                };
                if self.version.is_some() {
                    return Some(failure(id, -32600, "Already initialized"));
                }
                self.version = Some(
                    HANDSHAKE
                        .iter()
                        .copied()
                        .find(|&v| v == proposed)
                        .unwrap_or(HANDSHAKE[0]),
                );
                reply(
                    json!({"protocolVersion":self.version,"serverInfo":info(),"capabilities":{"tools":{}}}),
                )
            }
            "ping" => reply(json!({})),
            _ if !modern && !self.initialized => Some(failure(
                id,
                -32602,
                "Send request metadata or complete initialization",
            )),
            "tools/list" => {
                if !params["cursor"].is_null() {
                    return Some(failure(id, -32602, "This catalog fits on one page"));
                }
                let mut catalog = tools::catalog();
                if modern || self.version != Some("2024-11-05") {
                    for tool in &mut catalog {
                        tool["annotations"] = json!({"readOnlyHint":true,"openWorldHint":false});
                    }
                }
                reply(json!({"tools":catalog}))
            }
            "tools/call" => {
                let args = params.get("arguments").unwrap_or(&empty);
                let name = params["name"].as_str().unwrap_or_default();
                if !args.is_object() || !tools::known(name) {
                    return Some(failure(
                        id,
                        -32602,
                        "Expected a listed tool name and object arguments",
                    ));
                }
                // Distinguish a malformed RPC request from a known tool rejecting its arguments.
                match tools::invoke(name, args) {
                    Ok(value) => {
                        let mut result = json!({"isError":false,"content":[{"type":"text","text":value.to_string()}]});
                        if modern || matches!(self.version, Some("2025-11-25" | "2025-06-18")) {
                            result["structuredContent"] = value;
                        }
                        reply(result)
                    }
                    Err(e) => reply(json!({"isError":true, "content":[{"type":"text","text":e}]})),
                }
            }
            _ => Some(failure(id, -32601, "Method not found")),
        }
    }
}

pub fn serve() -> io::Result<()> {
    let mut server = Server::default();
    let mut input = io::stdin().lock();
    let mut output = io::stdout().lock();
    let mut line = Vec::new();
    loop {
        line.clear();
        let count = input
            .by_ref()
            .take((MAX_FRAME + 1) as u64)
            .read_until(b'\n', &mut line)?;
        if count == 0 {
            return Ok(());
        }
        let response = if count > MAX_FRAME {
            // Discard the rest of an oversized line without growing the buffer.
            if !line.ends_with(b"\n") {
                input.skip_until(b'\n')?;
            }
            Some(failure(&Value::Null, -32600, "Message exceeds one MiB"))
        } else {
            match serde_json::from_slice::<Value>(&line) {
                Ok(message) => server.dispatch(&message),
                Err(_) => Some(failure(&Value::Null, -32700, "Invalid JSON")),
            }
        };
        if let Some(response) = response {
            writeln!(output, "{response}")?;
            output.flush()?;
        }
    }
}
