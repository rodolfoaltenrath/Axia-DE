//! Compare Rust-prepared title-bar move limits with the compatibility adapter.
#![cfg(target_os = "linux")]
#[path = "support/ui.rs"]
mod ui;

#[test]
#[ignore = "requires built axia-server/axia-media and npm ci"]
fn native_move_plans_preserve_snapping_detach_and_fallbacks() {
    let repo=std::path::Path::new(env!("CARGO_MANIFEST_DIR")).ancestors().nth(2).unwrap();
    for mode in ["light","dark"] {
        let mut results=Vec::new();
        for variant in ["native","nativeStart","legacy"] {
            let report=ui::run_ui(repo,"window_move_plan",&DRIVER.replace("@VARIANT@",variant),mode,1000,"move-plan.png");
            for flag in ["capability","startCapability","rejectedWithoutButton","drawn","snapped","assistBridge","maximized","restored","path","nativeUsed","snapDisabled","malformedFallback","staleFallback","revisionFallback","nativeEndClears","completed","saved"] {
                assert_eq!(report[flag],true,"{mode}/{variant}/{flag}: {report}");
            }
            results.push(report["plans"].clone());
        }
        assert_eq!(results[0],results[1],"{mode}: native controller options differ");
        assert_eq!(results[0],results[2],"{mode}: native and compatibility move options differ");
    }
}

const DRIVER:&str=r#"
import {createElement as h} from 'react';
import {render,View,screen} from '@lordos/runtime';
import {Window} from '@ROOT@/themes/default/components/Window.jsx';
import {configureWindows,wm,useWindows,getApp,setSnapAssistHook} from '@ROOT@/sdk/windows.js';
import {settings,useSettings} from '@ROOT@/sdk/settings.js';
import {ThemeProvider} from '@ROOT@/sdk/theme.js';
import {makeTheme} from '@ROOT@/themes/default/tokens.js';
import {media} from '@ROOT@/sdk/media.js';
const sleep=ms=>new Promise(resolve=>setTimeout(resolve,ms));
async function until(fn){for(let i=0;i<150&&!fn();i++)await sleep(20);return!!fn();}
const capability=typeof lord.windowList.frameMovePlan==='function',source=lord.windowList.frameMovePlan?.bind(lord.windowList);
const startCapability=typeof lord.windowList.beginFrameMove==='function',startSource=lord.windowList.beginFrameMove?.bind(lord.windowList);
lord.windowList.startFrameMove=undefined;
let nativeCalls=0,emptyPlans=0,poison=false,revise=false,marker=false,lastPlan=null;
if('@VARIANT@'==='legacy')lord.windowList.frameMovePlan=undefined;
else lord.windowList.frameMovePlan=(...args)=>{nativeCalls++;const plan=source(...args);lastPlan=plan;if(!plan)emptyPlans++;if(plan&&poison)return {...plan,node:-1};
 if(plan&&revise){wm.setTitle(args[0],'During plan');return {...plan,opts:{...plan.opts,minW:777}};}
 if(plan&&marker)return {...plan,opts:{...plan.opts,minW:321}};return plan;};
const Body=()=>null;
const configure=minSize=>configureWindows({apps:[{id:'probe',name:'Probe',Component:Body,minSize}],workArea:{x:10,y:28,w:980,h:650},chrome:{w:2,h:43},snap:true,nativeSnap:true});
configure([180,120]);
settings.set({language:'en',nativeAppearance:'axia',effects:false,titleBarNativeView:false,reduceMotion:true,mode:'@MODE@'});
const theme=makeTheme({mode:'@MODE@',accent:'azul',effects:false});
const id=wm.open('probe',{new:true,frame:{x:100,y:80,w:300,h:260}}),raw=[];
let accept=false;
lord.wm.grab=(node,edges,opts)=>{raw.push(JSON.parse(JSON.stringify({node:node===wm.previewNode(id),edges,opts})));return accept;};
if('@VARIANT@'!=='nativeStart')lord.windowList.beginFrameMove=undefined;
else lord.windowList.beginFrameMove=()=>{raw.push(JSON.parse(JSON.stringify({node:lastPlan.node===wm.previewNode(id),edges:0,opts:lastPlan.opts})));return accept;};
function App(){useSettings();const{mounted,focused}=useWindows();return h(ThemeProvider,{tokens:theme},h(View,{style:{width:1000,height:700,backgroundColor:theme.windowBg}},
 mounted.map(win=>h(Window,{key:win.id,win,app:getApp(win.id),t:theme,focused:win.id===focused}))));}
render(h(App));
async function run(){
 const drawn=await until(()=>wm.previewNode(id));await sleep(250);
 const fresh=source(id,true),rejectedWithoutButton=!!fresh&&!startSource(id)&&!startSource(id);
 wm.beginMove(id);
 wm.snap(id,'left');const snapped=await until(()=>wm.get(id)?.snapped==='left');await sleep(100);wm.beginMove(id);
 const offers=[];setSnapAssistHook(value=>offers.push(value));
 const services=lord.nativeApps.takeServices.bind(lord.nativeApps);let injected=true;
 lord.nativeApps.takeServices=()=>{if(injected){injected=false;return [{kind:'windowMoveAssist',id,zone:'left',display:0},{kind:'windowMoveAssist',id,zone:'right',display:0}];}return services();};
 globalThis.__lordNativeView();lord.nativeApps.takeServices=services;setSnapAssistHook(null);
 const assistBridge=offers.length===1&&offers[0].id===id&&offers[0].zone==='left'&&offers[0].display===screen.displays[0];
 wm.toggleMaximize(id);const maximized=await until(()=>wm.get(id)?.maximized);await sleep(100);wm.beginMove(id);
 wm.toggleMaximize(id);const restored=await until(()=>!wm.get(id)?.maximized);await sleep(100);
 const savedSnap=lord.snap;lord.snap=null;wm.beginMove(id);lord.snap=savedSnap;
 const snapDisabled=!raw[3]?.opts?.snap;
 configure(['400',200]);await sleep(100);
 const beforeEmpty=emptyPlans;wm.beginMove(id);const malformedFallback='@VARIANT@'==='legacy'||emptyPlans===beforeEmpty+1;
 configure([180,120]);await sleep(100);
 poison=true;const before=raw.length;wm.beginMove(id);poison=false;
 const staleFallback=raw.length===before+1&&raw[before].node;
 const revisionAt=raw.length;revise=true;if('@VARIANT@'==='legacy')wm.setTitle(id,'During plan');wm.beginMove(id);revise=false;
 const revisionFallback=raw[revisionAt]?.opts?.minW===180;
 const plans=raw.slice(0,7),path='@VARIANT@'!=='legacy'?nativeCalls>=7:nativeCalls===0;
 const markerAt=raw.length;marker=true;wm.beginMove(id);marker=false;
 const nativeUsed=raw[markerAt]?.opts?.minW===('@VARIANT@'==='native'?321:180);
 const initial=wm.frame(wm.get(id));accept=true;wm.beginMove(id);
 globalThis.__lordWm('nativeEnd',{node:wm.previewNode(id)});
 globalThis.__lordWm('end',{node:wm.previewNode(id),dx:90,dy:80,dw:0,dh:0,links:[]});
 const nativeEndClears=wm.get(id)?.x===initial.x&&wm.get(id)?.y===initial.y;
 wm.beginMove(id);
 globalThis.__lordWm('end',{node:wm.previewNode(id),dx:30,dy:20,dw:0,dh:0,links:[]});
 const completed=await until(()=>wm.get(id)?.x===initial.x+30&&wm.get(id)?.y===initial.y+20);
 const image=lord.media.screenshot('screenshots'),saved=await media.saveImage(image,@IMAGE@);media.close(image);
 console.log('window_move_plan-observation '+JSON.stringify({capability,startCapability,rejectedWithoutButton,drawn:!!drawn,snapped,assistBridge,maximized,restored,path,nativeUsed,snapDisabled,malformedFallback,staleFallback,revisionFallback,nativeEndClears,completed,plans,nativeCalls,emptyPlans,saved:!!saved?.ok}));
}
setTimeout(()=>run().catch(error=>console.error('move plan: '+(error.stack||error))),200);
"#;
