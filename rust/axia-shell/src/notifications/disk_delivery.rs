//! Native disk-temperature notification delivery.
use super::*;

impl Service {
    /// Publish disk alerts directly through the session notification policy.
    pub(crate) fn disk_alerts(&mut self, alerts: &[Value], now: Instant) -> Vec<Value> {
        let mut effects = Vec::new();
        for alert in alerts {
            let disk = &alert["disk"];
            let Some(name) = disk["name"].as_str().filter(|name| !name.is_empty()) else {
                continue;
            };
            let Some(temp) = disk["temp"].as_f64() else {
                continue;
            };
            let label = disk["model"]
                .as_str()
                .filter(|model| !model.is_empty())
                .map(str::to_owned)
                .unwrap_or_else(|| format!("/dev/{name}"));
            self.configure_presentation(&Value::Null, &Value::Null);
            let title_key = if alert["critical"] == true {
                "monitor.diskAlert.critTitle"
            } else {
                "monitor.diskAlert.hotTitle"
            };
            let vars = json!({"name":label}).as_object().unwrap().clone();
            let title = self.presentation.i18n.t(title_key, &vars);
            let max = alert["max"]
                .as_f64()
                .map(|value| value.to_string())
                .unwrap_or_default();
            let vars =
                json!({"dev":format!("/dev/{name}"),"temp":(temp + 0.5).floor() as i64,"max":max})
                    .as_object()
                    .unwrap()
                    .clone();
            let body = self.presentation.i18n.t("monitor.diskAlert.hotBody", &vars);
            let action = self.presentation.text("monitor.diskAlert.open");
            let reply = self.command(
                &json!({"action":"push","notice":{
                "app":"monitor","title":title,"body":body,"sticky":alert["critical"] == true,
                "sound":true,"actions":[{"id":"open","label":action}]}}),
                now,
            );
            if let Some(id) = reply["result"].as_u64().filter(|id| *id > 0) {
                self.disk_actions
                    .insert(id, json!({"app":"monitor","disk":name}));
            }
            effects.extend(reply["effects"].as_array().into_iter().flatten().cloned());
        }
        effects
    }

    pub(crate) fn disk_health_alert(&mut self, alert: &Value, now: Instant) -> Vec<Value> {
        let disk = &alert["disk"];
        let Some(name) = disk["name"].as_str().filter(|name| !name.is_empty()) else {
            return Vec::new();
        };
        let failing = alert["health"] == "failing";
        let label = disk["model"]
            .as_str()
            .filter(|model| !model.is_empty())
            .map(str::to_owned)
            .unwrap_or_else(|| format!("/dev/{name}"));
        self.configure_presentation(&Value::Null, &Value::Null);
        let title_key = if failing {
            "monitor.diskAlert.failTitle"
        } else {
            "monitor.diskAlert.checkTitle"
        };
        let body_key = if failing {
            "monitor.diskAlert.failBody"
        } else {
            "monitor.diskAlert.checkBody"
        };
        let vars = json!({"name":label}).as_object().unwrap().clone();
        let title = self.presentation.i18n.t(title_key, &vars);
        let vars = json!({"dev":format!("/dev/{name}")})
            .as_object()
            .unwrap()
            .clone();
        let body = self.presentation.i18n.t(body_key, &vars);
        let action = self.presentation.text("monitor.health.openDisks");
        let reply = self.command(
            &json!({"action":"push","notice":{
            "app":"monitor","title":title,"body":body,"sticky":failing,
            "sound":true,"actions":[{"id":"open","label":action}]}}),
            now,
        );
        if let Some(id) = reply["result"].as_u64().filter(|id| *id > 0) {
            self.disk_actions
                .insert(id, json!({"app":"disks","disk":name}));
        }
        reply["effects"].as_array().cloned().unwrap_or_default()
    }
}
