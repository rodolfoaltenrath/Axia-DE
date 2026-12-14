//! The emoji picker (❖.) and the clipboard history (❖V) type into the text of a native app, which
//! loses the keyboard to them.
#![cfg(target_os = "linux")]
#[path = "support/ui.rs"]
mod ui;

#[test]
#[ignore = "requires built desktop and npm ci; shell overlays over a native app"]
fn shell_overlays_type_into_a_native_field_and_give_it_back() {
    let repo = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).ancestors().nth(2).unwrap();
    for mode in ["light", "dark"] {
        let report = ui::run_ui(repo, "overlay_text", DRIVER, mode, 1000, "overlays.png");
        for flag in ["typed", "opened", "inserted", "closed", "returned", "copiedNothing", "remembered", "pasted", "saved"] {
            assert_eq!(report[flag], true, "{mode}/{flag}: {report}");
        }
    }
}

const DRIVER: &str = r#"
import {createElement as h} from 'react';
import {render,View} from '@lordos/runtime';
import {nativeApp} from '@ROOT@/sdk/nativeapps.js';
import {configureWindows,wm} from '@ROOT@/sdk/windows.js';
import {AppWindowContext} from '@ROOT@/sdk/components.jsx';
import {ThemeProvider} from '@ROOT@/sdk/theme.js';
import {makeTheme} from '@ROOT@/themes/default/tokens.js';
import {enableShellLayers} from '@ROOT@/sdk/layers.js';
import {emoji} from '@ROOT@/sdk/emoji.jsx';
import {settings} from '@ROOT@/sdk/settings.js';
import {clipboard,clipboardHistory,clipboardPanel,ClipboardPanel,toggleClipboardPanel} from '@ROOT@/sdk/clipboard.js';
import {media} from '@ROOT@/sdk/media.js';
const sleep=ms=>new Promise(resolve=>setTimeout(resolve,ms));
async function until(fn){for(let i=0;i<150&&!fn();i++)await sleep(20);return!!fn();}
let handle=0;const copied=[];
const mount=lord.nativeViews.mount,set=lord.clipboard.set;
lord.nativeViews.mount=(node,id,raw,...source)=>{const view=mount(node,id,raw,...source);if(id==='characters'&&!JSON.parse(raw).icon)handle=view;return view;};
lord.clipboard.set=value=>{copied.push(value);return set(value);};
const app=nativeApp(lord.nativeApps.request(JSON.stringify({cmd:'catalog'})).find(a=>a.id==='characters'));
configureWindows({apps:[app],workArea:{x:0,y:0,w:1000,h:700}});
settings.set({language:'en',mode:'@MODE@',effects:false,emojiRecent:[]});
const theme=makeTheme({mode:'@MODE@',accent:'azul',effects:false});
const id=wm.open('characters');
enableShellLayers();
render(h(ThemeProvider,{tokens:theme},h(View,{style:{width:1000,height:700,backgroundColor:theme.windowBg}},
 h(AppWindowContext.Provider,{value:{id,args:{},focused:true}},h(View,{style:{width:900,height:600}},h(app.Component))),h(ClipboardPanel))));
// a field is found by its value, or by its placeholder while it is empty
const field=value=>handle?lord.nativeViews.findText(handle,value):0;
const key=(name,chr='')=>{__lordKey(0,1,name,chr,name,0);__lordKey(0,0,name,'',name,0);globalThis.__lordNativeView();};
const type=async text=>{for(const chr of text){key(chr,chr);await sleep(30);}};
// the picker is a scene view of the session: what it shows is asked to the host
const picker=()=>lord.nativeApps.request(JSON.stringify({cmd:'controlCenter',action:'status'})).handle;
const drive=fn=>until(()=>{globalThis.__lordNativeView?.();return fn();});
async function run(){
 await until(()=>!!field('Search emoji'));await sleep(150);
 const [x,y,w,height]=lord.getLayout(field('Search emoji'));
 for(const kind of ['down','up']){const px=x+w/2,py=y+height/2,target=lord.nativeViews.pointer(kind,lord.nativeViews.hitTest(px,py),px,py,0);__lordEvent(kind,target,px,py,0);globalThis.__lordNativeView();}
 await sleep(100);await type('zz');const typed=await until(()=>!!field('zz'));
 emoji.open();const opened=await drive(()=>picker()>0);await sleep(300);
 await type('pizza');await sleep(200);
 const image=lord.media.screenshot('screenshots'),saved=await media.saveImage(image,@IMAGE@);media.close(image);
 key('Enter');
 const inserted=await until(()=>!!field('zz🍕'));const closed=await drive(()=>picker()===0);
 // opened again and given up: typing goes on in the same field
 await sleep(150);emoji.open();await sleep(200);key('Escape');await sleep(250);await type('q');
 const returned=await until(()=>!!field('zz🍕q'));
 const copiedNothing=copied.length===0;
 // the clipboard history pastes there too
 clipboard.set('colado');clipboard.remember('colado');
 const remembered=await until(()=>clipboardHistory.get()[0]?.text==='colado');
 toggleClipboardPanel('quick');await sleep(400);key('Enter');
 // (only the pasted text is checked here, whatever the picker above managed to type)
 const pasted=await until(()=>(lord.nativeViews.text(handle)||'').includes('colado'))&&!clipboardPanel.get();
 console.log('overlay_text-observation '+JSON.stringify({typed,opened,inserted,closed,returned,copiedNothing,remembered,pasted,copied,saved:!!saved?.ok}));
}
setTimeout(()=>run().catch(error=>console.error('overlay_text driver: '+(error.stack||error))),200);
"#;
