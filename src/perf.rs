use std::{
    fs::OpenOptions,
    io::Write,
    time::{Instant, SystemTime, UNIX_EPOCH},
};

use crate::audio::{
    AudioOpenMetrics, AudioOpenOutcome, clear_prepared_audio_connections, open_audio_session,
    rebuild_prepared_audio_connections, wait_for_prepared_audio_connections_ready,
};
use crate::diagnostics::PrototypeError;
use crate::domain::{DeviceSummary, ProbeReport};
use crate::probe::{
    can_discover_candidates_from_report, discover_startup_candidates, finalize_probe_report,
    run_compatibility_probe,
};
use crate::recent::RecentDeviceStore;

#[path = "perf/json.rs"]
mod json;
use json::render_report_json;
const DEFAULT_PREPARED_CONNECT_WAIT_MS: u64 = 2000;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PerfOptions {
    pub connect: bool,
    pub device_id: Option<String>,
    pub include_device_ids: bool,
    pub prepare_wait_ms: u64,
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
    open_metrics: Option<AudioOpenMetrics>,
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
        prepare_wait_ms: 0,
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
        "--prepare-wait-ms" => {
            let Some(raw_value) = args.next() else {
                return Err("--prepare-wait-ms requires a value".to_string());
            };
            let prepare_wait_ms = raw_value
                .parse::<u64>()
                .map_err(|_| "--prepare-wait-ms must be an integer".to_string())?;
            options.prepare_wait_ms = prepare_wait_ms;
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
    "Usage: bluetooth_receiver --perf-evaluate [--connect] [--device-id <id>] [--include-device-ids] [--prepare-wait-ms <ms>]"
}

pub fn run_perf_evaluation(
    main_started_at: Instant,
    options: PerfOptions,
) -> Result<String, PrototypeError> {
    trace_perf_breadcrumb("run_perf_evaluation:start");
    let perf_entry_started_at = Instant::now();
    let probe_started_at = Instant::now();
    let compatibility_report = run_compatibility_probe()?;
    trace_perf_breadcrumb("run_perf_evaluation:compatibility_probe_done");
    let startup_probe_ms = probe_started_at.elapsed().as_millis();
    let devices = if can_discover_candidates_from_report(&compatibility_report) {
        discover_startup_candidates()?
    } else {
        Vec::new()
    };
    trace_perf_breadcrumb("run_perf_evaluation:discover_candidates_done");
    let probe_report = finalize_probe_report(compatibility_report, &devices);
    let prepared_device_ids = prepared_device_ids_for_perf(&devices, &options);
    trace_perf_breadcrumb("run_perf_evaluation:prepare_registry_before");
    trace_perf_breadcrumb(&format!(
        "run_perf_evaluation:prepared_device_ids={}",
        prepared_device_ids.join("|")
    ));
    rebuild_prepared_audio_connections(&prepared_device_ids);
    trace_perf_breadcrumb("run_perf_evaluation:prepare_registry_after");
    let effective_prepare_wait_ms = if options.connect && options.prepare_wait_ms == 0 {
        DEFAULT_PREPARED_CONNECT_WAIT_MS
    } else {
        options.prepare_wait_ms
    };
    if options.connect && effective_prepare_wait_ms > 0 {
        let _ = wait_for_prepared_audio_connections_ready(std::time::Duration::from_millis(
            effective_prepare_wait_ms,
        ))?;
    }
    let connection = measure_connection(&devices, &options);
    clear_prepared_audio_connections();
    trace_perf_breadcrumb("run_perf_evaluation:measure_connection_done");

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
    trace_perf_breadcrumb("run_perf_evaluation:report_built");

    Ok(render_report_json(&report, options.include_device_ids))
}

fn trace_perf_breadcrumb(step: &str) {
    if std::env::var_os("BLUETOOTH_RECEIVER_PERF_TRACE").is_none() {
        return;
    }

    let _ = std::fs::create_dir_all("target/perf");
    let Ok(mut file) = OpenOptions::new()
        .create(true)
        .append(true)
        .open("target/perf/perf-trace.log")
    else {
        return;
    };
    let _ = writeln!(file, "{step}");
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

    let recent_device_id = recent_paired_device_id(devices);
    let Some(device) = select_device(
        devices,
        options.device_id.as_deref(),
        recent_device_id.as_deref(),
    ) else {
        return no_candidate_connection();
    };

    let started_at = Instant::now();
    match open_audio_session(&device.id) {
        Ok(outcome) => build_success_connection_metric(device, outcome, started_at),
        Err(err) => failed_connection(device, err, started_at),
    }
}

fn prepared_device_ids_for_perf(devices: &[DeviceSummary], options: &PerfOptions) -> Vec<String> {
    if !options.connect {
        return Vec::new();
    }

    let recent_device_id = recent_paired_device_id(devices);
    let selected = select_device(
        devices,
        options.device_id.as_deref(),
        recent_device_id.as_deref(),
    );

    selected
        .map(|device| vec![device.id.clone()])
        .unwrap_or_default()
}

fn skipped_connection() -> ConnectionMetric {
    ConnectionMetric {
        attempted: false,
        status: "skipped".to_string(),
        elapsed_ms: None,
        device_name: None,
        error: None,
        close_error: None,
        open_metrics: None,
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
        open_metrics: None,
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
        open_metrics: None,
    }
}

fn select_device<'a>(
    devices: &'a [DeviceSummary],
    requested_id: Option<&str>,
    recent_device_id: Option<&str>,
) -> Option<&'a DeviceSummary> {
    match requested_id {
        Some(device_id) => devices
            .iter()
            .find(|device| device.id == device_id && device.is_paired),
        None => recent_device_id
            .and_then(|device_id| {
                devices
                    .iter()
                    .find(|device| device.id == device_id && device.is_paired)
            })
            .or_else(|| devices.iter().find(|device| device.is_paired)),
    }
}

fn recent_paired_device_id(devices: &[DeviceSummary]) -> Option<String> {
    let recent_device = RecentDeviceStore::portable_default()
        .load()
        .ok()
        .flatten()?;
    devices
        .iter()
        .find(|device| device.id == recent_device.id && device.is_paired)
        .map(|device| device.id.clone())
}

fn build_success_connection_metric(
    device: &DeviceSummary,
    outcome: AudioOpenOutcome,
    started_at: Instant,
) -> ConnectionMetric {
    let (status, close_result, open_metrics) = match outcome {
        AudioOpenOutcome::Ready(handle) => {
            ("ready", handle.close(), Some(handle.open_metrics().clone()))
        }
        AudioOpenOutcome::PendingVerification(handle) => (
            "pending_verification",
            handle.close(),
            Some(handle.open_metrics().clone()),
        ),
    };

    ConnectionMetric {
        attempted: true,
        status: status.to_string(),
        elapsed_ms: Some(started_at.elapsed().as_millis()),
        device_name: Some(device.name.clone()),
        error: None,
        close_error: close_result.err().map(|err| err.to_string()),
        open_metrics,
    }
}

#[cfg(test)]
mod tests {
    use super::{PerfArgMatch, parse_perf_args_with_help, select_device};
    use crate::domain::DeviceSummary;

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
                "--prepare-wait-ms",
                "250",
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
        assert_eq!(options.prepare_wait_ms, 250);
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

    #[test]
    fn perf_args_reject_missing_prepare_wait_value() {
        let err = parse_perf_args_with_help(
            ["--perf-evaluate", "--prepare-wait-ms"]
                .into_iter()
                .map(String::from),
        )
        .unwrap_err();

        assert_eq!(err, "--prepare-wait-ms requires a value");
    }

    #[test]
    fn perf_args_reject_non_numeric_prepare_wait_value() {
        let err = parse_perf_args_with_help(
            ["--perf-evaluate", "--prepare-wait-ms", "fast"]
                .into_iter()
                .map(String::from),
        )
        .unwrap_err();

        assert_eq!(err, "--prepare-wait-ms must be an integer");
    }

    #[test]
    fn select_device_prefers_recent_paired_device_when_request_is_absent() {
        let devices = vec![
            DeviceSummary {
                id: "device-iphone".to_string(),
                name: "iPhone".to_string(),
                is_paired: true,
            },
            DeviceSummary {
                id: "device-redmi".to_string(),
                name: "Redmi".to_string(),
                is_paired: true,
            },
        ];

        let selected = select_device(&devices, None, Some("device-redmi"))
            .expect("recent paired device should be selected");

        assert_eq!(selected.id, "device-redmi");
    }

    #[test]
    fn select_device_falls_back_to_first_paired_device_when_recent_is_missing() {
        let devices = vec![
            DeviceSummary {
                id: "device-iphone".to_string(),
                name: "iPhone".to_string(),
                is_paired: true,
            },
            DeviceSummary {
                id: "device-redmi".to_string(),
                name: "Redmi".to_string(),
                is_paired: true,
            },
        ];

        let selected = select_device(&devices, None, Some("missing-device"))
            .expect("first paired device should be selected");

        assert_eq!(selected.id, "device-iphone");
    }
}
