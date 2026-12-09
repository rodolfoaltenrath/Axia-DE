use super::*;

fn shell() -> Value {
    json!({ "windowBg": "#202020", "windowBorder": "rgba(255,255,255,0.1)", "titleBg": "#303030" })
}

fn plain(plan: Plan, csd: bool, focused: bool, maximized: bool, fullscreen: bool) -> Value {
    style_of(plan, csd, focused, maximized, fullscreen, &shell(), &json!({}), &Value::Null)
}

#[test]
fn a_colour_laid_over_an_opaque_one_becomes_one_opaque_colour() {
    assert_eq!(solid_over("rgba(255,255,255,0.1)", "#303030"), "rgb(69, 69, 69)");
    assert_eq!(solid_over("rgb(10,20,30)", "#000000"), "rgb(10, 20, 30)");
    // what it can't read stays as it was
    assert_eq!(solid_over("transparent", "#303030"), "transparent");
    assert_eq!(solid_over("rgba(1,2,3,0.5)", "red"), "rgba(1,2,3,0.5)");
}

#[test]
fn a_window_the_theme_draws_gets_the_palette_and_a_deeper_shadow_while_focused() {
    let focused = plain(Plan::default(), false, true, false, false);
    assert_eq!(focused["borderRadius"], 12);
    assert_eq!(focused["backgroundColor"], "#202020");
    assert_eq!(focused["border"], "1px solid rgba(255,255,255,0.1)");
    assert_eq!(focused["overflow"], "hidden");
    assert_eq!(focused["boxShadow"], "0 24px 56px rgba(0,0,0,0.55)");
    assert_eq!(plain(Plan::default(), false, false, false, false)["boxShadow"], "0 10px 28px rgba(0,0,0,0.32)");
}

#[test]
fn a_transparent_app_has_no_background_and_an_opaque_border() {
    let style = plain(Plan { own: false, transparent: true }, false, true, false, false);
    assert_eq!(style["backgroundColor"], "transparent");
    assert_eq!(style["border"], "1px solid rgb(69, 69, 69)");
}

#[test]
fn a_client_that_draws_its_own_frame_has_only_the_shadow() {
    let style = plain(Plan::default(), true, true, false, false);
    assert_eq!(style, json!({ "boxShadow": "0 24px 56px rgba(0,0,0,0.5)" }));
    assert_eq!(plain(Plan::default(), true, false, false, false)["boxShadow"], "0 10px 28px rgba(0,0,0,0.3)");
}

#[test]
fn an_app_the_theme_frames_itself_also_gets_the_radius_and_the_clipping() {
    let own = Plan { own: true, transparent: false };
    let style = plain(own, false, false, false, false);
    assert_eq!(style["borderRadius"], 12);
    assert_eq!(style["overflow"], "hidden");
    assert!(style.get("backgroundColor").is_none());
    assert_eq!(plain(own, false, false, true, true)["borderRadius"], 0);
}

#[test]
fn a_maximized_window_has_square_top_corners_unless_it_is_fullscreen() {
    let maximized = plain(Plan::default(), false, true, true, false);
    assert_eq!(maximized["borderTopLeftRadius"], 0);
    assert_eq!(maximized["borderBottomRightRadius"], 12);
    let fullscreen = plain(Plan::default(), false, true, true, true);
    assert_eq!(fullscreen["borderRadius"], 0);
    assert!(fullscreen.get("borderTopLeftRadius").is_none());
}

#[test]
fn a_files_dialog_brings_its_own_frame_and_palette() {
    let chrome = json!({ "schema": 1, "buttons": [], "radius": 18, "shadowFocused": "0 1px 2px red", "tokens": { "windowBg": "#fafafa", "windowBorder": "#ddd" } });
    let style = style_of(Plan::default(), false, true, false, false, &shell(), &json!({}), &chrome);
    assert_eq!(style["borderRadius"], 18);
    assert_eq!(style["backgroundColor"], "#fafafa");
    assert_eq!(style["border"], "1px solid #ddd");
    assert_eq!(style["boxShadow"], "0 1px 2px red");
    // what the dialog doesn't set comes from the shell
    let partial = json!({ "schema": 1, "buttons": [], "tokens": { "windowBg": "#fafafa" } });
    let style = style_of(Plan::default(), false, false, false, false, &shell(), &json!({}), &partial);
    assert_eq!(style["borderRadius"], 12);
    assert_eq!(style["border"], "1px solid rgba(255,255,255,0.1)");
    assert_eq!(style["boxShadow"], "0 10px 28px rgba(0,0,0,0.32)");
}
