//! Bounded offline import for saved agent benchmark observations.
// r[impl cairn.agent_efficiency.import]
use std::{error::Error, io, path::Path};

use cairn_core::verified::agent_benchmark::{
    compare,
    trigger_eval::{evaluate_trigger_matrix, render_trigger_markdown, TriggerInput, TriggerPolicy},
    validate, BenchmarkInput, BenchmarkPolicy, ComparisonInput,
};

use crate::support::{print_json, CapabilityRoot, CapabilityRootKind};

pub(crate) fn run(args: Vec<String>) -> Result<(), Box<dyn Error>> {
    match args.first().map(String::as_str) {
        Some("validate") => run_single("validate", &args[1..]),
        Some("compare") => run_single("compare", &args[1..]),
        Some("trigger-eval") => run_trigger_eval(&args[1..]),
        _ => Err("agent_benchmark.command.invalid".into()),
    }
}

fn run_single(operation: &str, rest: &[String]) -> Result<(), Box<dyn Error>> {
    if rest.len() < 2 || rest.len() > 4 || !rest.len().is_multiple_of(2) {
        return Err("agent_benchmark.arguments.invalid".into());
    }
    let (mut input, mut root) = (None, None);
    let (pairs, _) = rest.as_chunks::<2>();
    for pair in pairs {
        let value = pair[1].as_str();
        if value.is_empty() || value.starts_with('-') {
            return Err("agent_benchmark.arguments.invalid".into());
        }
        let slot = match pair[0].as_str() {
            "--input" => &mut input,
            "--root" => &mut root,
            _ => return Err("agent_benchmark.arguments.invalid".into()),
        };
        if slot.replace(value).is_some() {
            return Err("agent_benchmark.arguments.invalid".into());
        }
    }
    let input = input.ok_or("agent_benchmark.arguments.invalid")?;
    let policy = BenchmarkPolicy::bundled()?;
    let capability = CapabilityRoot::open_nofollow(
        CapabilityRootKind::Repository,
        Path::new(root.unwrap_or(".")),
    )
    .map_err(|_| "agent_benchmark.root.unavailable")?;
    let relative = capability
        .relative(Path::new(input))
        .map_err(|_| "agent_benchmark.input.unsafe_path")?;
    let bytes = capability
        .read_bounded(&relative, policy.max_input_bytes() as u64)
        .map_err(|error| match error.kind() {
            io::ErrorKind::InvalidData => "agent_benchmark.input.oversize",
            _ => "agent_benchmark.input.unavailable",
        })?;
    let report = match operation {
        "validate" => {
            let observation: BenchmarkInput =
                serde_json::from_slice(&bytes).map_err(|_| "agent_benchmark.input.malformed")?;
            serde_json::to_value(validate(&policy, &observation)?)?
        }
        "compare" => {
            let observation: ComparisonInput =
                serde_json::from_slice(&bytes).map_err(|_| "agent_benchmark.input.malformed")?;
            serde_json::to_value(compare(&policy, &observation)?)?
        }
        _ => unreachable!("operation checked above"),
    };
    print_json(report)
}

fn run_trigger_eval(rest: &[String]) -> Result<(), Box<dyn Error>> {
    if rest.len() < 2 || !rest.len().is_multiple_of(2) {
        return Err("agent_benchmark.arguments.invalid".into());
    }
    let mut inputs_paths: Vec<&str> = Vec::new();
    let mut root: Option<&str> = None;
    let mut format: Option<&str> = None;
    let (pairs, _) = rest.as_chunks::<2>();
    for pair in pairs {
        let value = pair[1].as_str();
        if value.is_empty() || value.starts_with('-') {
            return Err("agent_benchmark.arguments.invalid".into());
        }
        match pair[0].as_str() {
            "--input" => inputs_paths.push(value),
            "--root" => {
                if root.replace(value).is_some() {
                    return Err("agent_benchmark.arguments.invalid".into());
                }
            }
            "--format" => {
                if format.replace(value).is_some() {
                    return Err("agent_benchmark.arguments.invalid".into());
                }
            }
            _ => return Err("agent_benchmark.arguments.invalid".into()),
        }
    }
    let format = format.unwrap_or("json");
    if !matches!(format, "json" | "markdown") || inputs_paths.is_empty() {
        return Err("agent_benchmark.arguments.invalid".into());
    }
    let policy = TriggerPolicy::bundled()?;
    if inputs_paths.len() > policy.max_inputs() {
        return Err("agent_benchmark.trigger.bounds.exceeded".into());
    }
    let capability = CapabilityRoot::open_nofollow(
        CapabilityRootKind::Repository,
        Path::new(root.unwrap_or(".")),
    )
    .map_err(|_| "agent_benchmark.root.unavailable")?;

    let mut inputs = Vec::with_capacity(inputs_paths.len());
    for input_path in inputs_paths {
        let relative = capability
            .relative(Path::new(input_path))
            .map_err(|_| "agent_benchmark.input.unsafe_path")?;
        let bytes = capability
            .read_bounded(&relative, policy.max_input_bytes() as u64)
            .map_err(|error| match error.kind() {
                io::ErrorKind::InvalidData => "agent_benchmark.input.oversize",
                _ => "agent_benchmark.input.unavailable",
            })?;
        let text = std::str::from_utf8(&bytes).map_err(|_| "agent_benchmark.input.malformed")?;
        // Reject duplicate keys at any depth before deserializing.
        let _ = cairn_core::verified::ambient_annotations::parse_json_strict(text, 64)
            .map_err(|_| "agent_benchmark.input.malformed")?;
        let parsed: TriggerInput =
            serde_json::from_str(text).map_err(|_| "agent_benchmark.input.malformed")?;
        inputs.push(parsed);
    }

    let report = evaluate_trigger_matrix(&policy, &inputs)
        .map_err(|err| format!("agent_benchmark.{}", err.class))?;
    if format == "markdown" {
        print!("{}", render_trigger_markdown(&report));
        Ok(())
    } else {
        print_json(serde_json::to_value(report)?)
    }
}
