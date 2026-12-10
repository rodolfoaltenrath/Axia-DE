//! The emoji picker is a Rust scene view of the session: the shortcut opens it, the search field takes the
//! keyboard (typing finds emoji in the three languages), the arrows and Enter choose, the choice is
//! remembered and handed to JS (with no field to type into it is copied), Escape or a click outside close it.
#![cfg(target_os = "linux")]
#[path = "support/ui.rs"]
mod ui;
const DRIVER: &str = r#"
import {createElement as h} from 'react';
import {render,View} from '@lordos/runtime';
import {media} from '@ROOT@/sdk/media.js';
import {settings} from '@ROOT@/sdk/settings.js';
import {toggleEmojiPanel} from '@ROOT@/sdk/emoji.jsx';
import {toast} from '@ROOT@/sdk/clipboard.js';
import '@ROOT@/sdk/nativeview.js';
const sleep=ms=>new Promise(r=>setTimeout(r,ms));
const request=v=>lord.nativeApps.request(JSON.stringify(v));
const status=()=>request({cmd:'controlCenter',action:'status'});
const busy=()=>request({cmd:'shellKeyboard'}).busy===true;
async function until(f){for(let i=0;i<200;i++){globalThis.__lordNativeView?.();if(f())return true;await sleep(20);}return false;}
const click=(x,y)=>{const hit=lord.nativeViews.hitTest(x,y);for(const type of ['down','up']){const target=lord.nativeViews.pointer(type,hit,x,y,0);__lordEvent(type,target,x,y,0);globalThis.__lordNativeView?.();}return hit;};
const typed=async(s)=>{for(const c of s){__lordKey(0,1,c,c,'',0);__lordKey(0,0,c,c,'',0);globalThis.__lordNativeView?.();await sleep(30);}};
const key=async(k)=>{__lordKey(1,1,k,'',k,0);__lordKey(1,0,k,'',k,0);globalThis.__lordNativeView?.();await sleep(60);};
settings.set({mode:'@MODE@',effects:false,emojiRecent:[],emojiTone:0});
render(h(View,{style:{width:@WIDTH@,height:700,backgroundColor:'@MODE@'==='light'?'#eeeeee':'#222222'}}));
async function run(){
 await sleep(200);
 toggleEmojiPanel();
 const shown=await until(()=>status().handle>0);
 const handle=status().handle;
 const text=()=>lord.nativeViews.text(handle)||'';
 const drawn=await until(()=>text().includes('Smileys'));
 const typing=await until(()=>busy());
 await sleep(300);
 const source=lord.media.screenshot('screenshots'),saved=await media.saveImage(source,@IMAGE@);media.close(source);
 // typing searches, in any of the three languages
 await typed('gato');
 const found=await until(()=>/\d+ result/.test(text()));
 await key('ArrowRight');await key('ArrowLeft');
 await key('Enter');
 const closedByChoice=await until(()=>status().handle===0&&!busy());
 // with no field to type into, it is copied
 const copied=await until(()=>String(toast.get()||'').length>0);
 const remembered=await until(()=>(settings.get().emojiRecent||[]).length===1);
 // the next time it opens on what was chosen
 toggleEmojiPanel();
 const again=await until(()=>status().handle>0);
 const reopened=await until(()=>text2(status().handle).includes('Recent'));
 function text2(hd){return lord.nativeViews.text(hd)||'';}
 await key('Escape');
 const escapeCloses=await until(()=>status().handle===0&&!busy());
 toggleEmojiPanel();
 await until(()=>status().handle>0);await sleep(300);
 click(10,10);
 const outsideCloses=await until(()=>status().handle===0&&!busy());
 console.log('emoji_panel-observation '+JSON.stringify({shown,drawn,typing,saved:!!saved?.ok,found,closedByChoice,copied,remembered,again,reopened,escapeCloses,outsideCloses}));
}
setTimeout(()=>run().catch(e=>console.error('emoji_panel driver: '+(e.stack||e))),50);
"#;
#[test]
#[ignore = "requires a built compositor and bundles"]
fn the_emoji_picker_is_driven_by_the_session() {
    let repo = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .nth(2)
        .unwrap();
    for mode in ["light", "dark"] {
        let report = ui::run_ui_with_capture(repo, "emoji_panel", DRIVER, mode, 1000, "emoji-panel.png", |path| {
            let pixels = image::open(path).unwrap().into_rgb8();
            assert!(pixels.width() >= 1000, "a real capture for {mode}");
            if let Some(dir) = std::env::var_os("AXIA_CAPTURE_DIR") {
                std::fs::copy(path, std::path::Path::new(&dir).join(format!("emoji-panel-{mode}.png"))).unwrap();
            }
        });
        for flag in ["shown", "drawn", "typing", "saved", "found", "closedByChoice", "copied", "remembered", "again", "reopened", "escapeCloses", "outsideCloses"] {
            assert_eq!(report[flag], true, "{mode}/{flag}: {report}");
        }
    }
}
