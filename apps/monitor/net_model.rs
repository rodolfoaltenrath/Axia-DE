//! Pure network-list model shared by the native Monitor and SDK adapters.
//! This module owns no sockets or process state and is safe in isolated hosts.
use serde_json::{json, Value};
use std::{
    collections::HashMap,
    ffi::{c_char, CStr, CString},
};

// ECMAScript's trim and /\s/ include BOM and exclude U+0085.
fn js_space(c: char) -> bool {
    matches!(c, '\u{0009}'..='\u{000d}' | '\u{0020}' | '\u{00a0}' | '\u{1680}' | '\u{2000}'..='\u{200a}' | '\u{2028}' | '\u{2029}' | '\u{202f}' | '\u{205f}' | '\u{3000}' | '\u{feff}')
}
fn arr(v: &Value) -> &[Value] {
    v.as_array().map(Vec::as_slice).unwrap_or(&[])
}
fn text(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        Value::Number(n) => n.to_string(),
        Value::Bool(b) => b.to_string(),
        _ => String::new(),
    }
}
fn lc(v: &Value) -> String {
    text(v).to_lowercase()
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
fn number(v: &Value) -> f64 {
    match v {
        Value::Number(n) => n.as_f64().unwrap_or(0.),
        Value::String(s) => s.parse().unwrap_or(0.),
        Value::Bool(true) => 1.,
        _ => 0.,
    }
}
fn comparable_number(value: Option<&Value>) -> Option<f64> {
    match value? {
        Value::Null => Some(0.),
        Value::Bool(b) => Some(if *b { 1. } else { 0. }),
        Value::Number(n) => n.as_f64(),
        Value::String(s) => {
            let s = s.trim_matches(js_space);
            if s.is_empty() {
                Some(0.)
            } else {
                s.parse::<f64>().ok().filter(|n| n.is_finite())
            }
        }
        _ => None,
    }
}
fn v4(s: &str) -> Option<Vec<u8>> {
    let parts: Vec<_> = s.split('.').collect();
    if parts.len() != 4 {
        return None;
    }
    parts
        .iter()
        .map(|p| {
            if p.is_empty() || p.len() > 3 || !p.bytes().all(|b| b.is_ascii_digit()) {
                None
            } else {
                p.parse::<u8>().ok()
            }
        })
        .collect()
}
fn v6(s: &str) -> Option<Vec<u8>> {
    if !s.contains(':')
        || !s
            .bytes()
            .all(|b| b.is_ascii_hexdigit() || b == b':' || b == b'.')
    {
        return None;
    }
    let mut tail = Vec::new();
    let mut head = s;
    if s.contains('.') {
        let pos = s.rfind(':')?;
        tail = v4(&s[pos + 1..])?;
        head = if s[..=pos].ends_with("::") {
            &s[..=pos]
        } else {
            &s[..pos]
        };
    }
    let halves: Vec<_> = head.split("::").collect();
    if halves.len() > 2 {
        return None;
    }
    fn words(s: &str) -> Vec<&str> {
        if s.is_empty() {
            Vec::new()
        } else {
            s.split(':').collect()
        }
    }
    let a = words(halves[0]);
    let b = if halves.len() == 2 {
        words(halves[1])
    } else {
        vec![]
    };
    let needed = 8 - tail.len() / 2;
    if (halves.len() == 1 && a.len() != needed) || a.len() + b.len() > needed {
        return None;
    }
    let mut out = Vec::new();
    for word in &a {
        if word.is_empty() || word.len() > 4 || !word.bytes().all(|c| c.is_ascii_hexdigit()) {
            return None;
        }
        let n = u16::from_str_radix(word, 16).ok()?;
        out.extend(n.to_be_bytes());
    }
    if halves.len() == 2 {
        out.resize(out.len() + 2 * (needed - a.len() - b.len()), 0);
    }
    for word in &b {
        if word.is_empty() || word.len() > 4 || !word.bytes().all(|c| c.is_ascii_hexdigit()) {
            return None;
        }
        let n = u16::from_str_radix(word, 16).ok()?;
        out.extend(n.to_be_bytes());
    }
    out.extend(tail);
    Some(out)
}
fn address(s: &str) -> Option<Vec<u8>> {
    v4(s).or_else(|| v6(s))
}
fn cidr(s: &str) -> Option<(Vec<u8>, usize)> {
    if s.is_empty() {
        return None;
    }
    let p: Vec<_> = s.split('/').collect();
    if p.len() > 2 {
        return None;
    }
    let bytes = address(p[0])?;
    let max = bytes.len() * 8;
    let prefix = if p.len() == 1 {
        max
    } else {
        if p[1].is_empty() || p[1].len() > 3 || !p[1].bytes().all(|c| c.is_ascii_digit()) {
            return None;
        }
        p[1].parse().ok()?
    };
    (prefix <= max).then_some((bytes, prefix))
}
fn contains(bytes: &[u8], prefix: usize, ip: &str) -> bool {
    let Some(mut target) = address(ip) else {
        return false;
    };
    if bytes.len() == 4
        && target.len() == 16
        && target[..10] == [0; 10]
        && target[10..12] == [255, 255]
    {
        target = target[12..].to_vec();
    }
    bytes.len() == target.len()
        && prefix <= bytes.len() * 8
        && (0..prefix)
            .all(|i| (bytes[i / 8] >> (7 - i % 8)) & 1 == (target[i / 8] >> (7 - i % 8)) & 1)
}
fn normalized(kind: &str, value: &str) -> Option<Value> {
    let v = value.trim_matches(js_space);
    if v.is_empty() {
        return None;
    }
    let value = match kind {
        "ip" => {
            cidr(v)?;
            v.to_lowercase()
        }
        "port" => {
            if v.len() > 5 || !v.bytes().all(|c| c.is_ascii_digit()) {
                return None;
            }
            let n = v.parse::<u16>().ok()?;
            if n == 0 {
                return None;
            }
            n.to_string()
        }
        "proto" => {
            let n = v.to_lowercase();
            let n = if n == "quic" { "udp" } else { n.as_str() };
            if n != "tcp" && n != "udp" {
                return None;
            }
            n.into()
        }
        "country" => {
            if v.len() == 2 && v.bytes().all(|c| c.is_ascii_alphabetic()) {
                v.to_ascii_uppercase()
            } else {
                v.to_string()
            }
        }
        "domain" => {
            let low = v.to_lowercase();
            let stripped = low.strip_prefix("*.").unwrap_or(&low);
            stripped.strip_suffix('.').unwrap_or(stripped).to_owned()
        }
        _ => v.to_string(),
    };
    Some(json!({"type":kind,"value":value}))
}
fn typed(s: &str) -> Option<(&str, &str)> {
    let (kind, value) = s.split_once(':')?;
    (!kind.is_empty()
        && !value.is_empty()
        && kind.bytes().all(|c| c.is_ascii_alphabetic())
        && cidr(s).is_none())
    .then_some((kind, value))
}
fn chip(token: &str) -> Option<Value> {
    let s = token.trim_matches(js_space);
    if s.is_empty() {
        return None;
    }
    if let Some((kind, value)) = typed(s) {
        let name = kind.to_ascii_lowercase();
        let kind = match name.as_str() {
            "host" | "name" => "domain",
            "addr" | "address" | "cidr" => "ip",
            "protocol" => "proto",
            "cc" => "country",
            other => other,
        };
        if !["app", "domain", "ip", "port", "proto", "country"].contains(&kind) {
            return None;
        }
        return normalized(kind, value);
    }
    if cidr(s).is_some() {
        return normalized("ip", s);
    }
    if s.len() <= 5 && s.bytes().all(|c| c.is_ascii_digit()) {
        if let Ok(n) = s.parse::<u16>() {
            if n > 0 {
                return normalized("port", s);
            }
        }
    }
    if ["tcp", "udp", "quic"]
        .iter()
        .any(|v| s.eq_ignore_ascii_case(v))
    {
        return normalized("proto", s);
    }
    if s.len() == 2 && s.bytes().all(|b| b.is_ascii_uppercase()) {
        return normalized("country", s);
    }
    if s.contains('.') {
        return normalized("domain", s);
    }
    normalized("app", s)
}
fn parse_search(s: &str, commit: bool) -> Value {
    let mut chips = vec![];
    let mut rest = vec![];
    for tok in s.split(js_space).filter(|tok| !tok.is_empty()) {
        let c = if typed(tok).is_some() || commit {
            chip(tok)
        } else {
            None
        };
        if let Some(c) = c {
            chips.push(c)
        } else {
            rest.push(tok)
        }
    }
    json!({"chips":chips,"rest":rest.join(" ")})
}
fn chip_matches(flow: &Value, c: &Value, country: &str) -> bool {
    let value = lc(&c["value"]);
    match c["type"].as_str().unwrap_or("") {
        "app" => lc(&flow["appName"]).contains(&value) || lc(&flow["app"]).contains(&value),
        "domain" => {
            let fallback = vec![flow["name"].clone()];
            let names = if arr(&flow["names"]).is_empty() {
                &fallback
            } else {
                arr(&flow["names"])
            };
            names.iter().any(|n| {
                let n = lc(n);
                !n.is_empty()
                    && (n == value
                        || n.ends_with(&format!(".{value}"))
                        || (!value.contains('.') && n.contains(&value)))
            })
        }
        "ip" => {
            let addr = text(&flow["addr"]);
            !addr.is_empty()
                && cidr(&value).map_or_else(
                    || addr.to_lowercase().starts_with(&value),
                    |(b, p)| contains(&b, p, &addr),
                )
        }
        "port" => comparable_number(flow.get("port"))
            .zip(comparable_number(c.get("value")))
            .is_some_and(|(a, b)| a == b),
        "proto" => flow["proto"] == c["value"],
        "country" => {
            if text(&c["value"]).len() == 2 {
                flow["cc"] == c["value"]
            } else {
                country.to_lowercase().contains(&value)
            }
        }
        _ => true,
    }
}
fn matches(flow: &Value, query: &Value, country: &str) -> bool {
    let mut types: HashMap<String, Vec<&Value>> = HashMap::new();
    for c in arr(&query["chips"]) {
        types.entry(text(&c["type"])).or_default().push(c);
    }
    if types
        .values()
        .any(|list| !list.iter().any(|c| chip_matches(flow, c, country)))
    {
        return false;
    }
    let rest = lc(&query["rest"]);
    if rest.is_empty() {
        return true;
    }
    let mut fields = vec![
        text(&flow["appName"]),
        text(&flow["app"]),
        text(&flow["name"]),
    ];
    fields.extend(arr(&flow["names"]).iter().map(text));
    fields.extend([
        text(&flow["addr"]),
        text(&flow["port"]),
        text(&flow["proto"]),
        text(&flow["cc"]),
        country.into(),
    ]);
    let hay = fields.join(" ").to_lowercase();
    rest.split(js_space)
        .filter(|word| !word.is_empty())
        .all(|word| hay.contains(word))
}
fn key(flow: &Value, level: &str) -> Option<Value> {
    if !truthy(&flow["addr"])
        && (["dest", "ip", "country"].contains(&level)
            || (level == "port" && !truthy(&flow["port"])))
    {
        return None;
    }
    let app = text(&flow["app"]);
    let addr = text(&flow["addr"]);
    let name = text(&flow["name"]);
    let proto = text(&flow["proto"]);
    let port = text(&flow["port"]);
    let dir = text(&flow["dir"]);
    Some(match level {
        "app" => {
            json!({"key":format!("a:{app}"),"kind":"app","label":if truthy(&flow["appName"]){&flow["appName"]}else{&flow["app"]},"app":flow["app"]})
        }
        "dest" if !name.is_empty() => {
            json!({"key":format!("d:{name}"),"kind":"domain","label":name,"name":name})
        }
        "dest" | "ip" => json!({"key":format!("i:{addr}"),"kind":"ip","label":addr,"addr":addr}),
        "port" => {
            let label = if truthy(&flow["port"]) {
                format!(
                    "{} {}",
                    if proto == "other" {
                        String::new()
                    } else {
                        proto.to_uppercase()
                    },
                    port
                )
                .trim_matches(js_space)
                .to_string()
            } else {
                proto.to_uppercase()
            };
            json!({"key":format!("p:{proto}/{port}/{dir}"),"kind":"port","label":label,"port":flow["port"],"proto":flow["proto"],"dir":flow["dir"]})
        }
        "country" => {
            let cc = text(&flow["cc"]);
            let scope = text(&flow["scope"]);
            let label = if !cc.is_empty() {
                &cc
            } else if !scope.is_empty() {
                &scope
            } else {
                "?"
            };
            json!({"key":format!("c:{label}"),"kind":"country","label":label,"cc":cc,"scope":scope})
        }
        _ => return None,
    })
}
fn build(flows: &[Value], indices: &[usize], levels: &[&str]) -> Vec<Value> {
    if levels.is_empty() {
        return vec![];
    }
    let mut groups: Vec<(Value, Vec<usize>)> = Vec::new();
    let mut lookup = HashMap::new();
    for &i in indices {
        let f = &flows[i];
        let Some(k) = key(f, levels[0]) else { continue };
        let name = text(&k["key"]);
        let idx = *lookup.entry(name).or_insert_with(|| {
            groups.push((k, vec![]));
            groups.len() - 1
        });
        groups[idx].1.push(i);
    }
    groups
        .into_iter()
        .map(|(mut node, ids)| {
            for field in ["rx", "tx", "rateRx", "rateTx", "conns", "denied", "blocked"] {
                let sum: f64 = ids.iter().map(|&i| number(&flows[i][field])).sum();
                node[field] = json!(sum);
            }
            let last = ids
                .iter()
                .map(|&i| number(&flows[i]["last"]))
                .fold(0., f64::max);
            node["last"] = json!(last);
            node["listed"] = ids
                .iter()
                .map(|&i| &flows[i]["listed"])
                .find(|v| truthy(v))
                .cloned()
                .unwrap_or(Value::Null);
            node["system"] = json!(ids.iter().any(|&i| truthy(&flows[i]["system"])));
            node["flows"] = json!(ids);
            let mut next = &levels[1..];
            if next.first() == Some(&"ip") {
                let unique: std::collections::HashSet<_> =
                    ids.iter().map(|&i| text(&flows[i]["addr"])).collect();
                if node["kind"] != "domain" || unique.len() < 2 {
                    next = &next[1..];
                }
            }
            node["children"] = json!(build(flows, &ids, next));
            node
        })
        .collect()
}

pub fn request(input: &Value) -> Value {
    match input["op"].as_str().unwrap_or("") {
        "cidr" => cidr(&text(&input["text"]))
            .map(|(bytes, prefix)| json!({"bytes":bytes,"prefix":prefix}))
            .unwrap_or(Value::Null),
        "contains" => {
            let bytes: Vec<u8> = arr(&input["cidr"]["bytes"])
                .iter()
                .filter_map(|v| v.as_u64().and_then(|n| u8::try_from(n).ok()))
                .collect();
            json!(contains(
                &bytes,
                input["cidr"]["prefix"].as_u64().unwrap_or(u64::MAX) as usize,
                &text(&input["addr"])
            ))
        }
        "chip" => chip(&text(&input["text"])).unwrap_or(Value::Null),
        "search" => parse_search(&text(&input["text"]), input["commit"] == true),
        "matches" => json!(matches(
            &input["flow"],
            &input["search"],
            &text(&input["country"])
        )),
        "filter" => {
            let filters = &input["filters"];
            let flows = arr(&input["flows"]);
            let rules = arr(&input["rules"]);
            let countries = arr(&input["countries"]);
            let dir = filters["dir"].as_str().unwrap_or("all");
            let proto = filters["proto"].as_str().unwrap_or("all");
            let status = filters["status"].as_str().unwrap_or("all");
            json!(flows
                .iter()
                .enumerate()
                .filter_map(|(i, f)| {
                    let blocked = truthy(&f["denied"]) || truthy(&f["blocked"]);
                    if (dir != "all" && f["dir"] != dir)
                        || (proto != "all" && f["proto"] != proto)
                        || (status == "allowed" && blocked)
                        || (status == "denied" && !blocked)
                        || (status == "rules" && !rules.get(i).is_some_and(truthy))
                        || !matches(
                            f,
                            &input["search"],
                            &countries.get(i).map_or(String::new(), |v| text(v)),
                        )
                    {
                        None
                    } else {
                        Some(i)
                    }
                })
                .collect::<Vec<_>>())
        }
        "group" => {
            let levels: &[&str] = match input["group"].as_str().unwrap_or("app") {
                "domain" => &["dest", "app", "port"],
                "ip" => &["ip", "app", "port"],
                "port" => &["port", "app", "dest"],
                "country" => &["country", "app", "dest"],
                _ => &["app", "dest", "ip", "port"],
            };
            let flows = arr(&input["flows"]);
            json!(build(flows, &(0..flows.len()).collect::<Vec<_>>(), levels))
        }
        "view" => {
            let v = &input["value"];
            let pick = |k: &str, values: &[&str], fallback: &str| {
                let value = v[k].as_str().unwrap_or("");
                if values.contains(&value) {
                    value.to_owned()
                } else {
                    fallback.to_owned()
                }
            };
            json!({"group":pick("group",&["app","domain","ip","port","country"],"app"),"dir":pick("dir",&["all","in","out"],"all"),"proto":pick("proto",&["all","tcp","udp"],"all"),"status":pick("status",&["all","allowed","denied","rules"],"all"),"sort":pick("sort",&["name","most","least","recent","conns"],"most")})
        }
        _ => Value::Null,
    }
}

/// The caller owns the returned allocation and releases it with `axia_monitor_reply_free`.
#[no_mangle]
pub unsafe extern "C" fn axia_monitor_netmodel(input: *const c_char) -> *mut c_char {
    if input.is_null() {
        return std::ptr::null_mut();
    }
    let bytes = CStr::from_ptr(input).to_bytes();
    if bytes.len() > 4 * 1024 * 1024 {
        return std::ptr::null_mut();
    }
    let Ok(value) = serde_json::from_slice(bytes) else {
        return std::ptr::null_mut();
    };
    CString::new(request(&value).to_string())
        .map(CString::into_raw)
        .unwrap_or(std::ptr::null_mut())
}

#[cfg(test)]
mod tests {
    use super::*;
    fn equivalent(a: &Value, b: &Value) -> bool {
        match (a, b) {
            (Value::Number(a), Value::Number(b)) => a.as_f64() == b.as_f64(),
            (Value::Array(a), Value::Array(b)) => {
                a.len() == b.len() && a.iter().zip(b).all(|(a, b)| equivalent(a, b))
            }
            (Value::Object(a), Value::Object(b)) => {
                a.len() == b.len()
                    && a.iter().all(|(key, value)| {
                        b.get(key).is_some_and(|other| equivalent(value, other))
                    })
            }
            _ => a == b,
        }
    }
    #[test]
    fn previous_sdk_network_model_cases_keep_their_results() {
        let data =
            include_str!("../../rust/axia-app-monitor/tests/fixtures/net_model_parity.jsonl");
        for (index, line) in data.lines().enumerate() {
            let fixture: Value = serde_json::from_str(line).unwrap();
            let actual = request(&fixture["input"]);
            assert!(
                equivalent(&actual, &fixture["expected"]),
                "fixture {}: actual={actual} expected={}",
                index + 1,
                fixture["expected"]
            );
        }
    }
    #[test]
    fn cidr_rejects_invalid_prefix_and_matches_mapped_addresses() {
        assert!(cidr("10.0.0.0/33").is_none());
        assert!(cidr("2001:db8::/129").is_none());
        assert!(cidr("::1::2").is_none());
        let (addr, bits) = cidr("192.0.2.0/24").unwrap();
        assert!(contains(&addr, bits, "::ffff:192.0.2.9"));
        assert!(!contains(&addr, bits, "::ffff:192.0.3.9"));
    }
    #[test]
    fn search_uses_javascript_whitespace_rules() {
        assert_eq!(
            parse_search("a\u{feff}b", false),
            json!({"chips":[],"rest":"a b"})
        );
        assert_eq!(
            parse_search("a\u{0085}b", false),
            json!({"chips":[],"rest":"a\u{0085}b"})
        );
        assert_eq!(
            chip("domain:*.Example.."),
            Some(json!({"type":"domain","value":"example."}))
        );
    }
    #[test]
    fn invalid_port_values_do_not_match_each_other() {
        let chip = json!({"type":"port","value":"not-a-port"});
        assert!(!chip_matches(&json!({"port":"not-a-port"}), &chip, ""));
        assert!(!chip_matches(
            &json!({}),
            &json!({"type":"port","value":"0"}),
            ""
        ));
        assert!(chip_matches(
            &json!({"port":443}),
            &json!({"type":"port","value":"443"}),
            ""
        ));
    }
    #[test]
    fn ffi_rejects_invalid_inputs_and_releases_reply() {
        unsafe {
            assert!(axia_monitor_netmodel(std::ptr::null()).is_null());
            let malformed = CString::new("{").unwrap();
            assert!(axia_monitor_netmodel(malformed.as_ptr()).is_null());
            let input = CString::new(r#"{"op":"chip","text":"port:443"}"#).unwrap();
            let output = axia_monitor_netmodel(input.as_ptr());
            assert!(!output.is_null());
            let json: Value = serde_json::from_slice(CStr::from_ptr(output).to_bytes()).unwrap();
            super::super::compat::axia_monitor_reply_free(output);
            assert_eq!(json, json!({"type":"port","value":"443"}));
        }
    }
}
