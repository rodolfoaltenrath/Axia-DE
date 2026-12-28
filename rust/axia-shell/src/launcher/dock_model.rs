//! Dock identifiers, pinned-list policy and quick-action validation.
//! JS supplies callback results and retains callback/object identity; all policy
//! runs here through the existing context-owned launcher transport.
use serde_json::{json, Value};

const FIRST: &str = "app:files";
const LOCKED: [&str; 3] = [FIRST, "shell:launcher", "app:settings"];

fn valid_key(kind: &str, key: &str) -> bool {
    let bytes = key.as_bytes();
    let Some(first) = bytes.first() else {
        return false;
    };
    match kind {
        "app" | "lpk" => {
            (if kind == "app" { 1..=40 } else { 2..=40 }).contains(&bytes.len())
                && first.is_ascii_lowercase()
                && bytes
                    .iter()
                    .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || *c == b'-')
        }
        "desktop" => {
            bytes.len() <= 62
                && (first.is_ascii_alphanumeric() || *first == b'_')
                && bytes
                    .iter()
                    .all(|c| c.is_ascii_alphanumeric() || b"._-".contains(c))
                && !key.contains("..")
                && !key.starts_with("lpk-")
        }
        "shell" => key == "launcher",
        _ => false,
    }
}

fn parse(id: &Value) -> Option<(&str, &str)> {
    let (kind, key) = id.as_str()?.split_once(':')?;
    valid_key(kind, key).then_some((kind, key))
}
/// The (kind, key) of a typed dock id, for the session rules.
#[allow(dead_code)] // the Dock's node example does not include the session model
pub(crate) fn parse_id(id: &Value) -> Option<(&str, &str)> {
    parse(id)
}

fn dock_id(kind: &Value, key: &Value) -> Value {
    match (kind.as_str(), key.as_str()) {
        (Some(kind), Some(key)) if valid_key(kind, key) => json!(format!("{kind}:{key}")),
        _ => Value::Null,
    }
}

fn typed(id: &Value, kind: &Value) -> Value {
    if parse(id).is_some() {
        return id.clone();
    }
    match id.as_str() {
        Some(id) if !id.is_empty() && !id.contains(':') => dock_id(kind, &json!(id)),
        _ => Value::Null,
    }
}

/// Apply the Dock's typed-ID validation to a launcher identity and classification.
pub(crate) fn typed_identity(id: &str, package: bool) -> Option<String> {
    let kind = if package { "lpk" } else { "app" };
    typed(&json!(id), &json!(kind)).as_str().map(str::to_owned)
}

fn files_first(list: &mut Vec<Value>) {
    if let Some(i) = list.iter().position(|id| id == FIRST) {
        if i > 0 {
            let id = list.remove(i);
            list.insert(0, id);
        }
    }
}

fn insert(list: &mut Vec<Value>, id: Value, index: &Value, shown: &[Value]) {
    let mut k = index
        .as_f64()
        .filter(|n| n.is_finite())
        .map(|n| (n + 0.5).floor().max(0.) as usize)
        .unwrap_or(shown.len());
    if shown.first().is_some_and(|id| id == FIRST) {
        k = k.max(1);
    }
    let at = shown
        .get(k)
        .and_then(|id| list.iter().position(|x| x == id))
        .unwrap_or(list.len());
    list.insert(at, id);
    files_first(list);
}

fn action_id(id: &str) -> bool {
    let b = id.as_bytes();
    !b.is_empty()
        && b.len() <= 48
        && b[0].is_ascii_alphanumeric()
        && b.iter()
            .all(|c| c.is_ascii_alphanumeric() || b"._-".contains(c))
}

fn args_valid(args: &Value) -> bool {
    let Some(args) = args.as_object() else {
        return false;
    };
    args.iter().all(|(key, v)| {
        let b = key.as_bytes();
        !b.is_empty()
            && b.len() <= 32
            && key != "nonce"
            && (b[0].is_ascii_alphabetic() || b[0] == b'_')
            && b.iter().all(|c| c.is_ascii_alphanumeric() || *c == b'_')
            && (v.is_null() || v.is_string() || v.is_number() || v.is_boolean())
    })
}

const RECENT_LIMIT: usize = 64;

/// Which Dock entries are shown and in what order.
///
/// Pinned ids come first, in their saved order; an id the Dock cannot resolve
/// (an uninstalled app) keeps its place in the list but is not shown. Running
/// apps that are not pinned follow in the order they were first seen, which is
/// kept between calls in `opened` because the window list is in stacking
/// order and every raise would reshuffle it. Recent apps (neither pinned nor
/// running) close the list, at most `recents` of them.
///
/// Input: `pinned`, `available` (ids the Dock can resolve to an app),
/// `launcher` (is the app launcher drawn as an item), `groups` (ids of the
/// apps with windows, in window order), `opened` (the previous result) and
/// `recent` plus `recents` (candidates and how many to show).
/// Output: `entries` (`{id, state}` with state `pinned`, `opened` or `recent`)
/// and `opened` for the next call.
fn order(input: &Value) -> Value {
    let strings = |name: &str| -> Vec<&str> {
        input[name]
            .as_array()
            .map(|list| list.iter().filter_map(Value::as_str).collect())
            .unwrap_or_default()
    };
    let pinned = strings("pinned");
    let available = strings("available");
    let mut groups: Vec<&str> = Vec::new();
    for id in strings("groups") {
        if !groups.contains(&id) {
            groups.push(id);
        }
    }
    let mut opened: Vec<&str> = Vec::new();
    for id in strings("opened") {
        if groups.contains(&id) && !opened.contains(&id) {
            opened.push(id);
        }
    }
    for id in &groups {
        if !opened.contains(id) {
            opened.push(id);
        }
    }

    let mut entries: Vec<(&str, &str)> = Vec::new();
    for id in &pinned {
        let shown = if *id == "shell:launcher" {
            input["launcher"] == true
        } else {
            available.contains(id)
        };
        if shown && !entries.iter().any(|(seen, _)| seen == id) {
            entries.push((id, "pinned"));
        }
    }
    for id in &opened {
        if !pinned.contains(id) {
            entries.push((id, "opened"));
        }
    }
    let limit = (input["recents"].as_u64().unwrap_or(0) as usize).min(RECENT_LIMIT);
    let mut recent = 0;
    for id in strings("recent") {
        if recent == limit {
            break;
        }
        if available.contains(&id) && !entries.iter().any(|(seen, _)| *seen == id) {
            entries.push((id, "recent"));
            recent += 1;
        }
    }
    json!({
        "entries": entries.iter().map(|(id, state)| json!({"id": id, "state": state})).collect::<Vec<_>>(),
        "opened": opened,
    })
}

/// How long a Dock item held far from the bar shows the remove cue, in ms.
const REMOVE_HOLD: f64 = 350.;

/// What a Dock drag is doing at one pointer position.
///
/// A Dock item taken away from the bar (not over a drop target, and not near it)
/// and held there for `REMOVE_HOLD` ms is being removed; releasing it then
/// unpins it, if it can be. Input: `source` (`"dock"` for an item taken from
/// the Dock), `pinned`, `locked`, `over` (is there a drop target under the
/// pointer), `near` (is the pointer still close to the bar), `outSince` (when
/// it left, 0 if it has not) and `now`. Output: `out`, `removable`, `removing`,
/// `outSince` for the next call, and `armMs`: when set, call again after that
/// many ms, because the hold ends without the pointer moving.
fn drag_state(input: &Value) -> Value {
    let from_dock = input["source"] == "dock";
    let flag = |name: &str| input[name] == true;
    let removable = from_dock && flag("pinned") && !flag("locked");
    let out = from_dock && !flag("over") && !flag("near");
    let now = input["now"].as_f64().unwrap_or(0.);
    let since = input["outSince"].as_f64().unwrap_or(0.);
    let (since, arm) = match (out, since != 0.) {
        (true, false) => (now, Some(REMOVE_HOLD + 10.)),
        (true, true) => (since, None),
        (false, _) => (0., None),
    };
    json!({"out": out, "removable": removable,
        "removing": removable && out && now - since >= REMOVE_HOLD,
        "outSince": since, "armMs": arm})
}

/// What releasing a dragged Dock item does: `unpin` (dropped on the Trash, or
/// held away from the bar), `move` (an item of the Dock dropped on a slot),
/// `pin` (an app from outside dropped on a slot) or `none`. `index` is the slot.
/// Input: `source`, `pinned`, `removing` (the state at the last move) and
/// `over` (null, or `{trash}` / `{index}`).
fn drop_action(input: &Value) -> Value {
    let from_dock = input["source"] == "dock";
    let over = &input["over"];
    let (action, index) = if over["trash"] == true {
        (if from_dock { "unpin" } else { "none" }, Value::Null)
    } else if over["index"].is_number() {
        let action = if from_dock && input["pinned"] == true { "move" } else { "pin" };
        (action, over["index"].clone())
    } else if from_dock && input["removing"] == true {
        ("unpin", Value::Null)
    } else {
        ("none", Value::Null)
    };
    json!({"action": action, "index": index})
}

const RECENT_KEPT: usize = 8;

/// The «Show recent apps» list: an app that opens a window moves to the front.
///
/// Input: `now` (the launcher ids with a window now), `previous` (what `now`
/// was on the last call) and `current` (the saved list). A Linux window with no
/// `.desktop` (`linux:…`) is never remembered. Output: `open` (to pass as
/// `previous` next time), `recents` and whether they `changed`.
fn recent_apps(input: &Value) -> Value {
    let strings = |name: &str| -> Vec<&str> {
        input[name]
            .as_array()
            .map(|list| list.iter().filter_map(Value::as_str).collect())
            .unwrap_or_default()
    };
    let (previous, current) = (strings("previous"), strings("current"));
    let mut now: Vec<&str> = Vec::new();
    for id in strings("now") {
        if !now.contains(&id) {
            now.push(id);
        }
    }
    let fresh: Vec<&str> = now
        .iter()
        .copied()
        .filter(|id| !previous.contains(id) && !id.starts_with("linux:"))
        .collect();
    let mut next = fresh.clone();
    next.extend(current.iter().copied().filter(|id| !fresh.contains(id)));
    next.truncate(RECENT_KEPT);
    // with nothing new the saved list stays as it is, even a longer one
    let recents = if fresh.is_empty() { current.clone() } else { next };
    json!({"open": now, "changed": recents != current, "recents": recents})
}

/// Stateless operations also work in the isolated app host: no filesystem or
/// session capability is used. The existing launcher bridge bounds JSON input.
pub(super) fn request(input: &Value) -> Result<Value, &'static str> {
    let cmd = input["cmd"].as_str().unwrap_or("");
    let id = &input["id"];
    let array = |name: &str| input[name].as_array().cloned().unwrap_or_default();
    match cmd {
        "constants" => Ok(
            json!({"kinds":["app","lpk","desktop","shell"],"first":FIRST,
            "launcher":"shell:launcher","locked":LOCKED}),
        ),
        "parse" => Ok(parse(id)
            .map(|(kind, key)| json!({"kind":kind,"key":key}))
            .unwrap_or(Value::Null)),
        "id" => Ok(dock_id(&input["kind"], &input["key"])),
        "typed" => Ok(typed(id, &input["kind"])),
        "normalize" => {
            let Some(list) = input["list"].as_array() else {
                return Ok(json!({"list":[],"changed":!input["list"].is_null()}));
            };
            let kinds = array("kinds");
            let mut out = Vec::new();
            for (i, id) in list.iter().enumerate() {
                let value = typed(id, kinds.get(i).unwrap_or(&Value::Null));
                if !value.is_null() && !out.contains(&value) {
                    out.push(value);
                }
            }
            Ok(json!({"changed":out != *list,"list":out}))
        }
        "locked" => Ok(json!(array("locked").contains(id))),
        "movable" => Ok(json!(id != FIRST)),
        "move" | "pin" | "unpin" | "ensure" => {
            let mut list = array("list");
            match cmd {
                "move" | "pin" => {
                    let exists = list.contains(id);
                    if (cmd == "move" && (!exists || id == FIRST))
                        || (cmd == "pin"
                            && (parse(id).is_none() || (exists && input["omitted"] == true)))
                    {
                        return Ok(json!(list));
                    }
                    if exists && id == FIRST {
                        return Ok(json!(list));
                    }
                    list.retain(|x| x != id);
                    insert(&mut list, id.clone(), &input["index"], &array("shown"));
                }
                "unpin" => {
                    if !array("locked").contains(id) {
                        list.retain(|x| x != id);
                    }
                }
                "ensure" => {
                    let defaults = array("defaults");
                    for id in array("required") {
                        if list.contains(&id) || parse(&id).is_none() {
                            continue;
                        }
                        let at = defaults
                            .iter()
                            .position(|x| x == &id)
                            .map(|d| {
                                defaults[..d]
                                    .iter()
                                    .rev()
                                    .find_map(|x| list.iter().position(|y| y == x).map(|i| i + 1))
                                    .unwrap_or(0)
                            })
                            .unwrap_or(list.len());
                        list.insert(at, id);
                    }
                    files_first(&mut list);
                }
                _ => unreachable!(),
            }
            Ok(json!(list))
        }
        "order" => Ok(order(input)),
        "recent" => Ok(recent_apps(input)),
        "dragState" => Ok(drag_state(input)),
        "drop" => Ok(drop_action(input)),
        "actions" => {
            let mut identities = Vec::new();
            let mut selected = Vec::new();
            let max = input["max"].as_f64().unwrap_or(f64::INFINITY);
            for (i, a) in array("candidates").iter().enumerate() {
                if !action_id(a["id"].as_str().unwrap_or(""))
                    || identities.contains(&a["identity"])
                    || a["label"].as_str().unwrap_or("").is_empty()
                    || !args_valid(&a["args"])
                {
                    continue;
                }
                identities.push(a["identity"].clone());
                selected.push(i);
                if selected.len() as f64 >= max {
                    break;
                }
            }
            Ok(json!(selected))
        }
        _ => Err("unknown dock operation"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn identifiers_are_bounded_ascii_and_namespace_specific() {
        for id in [
            "app:files",
            "lpk:notes",
            "desktop:org.mozilla.firefox",
            "shell:launcher",
        ] {
            assert!(parse(&json!(id)).is_some());
        }
        for id in [
            "app:A",
            "lpk:a",
            "desktop:a..b",
            "desktop:lpk-notes",
            "app:á",
            "shell:trash",
            "app:x\n",
        ] {
            assert!(parse(&json!(id)).is_none(), "{id:?}");
        }
        assert!(valid_key("desktop", &"x".repeat(62)));
        assert!(!valid_key("desktop", &"x".repeat(63)));
    }
    #[test]
    fn hidden_items_do_not_count_and_files_stays_first() {
        let r = request(
            &json!({"cmd":"pin","list":[FIRST,"lpk:gone","app:last"],"id":"app:new",
            "index":0,"shown":[FIRST,"app:last"]}),
        )
        .unwrap();
        assert_eq!(r, json!([FIRST, "lpk:gone", "app:new", "app:last"]));
    }
    #[test]
    fn action_arguments_reject_reserved_nested_and_non_ascii_keys() {
        assert!(args_valid(
            &json!({"section":"network","enabled":true,"empty":null})
        ));
        for args in [
            json!({"nonce":1}),
            json!({"nested":{}}),
            json!({"arr":[]}),
            json!({"á":1}),
        ] {
            assert!(!args_valid(&args));
        }
    }
    fn ordered(input: Value) -> Vec<String> {
        order(&input)["entries"]
            .as_array()
            .unwrap()
            .iter()
            .map(|e| format!("{}:{}", e["state"].as_str().unwrap(), e["id"].as_str().unwrap()))
            .collect()
    }
    #[test]
    fn pinned_come_first_and_uninstalled_ones_keep_their_place_but_are_hidden() {
        let list = ordered(json!({"pinned":[FIRST,"shell:launcher","lpk:gone","app:notes"],
            "available":[FIRST,"app:notes"],"launcher":true}));
        assert_eq!(list, ["pinned:app:files", "pinned:shell:launcher", "pinned:app:notes"]);
        let no_launcher = ordered(json!({"pinned":[FIRST,"shell:launcher"],"available":[FIRST]}));
        assert_eq!(no_launcher, ["pinned:app:files"]);
    }
    #[test]
    fn running_apps_that_are_not_pinned_keep_the_order_they_opened_in() {
        let first = order(&json!({"pinned":[FIRST],"available":[FIRST],
            "groups":["app:b","app:files","app:a"],"opened":[]}));
        assert_eq!(first["opened"], json!(["app:b", "app:files", "app:a"]));
        // a raise puts app:a on top of the window list; the dock keeps its place
        let second = order(&json!({"pinned":[FIRST],"available":[FIRST],
            "groups":["app:a","app:files","app:b","app:c"],"opened":first["opened"]}));
        assert_eq!(second["opened"], json!(["app:b", "app:files", "app:a", "app:c"]));
        assert_eq!(
            ordered(json!({"pinned":[FIRST],"available":[FIRST],
                "groups":["app:a","app:files","app:b","app:c"],"opened":first["opened"]})),
            ["pinned:app:files", "opened:app:b", "opened:app:a", "opened:app:c"]
        );
        // an app that closed leaves the memory, so it opens at the end next time
        let third = order(&json!({"pinned":[FIRST],"available":[FIRST],
            "groups":["app:a"],"opened":second["opened"]}));
        assert_eq!(third["opened"], json!(["app:a"]));
    }
    #[test]
    fn a_running_app_is_shown_even_when_the_dock_cannot_resolve_it() {
        let list = ordered(json!({"pinned":[],"available":[],"groups":["linux:orphan"]}));
        assert_eq!(list, ["opened:linux:orphan"]);
    }
    #[test]
    fn recent_apps_are_neither_pinned_nor_running_and_are_limited() {
        let input = |recents: u64| {
            json!({"pinned":[FIRST],"available":[FIRST,"app:a","app:b","app:c","app:d"],
                "groups":["app:a"],"opened":[],"recent":["app:a",FIRST,"app:gone","app:b","app:c","app:d"],
                "recents":recents})
        };
        assert_eq!(
            ordered(input(2)),
            ["pinned:app:files", "opened:app:a", "recent:app:b", "recent:app:c"]
        );
        assert_eq!(ordered(input(0)), ["pinned:app:files", "opened:app:a"]);
        assert_eq!(ordered(json!({"recent":["app:a"],"available":["app:a"]})), Vec::<String>::new());
    }
    #[test]
    fn an_app_that_opens_a_window_moves_to_the_front_of_the_recent_list() {
        let r = recent_apps(&json!({"now":["files","notes"],"previous":["files"],"current":["a","notes","b"]}));
        assert_eq!(r["recents"], json!(["notes", "a", "b"]));
        assert_eq!(r["open"], json!(["files", "notes"]));
        assert_eq!(r["changed"], true);
    }
    #[test]
    fn recent_apps_are_limited_and_linux_windows_without_a_desktop_file_are_skipped() {
        let current: Vec<String> = (0..8).map(|i| format!("old{i}")).collect();
        let r = recent_apps(&json!({"now":["new","linux:foot","new"],"previous":[],"current":current}));
        assert_eq!(r["open"], json!(["new", "linux:foot"]));
        let recents = r["recents"].as_array().unwrap();
        assert_eq!((recents.len(), &recents[0], &recents[7]), (8, &json!("new"), &json!("old6")));
    }
    #[test]
    fn nothing_new_leaves_the_saved_list_alone() {
        let r = recent_apps(&json!({"now":["a"],"previous":["a","b"],"current":["x","y"]}));
        assert_eq!((r["changed"].clone(), r["recents"].clone()), (json!(false), json!(["x", "y"])));
        let again = recent_apps(&json!({"now":["x"],"previous":[],"current":["x","y"]}));
        assert_eq!(again["changed"], false, "already in front");
    }
    fn drag(extra: Value) -> Value {
        let mut input = json!({"source":"dock","pinned":true,"locked":false,"over":false,"near":false,"outSince":0,"now":1000});
        input.as_object_mut().unwrap().extend(extra.as_object().unwrap().clone());
        drag_state(&input)
    }
    #[test]
    fn an_item_held_away_from_the_bar_shows_the_remove_cue_after_the_hold() {
        let left = drag(json!({}));
        assert_eq!((&left["out"], &left["removing"], &left["outSince"]), (&json!(true), &json!(false), &json!(1000.)));
        assert_eq!(left["armMs"], 360., "the hold ends without the pointer moving");
        let held = drag(json!({"outSince":1000,"now":1349}));
        assert_eq!((&held["removing"], &held["armMs"]), (&json!(false), &Value::Null));
        assert_eq!(drag(json!({"outSince":1000,"now":1350}))["removing"], true);
        let back = drag(json!({"outSince":1000,"near":true}));
        assert_eq!((&back["out"], &back["outSince"]), (&json!(false), &json!(0.)));
    }
    #[test]
    fn locked_items_and_items_from_outside_never_show_the_remove_cue() {
        let locked = drag(json!({"locked":true,"outSince":1,"now":5000}));
        assert_eq!((&locked["out"], &locked["removable"], &locked["removing"]), (&json!(true), &json!(false), &json!(false)));
        let unpinned = drag(json!({"pinned":false,"outSince":1,"now":5000}));
        assert_eq!(unpinned["removing"], false);
        let outside = drag(json!({"source":"launcher","outSince":1,"now":5000}));
        assert_eq!((&outside["out"], &outside["removing"], &outside["armMs"]), (&json!(false), &json!(false), &Value::Null));
        assert_eq!(drag(json!({"over":true}))["out"], false);
    }
    #[test]
    fn releasing_a_dragged_item_unpins_moves_or_pins_it() {
        let drop = |extra: Value| {
            let mut input = json!({"source":"dock","pinned":true,"removing":false,"over":null});
            input.as_object_mut().unwrap().extend(extra.as_object().unwrap().clone());
            let r = drop_action(&input);
            (r["action"].as_str().unwrap().to_string(), r["index"].clone())
        };
        assert_eq!(drop(json!({"over":{"trash":true}})), ("unpin".into(), Value::Null));
        assert_eq!(drop(json!({"over":{"trash":true},"source":"launcher"})), ("none".into(), Value::Null));
        assert_eq!(drop(json!({"over":{"index":0}})), ("move".into(), json!(0)));
        assert_eq!(drop(json!({"over":{"index":2},"source":"launcher"})), ("pin".into(), json!(2)));
        assert_eq!(drop(json!({"over":{"index":2},"pinned":false})), ("pin".into(), json!(2)));
        assert_eq!(drop(json!({"removing":true})), ("unpin".into(), Value::Null));
        assert_eq!(drop(json!({"removing":true,"source":"launcher"})), ("none".into(), Value::Null));
        assert_eq!(drop(json!({})), ("none".into(), Value::Null));
    }
    #[test]
    fn malformed_ordering_input_is_ignored() {
        let list = ordered(json!({"pinned":[1,null,FIRST],"available":[FIRST,7],"groups":"x","recents":-3}));
        assert_eq!(list, ["pinned:app:files"]);
        assert_eq!(order(&json!({}))["opened"], json!([]));
    }
    #[test]
    fn malformed_operations_fail_without_session_state() {
        assert!(request(&json!({})).is_err());
        assert_eq!(
            request(&json!({"cmd":"normalize","list":null})).unwrap(),
            json!({"list":[],"changed":false})
        );
    }
}
