//! The Overview passes pointer input through each outer window box, including on old hosts.
#![cfg(target_os = "linux")]
#[path = "support/ui.rs"]
mod ui;

#[test]
#[ignore = "requires built axia-server/axia-media and npm ci"]
fn overview_input_tracks_the_session_without_js_style_writes() {
    let repo=std::path::Path::new(env!("CARGO_MANIFEST_DIR")).ancestors().nth(2).unwrap();
    for variant in ["native","legacy"] {
        let report=ui::run_ui(repo,"window_overview_input",&DRIVER.replace("@VARIANT@",variant),"dark",1000,"overview-input.png");
        for flag in ["capability","drawn","opened","passedThrough","childInteractive","closed","restored","correctPath","saved"] {
            assert_eq!(report[flag],true,"{variant}/{flag}: {report}");
        }
    }
}

const DRIVER:&str=r#"
import {createElement as h} from 'react';
import {render,View} from '@lordos/runtime';
import {Window} from '@ROOT@/themes/default/components/Window.jsx';
import {configureWindows,wm,useWindows,getApp} from '@ROOT@/sdk/windows.js';
import {overview} from '@ROOT@/sdk/overview.jsx';
import {settings,useSettings} from '@ROOT@/sdk/settings.js';
import {ThemeProvider} from '@ROOT@/sdk/theme.js';
import {makeTheme} from '@ROOT@/themes/default/tokens.js';
import {media} from '@ROOT@/sdk/media.js';
const sleep=ms=>new Promise(resolve=>setTimeout(resolve,ms));
async function until(fn){for(let i=0;i<150&&!fn();i++)await sleep(20);return!!fn();}
const capability=!!lord.windowList.frameOverviewInput?.();
if('@VARIANT@'==='legacy')lord.windowList.frameOverviewInput=()=>false;
const writes=[],setStyle=lord.setStyle.bind(lord);
lord.setStyle=(node,key,value)=>{if(key==='pointerEvents')writes.push({node,value});return setStyle(node,key,value);};
const Body=()=>h(View,{style:{flex:1,backgroundColor:'#f02030'}});
configureWindows({apps:[{id:'probe',name:'Probe',Component:Body}],workArea:{x:10,y:28,w:980,h:650},chrome:{w:2,h:43}});
settings.set({language:'en',nativeAppearance:'axia',effects:false,titleBarNativeView:false,reduceMotion:true,mode:'dark'});
const theme=makeTheme({mode:'dark',accent:'azul',effects:false});
const id=wm.open('probe',{new:true,frame:{x:300,y:200,w:400,h:260}});
function App(){useSettings();const{mounted,focused}=useWindows();return h(ThemeProvider,{tokens:theme},h(View,{style:{width:1000,height:700,backgroundColor:theme.windowBg}},
 mounted.map(win=>h(Window,{key:win.id,win,app:getApp(win.id),t:theme,focused:win.id===focused}))));}
render(h(App));
async function run(){
 const drawn=await until(()=>wm.previewNode(id));await sleep(300);
 const outer=wm.previewNode(id),before=lord.nativeViews.hitTest(350,300),background=lord.nativeViews.hitTest(50,300);
 overview.set({places:new Map([[id,{x:600,y:100,w:200,h:130,scale:0.5}]])});
 const opened=await until(()=>lord.nativeViews.hitTest(350,300)===background);await sleep(200);
 const passedThrough=!!before&&!!background&&before!==background&&lord.nativeViews.hitTest(350,300)===background;
 const child=lord.nativeViews.hitTest(650,145),childInteractive=!!child&&child!==background&&child!==outer;
 overview.set(null);const restored=await until(()=>lord.nativeViews.hitTest(350,300)===before);
 const closed=!overview.get();const count=writes.filter(write=>write.node===outer).length;
 const correctPath='@VARIANT@'==='native'?count===0:count>0;
 const image=lord.media.screenshot('screenshots'),saved=await media.saveImage(image,@IMAGE@);media.close(image);
 console.log('window_overview_input-observation '+JSON.stringify({capability,drawn:!!drawn,opened,passedThrough,childInteractive,closed,restored,correctPath,count,saved:!!saved?.ok,debug:{before,background,outer,child}}));
}
setTimeout(()=>run().catch(error=>console.error('overview input: '+(error.stack||error))),200);
"#;
