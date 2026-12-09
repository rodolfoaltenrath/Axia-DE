//! The Control Center is a Rust scene view of the session: the menu bar button opens it, its
//! switches write the profile, the playing app's keys come back to JS and a click outside closes it.
#![cfg(target_os = "linux")]
#[path = "support/ui.rs"]
mod ui;
const DRIVER: &str = r#"
import {createElement as h} from 'react';
import {render,View,mainDisplay} from '@lordos/runtime';
import {media} from '@ROOT@/sdk/media.js';
import {nowPlaying} from '@ROOT@/sdk/media.js';
import {settings} from '@ROOT@/sdk/settings.js';
import {toggleControlCenter,barPanel} from '@ROOT@/sdk/controlcenter.js';
import '@ROOT@/sdk/nativeview.js';
const sleep=ms=>new Promise(r=>setTimeout(r,ms));
const request=v=>lord.nativeApps.request(JSON.stringify(v));
const status=()=>request({cmd:'controlCenter',action:'status'});
async function until(f){for(let i=0;i<200;i++){globalThis.__lordNativeView?.();if(f())return true;await sleep(20);}return false;}
const click=(x,y)=>{const hit=lord.nativeViews.hitTest(x,y);for(const type of ['down','up']){const target=lord.nativeViews.pointer(type,hit,x,y,0);__lordEvent(type,target,x,y,0);globalThis.__lordNativeView?.();}return hit;};
settings.set({mode:'@MODE@',effects:false});
render(h(View,{style:{width:@WIDTH@,height:700,backgroundColor:'@MODE@'==='light'?'#eeeeee':'#222222'}}));
async function run(){
 await sleep(200);
 let toggled=0;
 nowPlaying.set({title:'Some Song',artist:'Some Band',playing:true,pos:10,duration:100,toggle(){toggled++;},next(){},prev(){}});
 toggleControlCenter(mainDisplay(),28);
 const opened=(barPanel.get()==='control')&&await until(()=>status().handle>0);
 const handle=status().handle;
 const text=()=>lord.nativeViews.text(handle)||'';
 const drawn=await until(()=>['Dark Mode','Transparency','Accent Color','Settings','Log Out','Some Song'].every(s=>text().includes(s)));
 const noBacklight=text().includes('monitor');
 await sleep(400);
 const source=lord.media.screenshot('screenshots'),saved=await media.saveImage(source,@IMAGE@);media.close(source);
 // the dark mode switch sits under its caption
 const caption=lord.nativeViews.findText(handle,'Dark Mode');
 const [x,y,w,h2]=caption?lord.getLayout(caption):[0,0,0,0];
 const before=settings.get().mode;
 const hit=click(x+10,y+h2+20);
 const flipped=await until(()=>settings.get().mode!==before);
 // what is playing changes while the panel is open
 nowPlaying.set({title:'Next Song',artist:'Some Band',playing:true,pos:20,duration:100,toggle(){toggled++;},next(){},prev(){}});
 const followed=await until(()=>text().includes('Next Song'));
 const key=lord.nativeViews.findText(handle,'⏸');
 const [kx,ky,kw,kh]=key?lord.getLayout(key):[0,0,0,0];
 click(kx+kw/2,ky+kh/2);
 const keyed=await until(()=>toggled===1);
 const stillOpen=status().open===true&&(barPanel.get()==='control');
 // a click on the display, away from the panel, closes it
 click(20,600);
 const closed=await until(()=>status().handle===0&&!(barPanel.get()==='control'));
 console.log('control_center-observation '+JSON.stringify({opened,drawn,noBacklight,saved:!!saved?.ok,hit:!!hit,flipped,followed,keyed,stillOpen,closed}));
}
setTimeout(()=>run().catch(e=>console.error('control_center driver: '+(e.stack||e))),50);
"#;
#[test]
#[ignore = "requires a built compositor and bundles"]
fn the_control_center_is_opened_by_the_bar_and_driven_by_the_session() {
    let repo = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .nth(2)
        .unwrap();
    for mode in ["light", "dark"] {
        let report = ui::run_ui_with_capture(
            repo,
            "control_center",
            DRIVER,
            mode,
            1000,
            "control-center.png",
            |path| {
                let pixels = image::open(path).unwrap().into_rgb8();
                assert!(pixels.width() >= 1000, "a real capture for {mode}");
                // AXIA_CAPTURE_DIR keeps the capture for a person to look at
                if let Some(dir) = std::env::var_os("AXIA_CAPTURE_DIR") {
                    std::fs::copy(path, std::path::Path::new(&dir).join(format!("control-center-{mode}.png"))).unwrap();
                }
            },
        );
        for flag in [
            "opened", "drawn", "saved", "hit", "flipped", "followed", "keyed", "stillOpen", "closed",
        ] {
            assert_eq!(report[flag], true, "{mode}/{flag}: {report}");
        }
    }
}
