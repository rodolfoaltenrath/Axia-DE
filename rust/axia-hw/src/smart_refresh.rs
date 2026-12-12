//! Decisions for refreshing cached SMART summaries; hardware reads remain in the transport.
use serde_json::{json, Value};

const SUMMARY_MS: f64 = 300_000.;

pub(super) fn plan(input: &Value) -> Value {
    let old = &input["old"];
    let cached = old.is_object()
        && input["force"] != true
        && old["t"].as_f64().is_some_and(|t| {
            t != 0.
                && input["now"]
                    .as_f64()
                    .is_some_and(|now| now - t < SUMMARY_MS)
        });
    if cached {
        return json!({"action":"cached"});
    }
    let Some(installed) = input["installed"].as_bool() else {
        return json!({"action":"probe"});
    };
    if installed {
        return json!({"action":"smartctl"});
    }
    if input["rotational"] != true || input["awake"] == true {
        return json!({"action":"own"});
    }
    if old.is_object() && old["health"] != "unknown" {
        return json!({"action":"cached"});
    }
    json!({"action":"idle", "summary":{
        "health":"unknown", "reasons":[], "temp":null, "wear":null, "hours":null,
        "standby":false, "supported":true, "idle":true, "t":0
    }})
}

pub(super) fn smartctl_summary(model: &Value, old: &Value, now: &Value) -> Value {
    if model["standby"] == true && old.is_object() {
        let mut summary = old.clone();
        summary["standby"] = json!(true);
        summary["t"] = now.clone();
        summary
    } else {
        super::smart::summarize(model, now)
    }
}

pub(super) fn error_summary(error: &Value, now: &Value) -> Value {
    json!({
        "health":"unknown", "reasons":[], "temp":null, "wear":null, "hours":null,
        "standby":false, "supported":false, "t":now, "error":error
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cache_expiration_force_and_probe() {
        let mut input = json!({"old":{"health":"ok","t":1000},"now":300_999});
        assert_eq!(plan(&input)["action"], "cached");
        input["now"] = json!(301_000);
        assert_eq!(plan(&input)["action"], "probe");
        input["now"] = json!(2000);
        input["force"] = json!(true);
        assert_eq!(plan(&input)["action"], "probe");
        input["installed"] = json!(true);
        assert_eq!(plan(&input)["action"], "smartctl");
    }

    #[test]
    fn standby_never_uses_own_reader_and_retries_without_cache() {
        let mut input = json!({"now":400_000,"installed":false,"rotational":true,"awake":false});
        let idle = plan(&input);
        assert_eq!(idle["action"], "idle");
        assert_eq!(idle["summary"]["t"], 0);
        assert_eq!(idle["summary"]["health"], "unknown");
        input["old"] = idle["summary"].clone();
        assert_eq!(plan(&input)["action"], "idle");
        input["old"] = json!({"health":"warning","t":1});
        assert_eq!(plan(&input)["action"], "cached");
        input["awake"] = json!(true);
        assert_eq!(plan(&input)["action"], "own");
        input["awake"] = json!(false);
        input["rotational"] = json!(false);
        assert_eq!(plan(&input)["action"], "own");
        input["rotational"] = json!(true);
        input["installed"] = json!(true);
        assert_eq!(plan(&input)["action"], "smartctl");
    }

    #[test]
    fn standby_preserves_old_data_and_failure_is_not_healthy() {
        let old = json!({"health":"warning","reasons":["pending"],"temp":40,"t":1});
        let summary = smartctl_summary(&json!({"standby":true}), &old, &json!(900));
        assert_eq!(summary["health"], "warning");
        assert_eq!(summary["reasons"], json!(["pending"]));
        assert_eq!(summary["standby"], true);
        assert_eq!(summary["t"], 900);
        let fresh = smartctl_summary(
            &json!({"standby":true,"health":"unknown","supported":true}),
            &Value::Null,
            &json!(900),
        );
        assert_eq!(fresh["health"], "unknown");
        let error = error_summary(&json!("admin.unavailable"), &json!(901));
        assert_eq!(error["health"], "unknown");
        assert_eq!(error["supported"], false);
        assert_eq!(error["error"], "admin.unavailable");
        let wrapped = super::super::smart::request(
            &json!({"cmd":"refreshError","error":"admin.unavailable","t":901}),
        )
        .unwrap();
        assert!(wrapped.get("error").is_none());
        assert_eq!(wrapped["summary"]["error"], "admin.unavailable");
        let wrapped = super::super::smart::request(
            &json!({"cmd":"refreshSmartctl","model":{"standby":true},"old":error,"t":902}),
        )
        .unwrap();
        assert!(wrapped.get("error").is_none());
        assert_eq!(wrapped["summary"]["error"], "admin.unavailable");
    }
}
