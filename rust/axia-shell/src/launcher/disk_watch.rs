//! Session disk-temperature alert policy. The host supplies samples and delivers notices.
use serde_json::{json, Value};
use std::collections::HashMap;

const RENOTIFY_MS: i64 = 30 * 60 * 1000;
const HYSTERESIS: f64 = 3.0;
const MAX_DISKS: usize = 4096;

struct Hot {
    at: i64,
    armed: bool,
}

#[derive(Default)]
pub(super) struct DiskWatch {
    hot: HashMap<String, Hot>,
}

impl DiskWatch {
    pub(super) fn request(&mut self, input: &Value) -> Result<Value, &'static str> {
        let now = input["now"]
            .as_i64()
            .filter(|n| *n >= 0)
            .ok_or("invalid time")?;
        let disks = input["disks"].as_array().ok_or("invalid disks")?;
        if disks.len() > MAX_DISKS {
            return Err("disk limit exceeded");
        }
        let mut alerts = Vec::new();
        for disk in disks {
            let Some(name) = disk["name"]
                .as_str()
                .filter(|n| !n.is_empty() && n.len() <= 256)
            else {
                continue;
            };
            let Some(temp) = disk["temp"].as_f64().filter(|n| n.is_finite()) else {
                continue;
            };
            if disk["sensor"].as_str().is_none_or(str::is_empty) {
                continue;
            }
            let max = disk["tempMax"].as_f64().unwrap_or_else(|| {
                if disk["sensor"] == "nvme" {
                    75.0
                } else if disk["rota"] == true {
                    55.0
                } else {
                    70.0
                }
            });
            let crit = disk["tempCrit"].as_f64();
            if !self.hot.contains_key(name) && self.hot.len() >= MAX_DISKS {
                continue;
            }
            let state = self
                .hot
                .entry(name.to_owned())
                .or_insert(Hot { at: 0, armed: true });
            if temp < max - HYSTERESIS {
                state.armed = true;
            }
            if temp >= max && state.armed && now.saturating_sub(state.at) > RENOTIFY_MS {
                state.at = now;
                state.armed = false;
                alerts.push(
                    json!({"disk":disk,"max":max,"critical":crit.is_some_and(|v| temp >= v)}),
                );
            }
        }
        Ok(json!({"alerts":alerts}))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn check(watch: &mut DiskWatch, now: i64, disks: Value) -> Value {
        watch.request(&json!({"now":now,"disks":disks})).unwrap()["alerts"].clone()
    }

    #[test]
    fn temperature_thresholds_cooldown_and_per_disk_state() {
        let mut watch = DiskWatch::default();
        let at = RENOTIFY_MS + 1;
        let sample = json!([
            {"name":"nvme0n1","temp":75,"sensor":"nvme","tempCrit":80},
            {"name":"sda","temp":55,"sensor":"ata","rota":true,"tempMax":50,"tempCrit":55},
            {"name":"sdb","temp":70,"sensor":"ata"},
            {"name":"ignored","temp":90},
        ]);
        let alerts = check(&mut watch, at, sample.clone());
        assert_eq!(alerts.as_array().unwrap().len(), 3);
        assert_eq!(alerts[0]["max"], 75.0);
        assert_eq!(alerts[0]["critical"], false);
        assert_eq!(alerts[1]["critical"], true);
        assert_eq!(alerts[2]["max"], 70.0);
        assert!(check(&mut watch, at + RENOTIFY_MS + 1, sample.clone())
            .as_array()
            .unwrap()
            .is_empty());
        check(
            &mut watch,
            at + 1,
            json!([{"name":"nvme0n1","temp":72,"sensor":"nvme"}]),
        );
        assert!(check(&mut watch, at + RENOTIFY_MS + 2, sample.clone())
            .as_array()
            .unwrap()
            .is_empty());
        check(
            &mut watch,
            at + 2,
            json!([{"name":"nvme0n1","temp":71,"sensor":"nvme"}]),
        );
        assert_eq!(
            check(&mut watch, at + RENOTIFY_MS, sample.clone())
                .as_array()
                .unwrap()
                .len(),
            0
        );
        let again = check(&mut watch, at + RENOTIFY_MS + 1, sample);
        assert_eq!(again.as_array().unwrap().len(), 1);
        assert_eq!(again[0]["disk"]["name"], "nvme0n1");
    }

    #[test]
    fn rejects_invalid_requests_without_changing_state() {
        let mut watch = DiskWatch::default();
        assert!(watch.request(&json!({"now":-1,"disks":[]})).is_err());
        assert!(watch.request(&json!({"now":100,"disks":null})).is_err());
        assert!(watch
            .request(&json!({"now":100,"disks":vec![Value::Null; MAX_DISKS + 1]}))
            .is_err());
        assert!(watch.hot.is_empty());
    }
}
