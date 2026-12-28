//! The session selects Dock preview windows while old hosts retain their adapter.
#![cfg(target_os = "linux")]
#[path = "support/ui.rs"]
mod ui;

#[test]
#[ignore = "requires built axia-server/axia-media and npm ci"]
fn session_selection_matches_the_previous_adapter() {
    let repo=std::path::Path::new(env!("CARGO_MANIFEST_DIR")).ancestors().nth(2).unwrap();
    for mode in ["light","dark"] {
        for variant in ["native","old"] {
            let report=ui::run_ui(repo,"dock_preview_selection",&DRIVER.replace("@VARIANT@",variant),mode,1000,"dock-preview-selection.png");
            for flag in ["opened","selected","afterClose","correctPath","saved"] {
                assert_eq!(report[flag],true,"{mode}/{variant}/{flag}: {report}");
            }
        }
    }
}

const DRIVER:&str=r#"
import {createElement as h} from 'react';
import {render,View} from '@lordos/runtime';
import {configureWindows,wm} from '@ROOT@/sdk/windows.js';
import {useDockPreviews} from '@ROOT@/sdk/dockpreviews.jsx';
import {settings} from '@ROOT@/sdk/settings.js';
import {enableShellLayers} from '@ROOT@/sdk/layers.js';
import {makeTheme} from '@ROOT@/themes/default/tokens.js';
import {media} from '@ROOT@/sdk/media.js';
const sleep=ms=>new Promise(resolve=>setTimeout(resolve,ms));
async function until(fn){for(let i=0;i<150&&!fn();i++)await sleep(20);return!!fn();}
const capability=typeof lord.windowList.dockPreviewSelection==='function';
if('@VARIANT@'==='old')lord.windowList.dockPreviewSelection=undefined;
let calls=0,last=[],nativeResults=[];const call=lord.windowList.call,preview=lord.wm.preview;
lord.windowList.call=(op,...args)=>{const result=call.call(lord.windowList,op,...args);if(op==='dockPreviewWindows'){calls++;nativeResults.push(JSON.parse(result));}return result;};
lord.wm.preview=(input)=>{const data=JSON.parse(input);if(data.windows)last=data.windows.map(w=>w.id);return preview(input);};
const Body=()=>null;
configureWindows({apps:[{id:'notes',name:'Notes',Component:Body},{id:'files',name:'Files',Component:Body}],workArea:{x:0,y:28,w:1000,h:672}});
settings.set({language:'en',nativeAppearance:'axia',effects:false,reduceMotion:true,mode:'@MODE@'});
const first=wm.open('notes',{new:true}),second=wm.open('notes',{new:true}),pip=wm.open('notes',{new:true}),other=wm.open('files',{new:true});
wm.setPip(pip,{x:30,y:40,w:200,h:120});
const theme=makeTheme({mode:'@MODE@',accent:'azul',effects:false});let open=false;
function App(){const p=useDockPreviews({hit:{id:'app:notes'},anchor:{x:500,y:620},area:{x:0,y:0,w:1000,h:700},position:'bottom',disabled:false,theme});open=p.open;
 return h(View,{style:{width:1000,height:700,backgroundColor:theme.windowBg}},p.panel);}
enableShellLayers();render(h(App));
async function run(){
 const opened=await until(()=>open),selected=last.length===2&&last[0]===second&&last[1]===first;
 wm.close(second);const afterClose=await until(()=>last.length===1&&last[0]===first);
 const correctPath=capability&&('@VARIANT@'==='native'?nativeResults.some(ids=>Array.isArray(ids)&&ids.length===2&&ids[0]===second&&ids[1]===first)
  &&nativeResults.some(ids=>Array.isArray(ids)&&ids.length===1&&ids[0]===first):calls===0);
 const image=lord.media.screenshot('screenshots'),saved=await media.saveImage(image,@IMAGE@);media.close(image);
 console.log('dock_preview_selection-observation '+JSON.stringify({opened,selected,afterClose,correctPath,saved:!!saved?.ok,last,calls,other}));
}
setTimeout(()=>run().catch(error=>console.error('dock preview selection: '+(error.stack||error))),200);
"#;
