//! Remote text-field hints owned by the session; never stores typed text.
use serde_json::{json, Value};

#[derive(Default)]
pub(crate) struct Fields { linux: Option<Value>, app: Option<Value> }

#[derive(Default)]
pub(crate) struct Lift { pub window: Option<String>, pub asked: f64 }

impl Fields {
    pub(crate) fn request(&mut self, input: &Value) -> Result<Value, String> {
        match input["cmd"].as_str().unwrap_or("") {
            "status" => Ok(json!({"remote":self.linux.as_ref().or(self.app.as_ref())})),
            "linux" | "app" => {
                let linux=input["cmd"] == "linux";
                let on=input["on"] == true;
                let focused=input["focused"].as_str();
                let id=if linux {input["id"].as_str()} else {focused};
                if (linux && (id.is_none() || id != focused)) ||
                    (!linux && on && (focused.is_none() || input["app"] != input["focusedApp"])) {
                    return Ok(json!({"ignored":true}));
                }
                let slot=if linux {&mut self.linux} else {&mut self.app};
                let moved=on && slot.as_ref().and_then(|hint|hint["id"].as_str()) == id;
                let number=|value: &Value| if value.is_number() { value.clone() } else { Value::Null };
                *slot=if on { Some(json!({"id":id,"y":number(&input["y"]),"h":number(&input["h"]),
                    "fw":number(&input["fw"]),"fh":number(&input["fh"])})) } else {None};
                Ok(json!({"ignored":false,"moved":moved}))
            }
            "focus" => {
                let focused=input["focused"].as_str();
                let mut cleared=0;
                for slot in [&mut self.linux,&mut self.app] {
                    if slot.as_ref().is_some_and(|hint|hint["id"].as_str()!=focused) { *slot=None; cleared+=1; }
                }
                Ok(json!({"cleared":cleared}))
            }
            _ => Err("unknown on-screen keyboard field command".into()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn hints_follow_focus_preserve_priority_and_reject_other_apps() {
        let mut fields=Fields::default();
        let status=|fields: &mut Fields|fields.request(&json!({"cmd":"status"})).unwrap()["remote"].clone();
        let app=json!({"cmd":"app","focused":"linux#1","focusedApp":"notes","app":"notes","on":true,"y":100,"h":20,"fw":600,"fh":500});
        assert_eq!(fields.request(&app).unwrap(),json!({"ignored":false,"moved":false}));
        assert_eq!(fields.request(&app).unwrap()["moved"],true);
        assert_eq!(status(&mut fields)["y"],100);
        let foreign=json!({"cmd":"app","focused":"linux#1","focusedApp":"notes","app":"other","on":true});
        assert_eq!(fields.request(&foreign).unwrap()["ignored"],true);
        assert_eq!(fields.request(&json!({"cmd":"linux","focused":"linux#1","id":"linux#2","on":true})).unwrap()["ignored"],true);
        let linux=json!({"cmd":"linux","focused":"linux#1","id":"linux#1","on":true,"y":200,"h":10,"fw":600,"fh":500});
        assert_eq!(fields.request(&linux).unwrap()["moved"],false);
        assert_eq!(fields.request(&linux).unwrap()["moved"],true);
        assert_eq!(status(&mut fields)["y"],200);
        assert_eq!(fields.request(&json!({"cmd":"linux","focused":"linux#1","id":"linux#1","on":false})).unwrap()["moved"],false);
        assert_eq!(status(&mut fields)["y"],100);
        fields.request(&linux).unwrap();
        assert_eq!(fields.request(&json!({"cmd":"focus","focused":"linux#1"})).unwrap()["cleared"],0);
        assert_eq!(fields.request(&json!({"cmd":"focus","focused":"another"})).unwrap()["cleared"],2);
        assert!(status(&mut fields).is_null());
        fields.request(&json!({"cmd":"linux","focused":"linux#1","id":"linux#1","on":true,"y":"private text"})).unwrap();
        assert!(status(&mut fields)["y"].is_null());
        assert!(fields.request(&json!({"cmd":"invalid"})).is_err());
    }
}
