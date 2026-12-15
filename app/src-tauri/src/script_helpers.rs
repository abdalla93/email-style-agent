//! Shared helpers for pipeline script output handling.

use serde_json::Value;

use crate::pipeline::ScriptRunOutput;

/// Parse the last non-empty JSON line printed by a pipeline script.
pub(crate) fn last_json_line(stdout: &str) -> Option<Value> {
    let line = stdout.lines().rev().find(|line| !line.trim().is_empty())?;
    serde_json::from_str(line).ok()
}

/// Render a safe one-line failure detail (never raw exception messages/data).
pub(crate) fn safe_failure_detail(output: &ScriptRunOutput) -> String {
    match output.safe_failure_line() {
        Some(line) => format!("The pipeline script stopped ({line})."),
        None => String::new(),
    }
}
