use std::time::{Instant, SystemTime, UNIX_EPOCH};

use crate::audio::{AudioOpenOutcome, open_audio_session};
use crate::diagnostics::PrototypeError;
use crate::domain::{DeviceSummary, ProbeReport};
use crate::probe::run_startup_probe;

#[path = "perf/json.rs"]
mod json;
use json::render_report_json;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PerfOptions {
    pub connect: bool,
    pub device_id: Option<String>,
    pub include_device_ids: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PerfArgMatch {
    NotRequested,
    Help,
    Run(PerfOptions),
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct ConnectionMetric {
    attempted: bool,
    status: String,
    elapsed_ms: Option<u128>,
    device_name: Option<String>,
    error: Option<String>,
    close_error: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct PerfReport {
    generated_at_epoch_ms: u128,
    process_start_to_perf_entry_ms: u128,
    startup_probe_ms: u128,
    probe_report: ProbeReport,
    devices: Vec<DeviceSummary>,
    connection: ConnectionMetric,
}

fn parse_perf_args<I>(mut args: I) -> Result<PerfArgMatch, String>
where
    I: Iterator<Item = String>,
{
    let Some(first) = args.next() else {
        return Ok(PerfArgMatch::NotRequested);
    };
    if first != "--perf-evaluate" {
        return Ok(PerfArgMatch::NotRequested);
    }

    let mut options = PerfOptions {
        connect: false,
        device_id: None,
        include_device_ids: false,
    };
    while let Some(arg) = args.next() {
        parse_perf_arg(arg, &mut args, &mut options)?;
    }

    Ok(PerfArgMatch::Run(options))
}

fn parse_perf_arg<I>(arg: String, args: &mut I, options: &mut PerfOptions) -> Result<(), String>
where
    I: Iterator<Item = String>,
{
    match arg.as_str() {
        "--connect" => options.connect = true,
        "--include-device-ids" => options.include_device_ids = true,
        "--device-id" => {
            let Some(device_id) = args.next() else {
                return Err("--device-id requires a value".to_string());
            };
            options.device_id = Some(device_id);
        }
        "--help" | "-h" => return Err("__perf_help__".to_string()),
        other => return Err(format!("unknown perf argument: {other}")),
    }
    Ok(())
}

pub fn parse_perf_args_with_help<I>(args: I) -> Result<PerfArgMatch, String>
where
    I: Iterator<Item = String>,
{
    match parse_perf_args(args) {
        Err(err) if err == "__perf_help__" => Ok(PerfArgMatch::Help),
        other => other,
    }
}

pub fn usage() -> &'static str {
    "Usage: bluetooth_receiver --perf-evaluate [--connect] [--device-id <id>] [--include-device-ids]"
}

pub fn run_perf_evaluation(
    main_started_at: Instant,
    options: PerfOptions,
) -> Result<String, PrototypeError> {
    let perf_entry_started_at = Instant::now();
    let probe_started_at = Instant::now();
    let (probe_report, devices) = run_startup_probe()?;
    let startup_probe_ms = probe_started_at.elapsed().as_millis();
    let connection = measure_connection(&devices, &options);

    let report = PerfReport {
        generated_at_epoch_ms: unix_epoch_ms(),
        process_start_to_perf_entry_ms: perf_entry_started_at
            .duration_since(main_started_at)
            .as_millis(),
        startup_probe_ms,
        probe_report,
        devices,
        connection,
    };

    Ok(render_report_json(&report, options.include_device_ids))
}

fn unix_epoch_ms() -> u128 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_millis())
        .unwrap_or_default()
}

fn measure_connection(devices: &[DeviceSummary], options: &PerfOptions) -> ConnectionMetric {
    if !options.connect {
        return skipped_connection();
    }

    let Some(device) = select_device(devices, options.device_id.as_deref()) else {
        return no_candidate_connection();
    };

    let started_at = Instant::now();
    match open_audio_session(&device.id) {
        Ok(outcome) => build_success_connection_metric(device, outcome, started_at),
        Err(err) => failed_connection(device, err, started_at),
    }
}

fn skipped_connection() -> ConnectionMetric {
    ConnectionMetric {
        attempted: false,
        status: "skipped".to_string(),
        elapsed_ms: None,
        device_name: None,
        error: None,
        close_error: None,
    }
}

fn no_candidate_connection() -> ConnectionMetric {
    ConnectionMetric {
        attempted: true,
        status: "no_candidate".to_string(),
        elapsed_ms: None,
        device_name: None,
        error: Some("No paired candidate device matched the requested selection.".to_string()),
        close_error: None,
    }
}

fn failed_connection(
    device: &DeviceSummary,
    err: PrototypeError,
    started_at: Instant,
) -> ConnectionMetric {
    ConnectionMetric {
        attempted: true,
        status: "failed".to_string(),
        elapsed_ms: Some(started_at.elapsed().as_millis()),
        device_name: Some(device.name.clone()),
        error: Some(err.to_string()),
        close_error: None,
    }
}

fn select_device<'a>(
    devices: &'a [DeviceSummary],
    requested_id: Option<&str>,
) -> Option<&'a DeviceSummary> {
    match requested_id {
        Some(device_id) => devices
            .iter()
            .find(|device| device.id == device_id && device.is_paired),
        None => devices.iter().find(|device| device.is_paired),
    }
}

fn build_success_connection_metric(
    device: &DeviceSummary,
    outcome: AudioOpenOutcome,
    started_at: Instant,
) -> ConnectionMetric {
    let (status, close_result) = match outcome {
        AudioOpenOutcome::Ready(handle) => ("ready", handle.close()),
        AudioOpenOutcome::PendingVerification(handle) => ("pending_verification", handle.close()),
    };

    ConnectionMetric {
        attempted: true,
        status: status.to_string(),
        elapsed_ms: Some(started_at.elapsed().as_millis()),
        device_name: Some(device.name.clone()),
        error: None,
        close_error: close_result.err().map(|err| err.to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::{PerfArgMatch, parse_perf_args_with_help};

    #[test]
    fn perf_args_are_not_requested_without_perf_flag() {
        let parsed = parse_perf_args_with_help(["--other".to_string()].into_iter()).unwrap();

        assert_eq!(parsed, PerfArgMatch::NotRequested);
    }

    #[test]
    fn perf_args_parse_connect_device_and_id_output() {
        let parsed = parse_perf_args_with_help(
            [
                "--perf-evaluate",
                "--connect",
                "--device-id",
                "device-1",
                "--include-device-ids",
            ]
            .into_iter()
            .map(String::from),
        )
        .unwrap();

        let PerfArgMatch::Run(options) = parsed else {
            panic!("expected run options");
        };
        assert!(options.connect);
        assert_eq!(options.device_id.as_deref(), Some("device-1"));
        assert!(options.include_device_ids);
    }

    #[test]
    fn perf_args_parse_help() {
        let parsed =
            parse_perf_args_with_help(["--perf-evaluate", "--help"].into_iter().map(String::from))
                .unwrap();

        assert_eq!(parsed, PerfArgMatch::Help);
    }

    #[test]
    fn perf_args_reject_missing_device_id_value() {
        let err = parse_perf_args_with_help(
            ["--perf-evaluate", "--device-id"]
                .into_iter()
                .map(String::from),
        )
        .unwrap_err();

        assert_eq!(err, "--device-id requires a value");
    }
}
