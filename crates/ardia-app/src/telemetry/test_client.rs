use std::sync::Arc;

use serde_json::{Map, json};

pub(crate) use ardia_telemetry::test_client::*;
#[test]
fn launches_say_which_engine_the_app_was_built_against_only_by_the_known_names() {
    for known in ["exact", "nearest", "local", "unknown"] {
        assert_eq!(super::launch_props(Some(known))["engine_match"], known);
    }
    for odd in [
        None,
        Some(""),
        Some("EXACT"),
        Some("nearest "),
        Some("09fc41004ed8"),
    ] {
        assert!(
            super::launch_props(odd).get("engine_match").is_none(),
            "{odd:?}"
        );
    }
    assert!(super::launch_props(None).contains_key("memory_gb"));
}

#[test]
fn a_restarted_test_client_carries_no_counts_from_the_last_one() {
    let first = start(true);
    ardia_telemetry::counts::add_for(
        ardia_telemetry::consent_now().as_ref(),
        "cli_control_restored",
        1,
    );
    drop(first);
    let _second = start(true);
    let counts = ardia_telemetry::counts::take(ardia_telemetry::consent_now().as_ref());
    assert_eq!(counts.get("cli_control_restored"), None);
}

#[test]
fn webkit_counts_from_before_an_anonymous_id_reset_never_land_in_the_new_period() {
    let started = start(true);
    crate::webkit::telemetry::set_allowed(true);
    let first = ardia_telemetry::consent_now();
    super::webkit_counts(first.as_ref());
    crate::webkit::telemetry::note_webkit_count("notification");
    crate::webkit::telemetry::note_webkit_media_fault("media_error_decode", false, false);
    started.client.replace_install_id();
    let next = ardia_telemetry::consent_now();
    assert_ne!(first, next);
    let fields = super::webkit_counts(next.as_ref());
    assert_eq!(
        fields
            .get("webkit_notifications")
            .and_then(|v| v.as_u64())
            .unwrap_or(0),
        0
    );
    assert!(fields.get("webkit_fault_media_error_decode").is_none());
    crate::webkit::telemetry::note_webkit_count("notification");
    let fields = super::webkit_counts(next.as_ref());
    assert_eq!(fields["webkit_notifications"], 1);
    crate::webkit::telemetry::set_allowed(false);
}

#[test]
fn freeze_event_activities_survive_telemetry_sanitization_without_host_masking() {
    for span in ardia_profile::Span::ALL {
        let hang = ardia_profile::Hang {
            at_ns: 1,
            us: 600_000,
            culprit: span.name(),
            ..ardia_profile::Hang::default()
        };
        let raw = ardia_profile::report::freeze_event(&hang, std::time::Duration::from_secs(10));
        let clean = ardia_telemetry::sanitize::clean_properties(&raw);
        let expected = ardia_profile::field_name(span.name());
        assert_eq!(
            clean.get("activity").and_then(serde_json::Value::as_str),
            Some(expected.as_str())
        );
    }
    for slot in ardia_profile::FrameSlot::ALL {
        let name = slot.trace_name(ardia_profile::FrameMetric::Frame);
        let hang = ardia_profile::Hang {
            at_ns: 1,
            us: 600_000,
            culprit: name,
            ..ardia_profile::Hang::default()
        };
        let raw = ardia_profile::report::freeze_event(&hang, std::time::Duration::from_secs(10));
        let clean = ardia_telemetry::sanitize::clean_properties(&raw);
        let expected = ardia_profile::field_name(name);
        assert_eq!(
            clean.get("activity").and_then(serde_json::Value::as_str),
            Some(expected.as_str())
        );
    }
}
