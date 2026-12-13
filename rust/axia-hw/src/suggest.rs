//! Hardware suggestion policy. Package information and plan checks are supplied
//! by the session; this module never installs or discovers packages itself.
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};

fn arr(v: &Value) -> &[Value] {
    v.as_array().map(Vec::as_slice).unwrap_or(&[])
}
fn text(v: &Value) -> &str {
    v.as_str().unwrap_or("")
}
fn truthy(v: &Value) -> bool {
    match v {
        Value::Null => false,
        Value::Bool(b) => *b,
        Value::Number(n) => n.as_f64().is_some_and(|n| n != 0.),
        Value::String(s) => !s.is_empty(),
        _ => true,
    }
}
fn contains(v: &Value, needle: &Value) -> bool {
    arr(v).contains(needle)
}

/// Match one or more declarative conditions against hardware facts.
pub fn matches(cond: &Value, facts: &Value) -> bool {
    let Some(map) = cond.as_object() else {
        return false;
    };
    if map.is_empty() {
        return false;
    }
    map.iter().all(|(key, v)| match key.as_str() {
        "any" => arr(v).iter().any(|c| matches(c, facts)),
        "all" => !arr(v).is_empty() && arr(v).iter().all(|c| matches(c, facts)),
        "dmi" => v.as_object().is_none_or(|m| {
            m.iter()
                .all(|(field, vals)| contains(vals, &json!(text(&facts["dmi"][field]))))
        }),
        "pci" => arr(&facts["pci"]).iter().any(|d| {
            ["vendor", "device"]
                .iter()
                .all(|k| !truthy(&v[*k]) || contains(&v[*k], &json!(text(&d[*k]))))
                && (!truthy(&v["class"])
                    || arr(&v["class"])
                        .iter()
                        .any(|p| text(&d["class"]).starts_with(text(p))))
        }),
        "virtio" | "compatible" => arr(&facts[key]).iter().any(|n| contains(v, n)),
        "arch" => contains(v, &json!(text(&facts["arch"]))),
        _ => false,
    })
}

fn package_name(s: &str) -> bool {
    let b = s.as_bytes();
    b.len() >= 2 && b[0].is_ascii_lowercase() || b.len() >= 2 && b[0].is_ascii_digit()
}
fn package_valid(s: &str) -> bool {
    package_name(s)
        && s.bytes()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || b"+.-".contains(&c))
}

fn build(
    mut base: Value,
    names: &[Value],
    info: &Value,
    require: &str,
    installed_when: Option<&Value>,
    explain: bool,
    blocked: &HashSet<String>,
) -> Option<Value> {
    let mut known = Vec::new();
    let mut missing = Vec::new();
    let mut installed = Vec::new();
    for name in names {
        let n = text(name);
        let item = if package_valid(n) {
            &info[n]
        } else {
            &Value::Null
        };
        if item.is_null() {
            missing.push(name.clone());
            continue;
        }
        known.push(name.clone());
        if truthy(&item["installed"]) {
            installed.push(name.clone());
        }
    }
    let install: Vec<_> = known
        .iter()
        .filter(|n| !installed.contains(n))
        .cloned()
        .collect();
    let done_by_key = installed_when.is_some_and(|x| arr(x).iter().all(|n| installed.contains(n)));
    let mut state = if done_by_key
        || (!known.is_empty() && install.is_empty() && (require == "any" || missing.is_empty()))
    {
        "installed"
    } else if if require.is_empty() || require == "all" {
        !missing.is_empty()
    } else {
        known.is_empty()
    } {
        "unavailable"
    } else {
        "install"
    };
    if state == "install" && blocked.contains(text(&base["id"])) {
        state = "unavailable";
    }
    if state == "unavailable" && !explain {
        return None;
    }
    base["packages"] = json!(names);
    base["install"] = if state == "install" {
        json!(install)
    } else {
        json!([])
    };
    base["missing"] = if !missing.is_empty() || state != "unavailable" {
        json!(missing)
    } else {
        json!(install)
    };
    base["state"] = json!(state);
    Some(base)
}

/// Evaluate the data rules using a package snapshot and IDs whose plans failed.
pub fn evaluate(
    data: &Value,
    facts: &Value,
    info: &Value,
    dismissed: &Value,
    blocked: &[String],
) -> Vec<Value> {
    if data.is_null() || facts.is_null() {
        return vec![];
    }
    let denied: HashSet<_> = arr(dismissed).iter().filter_map(Value::as_str).collect();
    let blocked: HashSet<_> = blocked.iter().cloned().collect();
    let mut out = Vec::new();
    if facts["caseFound"] == "argon-one-v5" {
        out.push(json!({"id":"argonCase","text":"argonCase","params":{},"packages":[],"install":[],"state":"setup","free":true,"component":"","notes":[],"icon":"board"}));
    }
    for r in arr(&data["rules"]) {
        let Some(id) = r["id"].as_str() else { continue };
        if !matches(&r["when"], facts) {
            continue;
        }
        let icon = if text(&r["icon"]).is_empty() {
            "package"
        } else {
            text(&r["icon"])
        };
        let base = json!({"id":id,"text":id,"params":{},"free":r["free"]!=false,"component":text(&r["component"]),"notes":arr(&r["notes"]),"icon":icon});
        if let Some(s) = build(
            base,
            arr(&r["packages"]),
            info,
            text(&r["require"]),
            r.get("installedWhen").filter(|v| truthy(v)),
            r["ifUnavailable"] == "explain",
            &blocked,
        ) {
            out.push(s);
        }
    }
    let mut seen = HashSet::new();
    let mut ipp = false;
    for d in arr(&facts["usb"]) {
        let vendor = text(&d["vendor"]);
        if vendor.len() != 4
            || !vendor
                .bytes()
                .all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(&c))
        {
            continue;
        }
        let interfaces = arr(&d["ifaces"]);
        if interfaces.iter().any(|i| i == "070104") {
            ipp = true;
        }
        let v = &data["usb"]["vendors"][vendor];
        if v.is_null() {
            continue;
        }
        for (kind, active) in [
            (
                "printer",
                interfaces.iter().any(|i| text(i).starts_with("07")),
            ),
            ("scanner", d["sane"] == true),
        ] {
            let id = format!("{kind}:{vendor}");
            let names = arr(&v[kind]);
            if !active || names.is_empty() || !seen.insert(id.clone()) {
                continue;
            }
            let base = json!({"id":id,"text":kind,"params":{"vendor":text(&v["name"])},"free":true,"component":"","notes":[],"icon":kind});
            if let Some(s) = build(base, names, info, "", None, false, &blocked) {
                out.push(s);
            }
        }
    }
    let names = arr(&data["usb"]["ippUsb"]);
    if ipp && !names.is_empty() {
        let base = json!({"id":"ippUsb","text":"ippUsb","params":{},"free":true,"component":"","notes":[],"icon":"printer"});
        if let Some(s) = build(base, names, info, "", None, false, &blocked) {
            out.push(s);
        }
    }
    struct Group {
        kind: String,
        files: Vec<String>,
        drivers: Vec<String>,
    }
    let fw = &data["firmware"];
    let mut groups: Vec<(String, Group)> = Vec::new();
    let mut index = HashMap::new();
    for item in arr(&facts["firmware"]["missing"]) {
        let file = text(&item["file"]);
        let hit = arr(&fw["map"])
            .iter()
            .find(|m| !text(&m["prefix"]).is_empty() && file.starts_with(text(&m["prefix"])));
        let Some(hit) = hit else { continue };
        let pkg = text(&hit["package"]);
        if file.is_empty() || !package_valid(pkg) {
            continue;
        }
        let idx = *index.entry(pkg.to_string()).or_insert_with(|| {
            groups.push((
                pkg.into(),
                Group {
                    kind: text(&hit["kind"]).into(),
                    files: vec![],
                    drivers: vec![],
                },
            ));
            groups.len() - 1
        });
        let group = &mut groups[idx].1;
        if !group.files.iter().any(|f| f == file) {
            group.files.push(file.into());
        }
        let driver = text(&item["driver"]);
        if !driver.is_empty() && driver != "-" && !group.drivers.iter().any(|d| d == driver) {
            group.drivers.push(driver.into());
        }
    }
    for (pkg, g) in groups {
        if truthy(&info[&pkg]["installed"]) {
            continue;
        }
        let kind = if ["wifi", "bluetooth", "network", "graphics"].contains(&g.kind.as_str()) {
            g.kind.as_str()
        } else {
            "other"
        };
        let component = if text(&fw["component"]).is_empty() {
            "non-free-firmware"
        } else {
            text(&fw["component"])
        };
        let base = json!({"id":format!("firmware:{pkg}"),"text":format!("firmware.{kind}"),"params":{"package":pkg,"driver":g.drivers.join(", "),"files":g.files.iter().take(3).cloned().collect::<Vec<_>>().join(", "),"count":g.files.len()},"free":false,"component":component,"notes":["firmware"],"icon":kind});
        if let Some(s) = build(base, &[json!(pkg)], info, "", None, true, &blocked) {
            out.push(s);
        }
    }
    out.retain(|s| !denied.contains(text(&s["id"])));
    out.sort_by_key(|s| match text(&s["state"]) {
        "setup" | "install" => 0,
        "unavailable" => 1,
        _ => 2,
    });
    out
}

/// Parse validated firmware records from the administrative helper.
pub fn firmware_from_log(lines: &Value) -> Vec<Value> {
    arr(lines)
        .iter()
        .filter_map(|line| {
            let mut p = text(line).split(' ');
            let (Some("fw"), Some(file), Some(driver), None) =
                (p.next(), p.next(), p.next(), p.next())
            else {
                return None;
            };
            if file.is_empty()
                || file.len() > 199
                || file.starts_with('/')
                || file.contains("..")
                || !file
                    .bytes()
                    .all(|c| c.is_ascii_alphanumeric() || b"._+,/-".contains(&c))
                || driver.is_empty()
                || driver.len() > 32
                || !driver
                    .bytes()
                    .all(|c| c.is_ascii_alphanumeric() || b"_-".contains(&c))
            {
                return None;
            }
            Some(json!({"file":file,"driver":if driver=="-" {""} else {driver}}))
        })
        .collect()
}

pub fn fresh(list: &Value, notified: &Value) -> Vec<Value> {
    let seen = arr(notified);
    arr(list)
        .iter()
        .filter(|s| (s["state"] == "install" || s["state"] == "setup") && !seen.contains(&s["id"]))
        .cloned()
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    fn data() -> Value {
        serde_json::from_str(include_str!("../../../assets/store/suggestions.json")).unwrap()
    }
    fn info() -> Value {
        json!({"open-vm-tools":{"installed":null},"linux-headers-amd64":{"installed":null},"nvidia-driver":{"installed":null},"firmware-misc-nonfree":{"installed":null},"firmware-iwlwifi":{"installed":null},"hplip":{"installed":null},"libsane-hpaio":{"installed":null},"ipp-usb":{"installed":null}})
    }
    #[test]
    fn rules_package_states_and_failed_plans() {
        let facts = json!({"arch":"x86_64","dmi":{"sysVendor":"VMware, Inc."},"pci":[{"vendor":"10de","class":"030000"}]});
        let got = evaluate(&data(), &facts, &info(), &json!([]), &[]);
        assert_eq!(
            got.iter().map(|v| text(&v["id"])).collect::<Vec<_>>(),
            vec!["vmwareTools", "nvidiaDriver"]
        );
        let got = evaluate(
            &data(),
            &facts,
            &info(),
            &json!(["vmwareTools"]),
            &["nvidiaDriver".into()],
        );
        assert_eq!(got.len(), 1);
        assert_eq!(got[0]["state"], "unavailable");
        assert_eq!(arr(&got[0]["missing"]).len(), 3);
        let mut installed = info();
        installed["nvidia-driver"]["installed"] = json!("1.0");
        let got = evaluate(
            &data(),
            &facts,
            &installed,
            &json!([]),
            &["nvidiaDriver".into()],
        );
        assert_eq!(
            got.iter().find(|v| v["id"] == "nvidiaDriver").unwrap()["state"],
            "installed"
        );
        assert!(!matches(&json!({"all":[]}), &facts));
        assert!(!matches(&json!({"unknown":["x"]}), &facts));
    }
    #[test]
    fn firmware_is_grouped_and_logs_are_confined() {
        let facts = json!({"firmware":{"missing":[{"file":"iwlwifi-one.ucode","driver":"iwlwifi"},{"file":"iwlwifi-two.ucode","driver":"iwlwifi"},{"file":"iwlwifi-one.ucode","driver":"iwlwifi"}]}});
        let got = evaluate(&data(), &facts, &info(), &json!([]), &[]);
        assert_eq!(got.len(), 1);
        assert_eq!(got[0]["id"], "firmware:firmware-iwlwifi");
        assert_eq!(got[0]["params"]["count"], 2);
        assert_eq!(
            firmware_from_log(&json!([
                "fw rtl_bt/a.bin -",
                "fw ../etc/shadow x",
                "fw /a x",
                "fw a b c"
            ])),
            vec![json!({"file":"rtl_bt/a.bin","driver":""})]
        );
        assert_eq!(
            fresh(&json!(got), &json!(["firmware:firmware-iwlwifi"])).len(),
            0
        );
    }
    #[test]
    fn usb_rules_are_deduplicated_and_no_device_is_invented() {
        let facts = json!({"usb":[{"vendor":"03f0","ifaces":["070104"],"sane":true},{"vendor":"03f0","ifaces":["070104"],"sane":true}]});
        let got = evaluate(&data(), &facts, &info(), &json!([]), &[]);
        let ids: Vec<_> = got.iter().map(|s| text(&s["id"])).collect();
        assert!(ids.contains(&"printer:03f0"));
        assert_eq!(ids.iter().filter(|id| **id == "printer:03f0").count(), 1);
        assert!(ids.contains(&"ippUsb"));
        assert!(evaluate(
            &data(),
            &json!({"usb":[{"vendor":"../x","ifaces":["070104"]}]}),
            &info(),
            &json!([]),
            &[]
        )
        .is_empty());
    }
}

#[cfg(test)]
mod migration_tests {
    use super::*;
    /// Frozen outputs from the pre-migration JavaScript rules, including all
    /// hardware, package, failure and dismissal cases from its test suite.
    #[test]
    fn matches_previous_suggestion_engine_on_recorded_cases() {
        let data: Value =
            serde_json::from_str(include_str!("../../../assets/store/suggestions.json")).unwrap();
        let cases = include_str!("../tests/fixtures/suggest_parity.jsonl");
        for (index, line) in cases.lines().enumerate() {
            let mut fixture: Value = serde_json::from_str(line).unwrap();
            let input = &mut fixture["input"];
            if input["data"] == "@DATA@" {
                input["data"] = data.clone();
            }
            let actual = match input["op"].as_str().unwrap() {
                "evaluate" => {
                    let blocked: Vec<String> = arr(&input["blocked"])
                        .iter()
                        .filter_map(|v| v.as_str().map(str::to_owned))
                        .collect();
                    json!(evaluate(
                        &input["data"],
                        &input["facts"],
                        &input["info"],
                        &input["dismissed"],
                        &blocked
                    ))
                }
                "matches" => json!(matches(&input["cond"], &input["facts"])),
                "firmware" => json!(firmware_from_log(&input["lines"])),
                "fresh" => json!(fresh(&input["list"], &input["notified"])),
                op => panic!("unexpected operation {op}"),
            };
            assert_eq!(actual, fixture["expected"], "fixture {}", index + 1);
        }
    }
}

#[cfg(test)]
mod data_tests {
    use super::*;
    #[test]
    fn suggestion_data_and_translations_are_complete() {
        let data: Value =
            serde_json::from_str(include_str!("../../../assets/store/suggestions.json")).unwrap();
        let mut ids = HashSet::new();
        let mut needed = vec![
            "title".to_string(),
            "subtitle".into(),
            "fixture".into(),
            "nonfreeBadge".into(),
            "installNonfree".into(),
            "confirmNonfree".into(),
            "dismiss".into(),
            "whatChanges".into(),
            "job".into(),
            "note.nonfree".into(),
            "note.firmware".into(),
            "notify.title".into(),
            "notify.body".into(),
            "notify.open".into(),
        ];
        for rule in arr(&data["rules"]) {
            let id = text(&rule["id"]);
            assert!(!id.is_empty() && ids.insert(id.to_string()));
            for p in arr(&rule["packages"]) {
                assert!(package_valid(text(p)));
                assert_ne!(p, "open-vm-tools-desktop");
            }
            for field in ["title", "why", "detail", "unavailable"] {
                needed.push(format!("{id}.{field}"));
            }
            for note in arr(&rule["notes"]) {
                if note != "nonfree" {
                    needed.push(format!("{id}.note.{}", text(note)));
                }
            }
        }
        if let Some(vendors) = data["usb"]["vendors"].as_object() {
            for (vendor, value) in vendors {
                assert!(
                    vendor.len() == 4
                        && vendor
                            .bytes()
                            .all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(&c))
                );
                for kind in ["printer", "scanner"] {
                    for package in arr(&value[kind]) {
                        assert!(package_valid(text(package)));
                    }
                }
            }
        }
        for package in arr(&data["usb"]["ippUsb"]) {
            assert!(package_valid(text(package)));
        }
        for item in arr(&data["firmware"]["map"]) {
            assert!(package_valid(text(&item["package"])));
            assert!(["wifi", "bluetooth", "network", "graphics", "other"]
                .contains(&text(&item["kind"])));
        }
        for kind in [
            "printer",
            "scanner",
            "ippUsb",
            "firmware.wifi",
            "firmware.bluetooth",
            "firmware.network",
            "firmware.graphics",
            "firmware.other",
        ] {
            for field in ["title", "why", "detail", "unavailable"] {
                needed.push(format!("{kind}.{field}"));
            }
        }
        needed.extend(
            ["argonCase.title", "argonCase.why", "argonCase.detail"]
                .iter()
                .map(|s| s.to_string()),
        );
        for (lang, raw) in [
            ("en", include_str!("../../../assets/locales/en/store.json")),
            ("es", include_str!("../../../assets/locales/es/store.json")),
            ("pt", include_str!("../../../assets/locales/pt/store.json")),
        ] {
            let catalog: Value = serde_json::from_str(raw).unwrap();
            for key in &needed {
                assert!(
                    !catalog[format!("suggest.{key}")].is_null(),
                    "missing {lang}: {key}"
                );
            }
        }
    }
}

#[cfg(test)]
mod abi_tests {
    use std::ffi::{CStr, CString};
    #[test]
    fn suggestion_json_abi_handles_invalid_input_and_returns_owned_json() {
        unsafe {
            assert!(crate::ffi::hw_suggest_json(std::ptr::null()).is_null());
            for bad in ["{", "{\"op\":\"invalid\"}"] {
                let input = CString::new(bad).unwrap();
                assert!(crate::ffi::hw_suggest_json(input.as_ptr()).is_null());
            }
            let input = CString::new(
                r#"{"op":"fresh","list":[{"id":"one","state":"install"}],"notified":[]}"#,
            )
            .unwrap();
            let output = crate::ffi::hw_suggest_json(input.as_ptr());
            assert!(!output.is_null());
            let value: serde_json::Value =
                serde_json::from_slice(CStr::from_ptr(output).to_bytes()).unwrap();
            libc::free(output.cast());
            assert_eq!(value[0]["id"], "one");
        }
    }
}
