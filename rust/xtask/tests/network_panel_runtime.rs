//! The network panel is a Rust scene view of the session: the menu bar icon opens it under the icon,
//! it takes the keyboard while it is open (its password field), "All networks" sends Settings the
//! Network page and a click outside closes it. This machine has no network service, so the panel
//! shows what it shows then; the lists themselves are covered by the view's own tests.
#![cfg(target_os = "linux")]
#[path = "support/ui.rs"]
mod ui;
const DRIVER: &str = r#"
import {createElement as h} from 'react';
import {render,View,mainDisplay} from '@lordos/runtime';
import {media} from '@ROOT@/sdk/media.js';
import {settings} from '@ROOT@/sdk/settings.js';
import {wm} from '@ROOT@/sdk/windows.js';
import {toggleNetworkPanel,toggleControlCenter,barPanel} from '@ROOT@/sdk/controlcenter.js';
import '@ROOT@/sdk/nativeview.js';
const sleep=ms=>new Promise(r=>setTimeout(r,ms));
const request=v=>lord.nativeApps.request(JSON.stringify(v));
const status=()=>request({cmd:'controlCenter',action:'status'});
const busy=()=>request({cmd:'shellKeyboard'}).busy===true;
async function until(f){for(let i=0;i<200;i++){globalThis.__lordNativeView?.();if(f())return true;await sleep(20);}return false;}
const click=(x,y)=>{const hit=lord.nativeViews.hitTest(x,y);for(const type of ['down','up']){const target=lord.nativeViews.pointer(type,hit,x,y,0);__lordEvent(type,target,x,y,0);globalThis.__lordNativeView?.();}return hit;};
const opened=[];wm.open=(...args)=>{opened.push(args);};
settings.set({mode:'@MODE@',effects:false});
render(h(View,{style:{width:@WIDTH@,height:700,backgroundColor:'@MODE@'==='light'?'#eeeeee':'#222222'}}));
async function run(){
 await sleep(200);
 toggleNetworkPanel(mainDisplay(),28,900);
 const shown=barPanel.get()==='network'&&await until(()=>status().handle>0);
 const handle=status().handle;
 const text=()=>lord.nativeViews.text(handle)||'';
 const drawn=await until(()=>text().includes('All networks and settings'));
 const typing=busy();
 await sleep(400);
 const source=lord.media.screenshot('screenshots'),saved=await media.saveImage(source,@IMAGE@);media.close(source);
 // the panel hangs under the icon: its right edge is the icon's
 const label=lord.nativeViews.findText(handle,'All networks and settings…');
 const [x,y,w,h2]=label?lord.getLayout(label):[0,0,0,0];
 const underIcon=x+w<=900&&x>=500;
 // the Control Center takes its place
 toggleControlCenter(mainDisplay(),28);
 const replaced=barPanel.get()==='control'&&await until(()=>status().handle>0&&status().handle!==handle);
 const released=await until(()=>!busy());
 toggleNetworkPanel(mainDisplay(),28,900);
 const again=await until(()=>barPanel.get()==='network'&&status().handle>0);
 const second=status().handle;
 await until(()=>(lord.nativeViews.text(second)||'').includes('All networks and settings'));await sleep(300);
 const target=lord.nativeViews.findText(second,'All networks and settings…');
 const [tx,ty,tw,th]=target?lord.getLayout(target):[0,0,0,0];
 click(tx+tw/2,ty+th/2);
 const toSettings=await until(()=>opened.some(a=>a[0]==='settings'&&a[1]?.args?.section==='network'));
 const closedBySettings=await until(()=>status().handle===0&&barPanel.get()===null);
 toggleNetworkPanel(mainDisplay(),28,900);
 await until(()=>status().handle>0&&(lord.nativeViews.text(status().handle)||'').includes('All networks and settings'));await sleep(300);
 click(20,600);
 const closed=await until(()=>status().handle===0&&barPanel.get()===null&&!busy());
 console.log('network_panel-observation '+JSON.stringify({shown,drawn,typing,saved:!!saved?.ok,underIcon,replaced,released,again,toSettings,closedBySettings,closed}));
}
setTimeout(()=>run().catch(e=>console.error('network_panel driver: '+(e.stack||e))),50);
"#;
#[test]
#[ignore = "requires a built compositor and bundles"]
fn the_network_panel_hangs_from_the_bar_icon_and_is_driven_by_the_session() {
    let repo = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .nth(2)
        .unwrap();
    for mode in ["light", "dark"] {
        let report = ui::run_ui_with_capture(
            repo,
            "network_panel",
            DRIVER,
            mode,
            1000,
            "network-panel.png",
            |path| {
                let pixels = image::open(path).unwrap().into_rgb8();
                assert!(pixels.width() >= 1000, "a real capture for {mode}");
                // AXIA_CAPTURE_DIR keeps the capture for a person to look at
                if let Some(dir) = std::env::var_os("AXIA_CAPTURE_DIR") {
                    std::fs::copy(path, std::path::Path::new(&dir).join(format!("network-panel-{mode}.png"))).unwrap();
                }
            },
        );
        for flag in [
            "shown", "drawn", "typing", "saved", "underIcon", "replaced", "released", "again", "toSettings", "closedBySettings", "closed",
        ] {
            assert_eq!(report[flag], true, "{mode}/{flag}: {report}");
        }
    }
}
