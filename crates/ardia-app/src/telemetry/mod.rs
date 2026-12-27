use std::path::Path;

use ardia_telemetry::{AppInfo, SharingSource};
use serde_json::{Map, Value, json};

pub use crate::platform::telemetry::{boot_time_ms, memory_gb, os_version};

pub const ENGINE_MATCHES: [&str; 4] = ["exact", "nearest", "local", "unknown"];
pub const ENGINE_MATCH_KEY: &str = "ArdiaEngineMatch";

pub fn engine_match(recorded: Option<&str>) -> Option<&'static str> {
    ENGINE_MATCHES
        .into_iter()
        .find(|known| Some(*known) == recorded)
}

pub fn launch_props(recorded_engine_match: Option<&str>) -> Map<String, Value> {
    let mut props = Map::new();
    props.insert("memory_gb".into(), json!(memory_gb()));
    if let Some(matched) = engine_match(recorded_engine_match) {
        props.insert("engine_match".into(), json!(matched));
    }
    props
}

pub fn app_info(scratch: bool) -> AppInfo {
    AppInfo {
        app_version: crate::cli::current_app_version(),
        app_build: Some("gpui".to_owned()),
        os_version: os_version(),
        dev: cfg!(debug_assertions),
        isolated: scratch,
        engine_version: None,
        process_start: Some(ardia_telemetry::ids::now_ms()),
        boot_time: boot_time_ms(),
        ..AppInfo::default()
    }
}

#[cfg(test)]
fn webkit_counts(consent: Option<&ardia_telemetry::Consent>) -> Map<String, Value> {
    crate::webkit::telemetry::take_for(consent)
}

pub fn shown(dir: &Path) -> Option<ardia_telemetry::choice::Shown> {
    ardia_telemetry::client()
        .filter(|client| client.data_dir() == dir)
        .map(|client| client.shown())
}

pub fn set_sharing(
    dir: &Path,
    on: bool,
    source: SharingSource,
    placement: Option<ardia_telemetry::AskPlacement>,
) -> bool {
    match ardia_telemetry::client().filter(|client| client.data_dir() == dir) {
        Some(client) => {
            client.set_sharing(on, source, placement);
            true
        }
        None => false,
    }
}

pub fn dismiss_ask(dir: &Path) -> bool {
    match ardia_telemetry::client().filter(|client| client.data_dir() == dir) {
        Some(client) => {
            client.dismiss_ask();
            true
        }
        None => false,
    }
}

pub fn replace_install_id(dir: &Path) -> Option<String> {
    ardia_telemetry::client()
        .filter(|client| client.data_dir() == dir)
        .map(|client| ardia_telemetry::reset_anonymous_id(&client))
}

pub fn session_ending_captures() {
    crate::telemetry_snapshot::session_ending();
    crate::telemetry_events::session_ending();
}

pub fn quit() {
    crate::telemetry_snapshot::session_ending();
    crate::telemetry_events::session_ending();
    ardia_telemetry::session_ending();
    ardia_telemetry::client::stop();
}

#[cfg(test)]
pub(crate) mod test_client;
