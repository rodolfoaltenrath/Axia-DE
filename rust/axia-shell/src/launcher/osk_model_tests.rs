//! Regression coverage migrated from the SDK's former Node model suite.
use super::*;

fn text(rows: &Value) -> Vec<String> {
    rows.as_array().unwrap().iter().map(|row| row.as_array().unwrap().iter()
        .map(|key| key["label"].as_str().unwrap()).collect()).collect()
}
fn latam() -> Value {
    let mut labels = fallback_labels();
    labels["altgr"] = json!(true);
    for (code, values) in [
        (39, json!(["ñ", "Ñ", "", ""])), (26, json!(["dead:´", "dead:¨", "", ""])),
        (27, json!(["+", "*", "dead:~", ""])), (16, json!(["q", "Q", "@", ""])),
        (3, json!(["2", "\"", "", ""])), (40, json!(["{", "[", "dead:^", ""])),
        (12, json!(["'", "?", "\\", ""])), (41, json!(["|", "°", "", ""])),
    ] { labels["keys"][code.to_string()] = values; }
    labels
}
fn arabic() -> Value {
    let mut labels = json!({"altgr":false,"keys":{}});
    for (code, symbol) in [(16,"ض"),(30,"ش"),(44,"ئ"),(39,"ك"),(51,"و"),(2,"١")] {
        labels["keys"][code.to_string()] = json!([symbol,"","",""]);
    }
    labels
}

#[test]
fn layouts_symbols_and_dead_keys_keep_their_codes_and_levels() {
    let (us, mut la, ar) = (fallback_labels(), latam(), arabic());
    assert_eq!(text(&letter_rows(&us, 0)), ["qwertyuiop", "asdfghjkl", "zxcvbnm"]);
    assert_eq!(text(&letter_rows(&us, 1)), ["QWERTYUIOP", "ASDFGHJKL", "ZXCVBNM"]);
    assert_eq!(letter_rows(&us, 2)[0][0], json!({"code":16,"level":1,"label":"Q"}));
    assert_eq!(letter_rows(&us, 0)[1][1], json!({"code":31,"level":0,"label":"s"}));
    assert_eq!(text(&letter_rows(&la, 0)), ["qwertyuiop´", "asdfghjklñ", "zxcvbnm"]);
    assert_eq!(letter_rows(&la, 0)[0][10], json!({"code":26,"level":0,"label":"´"}));
    assert_eq!(text(&letter_rows(&ar, 0)), ["ض", "شك", "ئو"]);
    assert_eq!(letter_rows(&ar, 1)[0][0], json!({"code":16,"level":0,"label":"ض"}));
    assert_eq!(symbol_rows(&ar, 1)[0], json!([{ "code":2,"level":0,"label":"١" }]));
    assert_eq!(key_for(&us, "a"), Some(json!({"code":30,"level":0,"label":"a"})));
    assert_eq!(key_for(&us, "@"), Some(json!({"code":3,"level":1,"label":"@"})));
    assert_eq!(key_for(&la, "@"), Some(json!({"code":16,"level":2,"label":"@"})));
    la["altgr"] = json!(false);
    assert_eq!(key_for(&la, "@"), None);
    la["altgr"] = json!(true);
    assert_eq!(key_for(&us, "€"), None);
    assert_eq!(key_for(&la, "~"), Some(json!({"code":27,"level":2,"label":"~","after":57})));
    assert!(key_for(&us, "`").unwrap().get("after").is_none());
    let symbols = symbol_rows(&us, 2);
    assert_eq!(&text(&json!([symbols[0], symbols[1]])), &["~`|\\^_=[]{}", "<>"]);
    assert_eq!(symbols[2].as_array().unwrap().iter().map(|k| k["code"].as_i64().unwrap()).collect::<Vec<_>>(), [15,105,108,103,106,1]);
    assert_eq!(text(&json!([symbol_rows(&us, 1)[0]])), ["1234567890"]);
    assert_eq!(punctuation(&us), json!([{ "code":51,"level":0,"label":"," },{ "code":52,"level":0,"label":"." }]));
    assert_eq!(punctuation(&ar)[0]["code"], 51);
}

#[test]
fn placement_handles_window_limits_refusals_and_stale_field_hints() {
    let area = json!({"x":0,"y":30,"w":1280,"h":770});
    let frame = json!({"x":100,"y":200,"w":600,"h":500});
    let plan = |caret: Value, frame: Value, panel_bottom: i64, refused: bool| plan_avoid(&json!({
        "caret":caret,"frame":frame,"area":area,"top":480,"panelBottom":panel_bottom,"refused":refused
    }));
    for y in [300,448] { assert_eq!(plan(json!({"y":y,"h":20}), frame.clone(), 0, false), json!({"dock":"bottom"})); }
    assert_eq!(plan(json!({"y":500,"h":20}), frame.clone(), 0, false), json!({"dock":"bottom","frameY":148.}));
    let shrunk_plan = json!({"dock":"bottom","frameY":30.,"frameH":450.});
    assert_eq!(plan(json!({"y":690,"h":20}), frame.clone(), 0, false), shrunk_plan);
    assert_eq!(plan(Value::Null, frame.clone(), 0, false), shrunk_plan);
    assert_eq!(plan(json!({"y":600,"h":20}), Value::Null, 0, false), json!({"dock":"top"}));
    assert_eq!(plan(json!({"y":100,"h":20}), Value::Null, 0, false), json!({"dock":"bottom"}));
    assert_eq!(plan(Value::Null, Value::Null, 0, false), json!({"dock":"bottom"}));
    let tall = json!({"x":0,"y":30,"w":1280,"h":450});
    assert_eq!(plan(json!({"y":470,"h":20}), tall.clone(), 0, false), json!({"dock":"top"}));
    let mut slightly_tall = tall.clone(); slightly_tall["h"] = json!(455);
    assert_eq!(plan(Value::Null, slightly_tall, 0, false), json!({"dock":"bottom","frameY":30.,"frameH":450.}));
    let refused = json!({"x":0,"y":30,"w":800,"h":696});
    assert_eq!(plan(json!({"y":500,"h":20}), refused.clone(), 0, true), json!({"dock":"top"}));
    assert_eq!(plan(Value::Null, refused.clone(), 0, true), json!({"dock":"bottom"}));
    assert_eq!(plan(json!({"y":300,"h":34}), refused.clone(), 350, true), json!({"dock":"bottom"}));
    assert_eq!(plan(json!({"y":600,"h":34}), refused, 350, true), json!({"dock":"top"}));
    let low = |y| plan_avoid(&json!({"caret":{"y":y,"h":20},"frame":null,"area":null,"top":244,"panelBottom":266}));
    assert_eq!(low(240), json!({"dock":"bottom"}));
    assert_eq!(low(266), json!({"dock":"top"}));
    let full = json!({"x":200,"y":60,"w":880,"h":700});
    let hint = json!({"y":500,"h":34,"fw":880,"fh":700});
    assert_eq!(caret_on_screen(&hint, &full, 40.), json!({"y":600.,"h":34.}));
    let mut moved = full.clone(); moved["y"] = json!(30);
    assert_eq!(caret_on_screen(&hint, &moved, 40.), json!({"y":570.,"h":34.}));
    moved["h"] = json!(450);
    assert_eq!(plan(json!({"y":570,"h":34}), moved.clone(), 350, false), json!({"dock":"top"}));
    assert_eq!(caret_on_screen(&hint, &moved, 40.), Value::Null);
    assert_eq!(plan(caret_on_screen(&hint, &moved, 40.), moved.clone(), 350, false), json!({"dock":"bottom"}));
    let fresh = json!({"y":200,"h":34,"fw":880,"fh":450});
    assert_eq!(plan(caret_on_screen(&fresh, &moved, 40.), moved.clone(), 350, false), json!({"dock":"bottom"}));
    for y in [440,400,360,340,300,200,100] {
        let result = plan(json!({"y":y,"h":34}), moved.clone(), 350, false);
        assert!(if result["dock"] == "top" { y >= 350 } else { y + 34 + 12 <= 480 });
    }
    moved["w"] = json!(700); moved["h"] = json!(700);
    assert_eq!(caret_on_screen(&hint, &moved, 40.), Value::Null);
    assert_eq!(caret_on_screen(&json!({"y":-1,"h":34,"fw":880,"fh":700}), &full, 0.), Value::Null);
    assert_eq!(caret_on_screen(&hint, &Value::Null, 0.), Value::Null);
}

#[test]
fn shift_pages_and_login_lift_follow_the_existing_keyboard_policy() {
    let run = |shift, page, last, event, value, now| transition(&json!({
        "shift":shift,"page":page,"lastShift":last,"event":event,"value":value,"now":now
    })).unwrap();
    assert_eq!(run(0,0,0,"shift",Value::Null,500), json!({"shift":1,"page":0,"lastShift":500.}));
    assert_eq!(run(1,0,500,"shift",Value::Null,899), json!({"shift":2,"page":0,"lastShift":899.}));
    assert_eq!(run(1,0,500,"shift",Value::Null,900), json!({"shift":0,"page":0,"lastShift":900.}));
    assert_eq!(run(2,0,500,"shift",Value::Null,600)["shift"], 0);
    assert_eq!(run(1,0,500,"key",Value::Null,0)["shift"], 0);
    assert_eq!(run(2,0,500,"key",Value::Null,0)["shift"], 2);
    assert_eq!(run(2,0,500,"page",json!(1),0), json!({"shift":0,"page":1,"lastShift":500.}));
    assert_eq!(run(0,1,500,"setShift",json!(2),0)["shift"], 2);
    assert!(transition(&json!({"event":"shift"})).is_err());
    assert!(transition(&json!({"event":"unknown"})).is_err());
    assert_eq!(login_lift(&json!({"visible":false})).unwrap(), json!(0));
    assert_eq!(login_lift(&json!({"visible":true,"fieldBottom":600,"displayHeight":800})).unwrap(), json!(140.));
    assert_eq!(login_lift(&json!({"visible":true,"fieldBottom":300,"displayHeight":800})).unwrap(), json!(0.));
}

#[test]
fn keyboard_panel_geometry_preserves_display_offsets_rounding_and_theme_radius() {
    let layout = |b: Value, dock: &str, radius: f64| panel_layout(&json!({"box":b,"dock":dock,"controlRadius":radius})).unwrap();
    let small=json!({"x":-800,"y":120,"w":800,"h":480});
    let bottom=layout(small.clone(),"bottom",15.);
    assert_eq!(bottom["left"],-780.);
    assert_eq!(bottom["top"],364.);
    assert_eq!(bottom["size"],json!({"width":760.,"height":236.,"gap":6.,"pad":8.,"keyH":50.}));
    assert_eq!(bottom["radius"],15.);
    assert_eq!(bottom["font"],20.);
    assert_eq!(bottom["small"],14.);
    assert_eq!(layout(small,"top",0.)["top"],150.);
    let fractional=layout(json!({"x":-1280.5,"y":100.25,"w":1023,"h":600}),"bottom",0.);
    assert_eq!(fractional["size"]["width"],818.);
    assert_eq!(fractional["left"],-1177.5);
    assert_eq!(fractional["top"],460.25);
    let large=layout(json!({"x":0,"y":0,"w":1000,"h":700}),"bottom",0.);
    assert_eq!((large["left"].as_f64(),large["top"].as_f64()),(Some(100.),Some(420.)));
    assert!(panel_layout(&json!({"box":{"w":1000,"h":700}})).is_err());
}

#[test]
fn complete_placement_uses_current_focus_remote_hints_and_window_limits() {
    let mut facts = json!({"box":{"x":0,"y":0,"w":1280,"h":800},
        "frame":{"x":100,"y":200,"w":600,"h":500},"area":{"x":0,"y":30,"w":1280,"h":770},
        "windowId":"app", "fieldActive":true, "caret":{"y":690,"h":20},"contentTop":40});
    assert_eq!(avoid_placement(&facts).unwrap(), json!({"dock":"bottom","frameY":30.,"frameH":450.}));
    facts["remote"] = json!({"y":450,"h":20,"fw":600,"fh":500});
    assert_eq!(avoid_placement(&facts).unwrap(), json!({"dock":"bottom","frameY":30.,"frameH":450.}));
    facts["remote"]["fh"] = json!(400); // stale hint: use the entire window instead
    assert_eq!(avoid_placement(&facts).unwrap(), json!({"dock":"bottom","frameY":30.,"frameH":450.}));
    facts["lifted"] = json!("app"); facts["liftAsked"] = json!(450);
    assert_eq!(avoid_placement(&facts).unwrap(), json!({"dock":"bottom"}));
    facts["remote"]["fh"] = json!(500);
    assert_eq!(avoid_placement(&facts).unwrap(), json!({"dock":"top"}));
    facts["fieldActive"] = json!(false); facts["remote"] = Value::Null;
    assert_eq!(avoid_placement(&facts).unwrap(), json!({"dock":"bottom"}));
    facts["windowId"] = json!("linux#1"); facts["caret"] = Value::Null;
    assert_eq!(avoid_placement(&facts).unwrap(), json!({"dock":"bottom","frameY":30.,"frameH":450.}));
    facts["windowId"] = Value::Null; facts["frame"] = Value::Null;
    facts["fieldActive"] = json!(true); facts["caret"] = json!({"y":690,"h":20});
    assert_eq!(avoid_placement(&facts).unwrap(), json!({"dock":"top"}));
    assert!(avoid_placement(&json!({"box":{"h":800}})).is_err());
}
