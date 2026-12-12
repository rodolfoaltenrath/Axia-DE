//! Native confirmation rendered by a compositor built with fake display hardware.
#![cfg(target_os = "linux")]
#[path = "support/ui.rs"]
mod ui;
const DRIVER: &str = r#"
import {createElement as h} from 'react';
import {render,View} from '@lordos/runtime';
import {media} from '@ROOT@/sdk/media.js';
import {settings} from '@ROOT@/sdk/settings.js';
import '@ROOT@/sdk/nativeview.js';
const sleep=ms=>new Promise(r=>setTimeout(r,ms));
const request=v=>lord.nativeApps.request(JSON.stringify(v));
const status=()=>request({cmd:'displayConfirmStatus'});
async function until(f){for(let i=0;i<160;i++){if(f())return true;await sleep(20);}return false;}
settings.set({mode:'@MODE@',effects:false});
render(h(View,{style:{width:@WIDTH@,height:700,backgroundColor:'@MODE@'==='light'?'#eeeeee':'#222222'}}));
async function run(){
 await sleep(200);
 let timers=0;const original=globalThis.setTimeout;
 globalThis.setTimeout=(f,ms,...args)=>{if(ms===250||ms===15000)timers++;return original(f,ms,...args);};
 const started=request({cmd:'displayConfirmTestStart'}).ok===true;
 const mounted=await until(()=>status().handle>0);const handle=status().handle;
 const text=lord.nativeViews.text(handle)||'';const count=text.includes('15');
 const keyboard=request({cmd:'shellKeyboard'}).busy===true;
 const source=lord.media.screenshot('screenshots'),saved=await media.saveImage(source,@IMAGE@);media.close(source);
 await sleep(1200);const advanced=(lord.nativeViews.text(handle)||'').includes('14');
 const button=lord.nativeViews.findText(handle,'Revert');
 const [x,y,w,h]=button?lord.getLayout(button):[0,0,0,0];
 const hit=lord.nativeViews.hitTest(x+w/2,y+h/2);const buttonHit=!!button&&hit===button;
 for(const type of ['down','up']){const target=lord.nativeViews.pointer(type,hit,x+w/2,y+h/2,0);__lordEvent(type,target,x+w/2,y+h/2,0);globalThis.__lordNativeView?.();}
 const closed=await until(()=>status().handle===0);
 const reverted=request({cmd:'displayConfirmCommand',action:'status'}).state===null;
 const released=request({cmd:'shellKeyboard'}).busy===false;
 globalThis.setTimeout=original;
 console.log('display_confirm-observation '+JSON.stringify({started,mounted,count,keyboard,advanced,buttonHit,closed,reverted,released,noTimer:timers===0,saved:!!saved?.ok}));
}
setTimeout(()=>run().catch(e=>console.error('display_confirm driver: '+(e.stack||e))),50);
"#;
#[test]
#[ignore = "requires a compositor built with display-confirm-test and bundles"]
fn confirmation_is_native_and_driven_by_the_session() {
    let repo = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .nth(2)
        .unwrap();
    for mode in ["light", "dark"] {
        for width in [640, 1000] {
            let report = ui::run_ui_with_capture(
                repo,
                "display_confirm",
                DRIVER,
                mode,
                width,
                "display-confirm.png",
                |path| {
                    let pixels = image::open(path).unwrap().into_rgb8();
                    let panel = if mode == "light" {
                        [236, 236, 238]
                    } else {
                        [43, 43, 47]
                    };
                    assert!(
                        pixels.pixels().filter(|pixel| pixel.0 == panel).count() > 2000,
                        "panel color for {mode}/{width}"
                    );
                    assert!(
                        pixels
                            .pixels()
                            .filter(|pixel| pixel.0 == [10, 132, 255])
                            .count()
                            > 20,
                        "native accent for {mode}/{width}"
                    );
                },
            );
            for flag in [
                "started", "mounted", "count", "keyboard", "advanced", "closed", "reverted",
                "released", "noTimer", "saved",
            ] {
                assert_eq!(report[flag], true, "{mode}/{width}/{flag}: {report}");
            }
        }
    }
}
