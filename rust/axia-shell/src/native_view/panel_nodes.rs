//! The panels of the bar that Rust already described for the React renderer (`network.rs`, `tray.rs`:
//! `{"type": "view" | "text" | "button" | "input" | "image" | "scroll" | "fileTile" | "contextMenu", …}`)
//! as the nodes the native view host draws (`{"kind": …}`). The panels keep their own logic; only the
//! vocabulary changes:
//!   - `text`: the caption is `text` there and `label` here;
//!   - `button`: always the small one, as the panels have always drawn it;
//!   - `input`: its edits go to `change` (the host's name for what the panel called `action`);
//!   - `fileTile`: a view that carries its full name as a `tooltip`;
//!   - `contextMenu`: the host's `menu` node.
use serde_json::{json, Value};

pub(super) fn convert(node: &Value) -> Value {
    let Some(fields) = node.as_object() else { return Value::Null };
    let mut out = serde_json::Map::new();
    for (key, value) in fields {
        match key.as_str() {
            "type" | "children" | "text" | "action" => {}
            _ => {
                out.insert(key.clone(), value.clone());
            }
        }
    }
    let kind = node["type"].as_str().unwrap_or("view");
    let children = || -> Vec<Value> {
        node["children"].as_array().map(|c| c.iter().map(convert).filter(|v| !v.is_null()).collect()).unwrap_or_default()
    };
    match kind {
        "text" => {
            out.insert("kind".into(), json!("text"));
            out.insert("label".into(), node["text"].clone());
        }
        "button" => {
            out.insert("kind".into(), json!("button"));
            out.insert("small".into(), json!(true));
            out.insert("action".into(), node["action"].clone());
        }
        "input" => {
            out.insert("kind".into(), json!("input"));
            out.insert("change".into(), node["action"].clone());
        }
        "image" => {
            out.insert("kind".into(), json!("image"));
        }
        "scroll" => {
            out.insert("kind".into(), json!("scroll"));
            out.insert("children".into(), Value::Array(children()));
        }
        "contextMenu" => {
            out.insert("kind".into(), json!("menu"));
            out.insert("events".into(), json!({"onDismiss":["closeContext"]}));
        }
        // "fileTile" keeps its `tooltip`: the host shows it after the pointer rests on the view
        _ => {
            out.insert("kind".into(), json!("view"));
            out.insert("children".into(), Value::Array(children()));
        }
    }
    Value::Object(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_react_vocabulary_becomes_native_nodes() {
        let tree = json!({"type":"view","style":{"gap":10},"children":[
            {"type":"text","text":{"key":"network.quick.wired"},"style":{"fontSize":13}},
            {"type":"button","label":{"key":"network.quick.scan"},"action":["scan"],"disabled":true},
            {"type":"input","value":"pw","secure":true,"action":["password"],"submit":["connect"],"cancel":["cancel"]},
            {"type":"scroll","style":{"height":40},"children":[{"type":"view","events":{"onClick":["select","a"]}}]},
            {"type":"fileTile","tooltip":"Discord","events":{"onClick":["activate","k"]},"children":[{"type":"image","src":"/x.png"}]}]});
        let out = convert(&tree);
        assert_eq!(out["kind"], "view");
        assert_eq!(out["style"]["gap"], 10);
        let kids = out["children"].as_array().unwrap();
        assert_eq!((kids[0]["kind"].clone(), kids[0]["label"].clone()), (json!("text"), json!({"key":"network.quick.wired"})));
        assert!(kids[0].get("text").is_none() && kids[0].get("type").is_none());
        assert_eq!((kids[1]["kind"].clone(), kids[1]["action"].clone(), kids[1]["small"].clone(), kids[1]["disabled"].clone()),
            (json!("button"), json!(["scan"]), json!(true), json!(true)));
        assert_eq!((kids[2]["kind"].clone(), kids[2]["change"].clone(), kids[2]["submit"].clone(), kids[2]["secure"].clone()),
            (json!("input"), json!(["password"]), json!(["connect"]), json!(true)));
        assert!(kids[2].get("action").is_none(), "an edit is a `change` for the host");
        assert_eq!(kids[3]["kind"], "scroll");
        assert_eq!(kids[3]["children"][0]["events"]["onClick"], json!(["select", "a"]));
        assert_eq!((kids[4]["kind"].clone(), kids[4]["tooltip"].clone()), (json!("view"), json!("Discord")));
        assert_eq!(kids[4]["children"][0], json!({"kind":"image","src":"/x.png"}));
    }

    #[test]
    fn a_context_menu_is_the_hosts_menu_that_closes_with_the_panel() {
        let out = convert(&json!({"type":"contextMenu","absolute":true,"x":5,"y":6,"items":[{"label":"Open","action":["menuEvent","k",1]}]}));
        assert_eq!(out["kind"], "menu");
        assert_eq!((out["x"].clone(), out["y"].clone(), out["absolute"].clone()), (json!(5), json!(6), json!(true)));
        assert_eq!(out["items"][0]["action"], json!(["menuEvent", "k", 1]));
        assert_eq!(out["events"]["onDismiss"], json!(["closeContext"]));
    }

    #[test]
    fn what_is_not_a_node_is_dropped() {
        assert!(convert(&Value::Null).is_null());
        let out = convert(&json!({"type":"view","children":[null, {"type":"text","text":"a"}]}));
        assert_eq!(out["children"].as_array().unwrap().len(), 1);
    }
}
