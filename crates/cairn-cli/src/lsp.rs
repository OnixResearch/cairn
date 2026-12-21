use std::{
    collections::BTreeMap,
    error::Error,
    io::{self, BufRead, BufReader, BufWriter, Write},
    path::{Component, Path, PathBuf},
};

use cairn_core::{
    lsp_core::{
        encode_lsp_message, lsp_code_actions, lsp_definition_with_root, lsp_diagnostics, lsp_hover,
        parse_lsp_headers, relative_path_to_uri, uri_to_relative_path, LspPosition, LspRange,
        LspUriError,
    },
    workspace_index::{
        apply_index_updates, classify_workspace_path, plan_index_refresh, WorkspaceFileContent,
        WorkspaceFileInput, WorkspaceIndex, MAX_INDEXED_FILE_BYTES,
    },
};
use serde_json::{json, Value};

use crate::{
    support::{
        read_option, reject_positional_arguments, reject_unknown_options, CapabilityRoot,
        CapabilityRootKind,
    },
    workspace_index::{
        build_in_memory_workspace_index, read_bounded_utf8_no_symlink, should_index_file,
    },
};

const MAX_HEADER_BYTES: usize = 16 * 1024;
const MAX_HEADER_LINES: usize = 64;
const MAX_OPEN_DOCS: usize = 1_024;

pub(crate) fn run_lsp(args: Vec<String>) -> Result<(), Box<dyn Error>> {
    reject_unknown_options(&args, &["--root"])?;
    reject_positional_arguments(&args)?;

    let root = read_option(args, "--root", ".");
    let cap = CapabilityRoot::open_nofollow(CapabilityRootKind::Scan, &root)?;
    let root_abs = normalized_abs_root(&root)?;

    let stdin = io::stdin();
    let stdout = io::stdout();
    let mut reader = BufReader::new(stdin.lock());
    let mut writer = BufWriter::new(stdout.lock());

    let mut state = LspServerState {
        cap,
        root,
        root_abs,
        index: None,
        open_docs: BTreeMap::new(),
        shutdown_requested: false,
    };

    loop {
        let Some(frame) = read_lsp_frame(&mut reader)? else {
            break;
        };
        let message: Value = match serde_json::from_slice(&frame) {
            Ok(v) => v,
            Err(err) => {
                send_error(
                    &mut writer,
                    Value::Null,
                    -32700,
                    &format!("parse error: {err}"),
                )?;
                continue;
            }
        };

        let id = message.get("id").cloned();
        let method = message
            .get("method")
            .and_then(Value::as_str)
            .unwrap_or_default();
        let params = message.get("params").cloned().unwrap_or(Value::Null);

        if method == "exit" {
            writer.flush()?;
            if !state.shutdown_requested {
                std::process::exit(1);
            }
            return Ok(());
        }

        if state.shutdown_requested {
            if let Some(req_id) = id {
                send_error(
                    &mut writer,
                    req_id,
                    -32600,
                    "server is shutting down; only `exit` is permitted",
                )?;
            }
            continue;
        }

        match id {
            Some(req_id) => {
                handle_request(&mut state, &mut writer, req_id, method, &params)?;
            }
            None => {
                handle_notification(&mut state, &mut writer, method, &params)?;
            }
        }
    }

    writer.flush()?;
    Ok(())
}

struct LspServerState {
    cap: CapabilityRoot,
    root: PathBuf,
    root_abs: String,
    index: Option<WorkspaceIndex>,
    open_docs: BTreeMap<String, String>,
    shutdown_requested: bool,
}

impl LspServerState {
    fn ensure_index(&mut self) -> Result<&WorkspaceIndex, Box<dyn Error>> {
        if self.index.is_none() {
            let built = build_in_memory_workspace_index(&self.root)?;
            return Ok(self.index.insert(built));
        }
        self.index
            .as_ref()
            .ok_or_else(|| "workspace index unavailable".into())
    }
}

fn handle_request<W: Write>(
    state: &mut LspServerState,
    writer: &mut W,
    id: Value,
    method: &str,
    params: &Value,
) -> Result<(), Box<dyn Error>> {
    match method {
        "initialize" => {
            if let Some(root_uri) = params.get("rootUri").and_then(Value::as_str) {
                if let Err(err) = validate_root_uri(&state.root_abs, root_uri) {
                    return send_error(writer, id, -32602, &err);
                }
            }
            state.index = Some(build_in_memory_workspace_index(&state.root)?);
            let result = json!({
                "capabilities": {
                    "textDocumentSync": {
                        "openClose": true,
                        "change": 1,
                        "save": { "includeText": true }
                    },
                    "hoverProvider": true,
                    "definitionProvider": true,
                    "codeActionProvider": true
                },
                "serverInfo": {
                    "name": "cairn-lsp",
                    "version": env!("CARGO_PKG_VERSION")
                }
            });
            send_result(writer, id, result)?;
        }
        "shutdown" => {
            state.shutdown_requested = true;
            send_result(writer, id, Value::Null)?;
        }
        "textDocument/hover" => {
            let Some((uri, line, character)) = extract_text_doc_position(params) else {
                return send_error(writer, id, -32602, "invalid hover parameters");
            };
            let rel = match confine_uri_no_symlink(&state.cap, &state.root_abs, &uri) {
                Ok(rel) => rel,
                Err(err) => return send_error(writer, id, -32602, &err),
            };
            let text = match load_document_text(state, &rel) {
                Ok(text) => text,
                Err(err) => return send_error(writer, id, -32602, &err.to_string()),
            };
            let index = state.ensure_index()?;
            let hover = lsp_hover(index, &uri, &text, line, character);
            send_result(writer, id, serde_json::to_value(hover)?)?;
        }
        "textDocument/definition" => {
            let Some((uri, line, character)) = extract_text_doc_position(params) else {
                return send_error(writer, id, -32602, "invalid definition parameters");
            };
            let rel = match confine_uri_no_symlink(&state.cap, &state.root_abs, &uri) {
                Ok(rel) => rel,
                Err(err) => return send_error(writer, id, -32602, &err),
            };
            let text = match load_document_text(state, &rel) {
                Ok(text) => text,
                Err(err) => return send_error(writer, id, -32602, &err.to_string()),
            };
            let root_abs = state.root_abs.clone();
            let index = state.ensure_index()?;
            let locations =
                lsp_definition_with_root(index, &root_abs, &uri, &text, line, character);
            send_result(writer, id, serde_json::to_value(locations)?)?;
        }
        "textDocument/codeAction" => {
            let Some(uri) = params
                .get("textDocument")
                .and_then(|td| td.get("uri"))
                .and_then(Value::as_str)
                .map(str::to_string)
            else {
                return send_error(writer, id, -32602, "missing textDocument.uri");
            };
            let Some(range) = parse_lsp_range(params.get("range")) else {
                return send_error(writer, id, -32602, "missing or invalid range");
            };
            let rel = match confine_uri_no_symlink(&state.cap, &state.root_abs, &uri) {
                Ok(rel) => rel,
                Err(err) => return send_error(writer, id, -32602, &err),
            };
            let text = match load_document_text(state, &rel) {
                Ok(text) => text,
                Err(err) => return send_error(writer, id, -32602, &err.to_string()),
            };
            let index = state.ensure_index()?;
            let actions = lsp_code_actions(index, &uri, &text, range);
            send_result(writer, id, serde_json::to_value(actions)?)?;
        }
        other => {
            send_error(writer, id, -32601, &format!("method not found: {other}"))?;
        }
    }
    Ok(())
}

fn handle_notification<W: Write>(
    state: &mut LspServerState,
    writer: &mut W,
    method: &str,
    params: &Value,
) -> Result<(), Box<dyn Error>> {
    match method {
        "initialized" => {}
        "textDocument/didOpen" => {
            let Some(td) = params.get("textDocument") else {
                return Ok(());
            };
            let Some(uri) = td.get("uri").and_then(Value::as_str) else {
                return Ok(());
            };
            let Some(text) = td.get("text").and_then(Value::as_str) else {
                return Ok(());
            };
            if text.len() as u64 > MAX_INDEXED_FILE_BYTES {
                return Ok(());
            }
            let Ok(rel) = confine_uri_no_symlink(&state.cap, &state.root_abs, uri) else {
                return Ok(());
            };
            if state.open_docs.len() < MAX_OPEN_DOCS || state.open_docs.contains_key(&rel) {
                state.open_docs.insert(rel, text.to_string());
            }
            let index = state.ensure_index()?;
            let diagnostics = lsp_diagnostics(index, uri, text);
            publish_diagnostics(writer, uri, diagnostics)?;
        }
        "textDocument/didChange" => {
            let Some(uri) = params
                .get("textDocument")
                .and_then(|td| td.get("uri"))
                .and_then(Value::as_str)
            else {
                return Ok(());
            };
            let Ok(rel) = confine_uri_no_symlink(&state.cap, &state.root_abs, uri) else {
                return Ok(());
            };
            let Some(changes) = params.get("contentChanges").and_then(Value::as_array) else {
                return Ok(());
            };
            let mut text = state.open_docs.get(&rel).cloned().unwrap_or_default();
            for change in changes {
                let Some(new_text) = change.get("text").and_then(Value::as_str) else {
                    continue;
                };
                if let Some(range) = parse_lsp_range(change.get("range")) {
                    text = apply_text_edit(&text, range, new_text);
                } else {
                    text = new_text.to_string();
                }
                if text.len() as u64 > MAX_INDEXED_FILE_BYTES {
                    return Ok(());
                }
            }
            state.open_docs.insert(rel, text.clone());
            let index = state.ensure_index()?;
            let diagnostics = lsp_diagnostics(index, uri, &text);
            publish_diagnostics(writer, uri, diagnostics)?;
        }
        "textDocument/didSave" => {
            let Some(uri) = params
                .get("textDocument")
                .and_then(|td| td.get("uri"))
                .and_then(Value::as_str)
            else {
                return Ok(());
            };
            let Ok(rel) = confine_uri_no_symlink(&state.cap, &state.root_abs, uri) else {
                return Ok(());
            };
            let text = if let Some(saved_text) = params.get("text").and_then(Value::as_str) {
                if saved_text.len() as u64 > MAX_INDEXED_FILE_BYTES {
                    return Ok(());
                }
                saved_text.to_string()
            } else {
                match load_document_text_from_disk_or_overlay(state, &rel) {
                    Ok(t) => t,
                    Err(_) => return Ok(()),
                }
            };
            if state.open_docs.contains_key(&rel) {
                state.open_docs.insert(rel.clone(), text.clone());
            }
            refresh_index_on_save(state, &rel, &text)?;
            let index = state.ensure_index()?;
            let diagnostics = lsp_diagnostics(index, uri, &text);
            publish_diagnostics(writer, uri, diagnostics)?;

            // Re-publish diagnostics for open documents when a spec changes.
            if classify_workspace_path(&rel) == cairn_core::workspace_index::IndexedFileKind::Spec {
                let root_abs = state.root_abs.clone();
                let open_snapshot: Vec<(String, String)> = state
                    .open_docs
                    .iter()
                    .filter(|(p, _)| *p != &rel)
                    .map(|(p, t)| (p.clone(), t.clone()))
                    .collect();
                let index = state.ensure_index()?;
                for (open_rel, open_text) in open_snapshot {
                    if let Ok(open_uri) = relative_path_to_uri(&root_abs, &open_rel) {
                        let diags = lsp_diagnostics(index, &open_uri, &open_text);
                        publish_diagnostics(writer, &open_uri, diags)?;
                    }
                }
            }
        }
        "textDocument/didClose" => {
            let Some(uri) = params
                .get("textDocument")
                .and_then(|td| td.get("uri"))
                .and_then(Value::as_str)
            else {
                return Ok(());
            };
            if let Ok(rel) = confine_uri_no_symlink(&state.cap, &state.root_abs, uri) {
                state.open_docs.remove(&rel);
                publish_diagnostics(writer, uri, Vec::new())?;
            }
        }
        _ => {}
    }
    Ok(())
}

fn refresh_index_on_save(
    state: &mut LspServerState,
    rel_path: &str,
    text: &str,
) -> Result<(), Box<dyn Error>> {
    if !should_index_file(rel_path) {
        return Ok(());
    }
    let _ = state.ensure_index()?;
    let Some(prior) = state.index.as_ref() else {
        return Ok(());
    };
    let kind = classify_workspace_path(rel_path);
    let blake3 = cairn_core::verified::evidence::Blake3Hex::from_bytes(text.as_bytes());
    let size_bytes = text.len() as u64;

    let mut current_inputs: Vec<WorkspaceFileInput> = prior
        .files
        .iter()
        .filter(|(p, _)| p.as_str() != rel_path)
        .map(|(p, f)| WorkspaceFileInput {
            path: p.clone(),
            size_bytes: f.size_bytes,
            blake3: f.blake3.clone(),
            kind: f.kind,
        })
        .collect();
    current_inputs.push(WorkspaceFileInput {
        path: rel_path.to_string(),
        size_bytes,
        blake3: blake3.clone(),
        kind,
    });

    let plan = plan_index_refresh(Some(prior), &current_inputs)?;
    let mut reparsed = Vec::new();
    if plan.reparsed_files.iter().any(|p| p == rel_path) {
        reparsed.push(WorkspaceFileContent {
            path: rel_path.to_string(),
            size_bytes,
            blake3,
            kind,
            text: text.to_string(),
        });
    }
    let updated = apply_index_updates(Some(prior), &plan, &reparsed)?;
    state.index = Some(updated);
    Ok(())
}

fn load_document_text(state: &LspServerState, rel: &str) -> Result<String, Box<dyn Error>> {
    if let Some(text) = state.open_docs.get(rel) {
        return Ok(text.clone());
    }
    read_bounded_utf8_no_symlink(&state.cap, Path::new(rel))
}

fn load_document_text_from_disk_or_overlay(
    state: &LspServerState,
    rel: &str,
) -> Result<String, Box<dyn Error>> {
    match read_bounded_utf8_no_symlink(&state.cap, Path::new(rel)) {
        Ok(text) => Ok(text),
        Err(err) => state.open_docs.get(rel).cloned().ok_or(err),
    }
}

fn confine_uri_no_symlink(
    cap: &CapabilityRoot,
    root_abs: &str,
    uri: &str,
) -> Result<String, String> {
    let rel = uri_to_relative_path(root_abs, uri).map_err(|err| err.to_string())?;
    let rel_path = Path::new(&rel);
    // Walk parent directories without following symlinks, and check target if present on disk.
    let mut current = PathBuf::new();
    let components: Vec<_> = rel_path.components().collect();
    for (idx, comp) in components.iter().enumerate() {
        let Component::Normal(seg) = comp else {
            return Err(format!("invalid path component in URI: {rel}"));
        };
        current.push(seg);
        let is_last = idx + 1 == components.len();
        match cap.metadata_nofollow(&current) {
            Ok(meta) => {
                if meta.file_type().is_symlink() {
                    return Err(format!("LSP refuses symbolic link path: {rel}"));
                }
                if !is_last && !meta.is_dir() {
                    return Err(format!("LSP parent path is not a directory: {rel}"));
                }
                if is_last && !meta.is_file() {
                    return Err(format!("LSP target path is not a regular file: {rel}"));
                }
            }
            Err(err) if err.kind() == io::ErrorKind::NotFound => {
                // Unsaved in-memory buffer is permitted as long as existing ancestors are not symlinks.
                break;
            }
            Err(err) => return Err(format!("LSP path check failed for {rel}: {err}")),
        }
    }
    Ok(rel)
}

fn validate_root_uri(root_abs: &str, root_uri: &str) -> Result<(), String> {
    match uri_to_relative_path(root_abs, root_uri) {
        Ok(_) => Ok(()),
        Err(LspUriError::InvalidRelativePath(p)) if p == "." => Ok(()),
        Err(err) => Err(err.to_string()),
    }
}

fn normalized_abs_root(root: &Path) -> Result<String, Box<dyn Error>> {
    let abs = std::path::absolute(root)?;
    let mut parts: Vec<String> = Vec::new();
    for comp in abs.components() {
        match comp {
            Component::RootDir | Component::CurDir => {}
            Component::Normal(s) => parts.push(s.to_string_lossy().to_string()),
            Component::ParentDir => {
                parts.pop();
            }
            Component::Prefix(_) => return Err("unsupported path prefix for LSP root".into()),
        }
    }
    if parts.is_empty() {
        Ok("/".to_string())
    } else {
        Ok(format!("/{}", parts.join("/")))
    }
}

fn read_lsp_frame<R: BufRead>(reader: &mut R) -> Result<Option<Vec<u8>>, Box<dyn Error>> {
    let mut header_block = String::new();
    let mut line_count = 0usize;
    loop {
        let mut line = String::new();
        let bytes_read = reader.read_line(&mut line)?;
        if bytes_read == 0 {
            if header_block.is_empty() {
                return Ok(None);
            }
            return Err("unexpected EOF while reading LSP headers".into());
        }
        line_count += 1;
        if line_count > MAX_HEADER_LINES || header_block.len() + line.len() > MAX_HEADER_BYTES {
            return Err("LSP header block exceeds size bound".into());
        }
        if line == "\r\n" || line == "\n" {
            break;
        }
        header_block.push_str(&line);
    }

    let content_length = parse_lsp_headers(&header_block)?;
    let mut body = vec![0u8; content_length];
    reader.read_exact(&mut body)?;
    Ok(Some(body))
}

fn send_result<W: Write>(writer: &mut W, id: Value, result: Value) -> Result<(), Box<dyn Error>> {
    let payload = serde_json::to_string(&json!({
        "jsonrpc": "2.0",
        "id": id,
        "result": result,
    }))?;
    let frame = encode_lsp_message(&payload);
    writer.write_all(frame.as_bytes())?;
    writer.flush()?;
    Ok(())
}

fn send_error<W: Write>(
    writer: &mut W,
    id: Value,
    code: i64,
    message: &str,
) -> Result<(), Box<dyn Error>> {
    let payload = serde_json::to_string(&json!({
        "jsonrpc": "2.0",
        "id": id,
        "error": {
            "code": code,
            "message": message,
        }
    }))?;
    let frame = encode_lsp_message(&payload);
    writer.write_all(frame.as_bytes())?;
    writer.flush()?;
    Ok(())
}

fn publish_diagnostics<W: Write>(
    writer: &mut W,
    uri: &str,
    diagnostics: Vec<cairn_core::lsp_core::LspDiagnostic>,
) -> Result<(), Box<dyn Error>> {
    let payload = serde_json::to_string(&json!({
        "jsonrpc": "2.0",
        "method": "textDocument/publishDiagnostics",
        "params": {
            "uri": uri,
            "diagnostics": diagnostics,
        }
    }))?;
    let frame = encode_lsp_message(&payload);
    writer.write_all(frame.as_bytes())?;
    writer.flush()?;
    Ok(())
}

fn extract_text_doc_position(params: &Value) -> Option<(String, u32, u32)> {
    let uri = params
        .get("textDocument")?
        .get("uri")?
        .as_str()?
        .to_string();
    let pos = params.get("position")?;
    let line = u32::try_from(pos.get("line")?.as_u64()?).ok()?;
    let character = u32::try_from(pos.get("character")?.as_u64()?).ok()?;
    Some((uri, line, character))
}

fn parse_lsp_range(val: Option<&Value>) -> Option<LspRange> {
    let obj = val?;
    let start = obj.get("start")?;
    let end = obj.get("end")?;
    Some(LspRange {
        start: LspPosition {
            line: u32::try_from(start.get("line")?.as_u64()?).ok()?,
            character: u32::try_from(start.get("character")?.as_u64()?).ok()?,
        },
        end: LspPosition {
            line: u32::try_from(end.get("line")?.as_u64()?).ok()?,
            character: u32::try_from(end.get("character")?.as_u64()?).ok()?,
        },
    })
}

fn apply_text_edit(text: &str, range: LspRange, replacement: &str) -> String {
    let start_byte = position_to_byte_offset(text, range.start);
    let end_byte = position_to_byte_offset(text, range.end).max(start_byte);
    let mut out = String::with_capacity(text.len() - (end_byte - start_byte) + replacement.len());
    out.push_str(&text[..start_byte]);
    out.push_str(replacement);
    out.push_str(&text[end_byte..]);
    out
}

fn position_to_byte_offset(text: &str, pos: LspPosition) -> usize {
    let mut current_line = 0u32;
    let mut line_start = 0usize;
    for segment in text.split_inclusive('\n') {
        if current_line == pos.line {
            let line_no_nl = segment.strip_suffix('\n').unwrap_or(segment);
            let line_no_cr = line_no_nl.strip_suffix('\r').unwrap_or(line_no_nl);
            return line_start + utf16_col_to_byte(line_no_cr, pos.character);
        }
        line_start += segment.len();
        current_line += 1;
    }
    if current_line == pos.line {
        return text.len();
    }
    text.len()
}

fn utf16_col_to_byte(line: &str, utf16_col: u32) -> usize {
    let mut utf16_seen = 0u32;
    for (byte_idx, ch) in line.char_indices() {
        if utf16_seen >= utf16_col {
            return byte_idx;
        }
        utf16_seen = utf16_seen.saturating_add(u32::try_from(ch.len_utf16()).unwrap_or(u32::MAX));
    }
    line.len()
}
