use super::{ConnectionMetric, PerfReport};
use crate::{
    audio::{AudioOpenAttemptMetrics, AudioOpenMetrics},
    domain::{DeviceSummary, ProbeReport},
};

pub(super) fn render_report_json(report: &PerfReport, include_device_ids: bool) -> String {
    let mut json = String::new();
    json.push_str("{\n");
    push_number_field(
        &mut json,
        "generated_at_epoch_ms",
        report.generated_at_epoch_ms,
        1,
        true,
    );
    push_number_field(
        &mut json,
        "process_start_to_perf_entry_ms",
        report.process_start_to_perf_entry_ms,
        1,
        true,
    );
    push_number_field(
        &mut json,
        "startup_probe_ms",
        report.startup_probe_ms,
        1,
        true,
    );
    push_probe_report(&mut json, &report.probe_report);
    json.push_str(",\n  \"devices\": ");
    push_devices(&mut json, &report.devices, include_device_ids);
    json.push_str(",\n  \"connection\": ");
    push_connection(&mut json, &report.connection);
    json.push_str("\n}\n");
    json
}

fn push_probe_report(json: &mut String, report: &ProbeReport) {
    json.push_str("  \"probe\": {\n");
    push_string_field(json, "state", report.state.label(), 2, true);
    push_bool_field(
        json,
        "bluetooth_available",
        report.bluetooth_available,
        2,
        true,
    );
    push_number_field(
        json,
        "candidate_count",
        report.candidate_count as u128,
        2,
        true,
    );
    json.push_str("    \"issues\": [");
    for (index, issue) in report.issues.iter().enumerate() {
        if index > 0 {
            json.push_str(", ");
        }
        json.push_str(&json_string(&format!("{issue:?}")));
    }
    json.push_str("]\n");
    json.push_str("  }");
}

fn push_devices(json: &mut String, devices: &[DeviceSummary], include_device_ids: bool) {
    json.push_str("[\n");
    for (index, device) in devices.iter().enumerate() {
        json.push_str("    {");
        if include_device_ids {
            push_inline_string_field(json, "id", &device.id, true);
        }
        push_inline_string_field(json, "name", &device.name, true);
        push_inline_bool_field(json, "is_paired", device.is_paired, false);
        json.push('}');
        if index + 1 < devices.len() {
            json.push(',');
        }
        json.push('\n');
    }
    json.push_str("  ]");
}

fn push_connection(json: &mut String, connection: &ConnectionMetric) {
    json.push_str("{\n");
    push_bool_field(json, "attempted", connection.attempted, 2, true);
    push_string_field(json, "status", &connection.status, 2, true);
    push_optional_number_field(json, "elapsed_ms", connection.elapsed_ms, 2, true);
    push_optional_string_field(
        json,
        "device_name",
        connection.device_name.as_deref(),
        2,
        true,
    );
    push_optional_string_field(json, "error", connection.error.as_deref(), 2, true);
    push_optional_string_field(
        json,
        "close_error",
        connection.close_error.as_deref(),
        2,
        true,
    );
    push_optional_audio_open_metrics(json, connection.open_metrics.as_ref(), 2, false);
    json.push_str("  }");
}

fn push_optional_audio_open_metrics(
    json: &mut String,
    metrics: Option<&AudioOpenMetrics>,
    indent: usize,
    comma: bool,
) {
    push_named_prefix(json, "open_metrics", indent);
    match metrics {
        Some(metrics) => push_audio_open_metrics(json, metrics, indent),
        None => json.push_str("null"),
    }
    push_line_end(json, comma);
}

fn push_audio_open_metrics(json: &mut String, metrics: &AudioOpenMetrics, indent: usize) {
    json.push_str("{\n");
    push_number_field(
        json,
        "attempt_count",
        metrics.attempt_count as u128,
        indent + 1,
        true,
    );
    push_number_field(
        json,
        "recovery_count",
        metrics.recovery_count as u128,
        indent + 1,
        true,
    );
    push_number_field(
        json,
        "recovery_delay_ms",
        metrics.recovery_delay_ms,
        indent + 1,
        true,
    );
    push_optional_number_field(
        json,
        "readiness_probe_ms",
        metrics.readiness_probe_ms,
        indent + 1,
        true,
    );
    push_bool_field(
        json,
        "returned_pending_verification",
        metrics.returned_pending_verification,
        indent + 1,
        true,
    );
    push_indent(json, indent + 1);
    json.push_str("\"attempts\": [\n");
    for (index, attempt) in metrics.attempts.iter().enumerate() {
        push_indent(json, indent + 2);
        push_audio_open_attempt_metrics(json, attempt);
        if index + 1 < metrics.attempts.len() {
            json.push(',');
        }
        json.push('\n');
    }
    push_indent(json, indent + 1);
    json.push_str("]\n");
    push_indent(json, indent);
    json.push('}');
}

fn push_audio_open_attempt_metrics(json: &mut String, metrics: &AudioOpenAttemptMetrics) {
    json.push_str("{\n");
    push_number_field(
        json,
        "attempt_index",
        metrics.attempt_index as u128,
        0,
        true,
    );
    push_number_field(
        json,
        "baseline_probe_ms",
        metrics.baseline_probe_ms,
        0,
        true,
    );
    push_number_field(
        json,
        "create_connection_ms",
        metrics.create_connection_ms,
        0,
        true,
    );
    push_number_field(json, "start_async_ms", metrics.start_async_ms, 0, true);
    push_number_field(json, "open_async_ms", metrics.open_async_ms, 0, true);
    push_number_field(json, "wait_opened_ms", metrics.wait_opened_ms, 0, true);
    push_number_field(
        json,
        "total_until_opened_ms",
        metrics.total_until_opened_ms,
        0,
        false,
    );
    json.push('}');
}

fn push_string_field(json: &mut String, name: &str, value: &str, indent: usize, comma: bool) {
    push_named_prefix(json, name, indent);
    json.push_str(&json_string(value));
    push_line_end(json, comma);
}

fn push_optional_string_field(
    json: &mut String,
    name: &str,
    value: Option<&str>,
    indent: usize,
    comma: bool,
) {
    push_named_prefix(json, name, indent);
    match value {
        Some(value) => json.push_str(&json_string(value)),
        None => json.push_str("null"),
    }
    push_line_end(json, comma);
}

fn push_number_field(json: &mut String, name: &str, value: u128, indent: usize, comma: bool) {
    push_named_prefix(json, name, indent);
    json.push_str(&value.to_string());
    push_line_end(json, comma);
}

fn push_optional_number_field(
    json: &mut String,
    name: &str,
    value: Option<u128>,
    indent: usize,
    comma: bool,
) {
    push_named_prefix(json, name, indent);
    match value {
        Some(value) => json.push_str(&value.to_string()),
        None => json.push_str("null"),
    }
    push_line_end(json, comma);
}

fn push_bool_field(json: &mut String, name: &str, value: bool, indent: usize, comma: bool) {
    push_named_prefix(json, name, indent);
    json.push_str(if value { "true" } else { "false" });
    push_line_end(json, comma);
}

fn push_named_prefix(json: &mut String, name: &str, indent: usize) {
    push_indent(json, indent);
    json.push('"');
    json.push_str(name);
    json.push_str("\": ");
}

fn push_inline_string_field(json: &mut String, name: &str, value: &str, comma: bool) {
    json.push('"');
    json.push_str(name);
    json.push_str("\": ");
    json.push_str(&json_string(value));
    if comma {
        json.push_str(", ");
    }
}

fn push_inline_bool_field(json: &mut String, name: &str, value: bool, comma: bool) {
    json.push('"');
    json.push_str(name);
    json.push_str("\": ");
    json.push_str(if value { "true" } else { "false" });
    if comma {
        json.push_str(", ");
    }
}

fn push_indent(json: &mut String, indent: usize) {
    for _ in 0..indent {
        json.push_str("  ");
    }
}

fn push_line_end(json: &mut String, comma: bool) {
    if comma {
        json.push(',');
    }
    json.push('\n');
}

fn json_string(value: &str) -> String {
    let mut escaped = String::from("\"");
    for ch in value.chars() {
        match ch {
            '"' => escaped.push_str("\\\""),
            '\\' => escaped.push_str("\\\\"),
            '\n' => escaped.push_str("\\n"),
            '\r' => escaped.push_str("\\r"),
            '\t' => escaped.push_str("\\t"),
            ch if ch.is_control() => escaped.push_str(&format!("\\u{:04x}", ch as u32)),
            ch => escaped.push(ch),
        }
    }
    escaped.push('"');
    escaped
}

#[cfg(test)]
mod tests {
    use super::json_string;

    #[test]
    fn json_string_escapes_control_characters() {
        let escaped = json_string("A \"quoted\" path\\name\n");

        assert_eq!(escaped, "\"A \\\"quoted\\\" path\\\\name\\n\"");
    }
}
