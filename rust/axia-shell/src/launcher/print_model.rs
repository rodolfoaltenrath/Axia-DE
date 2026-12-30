//! Stateless decisions for the system print dialog. The UI and I/O remain with
//! the existing adapter while the same model can later drive a native view.
use serde_json::{json, Value};

const MAX_PREVIEW_PAGES: usize = 1_000_000;

fn pages(text: &str, count: u64) -> Option<Vec<u64>> {
    let mut result = Vec::new();
    for part in text.split(',') {
        let part = part.trim();
        if part.is_empty() { continue; }
        let mut pieces = part.split('-');
        let start = pieces.next()?.trim();
        let end = pieces.next().map(str::trim);
        if pieces.next().is_some() || start.is_empty() || !start.bytes().all(|b| b.is_ascii_digit()) ||
            end.is_some_and(|s| s.is_empty() || !s.bytes().all(|b| b.is_ascii_digit())) { return None; }
        // Very large numbers cannot identify a page in a supported PDF, but still
        // need to participate in range ordering without integer overflow.
        let a = start.parse::<f64>().unwrap_or(f64::INFINITY);
        let b = end.map_or(a, |s| s.parse::<f64>().unwrap_or(f64::INFINITY));
        if a < 1. || b < a { return None; }
        let last = b.min(count as f64) as u64;
        let a = a as u64;
        if a <= last {
            let amount = usize::try_from(last - a + 1).ok()?;
            if result.len().checked_add(amount)? > MAX_PREVIEW_PAGES { return None; }
            result.extend((a..=last).map(|p| p - 1));
        }
    }
    Some(result)
}

fn media(paper: &str) -> Option<&'static str> {
    match paper {
        "a4" => Some("iso_a4_210x297mm"), "letter" => Some("na_letter_8.5x11in"),
        "legal" => Some("na_legal_8.5x14in"), "a5" => Some("iso_a5_148x210mm"), _ => None,
    }
}

pub(crate) fn request(input: &Value) -> Result<Value, &'static str> {
    match input["cmd"].as_str().unwrap_or("") {
        "capabilities" => Ok(json!({"supported":true,"nativeOptions":true,"nativeOptionState":true,"nativePreview":true,"nativePreviewRender":true,"nativePreviewNavigation":true,"nativePrinters":true,"nativeSubmit":true,"nativeSave":true,"nativeOpenPath":true,"nativeOpenBlob":true,"nativePrepare":true,"nativePrepareDocument":true,"nativeFrame":true,"nativeResidentDocument":true,"nativeResidentOptions":true,"nativeResidentFeedback":true,"nativeAppearance":true,"nativeLabels":true,"nativeDefaults":true,"nativeDefaultName":true,"nativeCompletion":true})),
        "defaultPaper" => {
            let region = input["region"].as_str().unwrap_or("").split('_').nth(1).unwrap_or("");
            let letter = ["US", "CA", "MX", "PH", "CO", "VE", "CL", "CR", "GT", "PR", "SV", "NI", "PA", "DO"].contains(&region);
            Ok(json!({"paper":if letter {"letter"} else {"a4"}}))
        }
        "plan" => {
            let selected = input["range"] == "some";
            let page_text = input["pagesText"].as_str().unwrap_or("");
            let selected_pages = selected.then(|| pages(page_text, input["count"].as_u64().unwrap_or(0))).flatten();
            let bad_pages = selected && selected_pages.as_ref().is_none_or(Vec::is_empty);
            let printer = &input["printer"];
            let color = printer.is_null() || printer["color"] == true || printer["colorModes"].as_array().is_some_and(|m| m.iter().any(|v| v == "color"));
            let duplex = printer["sides"].as_array().is_some_and(|s| s.iter().any(|v| v.as_str().is_some_and(|s| s.starts_with("two-sided"))));
            let mut options = json!({"name":input["title"].as_str().unwrap_or(""),"copies":input["copies"],
                "color":if color {input["color"].as_str().unwrap_or("color")} else {"monochrome"},
                "media":media(input["paper"].as_str().unwrap_or(""))});
            if selected_pages.is_some() { options["pages"] = json!(page_text); }
            if duplex { options["sides"] = input["duplex"].clone(); }
            Ok(json!({"pages":selected_pages,"badPages":bad_pages,"hasColor":color,"hasDuplex":duplex,"options":options}))
        }
        _ => Err("unknown print dialog operation"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn page_ranges_preserve_order_duplicates_and_validate_each_part() {
        assert_eq!(pages("1-3, 2, 7-12,,", 8),Some(vec![0,1,2,1,6,7]));
        for text in ["0", "3-2", "1-", "1 - 2 - 3", "a", "1.5", "-1", "1, +2"] { assert_eq!(pages(text,10),None,"{text}"); }
        assert_eq!(pages("10-12", 3),Some(vec![]));
        assert_eq!(pages("9999999999999999999999999999", 3),Some(vec![]));
        assert_eq!(pages("00000000000000000000000001", 3),Some(vec![0]));
        assert_eq!(pages("1-9999999999999999999999999999", 3),Some(vec![0,1,2]));
        assert_eq!(pages("1-1000001", 1000001),None);
    }
    #[test]
    fn dialog_plan_uses_printer_capabilities_and_preserves_submission_options() {
        let input=json!({"cmd":"plan","range":"some","pagesText":"1-2,4","count":3,"printer":{"colorModes":["color"],"sides":["one-sided","two-sided-long-edge"]},"copies":2,"paper":"letter","color":"color","duplex":"two-sided-long-edge","title":"Report"});
        let plan=request(&input).unwrap();
        assert_eq!(plan["pages"],json!([0,1]));
        assert_eq!(plan["badPages"],false);
        assert_eq!(plan["options"],json!({"name":"Report","copies":2,"color":"color","media":"na_letter_8.5x11in","pages":"1-2,4","sides":"two-sided-long-edge"}));
        let mono=request(&json!({"cmd":"plan","range":"some","pagesText":"0","count":3,"printer":{"color":false},"copies":1,"paper":"a4","color":"color"})).unwrap();
        assert_eq!(mono["badPages"],true);
        assert!(mono["pages"].is_null());
        assert_eq!(mono["options"]["color"],"monochrome");
        assert!(mono["options"].get("sides").is_none());
        let pdf=request(&json!({"cmd":"plan","range":"all","count":0,"printer":null,"copies":1,"paper":"a5"})).unwrap();
        assert_eq!(pdf["hasColor"],true);
        assert_eq!(pdf["hasDuplex"],false);
        assert_eq!(pdf["badPages"],false);
        assert_eq!(pdf["options"]["media"],"iso_a5_148x210mm");
    }
    #[test]
    fn default_paper_follows_current_region_format() {
        for (region,expected) in [("en_US","letter"),("pt_BR","a4"),("es_MX","letter"),("en-US","a4"),("","a4")] {
            assert_eq!(request(&json!({"cmd":"defaultPaper","region":region})).unwrap()["paper"],expected);
        }
    }
}
