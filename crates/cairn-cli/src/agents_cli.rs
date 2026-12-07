//! Early, policy-free shell for `cairn agents [topic] [--format markdown|json]`.
//!
//! Owns stdout, stderr, and exit codes (0, 2, or 70) without consulting any
//! project root, lifecycle policy, environment variable, or network endpoint.

use std::io::{self, Write};

use cairn_core::{admit_embedded_registry, AGENTS_CLI_USAGE_LINE};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum OutputFormat {
    Markdown,
    Json,
}

#[derive(Debug)]
struct ParsedArgs {
    topic: Option<String>,
    format: OutputFormat,
    list: bool,
    help: bool,
}

pub(crate) fn run_agents(args: &[String]) -> i32 {
    let parsed = match parse_args(args) {
        Ok(parsed) => parsed,
        Err(()) => {
            let _ = writeln!(io::stderr(), "{AGENTS_CLI_USAGE_LINE}");
            return 2;
        }
    };

    if parsed.help {
        let _ = writeln!(
            io::stdout(),
            "cairn agents [topic] [--format markdown|json] [--list] [--json]\n\n\
             Prints embedded orientation (bare invocation) or a specific judgment page.\n\
             Works in any directory with no setup, lifecycle policy, or network.\n\n\
             Exit codes:\n  0  page printed\n  2  unknown topic or invalid arguments\n  70 embedded registry invalid"
        );
        return 0;
    }

    let registry = match admit_embedded_registry(env!("CARGO_PKG_VERSION")) {
        Ok(registry) => registry,
        Err(_) => {
            let _ = writeln!(io::stderr(), "cairn agents: embedded registry invalid");
            return 70;
        }
    };

    if parsed.list {
        let output = match parsed.format {
            OutputFormat::Markdown => registry.topic_list_markdown(),
            OutputFormat::Json => {
                match serde_json::to_string_pretty(&registry.topic_list_value()) {
                    Ok(json) => format!("{json}\n"),
                    Err(_) => {
                        let _ = writeln!(io::stderr(), "cairn agents: embedded registry invalid");
                        return 70;
                    }
                }
            }
        };
        let _ = io::stdout().write_all(output.as_bytes());
        return 0;
    }

    match registry.resolve_page(parsed.topic.as_deref()) {
        Ok(page) => {
            let output = match parsed.format {
                OutputFormat::Markdown => page.markdown,
                OutputFormat::Json => match serde_json::to_string_pretty(&page) {
                    Ok(json) => format!("{json}\n"),
                    Err(_) => {
                        let _ = writeln!(io::stderr(), "cairn agents: embedded registry invalid");
                        return 70;
                    }
                },
            };
            let _ = io::stdout().write_all(output.as_bytes());
            0
        }
        Err(diagnostic) => {
            let _ = writeln!(io::stderr(), "{diagnostic}");
            2
        }
    }
}

fn parse_args(args: &[String]) -> Result<ParsedArgs, ()> {
    let mut topic: Option<String> = None;
    let mut format: Option<OutputFormat> = None;
    let mut list = false;
    let mut help = false;
    let mut index = 0;

    while index < args.len() {
        let arg = &args[index];
        match arg.as_str() {
            "--help" | "-h" => {
                help = true;
                index += 1;
            }
            "--list" => {
                if list {
                    return Err(());
                }
                list = true;
                index += 1;
            }
            "--json" => {
                if format.is_some() {
                    return Err(());
                }
                format = Some(OutputFormat::Json);
                index += 1;
            }
            "--format" => {
                if format.is_some() {
                    return Err(());
                }
                let value = args.get(index + 1).ok_or(())?;
                format = Some(match value.as_str() {
                    "markdown" => OutputFormat::Markdown,
                    "json" => OutputFormat::Json,
                    _ => return Err(()),
                });
                index += 2;
            }
            other if other.starts_with('-') => return Err(()),
            positional => {
                if topic.is_some() || list {
                    return Err(());
                }
                topic = Some(positional.to_string());
                index += 1;
            }
        }
    }

    if list && topic.is_some() {
        return Err(());
    }

    Ok(ParsedArgs {
        topic,
        format: format.unwrap_or(OutputFormat::Markdown),
        list,
        help,
    })
}
