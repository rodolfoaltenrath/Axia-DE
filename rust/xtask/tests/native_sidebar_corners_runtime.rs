//! The glass and the content underneath its rounded corners meet cleanly.
#![cfg(target_os = "linux")]
#[path = "support/ui.rs"]
mod ui;
#[path = "support/app_appearance.rs"]
mod appearance;

#[test]
#[ignore = "requires built desktop; captures native glass sidebars"]
fn settings_and_monitor_corners_reveal_content_not_the_desktop() {
    let repo = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).ancestors().nth(2).unwrap();
    for (app, width) in [("settings", 220), ("monitor", 208)] {
        let driver = appearance::DRIVER.replace("@APP_ID@", app)
            .replace("effects:false", "effects:true")
            .replace("nativeAppearance:'adwaita'", "nativeAppearance:'axia'")
            .replace("backgroundColor:theme.windowBg", "backgroundColor:'#9a32b5'");
        let kind = format!("appearance_{app}");
        let report = ui::run_ui_with_capture(repo, &kind, &driver, "dark", 1000, "corners.png", |path| {
            let image = image::open(path).unwrap().into_rgb8();
            // The test view is inset by 10 px; these are outside the two
            // rounded right corners, immediately next to the content pane.
            for y in [10, 689] {
                let pixel = image.get_pixel(10 + width - 2, y).0;
                assert_eq!(pixel, [27, 27, 30], "{app} corner at y={y}: {pixel:?}");
            }
        });
        assert_eq!(report["mounted"], true, "{app}: {report}");
        assert_eq!(report["saved"], true, "{app}: {report}");
    }
}
