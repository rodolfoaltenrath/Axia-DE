//! Real-session regression for the transitional widget adapter. Assertions and
//! process lifetime are Rust; the fixture drives the existing JS shell boundary.
#![cfg(target_os = "linux")]
#[path = "support/ui.rs"]
mod ui;

const DRIVER: &str = r#"
import {createElement as h} from 'react';
import {render,View} from '@lordos/runtime';
import {nativeApp} from '@ROOT@/runtime/nativeapps.js';
import {AppWindowContext} from '@ROOT@/sdk/components.jsx';
import {ThemeProvider} from '@ROOT@/sdk/theme.js';
import {makeTheme} from '@ROOT@/themes/default/tokens.js';
import {configureWindows,wm} from '@ROOT@/sdk/windows.js';
import {DesktopWidgets,desktopWidgets} from '@ROOT@/sdk/widgets.js';
import {media} from '@ROOT@/sdk/media.js';
const sleep=ms=>new Promise(r=>setTimeout(r,ms));
async function until(f){for(let i=0;i<200;i++){if(f())return true;await sleep(20);}return false;}
const manifest=lord.nativeApps.request(JSON.stringify({cmd:'catalog'})).find(a=>a.id==='notes');
let timers200=0;const interval=globalThis.setInterval;
globalThis.setInterval=(fn,ms,...args)=>{if(ms===200)timers200++;return interval(fn,ms,...args)};
const app=nativeApp({...manifest,process:'session'});
let events=0;const onNotes=globalThis.__lordNotesUpdate;
globalThis.__lordNotesUpdate=()=>{events++;return onNotes();};
let handle=0;const mount=lord.nativeViews.mount;
lord.nativeViews.mount=(node,id,...rest)=>{const h=mount(node,id,...rest);if(id==='notes'&&!handle)handle=h;return h;};
configureWindows({apps:[app],workArea:{x:0,y:0,w:@WIDTH@,h:700}});
const id=wm.open('notes'),theme=makeTheme({mode:'@MODE@',accent:'azul',effects:false});
render(h(ThemeProvider,{tokens:theme},h(View,{style:{width:@WIDTH@,height:700,backgroundColor:theme.windowBg}},
 h(DesktopWidgets,{layer:'below'}),
 h(AppWindowContext.Provider,{value:{id,args:{},focused:true}},h(View,{style:{width:800,height:600}},h(app.Component))),
 h(DesktopWidgets,{layer:'above'}))));
const action=a=>lord.nativeViews.action(handle,JSON.stringify({action:[a],extra:{}}));
async function run(){
 const mounted=await until(()=>handle&&lord.nativeViews.text(handle)?.includes('Search'));
 const loaded=await until(()=>events>0);await sleep(250);globalThis.setInterval=interval;const startEvents=events;
 action('new');await until(()=>lord.nativeViews.text(handle)?.length>0);
 action('desktop');const appeared=await until(()=>(desktopWidgets.get().note||[]).length===1);
 const changed=events>startEvents;
 await sleep(1200);const list=desktopWidgets.get().note, beforeEdit=events;
 lord.nativeViews.paste(handle,'native content update');
 const edited=await until(()=>lord.nativeViews.text(handle)?.includes('native content update'));
 await sleep(100);const contentLocal=desktopWidgets.get().note===list&&events===beforeEdit;
 action('desktop');const disappeared=await until(()=>(desktopWidgets.get().note||[]).length===0);
 await sleep(1200);const before=events;await sleep(500);const idle=events===before;
 const source=lord.media.screenshot('screenshots'),saved=await media.saveImage(source,@IMAGE@);media.close(source);
 console.log('notes_widgets-observation '+JSON.stringify({mounted,loaded,changed,appeared,edited,contentLocal,disappeared,idle,noTimer:timers200===0,saved:!!saved?.ok}));
}
setTimeout(()=>run().catch(e=>console.error('notes_widgets driver: '+(e.stack||e))),20);
"#;

#[test]
#[ignore = "requires built desktop and bundles; real compositor integration"]
fn notes_widgets_follow_native_wake_without_a_polling_interval() {
    let repo = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .nth(2)
        .unwrap();
    let report = ui::run_ui(repo, "notes_widgets", DRIVER, "light", 1000, "notes.png");
    for flag in [
        "mounted",
        "loaded",
        "changed",
        "appeared",
        "edited",
        "contentLocal",
        "disappeared",
        "idle",
        "noTimer",
        "saved",
    ] {
        assert_eq!(report[flag], true, "{flag}: {report}");
    }
}
