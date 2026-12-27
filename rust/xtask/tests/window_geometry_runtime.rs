//! Geometry of session-owned frames and the older React frame path.
#![cfg(target_os = "linux")]
#[path = "support/ui.rs"]
mod ui;

#[test]
#[ignore = "requires built axia-server/axia-media and npm ci"]
fn geometry_follows_window_work_area_and_ownership_changes() {
    let repo=std::path::Path::new(env!("CARGO_MANIFEST_DIR")).ancestors().nth(2).unwrap();
    for mode in ["light","dark"] {
        let mut shots=Vec::new();
        for variant in ["native","legacy","custom"] {
            let mut image=None;
            let report=ui::run_ui_with_capture(repo,"window_geometry",&DRIVER.replace("@VARIANT@",variant),mode,1000,"window-geometry.png",|path| {
                image=Some(image::open(path).unwrap().into_rgba8());
            });
            for flag in ["capability","drawn","initial","moved","maximized","workArea","restored","overview","overviewClosed","handoff","invalidFallback","correctPath","saved"] {
                assert_eq!(report[flag],true,"{mode}/{variant}/{flag}: {report}");
            }
            if variant!="custom" {shots.push(image.unwrap());}
        }
        assert_eq!(shots[0],shots[1],"{mode}: native and legacy frames must look identical");
    }
}

const DRIVER:&str=r#"
import {createElement as h} from 'react';
import {render,View,Text} from '@lordos/runtime';
import {Window} from '@ROOT@/themes/default/components/Window.jsx';
import {WindowShell} from '@ROOT@/sdk/windowshell.jsx';
import {configureWindows,wm,useWindows,getApp,nativeFrameGeometry} from '@ROOT@/sdk/windows.js';
import {overview} from '@ROOT@/sdk/overview.jsx';
import {settings,useSettings} from '@ROOT@/sdk/settings.js';
import {ThemeProvider} from '@ROOT@/sdk/theme.js';
import {makeTheme} from '@ROOT@/themes/default/tokens.js';
import {media} from '@ROOT@/sdk/media.js';
const sleep=ms=>new Promise(resolve=>setTimeout(resolve,ms));
async function until(fn){for(let i=0;i<150&&!fn();i++)await sleep(20);return!!fn();}
const capability=typeof lord.windowList.frameGeometry==='function';
if('@VARIANT@'==='legacy')lord.windowList.frameGeometry=()=>false;
const writes=[],setStyle=lord.setStyle.bind(lord);
lord.setStyle=(node,key,value)=>{if(['left','top','width','height'].includes(key))writes.push({node,key,value});return setStyle(node,key,value);};
const Body=()=>h(View,{style:{flex:1,backgroundColor:'#f02030'}},h(Text,null,'Geometry probe'));
const apps=[{id:'probe',name:'Probe',Component:Body,minSize:[180,120]}];
function configure(area,nativeSnap=true){configureWindows({apps,workArea:area,chrome:{w:2,h:43},snap:true,nativeSnap});}
configure({x:10,y:28,w:980,h:650});
settings.set({language:'en',nativeAppearance:'axia',effects:false,titleBarNativeView:false,reduceMotion:true,mode:'@MODE@'});
const theme=makeTheme({mode:'@MODE@',accent:'azul',effects:false});
const id=wm.open('probe',{new:true,frame:{x:100,y:100,w:300,h:220}});
function App(){useSettings();const{mounted,focused}=useWindows();return h(ThemeProvider,{tokens:theme},h(View,{style:{width:1000,height:700,backgroundColor:theme.windowBg}},
 mounted.map(win=>'@VARIANT@'==='custom'
  ?h(WindowShell,{key:win.id,win,frame:{own:false,transparent:false},style:{left:6}},h(Body))
  :h(Window,{key:win.id,win,app:getApp(win.id),t:theme,focused:win.id===focused}))));}
render(h(App));
const hit=(x,y)=>lord.nativeViews.hitTest(x,y);
async function run(){
 const drawn=await until(()=>wm.previewNode(id));await sleep(300);
 const outer=wm.previewNode(id),background=hit(20,500);
 const inside=(x,y)=>{const target=hit(x,y);return !!target&&target!==background;};
 const initial=inside(150,200)&&!inside(450,350);
 wm.setFrame(id,{x:400,y:150,w:360,h:260});
 const moved=await until(()=>inside(500,300)&&!inside(150,200));
 wm.toggleMaximize(id);const maximized=await until(()=>!!wm.get(id)?.maximized&&inside(20,50));
 configure({x:80,y:60,w:840,h:580});
 if('@VARIANT@'!=='native')wm.setTitle(id,'Updated area');
 const workArea=await until(()=>!inside(20,50)&&inside(100,100));
 if('@VARIANT@'==='native')wm.setTitle(id,'Updated area');
 wm.toggleMaximize(id);const restored=await until(()=>!wm.get(id)?.maximized&&inside(500,300)&&!inside(100,100));
 overview.set({places:new Map([[id,{x:100,y:100,w:180,h:130,scale:0.5}]])});
 const overviewOk=await until(()=>!inside(500,300)&&inside(150,160));
 overview.set(null);const overviewClosed=await until(()=>inside(500,300)&&!inside(150,160));
 const nativeWrites=writes.filter(w=>w.node===outer).length;
 configure({x:80,y:60,w:840,h:580},false);await sleep(200);
 wm.setFrame(id,{x:500,y:200,w:300,h:230});
 const switchedOff=await until(()=>!nativeFrameGeometry.get()&&inside(650,300)&&!inside(420,200));
 configure({x:80,y:60,w:840,h:580},true);await sleep(200);
 const switchedOn=('@VARIANT@'!=='legacy'?nativeFrameGeometry.get():!nativeFrameGeometry.get())&&inside(650,300)&&!inside(420,200);
 const handoff=switchedOff&&switchedOn;
 configure({x:80,y:null,w:840,h:580},true);await sleep(200);
 const invalidDisabled=!nativeFrameGeometry.get()&&inside(650,300);
 configure({x:80,y:60,w:840,h:580},true);await sleep(200);
 const invalidFallback=invalidDisabled&&('@VARIANT@'!=='legacy'?nativeFrameGeometry.get():!nativeFrameGeometry.get())&&inside(650,300);
 const correctPath='@VARIANT@'==='native'?nativeWrites===0:nativeWrites>0;
 const image=lord.media.screenshot('screenshots'),saved=await media.saveImage(image,@IMAGE@);media.close(image);
 console.log('window_geometry-observation '+JSON.stringify({capability,drawn:!!drawn,initial,moved,maximized,workArea,restored,overview:overviewOk,overviewClosed,handoff,invalidFallback,correctPath,nativeWrites,saved:!!saved?.ok}));
}
setTimeout(()=>run().catch(error=>console.error('window geometry: '+(error.stack||error))),200);
"#;
