//! The SDK and the native window policy agree when a Linux dialog resizes itself.
#![cfg(target_os = "linux")]
#[path = "support/ui.rs"]
mod ui;

#[test]
#[ignore = "requires built axia-server and npm ci"]
fn linux_dialog_stays_in_the_work_area_after_client_resize() {
    let repo = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).ancestors().nth(2).unwrap();
    let report = ui::run_ui(repo, "linux_dialog_geometry", DRIVER, "dark", 800, "dialog.png");
    for flag in ["initial", "bounded", "shrinks", "normalUnchanged"] {
        assert_eq!(report[flag], true, "{flag}: {report}");
    }
}

const DRIVER: &str = r#"
import {createElement as h} from 'react';
import {render, View, mainDisplay} from '@lordos/runtime';
import {configureWindows,wm,workArea} from '@ROOT@/sdk/windows.js';
import {media} from '@ROOT@/sdk/media.js';
import '@ROOT@/sdk/wayland.js';
configureWindows({apps:[],workArea:{x:0,y:28,w:@WIDTH@,h:500},chrome:{w:0,h:0}});
render(h(View,{style:{width:@WIDTH@,height:600,backgroundColor:'#222'}}));
const inside=(f,a)=>f.x>=a.x&&f.y>=a.y&&f.x+f.w<=a.x+a.w&&f.y+f.h<=a.y+a.h;
setTimeout(async ()=>{
  const area=workArea(mainDisplay());
  __lordWayland(91,'map',{title:'Open external link',width:5000,height:180,csd:true,dialog:true});
  let f=wm.frame(wm.get('linux#91'));
  const initial=inside(f,area);
  __lordWayland(91,'geometry',{width:9000,height:900});
  f=wm.frame(wm.get('linux#91'));
  const bounded=inside(f,area)&&f.w===area.w&&f.h===area.h;
  __lordWayland(91,'geometry',{width:300,height:120});
  f=wm.frame(wm.get('linux#91'));
  const shrinks=inside(f,area)&&f.w===300&&f.h===120;
  __lordWayland(92,'map',{title:'Main',width:400,height:300,csd:true});
  __lordWayland(92,'geometry',{width:1200,height:700});
  const ordinary=wm.frame(wm.get('linux#92'));
  const normalUnchanged=ordinary.w===1200&&ordinary.h===700;
  const image=lord.media.screenshot('screenshots'); await media.saveImage(image,@IMAGE@); media.close(image);
  console.log('linux_dialog_geometry-observation '+JSON.stringify({initial,bounded,shrinks,normalUnchanged}));
},100);
"#;
