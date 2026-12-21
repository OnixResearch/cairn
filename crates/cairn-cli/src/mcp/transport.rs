use std::io::Read as _;

use super::common::McpContext;
use super::*;

pub(super) const MAX_MCP_REQUEST_BYTES: usize = 1_048_576;
pub(super) const MAX_MCP_RESPONSE_BYTES: usize = 4 * 1_048_576;

enum BoundedLine {
    Eof,
    Line(Vec<u8>),
    Oversized,
}

fn read_bounded_line<R: BufRead>(reader: &mut R, max_bytes: usize) -> io::Result<BoundedLine> {
    let mut buf = Vec::new();
    let limit = u64::try_from(max_bytes)
        .unwrap_or(u64::MAX)
        .saturating_add(1);
    let read_bytes = reader.by_ref().take(limit).read_until(b'\n', &mut buf)?;
    if read_bytes == 0 {
        return Ok(BoundedLine::Eof);
    }
    let ended_with_newline = buf.last() == Some(&b'\n');
    let line_len = if ended_with_newline {
        buf.len().saturating_sub(1)
    } else {
        buf.len()
    };
    if line_len > max_bytes || (!ended_with_newline && buf.len() > max_bytes) {
        if !ended_with_newline {
            // Drain the remainder of the oversized line so subsequent frames parse cleanly.
            loop {
                let available = reader.fill_buf()?;
                if available.is_empty() {
                    break;
                }
                if let Some(pos) = available.iter().position(|byte| *byte == b'\n') {
                    let consume_len = pos + 1;
                    reader.consume(consume_len);
                    break;
                }
                let len = available.len();
                reader.consume(len);
            }
        }
        return Ok(BoundedLine::Oversized);
    }
    Ok(BoundedLine::Line(buf))
}

pub(super) fn run_mcp_json_rpc(
    ctx: &McpContext,
    catalog: &cairn_core::verified::mcp_discovery::ToolCatalog,
    paged_tools: bool,
    profile: ResponseProfile,
    policy: &ResponsePolicy,
) -> Result<(), Box<dyn Error>> {
    let stdin = io::stdin();
    let mut stdout = io::stdout();
    process_mcp_json_rpc_stream(
        stdin.lock(),
        &mut stdout,
        ctx,
        catalog,
        paged_tools,
        profile,
        policy,
    )
}

pub(super) fn process_mcp_json_rpc_stream<R: BufRead, W: Write>(
    mut reader: R,
    writer: &mut W,
    ctx: &McpContext,
    catalog: &cairn_core::verified::mcp_discovery::ToolCatalog,
    paged_tools: bool,
    profile: ResponseProfile,
    policy: &ResponsePolicy,
) -> Result<(), Box<dyn Error>> {
    loop {
        let raw_line = match read_bounded_line(&mut reader, MAX_MCP_REQUEST_BYTES)? {
            BoundedLine::Eof => break,
            BoundedLine::Oversized => {
                let error_response = json!({
                    "jsonrpc": "2.0",
                    "id": Value::Null,
                    "error": {
                        "code": -32700,
                        "message": format!("request frame exceeds maximum size of {MAX_MCP_REQUEST_BYTES} bytes")
                    }
                });
                write_bounded_response(writer, &error_response)?;
                continue;
            }
            BoundedLine::Line(bytes) => bytes,
        };
        let line = match String::from_utf8(raw_line) {
            Ok(text) => text,
            Err(_) => {
                let error_response = json!({
                    "jsonrpc": "2.0",
                    "id": Value::Null,
                    "error": {"code": -32700, "message": "parse error: request is not valid UTF-8"}
                });
                write_bounded_response(writer, &error_response)?;
                continue;
            }
        };
        if line.trim().is_empty() {
            continue;
        }
        let request: Value = match serde_json::from_str(&line) {
            Ok(value) => value,
            Err(error) => {
                let error_response = json!({
                    "jsonrpc": "2.0",
                    "id": Value::Null,
                    "error": {"code": -32700, "message": format!("parse error: {error}")}
                });
                write_bounded_response(writer, &error_response)?;
                continue;
            }
        };
        let Some(request_obj) = request.as_object() else {
            let error_response = json!({
                "jsonrpc": "2.0",
                "id": Value::Null,
                "error": {"code": -32600, "message": "invalid request: expected JSON object"}
            });
            write_bounded_response(writer, &error_response)?;
            continue;
        };
        let id = request_obj.get("id").cloned().unwrap_or(Value::Null);
        if let Some(version) = request_obj.get("jsonrpc") {
            if version.as_str() != Some("2.0") {
                let error_response = json!({
                    "jsonrpc": "2.0",
                    "id": id,
                    "error": {"code": -32600, "message": "invalid request: jsonrpc must be \"2.0\""}
                });
                write_bounded_response(writer, &error_response)?;
                continue;
            }
        }
        let Some(method) = request_obj.get("method").and_then(Value::as_str) else {
            let error_response = json!({
                "jsonrpc": "2.0",
                "id": id,
                "error": {"code": -32600, "message": "invalid request: missing string method"}
            });
            write_bounded_response(writer, &error_response)?;
            continue;
        };
        let response = match method {
            "initialize" => json!({
                "jsonrpc": "2.0", "id": id,
                "result": {"protocolVersion": MCP_PROTOCOL_VERSION, "serverInfo": {"name": "cairn", "version": env!("CARGO_PKG_VERSION")}, "capabilities": {"tools": {}}}
            }),
            "tools/list" => match catalog.list(request.get("params"), paged_tools) {
                Ok(result) => json!({"jsonrpc": "2.0", "id": id, "result": result}),
                Err(error) => {
                    json!({"jsonrpc": "2.0", "id": id, "error": {"code": -32602, "message": error.to_string()}})
                }
            },
            "tools/call" => {
                let params = &request["params"];
                let name = params["name"].as_str().unwrap_or_default();
                let arguments = params.get("arguments").unwrap_or(&Value::Null);
                match mcp_call_tool_in_catalog(
                    ctx,
                    name,
                    arguments,
                    catalog,
                    Some((profile, policy)),
                ) {
                    Ok(result) => json!({"jsonrpc": "2.0", "id": id, "result": result}),
                    Err(error) => {
                        if let Some(
                            cairn_core::verified::mcp_discovery::DiscoveryError::Unavailable(tool),
                        ) = error.downcast_ref()
                        {
                            json!({"jsonrpc":"2.0", "id":id, "error":{
                                "code":-32000, "message":error.to_string(),
                                "data":{"code":"tool_unavailable", "tool":tool, "allowed":false, "mutated":false}
                            }})
                        } else {
                            json!({"jsonrpc": "2.0", "id": id, "error": {"code": -32000, "message": error.to_string()}})
                        }
                    }
                }
            }
            _ => {
                json!({"jsonrpc": "2.0", "id": id, "error": {"code": -32601, "message": format!("unknown method: {method}")}})
            }
        };
        write_bounded_response(writer, &response)?;
    }
    Ok(())
}

fn write_bounded_response<W: Write>(
    writer: &mut W,
    response: &Value,
) -> Result<(), Box<dyn Error>> {
    let serialized = serde_json::to_string(response)?;
    if serialized.len() > MAX_MCP_RESPONSE_BYTES {
        let id = response.get("id").cloned().unwrap_or(Value::Null);
        let fallback = json!({
            "jsonrpc": "2.0",
            "id": id,
            "error": {
                "code": -32000,
                "message": format!("response frame exceeds maximum size of {MAX_MCP_RESPONSE_BYTES} bytes")
            }
        });
        writeln!(writer, "{}", serde_json::to_string(&fallback)?)?;
    } else {
        writeln!(writer, "{serialized}")?;
    }
    writer.flush()?;
    Ok(())
}
