use super::*;
use std::{
    fs,
    path::PathBuf,
    sync::atomic::{AtomicU64, Ordering},
};
// Inspect the complete retained specifications, as the native host does on mount.
fn expanded(app: &App, value: &Value) -> Value {
    if value["retained"] == true {
        return expanded(app, app.retained_tree(value["key"].as_str().unwrap()).unwrap());
    }
    let mut out = value.clone();
    if let Some(children) = value["children"].as_array() {
        out["children"] = Value::Array(children.iter().map(|v| expanded(app, v)).collect());
    }
    out
}
fn full_tree(app: &mut App, now: i64) -> Value {
    let marker = ui::tree(app, now);
    expanded(app, &marker)
}
struct Home(PathBuf);
impl Home {
    fn new() -> Self {
        static SEQ: AtomicU64 = AtomicU64::new(0);
        let p = std::env::temp_dir().join(format!(
            "axia-notes-{}-{}",
            std::process::id(),
            SEQ.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir_all(&p).unwrap();
        Self(p)
    }
    fn path(&self) -> &str {
        self.0.to_str().unwrap()
    }
}
impl Drop for Home {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
const FROZEN: &str = r###"[{"note":{"slug":"test","body":"# Hello\n\n- [ ] todo\n","title":"Hello","color":"yellow","x":80,"y":90,"w":260,"h":240,"desktop":true,"pinned":false,"created":"2026-10-16T10:12:00.000Z","updated":"2026-10-16T10:20:31.000Z"},"serialized":"---\ntitle: Hello\ncolor: yellow\nx: 80\ny: 90\nw: 260\nh: 240\ndesktop: true\npinned: false\ncreated: \"2026-10-16T10:12:00.000Z\"\nupdated: \"2026-10-16T10:20:31.000Z\"\n---\n# Hello\n\n- [ ] todo\n","parsed":{"meta":{"title":"Hello","color":"yellow","x":80,"y":90,"w":260,"h":240,"desktop":true,"pinned":false,"created":"2026-10-16T10:12:00.000Z","updated":"2026-10-16T10:20:31.000Z"},"body":"# Hello\n\n- [ ] todo\n"},"title":"Hello"},{"note":{"slug":"test","body":"\r\n## Olá 😀\r\ntext","title":"Olá 😀","color":"pink","x":80.5,"y":90,"w":260,"h":240,"desktop":false,"pinned":false,"created":"2026-10-16T10:12:00.000Z","updated":"2026-10-16T10:20:31.000Z"},"serialized":"---\ntitle: Olá 😀\ncolor: pink\nx: 80.5\ny: 90\nw: 260\nh: 240\ndesktop: false\npinned: false\ncreated: \"2026-10-16T10:12:00.000Z\"\nupdated: \"2026-10-16T10:20:31.000Z\"\n---\n\r\n## Olá 😀\r\ntext","parsed":{"meta":{"title":"Olá 😀","color":"pink","x":80.5,"y":90,"w":260,"h":240,"desktop":false,"pinned":false,"created":"2026-10-16T10:12:00.000Z","updated":"2026-10-16T10:20:31.000Z"},"body":"\n## Olá 😀\ntext"},"title":"Olá 😀"},{"note":{"slug":"test","body":"> quote","title":"quote","color":"green","x":81,"y":90,"w":260,"h":240,"desktop":true,"pinned":false,"created":"2026-10-16T10:12:00.000Z","updated":"2026-10-16T10:20:31.000Z"},"serialized":"---\ntitle: quote\ncolor: green\nx: 81\ny: 90\nw: 260\nh: 240\ndesktop: true\npinned: false\ncreated: \"2026-10-16T10:12:00.000Z\"\nupdated: \"2026-10-16T10:20:31.000Z\"\n---\n> quote","parsed":{"meta":{"title":"quote","color":"green","x":81,"y":90,"w":260,"h":240,"desktop":true,"pinned":false,"created":"2026-10-16T10:12:00.000Z","updated":"2026-10-16T10:20:31.000Z"},"body":"> quote"},"title":"quote"},{"note":{"slug":"test","body":"1. item","title":"item","color":"blue","x":81.5,"y":90,"w":260,"h":240,"desktop":false,"pinned":false,"created":"2026-10-16T10:12:00.000Z","updated":"2026-10-16T10:20:31.000Z"},"serialized":"---\ntitle: item\ncolor: blue\nx: 81.5\ny: 90\nw: 260\nh: 240\ndesktop: false\npinned: false\ncreated: \"2026-10-16T10:12:00.000Z\"\nupdated: \"2026-10-16T10:20:31.000Z\"\n---\n1. item","parsed":{"meta":{"title":"item","color":"blue","x":81.5,"y":90,"w":260,"h":240,"desktop":false,"pinned":false,"created":"2026-10-16T10:12:00.000Z","updated":"2026-10-16T10:20:31.000Z"},"body":"1. item"},"title":"item"},{"note":{"slug":"test","body":"- [x] **done**","title":"done","color":"purple","x":82,"y":90,"w":260,"h":240,"desktop":true,"pinned":false,"created":"2026-10-16T10:12:00.000Z","updated":"2026-10-16T10:20:31.000Z"},"serialized":"---\ntitle: done\ncolor: purple\nx: 82\ny: 90\nw: 260\nh: 240\ndesktop: true\npinned: false\ncreated: \"2026-10-16T10:12:00.000Z\"\nupdated: \"2026-10-16T10:20:31.000Z\"\n---\n- [x] **done**","parsed":{"meta":{"title":"done","color":"purple","x":82,"y":90,"w":260,"h":240,"desktop":true,"pinned":false,"created":"2026-10-16T10:12:00.000Z","updated":"2026-10-16T10:20:31.000Z"},"body":"- [x] **done**"},"title":"done"},{"note":{"slug":"test","body":"```\ncode\n```","title":"code","color":"gray","x":82.5,"y":90,"w":260,"h":240,"desktop":false,"pinned":false,"created":"2026-10-16T10:12:00.000Z","updated":"2026-10-16T10:20:31.000Z"},"serialized":"---\ntitle: code\ncolor: gray\nx: 82.5\ny: 90\nw: 260\nh: 240\ndesktop: false\npinned: false\ncreated: \"2026-10-16T10:12:00.000Z\"\nupdated: \"2026-10-16T10:20:31.000Z\"\n---\n```\ncode\n```","parsed":{"meta":{"title":"code","color":"gray","x":82.5,"y":90,"w":260,"h":240,"desktop":false,"pinned":false,"created":"2026-10-16T10:12:00.000Z","updated":"2026-10-16T10:20:31.000Z"},"body":"```\ncode\n```"},"title":"code"},{"note":{"slug":"test","body":"![image](x.png)\ntext","title":"","color":"yellow","x":83,"y":90,"w":260,"h":240,"desktop":true,"pinned":false,"created":"2026-10-16T10:12:00.000Z","updated":"2026-10-16T10:20:31.000Z"},"serialized":"---\ntitle: \"\"\ncolor: yellow\nx: 83\ny: 90\nw: 260\nh: 240\ndesktop: true\npinned: false\ncreated: \"2026-10-16T10:12:00.000Z\"\nupdated: \"2026-10-16T10:20:31.000Z\"\n---\n![image](x.png)\ntext","parsed":{"meta":{"title":"","color":"yellow","x":83,"y":90,"w":260,"h":240,"desktop":true,"pinned":false,"created":"2026-10-16T10:12:00.000Z","updated":"2026-10-16T10:20:31.000Z"},"body":"![image](x.png)\ntext"},"title":""},{"note":{"slug":"test","body":"---\n# Header\n","title":"Header","color":"pink","x":83.5,"y":90,"w":260,"h":240,"desktop":false,"pinned":false,"created":"2026-10-16T10:12:00.000Z","updated":"2026-10-16T10:20:31.000Z"},"serialized":"---\ntitle: Header\ncolor: pink\nx: 83.5\ny: 90\nw: 260\nh: 240\ndesktop: false\npinned: false\ncreated: \"2026-10-16T10:12:00.000Z\"\nupdated: \"2026-10-16T10:20:31.000Z\"\n---\n---\n# Header\n","parsed":{"meta":{"title":"Header","color":"pink","x":83.5,"y":90,"w":260,"h":240,"desktop":false,"pinned":false,"created":"2026-10-16T10:12:00.000Z","updated":"2026-10-16T10:20:31.000Z"},"body":"---\n# Header\n"},"title":"Header"},{"note":{"slug":"test","body":"  ### **Título**  \nnext","title":"Título","color":"green","x":84,"y":90,"w":260,"h":240,"desktop":true,"pinned":false,"created":"2026-10-16T10:12:00.000Z","updated":"2026-10-16T10:20:31.000Z"},"serialized":"---\ntitle: Título\ncolor: green\nx: 84\ny: 90\nw: 260\nh: 240\ndesktop: true\npinned: false\ncreated: \"2026-10-16T10:12:00.000Z\"\nupdated: \"2026-10-16T10:20:31.000Z\"\n---\n  ### **Título**  \nnext","parsed":{"meta":{"title":"Título","color":"green","x":84,"y":90,"w":260,"h":240,"desktop":true,"pinned":false,"created":"2026-10-16T10:12:00.000Z","updated":"2026-10-16T10:20:31.000Z"},"body":"  ### **Título**  \nnext"},"title":"Título"},{"note":{"slug":"test","body":"\n","title":"","color":"blue","x":84.5,"y":90,"w":260,"h":240,"desktop":false,"pinned":false,"created":"2026-10-16T10:12:00.000Z","updated":"2026-10-16T10:20:31.000Z"},"serialized":"---\ntitle: \"\"\ncolor: blue\nx: 84.5\ny: 90\nw: 260\nh: 240\ndesktop: false\npinned: false\ncreated: \"2026-10-16T10:12:00.000Z\"\nupdated: \"2026-10-16T10:20:31.000Z\"\n---\n\n","parsed":{"meta":{"title":"","color":"blue","x":84.5,"y":90,"w":260,"h":240,"desktop":false,"pinned":false,"created":"2026-10-16T10:12:00.000Z","updated":"2026-10-16T10:20:31.000Z"},"body":"\n"},"title":""},{"note":{"slug":"test","body":"_italic_ ~strike~ `code`","title":"italic strike code","color":"purple","x":85,"y":90,"w":260,"h":240,"desktop":true,"pinned":false,"created":"2026-10-16T10:12:00.000Z","updated":"2026-10-16T10:20:31.000Z"},"serialized":"---\ntitle: italic strike code\ncolor: purple\nx: 85\ny: 90\nw: 260\nh: 240\ndesktop: true\npinned: false\ncreated: \"2026-10-16T10:12:00.000Z\"\nupdated: \"2026-10-16T10:20:31.000Z\"\n---\n_italic_ ~strike~ `code`","parsed":{"meta":{"title":"italic strike code","color":"purple","x":85,"y":90,"w":260,"h":240,"desktop":true,"pinned":false,"created":"2026-10-16T10:12:00.000Z","updated":"2026-10-16T10:20:31.000Z"},"body":"_italic_ ~strike~ `code`"},"title":"italic strike code"}]"###;
fn wait_until(mut done: impl FnMut() -> bool) {
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
    while !done() {
        assert!(std::time::Instant::now() < deadline, "Notes worker timed out");
        std::thread::sleep(std::time::Duration::from_millis(1));
    }
}
fn loaded(home: &str) -> store::Session {
    let mut s = store::Session::new(home);
    wait_until(|| { s.tick(0); s.ready() });
    assert!(s.error.is_empty(), "{}", s.error);
    s
}
fn settled(s: &mut store::Session) {
    s.flush(10000, true);
    wait_until(|| { s.tick(10000); !s.saving() });
    assert!(s.error.is_empty(), "{}", s.error);
}
fn session_ready(home: &str) {
    wait_until(|| store::with(home, |s| { s.tick(0); s.ready() }));
}
fn normalize(v: &Value) -> Value {
    match v {
        Value::Number(n) => json!(n.as_f64().unwrap()),
        Value::Object(m) => json!(m
            .iter()
            .map(|(k, v)| (k, normalize(v)))
            .collect::<std::collections::BTreeMap<_, _>>()),
        _ => v.clone(),
    }
}
#[test]
fn original_yaml_storage_and_titles_are_preserved() {
    let cases: Value = serde_json::from_str(FROZEN).unwrap();
    for c in cases.as_array().unwrap() {
        let n: store::Note = serde_json::from_value(c["note"].clone()).unwrap();
        assert_eq!(store::title(&n.body), c["title"].as_str().unwrap());
        assert_eq!(store::serialize(&n), c["serialized"].as_str().unwrap());
        let (m, b) = store::parse(c["serialized"].as_str().unwrap());
        assert_eq!(normalize(&m), normalize(&c["parsed"]["meta"]));
        assert_eq!(b, c["parsed"]["body"].as_str().unwrap());
    }
}
#[test]
fn legacy_directory_migrates_and_updates_flush_without_losing_metadata() {
    let h = Home::new();
    fs::create_dir_all(h.0.join("Notas/old")).unwrap();
    fs::write(
        h.0.join("Notas/old/nota.md"),
        "---\ncolor: blue\nx: 150\ndesktop: true\n---\n# Old\ntext",
    )
    .unwrap();
    let mut s = loaded(h.path());
    assert!(h.0.join("Notes/old/nota.md").exists());
    assert_eq!(s.list[0].color, "blue");
    s.update("old", &json!({"body":"# Changed\n😀"}), true, 1000);
    s.flush(1599, false);
    assert!(fs::read_to_string(h.0.join("Notes/old/nota.md"))
        .unwrap()
        .contains("# Old"));
    s.flush(1600, false);
    settled(&mut s);
    let reload = loaded(h.path());
    assert_eq!(reload.list[0].title, "Changed");
    assert_eq!(reload.list[0].x, 150.);
    assert!(reload.list[0].desktop);
}
#[test]
fn new_slugs_do_not_overwrite_notes_missing_from_memory() {
    let h = Home::new();
    let mut s = loaded(h.path());
    let a = s.create("a".into(), "yellow", false, 1000).unwrap();
    s.list.clear();
    let b = s.create("b".into(), "pink", false, 1000).unwrap();
    assert_ne!(a, b);
    settled(&mut s);
    assert_eq!(
        store::parse(&fs::read_to_string(s.root().join(a).join("nota.md")).unwrap()).1,
        "a"
    );
}
#[test]
fn multiline_editing_is_unicode_safe_and_preserves_history_and_markdown() {
    let mut e = editor::Editor::default();
    e.reset("😀 café");
    e.key("ArrowLeft", "", 0, 1000);
    e.key("Backspace", "", 0, 1100);
    assert_eq!(e.body, "😀 caé");
    e.key("z", "", 2, 1200);
    assert_eq!(e.body, "😀 café");
    e.reset("- [x] done");
    e.key("Enter", "", 0, 2000);
    assert_eq!(e.body, "- [x] done\n- [ ] ");
    e.key("Enter", "", 0, 3000);
    assert_eq!(e.body, "- [x] done\n");
    e.reset("hello");
    e.a = 0;
    e.b = 5;
    e.format("bold", 4000);
    assert_eq!(e.body, "**hello**");
    assert_eq!((e.a, e.b), (2, 7));
}
#[test]
fn emoji_lookup_search_and_completion_preserve_bilingual_names() {
    assert_eq!(emoji::get("cafe"), Some("☕"));
    assert!(emoji::search("sonrisa").iter().any(|e| e.ch == "😀"));
    let mut e = editor::Editor::default();
    e.reset(":caf");
    e.key("e", "e", 0, 1000);
    assert!(e.suggestion.is_some());
    e.key("Enter", "", 0, 1100);
    assert!(e.body.contains("☕"));
}
#[test]
fn long_unicode_documents_wrap_without_truncation() {
    let body = "界😀 hello world\n".repeat(1000);
    let mut e = editor::Editor::default();
    e.reset(&body);
    e.width = 260.;
    e.layout();
    assert!(e.rows.len() > 1000);
    assert_eq!(e.rows.last().unwrap().end, body.chars().count());
    e.key("a", "", 2, 1000);
    e.insert("new\nbody", 2000);
    assert_eq!(e.body, "new\nbody");
}
#[test]
fn attachment_copy_finishes_before_publishing_markdown_and_preserves_concurrent_edits() {
    let h = Home::new();
    fs::write(h.0.join("file.txt"), "attachment").unwrap();
    let mut s = loaded(h.path());
    let slug = s.create("base".into(), "yellow", false, 1000).unwrap();
    s.attach(&slug, h.0.join("file.txt").to_str().unwrap(), (4, 4))
        .unwrap();
    s.update(&slug, &json!({"body":"new edits"}), true, 1001);
    for _ in 0..100 {
        std::thread::sleep(std::time::Duration::from_millis(5));
        s.tick(2000);
        if s.get(&slug).unwrap().body.contains("file.txt") {
            break;
        }
    }
    assert!(s.get(&slug).unwrap().body.starts_with("new edits"));
    assert!(s
        .get(&slug)
        .unwrap()
        .body
        .contains("[📎 file.txt](file.txt)"));
    assert_eq!(
        fs::read_to_string(s.path(&slug).unwrap().join("file.txt")).unwrap(),
        "attachment"
    );
}
#[test]
fn notes_and_attachments_cannot_escape_the_home_root() {
    let h = Home::new();
    let out = Home::new();
    fs::create_dir_all(h.0.join("Notes")).unwrap();
    std::os::unix::fs::symlink(&out.0, h.0.join("Notes/escape")).unwrap();
    let mut s = loaded(h.path());
    assert!(s.path("escape").is_err());
    assert!(s.path("../escape").is_err());
    let slug = s.create("safe".into(), "yellow", false, 1000).unwrap();
    fs::write(out.0.join("secret"), "secret").unwrap();
    assert!(s
        .attach(&slug, out.0.join("secret").to_str().unwrap(), (0, 0))
        .is_err());
}
#[test]
fn desktop_widgets_restore_pin_geometry_and_do_not_touch_updated_date() {
    let h = Home::new();
    let mut s = loaded(h.path());
    let slug = s.create("# Widget".into(), "green", true, 1000).unwrap();
    let date = s.get(&slug).unwrap().updated.clone();
    s.update(
        &slug,
        &json!({"x":9000,"y":9000,"w":320,"h":200,"pinned":true}),
        false,
        2000,
    );
    let w = s.widgets(800., 600.);
    assert_eq!(w[0]["rect"]["left"], 720.);
    assert_eq!(w[0]["rect"]["top"], 540.);
    assert_eq!(w[0]["pinned"], true);
    assert_eq!(s.get(&slug).unwrap().updated, date);
    s.flush(2000, true);
    settled(&mut s);
    let again = loaded(h.path());
    assert!(again.get(&slug).unwrap().pinned);
}

fn app_at(home: &Home) -> App {
    session_ready(home.path());
    let mut app = App::default();
    app.resources("", Some(home.path()));
    app.request_at(&json!({"cmd":"sync","args":{"__nativeOwner":9,"__nativeWindow":"notes#2"},"context":{"width":860,"height":560,"theme":{"text":"#222","textDim":"#666","accent":"#06c","separator":"#ddd","windowBg":"#fff"}}}), 1000);
    app
}

#[test]
fn print_passes_the_note_to_the_session() {
    let home=Home::new();let mut app=app_at(&home);
    app.command("new",&json!({}),1000);app.paste("# Report\nBody");
    let seen=std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));let calls=seen.clone();
    app.set_print_action(std::rc::Rc::new(move |source|{calls.borrow_mut().push(source.clone());true}));
    let body=app.note().unwrap().body;
    app.command("print",&json!({}),1001);
    assert_eq!(seen.borrow().len(),1);assert_eq!(seen.borrow()[0]["text"],body);
}
#[test]
fn window_actions_and_another_mount_share_the_rust_session() {
    let home = Home::new();
    let mut first = app_at(&home);
    first.command("new", &json!({}), 1000);
    let slug = first.note().unwrap().slug;
    first.paste("# Unicode 😀\n- [ ] task\n\n## Section\nbody");
    first.command("desktop", &json!({}), 2000);
    first.command("pin", &json!({}), 2001);
    first.command("mode", &json!({"key":"read"}), 2002);
    let mut second = app_at(&home);
    assert_eq!(second.note().unwrap().slug, slug);
    assert!(second.note().unwrap().body.contains("Unicode 😀"));
    second.command("toggleTask", &json!({"key":3}), 2003);
    assert!(first.note().unwrap().body.contains("[x] task"));
    let reply = store::background(&json!({"home":home.path(),"screen":{"width":800,"height":600}}));
    assert_eq!(reply["widgets"][0]["id"], slug);
    assert_eq!(reply["widgets"][0]["pinned"], true);
    // Modal confirmation must keep its original target despite background actions.
    second.command("delete", &json!({}), 2004);
    second.command("new", &json!({}), 2005);
    assert!(second.key("n", "", 2).is_none());
    assert_eq!(second.note().unwrap().slug, slug);
    second.command("dismiss", &json!({}), 2006);
    assert!(second.panel.is_empty());
    second.request_at(&json!({"cmd":"close"}), 3000);
    store::with(home.path(), settled);
    let restored = loaded(home.path());
    assert!(restored.get(&slug).unwrap().body.contains("[x] task"));
    assert!(restored.get(&slug).unwrap().pinned);
}
#[test]
fn desktop_geometry_updates_preserve_editing_and_deleted_widgets_do_not_switch_notes() {
    let home = Home::new();
    let mut app = app_at(&home);
    app.command("new", &json!({}), 1000);
    let slug = app.note().unwrap().slug;
    let facts = |left| json!({"cmd":"sync","args":{"__nativeOwner":12,"widget":slug,"rect":{"left":left,"top":80,"width":260,"height":240}},"context":{"width":260,"height":240}});
    app.request_at(&facts(100), 2000);
    app.set_mode("edit");
    app.request_at(&facts(130), 2001);
    assert!(app.text_input());
    store::with(home.path(), |s| s.list.retain(|n| n.slug != slug));
    assert!(app.note().is_none());
    let tree = app.request_at(&facts(130), 2002);
    assert_eq!(tree["tree"]["children"], json!([]));
}
#[test]
fn formatting_menu_and_composition_are_native_and_copy_does_not_erase_empty_clipboard() {
    let home = Home::new();
    let mut app = app_at(&home);
    app.command("new", &json!({}), 1000);
    app.editor.reset("hello");
    app.editor.focused = true;
    app.editor.a = 0;
    app.editor.b = 5;
    app.command("format", &json!({"key":"bold"}), 1001);
    assert_eq!(app.note().unwrap().body, "**hello**");
    app.menu();
    assert_eq!(
        app.menus[1]["items"][0]["action"],
        json!(["format", "bold"])
    );
    app.composition = ImeComposition { preedit:"にほん".into(), candidates:vec!["日本".into(),"二本".into()], selected:0 };
    let tree = full_tree(&mut app, 1002).to_string();
    assert!(tree.contains("にほん") && tree.contains("日本"));
    app.editor.reset("code");
    app.editor.focused = true;
    app.editor.a = 0;
    app.editor.b = 4;
    app.key("C", "", 2 | 1);
    assert!(app.note().unwrap().body.contains("```"));
}
#[test]
fn shift_reported_apart_from_the_other_modifiers_still_selects_and_formats() {
    let home = Home::new();
    let mut app = app_at(&home);
    app.command("new", &json!({}), 1000);
    app.editor.reset("hello");
    app.editor.focused = true;
    app.mode = "edit".into();
    let shift = crate::native_view::KeyFacts { shift: true, ..Default::default() };
    app.key_event("ArrowLeft", "", 0, &shift);
    app.key_event("ArrowLeft", "", 0, &shift);
    assert_eq!(app.editor.range(), (3, 5));
    app.key_event("8", "", 2, &shift);
    assert_eq!(app.note().unwrap().body, "- hello");
}
#[test]
fn closing_after_the_thread_local_session_is_gone_is_a_no_op_and_edits_are_kept() {
    // A host is dropped at process exit, after the thread's session: its `close` must not touch it.
    thread_local! { static LATE: std::cell::RefCell<Option<(App, String)>> = const { std::cell::RefCell::new(None) }; }
    struct Closer;
    impl Drop for Closer {
        fn drop(&mut self) {
            LATE.with(|l| {
                if let Some((mut app, _)) = l.borrow_mut().take() {
                    assert_eq!(app.request_at(&json!({"cmd":"close"}), 1), json!({}));
                }
            });
        }
    }
    let h = Home::new();
    let home = h.path().to_string();
    let slug = std::thread::spawn({
        let home = home.clone();
        move || {
            let mut app = App::default();
            app.home = home.clone();
            // the holder is created first, so it is destroyed after the session
            LATE.with(|l| *l.borrow_mut() = Some((app, home.clone())));
            thread_local! { static C: Closer = const { Closer }; }
            C.with(|_| ());
            session_ready(&home);
            let slug = store::with(&home, |s| s.create("# Kept\n".into(), "yellow", false, 1)).unwrap();
            store::with(&home, |s| s.update(&slug, &json!({"body":"# Kept\nedited"}), true, 2));
            slug
        }
    })
    .join()
    .unwrap();
    // the unflushed edit reached the disk when the session was dropped
    let text = fs::read_to_string(h.0.join("Notes").join(&slug).join("nota.md")).unwrap();
    assert!(text.contains("edited"), "{text}");
}

#[test]
fn queued_snapshots_coalesce_and_old_acknowledgements_preserve_new_edits() {
    let h = Home::new();
    let mut s = loaded(h.path());
    let slug = s.create("initial".into(), "yellow", false, 1).unwrap();
    settled(&mut s);
    s.pause_storage(true);
    for i in 0..100 {
        s.update(&slug, &json!({"body":format!("version {i}")}), true, 1000 + i);
        s.flush(1000 + i, true);
    }
    assert_eq!(s.queued_saves(), 1);
    s.update(&slug, &json!({"body":"newer dirty edit"}), true, 2000);
    s.pause_storage(false);
    // Receiving the earlier completion cannot erase the newer dirty revision.
    for _ in 0..100 { s.tick(2000); std::thread::sleep(std::time::Duration::from_millis(1)); }
    assert!(s.saving());
    assert_eq!(s.get(&slug).unwrap().body, "newer dirty edit");
    settled(&mut s);
    assert_eq!(loaded(h.path()).get(&slug).unwrap().body, "newer dirty edit");
}

#[test]
fn failed_writes_keep_dirty_revisions_and_clean_up_temporary_files() {
    let h = Home::new();
    let mut s = loaded(h.path());
    let slug = s.create("original".into(), "yellow", false, 1).unwrap();
    settled(&mut s);
    let dir = s.path(&slug).unwrap();
    fs::remove_file(dir.join("nota.md")).unwrap();
    fs::create_dir(dir.join("nota.md")).unwrap(); // deterministic rename failure, even as root
    s.update(&slug, &json!({"body":"retry me"}), true, 1000);
    s.flush(1000, true);
    wait_until(|| { s.tick(1000); !s.error.is_empty() });
    assert!(s.saving());
    assert!(fs::read_dir(&dir).unwrap().all(|e| !e.unwrap().file_name().to_string_lossy().starts_with(".nota-")));
    fs::remove_dir(dir.join("nota.md")).unwrap();
    settled(&mut s);
    assert_eq!(loaded(h.path()).get(&slug).unwrap().body, "retry me");
}

#[test]
fn deleting_with_a_pending_save_cannot_reuse_its_slug_or_resurrect_the_note() {
    let h = Home::new();
    let mut s = loaded(h.path());
    let old = s.create("old".into(), "yellow", false, 1).unwrap();
    settled(&mut s);
    s.pause_storage(true);
    s.update(&old, &json!({"body":"obsolete"}), true, 2);
    s.flush(2, true);
    s.delete(&old).unwrap();
    let new = s.create("new".into(), "yellow", false, 1).unwrap();
    assert_ne!(old, new);
    s.pause_storage(false);
    settled(&mut s);
    assert!(!s.root().join(&old).exists());
    assert_eq!(loaded(h.path()).get(&new).unwrap().body, "new");
}

#[test]
fn session_teardown_drains_more_dirty_notes_than_the_bounded_queue() {
    let h = Home::new();
    let mut s = loaded(h.path());
    for i in 0..80 { s.create(format!("note {i}"), "yellow", false, i).unwrap(); }
    settled(&mut s);
    let slugs: Vec<_> = s.list.iter().map(|n| n.slug.clone()).collect();
    for slug in &slugs { s.update(slug, &json!({"body":"last revision"}), true, 1000); }
    drop(s); // joins only at teardown; pending debounce deadlines must not lose edits
    let s = loaded(h.path());
    assert_eq!(s.list.len(), 80);
    assert!(s.list.iter().all(|n| n.body == "last revision"));
}

#[test]
fn summaries_are_reused_and_sidebar_mounts_only_visible_rows() {
    let home = Home::new();
    session_ready(home.path());
    store::with(home.path(), |s| {
        for i in 0..200 { s.create(format!("# Title {i}\nbody {i}"), "yellow", false, i).unwrap(); }
        let a = s.sidebar(""); let b = s.sidebar("");
        assert!(std::rc::Rc::ptr_eq(&a, &b));
        let slug = a[0].slug.clone();
        s.update(&slug, &json!({"body":"# Changed\nnew preview"}), true, 1000);
        let c = s.sidebar("");
        assert!(!std::rc::Rc::ptr_eq(&a, &c));
        assert_eq!(c[0].preview, "new preview");
    });
    let mut app = app_at(&home);
    fn find<'a>(v: &'a Value, key: &str) -> Option<&'a Value> {
        if v["key"] == key { return Some(v); }
        v["children"].as_array()?.iter().find_map(|c| find(c, key))
    }
    let tree = full_tree(&mut app, 1000);
    let first = find(&tree, "notes-list").unwrap();
    assert!(first["children"].as_array().unwrap().len() < 15);
    app.command("sidebarWheel", &json!({"deltaY":6000}), 1001);
    let tree = full_tree(&mut app, 1001);
    let next = find(&tree, "notes-list").unwrap();
    assert_ne!(first["children"][0]["key"], next["children"][0]["key"]);
    app.command("query", &json!({"value":"new preview"}), 1002);
    assert_eq!(app.sidebar_offset, 0.);
    assert!(full_tree(&mut app, 1002).to_string().contains("Changed"));
}

#[test]
fn retained_notes_regions_track_content_selection_query_and_presentation() {
    let home = Home::new();
    let mut app = app_at(&home);
    app.command("new", &json!({}), 1000);
    let slug = app.note().unwrap().slug;
    store::with(home.path(), |s| s.update(&slug, &json!({"body":"# First\n\n## Section\nBody"}), true, 1001));
    app.mode = "read".into();
    full_tree(&mut app, 1002);
    let reader = app.reader_tree.tree("notes-reader").unwrap().clone();
    let sidebar = app.sidebar_tree.tree("sidebar").unwrap().clone();
    full_tree(&mut app, 1003);
    assert_eq!(app.reader_tree.tree("notes-reader"), Some(&reader));
    assert_eq!(app.sidebar_tree.tree("sidebar"), Some(&sidebar));
    // Unrelated chrome changes keep Markdown and sidebar trees intact.
    app.panel = "more".into(); full_tree(&mut app, 1004);
    assert_eq!(app.reader_tree.tree("notes-reader"), Some(&reader));
    assert_eq!(app.sidebar_tree.tree("sidebar"), Some(&sidebar));
    store::with(home.path(), |s| s.update(&slug, &json!({"body":"# Replacement\n\n## Section\nUpdated"}), true, 1005));
    let tree = full_tree(&mut app, 1006);
    assert!(tree.to_string().contains("Replacement"));
    assert_ne!(app.reader_tree.tree("notes-reader").unwrap()["revision"], reader["revision"]);
    assert_ne!(app.sidebar_tree.tree("sidebar").unwrap()["revision"], sidebar["revision"]);
    app.query = "no matches".into(); full_tree(&mut app, 1007);
    let sidebar = app.sidebar_tree.tree("sidebar").unwrap().clone();
    assert!(!sidebar.to_string().contains("Replacement"));
    app.query.clear(); full_tree(&mut app, 1008);
    assert!(app.sidebar_tree.tree("sidebar").unwrap().to_string().contains("Replacement"));
    let reader_revision=app.reader_tree.tree("notes-reader").unwrap()["revision"].clone();
    app.mode="edit".into(); full_tree(&mut app, 1009);
    assert!(app.reader_tree.tree("notes-reader").is_none());
    app.mode="read".into();full_tree(&mut app,1010);
    assert_ne!(app.reader_tree.tree("notes-reader").unwrap()["revision"],reader_revision);
    let mut facts=json!({"cmd":"sync","lang":"en","args":{},"context":{"width":860,"height":560,"theme":{"text":"#222"}}});
    app.request_at(&facts,1011);
    let old=app.reader_tree.tree("notes-reader").unwrap()["revision"].clone();
    for (key,value) in [("width",json!(980)),("height",json!(640)),("theme",json!({"text":"#fff"}))] {
        facts["context"][key]=value; app.request_at(&facts,1012);
        assert_ne!(app.reader_tree.tree("notes-reader").unwrap()["revision"],old);
    }
    let old=app.sidebar_tree.tree("sidebar").unwrap()["revision"].clone();
    facts["lang"]=json!("pt");facts["settings"]=json!({"region":"BR"});app.request_at(&facts,1013);
    assert_ne!(app.sidebar_tree.tree("sidebar").unwrap()["revision"],old);
    // Another note has its own body revision even when both start at zero.
    app.command("new",&json!({}),1014);app.mode="read".into();full_tree(&mut app,1015);
    assert_ne!(app.note().unwrap().slug,slug);
    assert!(!app.reader_tree.tree("notes-reader").unwrap().to_string().contains("Replacement"));
}

#[test]
fn native_appearance_invalidates_retained_sidebar_without_copying_the_plan() {
    let home=Home::new();let mut app=app_at(&home);
    app.command("new",&json!({}),1000);
    let slug=app.note().unwrap().slug;
    store::with(home.path(),|s|s.update(&slug,&json!({"body":"# Same note\nBody"}),true,1001));
    app.mode="read".into();
    let mut colors=(*app.theme).clone();colors["sidebarBg"]=json!("#13579b");
    let first=std::rc::Rc::new(colors.clone());
    app.set_native_appearance(first.clone());full_tree(&mut app,1002);
    let before=app.sidebar_tree.tree("sidebar").unwrap().clone();
    assert!(before.to_string().contains("#13579b"));
    let revision=app.ui_revision;
    app.set_native_appearance(first);full_tree(&mut app,1003);
    assert_eq!(app.ui_revision,revision);assert_eq!(app.sidebar_tree.tree("sidebar"),Some(&before));
    colors["sidebarBg"]=json!("#abcdef");let second=std::rc::Rc::new(colors);
    app.set_native_appearance(second.clone());let tree=full_tree(&mut app,1004);
    assert!(std::rc::Rc::ptr_eq(&app.theme,&second));
    assert_ne!(app.sidebar_tree.tree("sidebar").unwrap()["revision"],before["revision"]);
    assert!(tree.to_string().contains("#abcdef"));
    assert!(!app.sidebar_tree.tree("sidebar").unwrap().to_string().contains("#13579b"));
}

#[test]
fn shared_session_invalidations_reach_each_window_and_coalesce() {
    let home = Home::new();
    let mut first = app_at(&home);
    let mut second = app_at(&home);
    assert!(!first.invalidated());
    assert!(!second.invalidated());
    first.command("new", &json!({}), 2000);
    let slug = first.note().unwrap().slug;
    assert!(first.invalidated());
    assert!(second.invalidated());
    store::with(home.path(), |s| {
        s.update(&slug, &json!({"body":"# Shared note"}), true, 2001);
        s.update(&slug, &json!({"color":"blue"}), false, 2002);
    });
    let sync = json!({"cmd":"sync","args":{"__nativeOwner":9,"__nativeWindow":"notes#2"},"context":{}});
    second.request_at(&sync, 2003);
    assert!(!second.invalidated());
    assert!(first.invalidated(), "one subscriber must not consume another's notice");
    assert_eq!(second.note().unwrap().body, "# Shared note");
    first.request_at(&sync, 2004);
    assert!(!first.invalidated());
    store::with(home.path(), |s| { let _ = s.get("missing"); });
    assert!(!first.invalidated(), "reads do not publish changes");
    assert!(!second.invalidated());
}

#[test]
fn background_worker_signals_load_changes_and_saves_without_idle_polling() {
    fn ready(fd: i32, timeout: i32) -> bool {
        let mut poll = libc::pollfd { fd, events: libc::POLLIN, revents: 0 };
        assert!(unsafe { libc::poll(&mut poll, 1, timeout) } >= 0);
        poll.revents & libc::POLLIN != 0
    }
    let home = Home::new();
    let input = json!({"home":home.path(),"screen":{"width":800,"height":600}});
    assert_eq!(store::background_fd(), -1);
    assert_eq!(store::background(&input)["events"], true);
    let fd = store::background_fd();
    assert!(fd >= 0);
    assert!(ready(fd, 5000), "initial load must wake the poll loop");
    store::background_ack();
    store::background(&input);
    // Applying the loaded revision also signals consumers; coalesce it.
    store::background_ack();
    assert!(!ready(fd, 0));
    assert!(store::background_wait(crate::clock::now()).is_none());

    let now = crate::clock::now();
    let slug = store::with(home.path(), |s| s.create("# Desktop".into(), "yellow", true, now).unwrap());
    assert!(ready(fd, 5000), "a change wakes the widget adapter");
    store::background_ack();
    let snapshot = store::background(&input);
    assert_eq!(snapshot["widgets"][0]["id"], slug);
    store::with(home.path(), |s| s.update(&slug, &json!({"body":"# Changed"}), true, now));
    assert_eq!(store::background_wait(now), Some(600.));
    store::background_tick(now + 599);
    assert_eq!(store::background_wait(now + 599), Some(1.));
    store::background_tick(now + 600);
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
    loop {
        store::background_ack();
        store::background(&input);
        if !store::with(home.path(), |s| s.saving()) { break; }
        assert!(std::time::Instant::now() < deadline, "save completion must wake the loop");
        assert!(ready(fd, 5000));
    }
    store::background_ack();
    assert!(!ready(fd, 0));
    assert!(store::background_wait(now + 600).is_none());
    let body = fs::read_to_string(home.0.join("Notes").join(&slug).join("nota.md")).unwrap();
    assert!(body.contains("# Changed"));
}

#[test]
fn widget_revisions_only_change_for_visible_membership_or_layout() {
    let home = Home::new();
    session_ready(home.path());
    let mut input = json!({"home":home.path(),"screen":{"width":800,"height":600}});
    let first = store::background(&input);
    let mut revision = first["revision"].as_u64().unwrap();
    input["revision"] = json!(revision);
    let mut initial = libc::pollfd { fd: store::background_fd(), events: libc::POLLIN, revents: 0 };
    assert_eq!(unsafe { libc::poll(&mut initial, 1, 5000) }, 1, "worker load signal");
    store::background_ack();
    store::with(home.path(), |s| s.pause_storage(true));
    let slug = store::with(home.path(), |s| s.create("# Hidden".into(), "yellow", false, 1000).unwrap());
    assert_eq!(store::background(&input)["same"], true, "hidden notes do not alter the widget list");
    store::with(home.path(), |s| s.update(&slug, &json!({"body":"# Edited", "pinned":true, "x":200}), true, 2000));
    assert_eq!(store::background(&input)["same"], true, "hidden geometry and text stay local");
    store::with(home.path(), |s| s.update(&slug, &json!({"desktop":true}), false, 2001));
    let shown = store::background(&input);
    assert_eq!(shown["widgets"][0]["id"], slug);
    assert_eq!(shown["widgets"][0]["pinned"], true);
    assert_eq!(shown["widgets"][0]["rect"]["left"], 200.);
    revision = shown["revision"].as_u64().unwrap();
    input["revision"] = json!(revision);
    store::background_ack();
    store::with(home.path(), |s| s.update(&slug, &json!({"body":"# More text", "color":"blue"}), true, 2002));
    assert_eq!(store::background(&input)["same"], true, "content is rendered by the native card");
    let fd = store::background_fd();
    let mut poll = libc::pollfd { fd, events: libc::POLLIN, revents: 0 };
    assert_eq!(unsafe { libc::poll(&mut poll, 1, 0) }, 0, "content-only edits do not wake the widget adapter");
    store::with(home.path(), |s| s.update(&slug, &json!({"x":250, "pinned":false}), false, 2003));
    let moved = store::background(&input);
    assert_eq!(moved["widgets"][0]["rect"]["left"], 250.);
    assert_eq!(moved["widgets"][0]["pinned"], false);
    input["revision"] = moved["revision"].clone();
    store::with(home.path(), |s| s.update(&slug, &json!({"desktop":false}), false, 2004));
    let hidden = store::background(&input);
    assert_eq!(hidden["widgets"], json!([]));
    input["revision"] = hidden["revision"].clone();
    store::with(home.path(), |s| s.delete(&slug).unwrap());
    assert_eq!(store::background(&input)["same"], true, "deleting a hidden note leaves widgets unchanged");
    store::with(home.path(), |s| s.pause_storage(false));
}
