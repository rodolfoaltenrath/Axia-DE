//! Native grip keeps its limits in the session until focus has been published.
#![cfg(target_os = "linux")]
#[path = "support/ui.rs"]
mod ui;

#[test]
#[ignore = "requires built axia-server/axia-media and npm ci"]
fn atomic_resize_preserves_linked_windows_and_revalidates_focus() {
    let repo=std::path::Path::new(env!("CARGO_MANIFEST_DIR")).ancestors().nth(2).unwrap();
    for mode in ["light","dark"] {
        let report=ui::run_ui(repo,"window_resize_atomic",DRIVER,mode,1000,"resize-atomic.png");
        for flag in ["drawn","snapped","capability","noButton","compact","nativePath","completed",
            "nativeEndClears","reentrantFacts","reentrantWindows","saved"] {
            assert_eq!(report[flag],true,"{mode}/{flag}: {report}");
        }
    }
}

const DRIVER:&str=r#"
import {createElement as h} from 'react';
import {render,View} from '@lordos/runtime';
import {Window} from '@ROOT@/themes/default/components/Window.jsx';
import {configureWindows,wm,useWindows,getApp,windowViews} from '@ROOT@/sdk/windows.js';
import {settings,useSettings} from '@ROOT@/sdk/settings.js';
import {ThemeProvider} from '@ROOT@/sdk/theme.js';
import {makeTheme} from '@ROOT@/themes/default/tokens.js';
import {media} from '@ROOT@/sdk/media.js';
const sleep=ms=>new Promise(resolve=>setTimeout(resolve,ms));
async function until(fn){for(let i=0;i<150&&!fn();i++)await sleep(20);return!!fn();}
const Body=()=>null;
function configure(a,b){configureWindows({apps:[{id:'one',name:'One',Component:Body,minSize:a},{id:'two',name:'Two',Component:Body,minSize:b}],
 workArea:{x:10,y:28,w:980,h:650},chrome:{w:2,h:43},snap:true,nativeSnap:true});}
configure([180,120],[250,160]);
settings.set({language:'en',nativeAppearance:'axia',effects:false,reduceMotion:true,mode:'@MODE@'});
const theme=makeTheme({mode:'@MODE@',accent:'azul',effects:false});
const one=wm.open('one',{new:true,frame:{x:100,y:80,w:300,h:260}}),two=wm.open('two',{new:true,frame:{x:600,y:80,w:300,h:260}});
const start=lord.windowList.startFrameResize?.bind(lord.windowList),capability=typeof start==='function';
const fallback=wm.beginResize;let fallbackCalls=0,grabs=[];wm.beginResize=(id,edges)=>{fallbackCalls++;return fallback(id,edges);};
lord.wm.grab=(node,edges,opts)=>{grabs.push({node,edges,opts});return false;};
const services=lord.nativeApps.takeServices.bind(lord.nativeApps);let compact=true,seen=0;
lord.nativeApps.takeServices=()=>{const list=services();for(const e of list||[])if(e.kind==='shellResize'){seen++;compact&&=e.atomic===true&&!('plan'in e);}return list;};
let mode='real',calls=0,firstResult=null,stamps=[];
lord.windowList.startFrameResize=(id,edges,json)=>{calls++;const stamp=JSON.parse(json);stamps.push(stamp);
 if(mode==='real'){const result=start(id,edges,json);if(firstResult===null)firstResult=result;return result;}
 const linked=stamp.bindings.find(binding=>binding.id===two);
 return {node:stamp.node,frame:stamp.frame,links:linked?[{id:two,node:linked.node}]:[]};};
function App(){useSettings();const{mounted,focused}=useWindows();return h(ThemeProvider,{tokens:theme},
 h(View,{style:{width:1000,height:700,backgroundColor:theme.windowBg}},mounted.map(win=>h(Window,{key:win.id,win,app:getApp(win.id),t:theme,focused:win.id===focused}))));}
render(h(App));
const press=(x,y)=>{const node=lord.nativeViews.hitTest(x,y);for(const type of ['down','up']){const target=lord.nativeViews.pointer(type,node,x,y,0);__lordEvent(type,target,x,y,0);globalThis.__lordNativeView();}};
async function run(){
 const drawn=await until(()=>wm.previewNode(one)&&wm.previewNode(two));
 wm.snap(one,'left');wm.snap(two,'right');wm.focus(one);
 const snapped=await until(()=>wm.get(one)?.snapped==='left'&&wm.get(two)?.snapped==='right');await sleep(250);
 let f=wm.frame(wm.get(one));press(f.x+f.w-1,f.y+100);
 const noButton=firstResult===false&&fallbackCalls===0;
 mode='fake';const beforeCalls=calls;press(f.x+f.w-1,f.y+100);
 const nativePath=calls===beforeCalls+1&&fallbackCalls===0&&stamps.at(-1).bindings.some(binding=>binding.id===two);
 const other=wm.frame(wm.get(two));
 globalThis.__lordWm('end',{node:wm.previewNode(one),dx:0,dy:0,dw:20,dh:0,links:[{node:wm.previewNode(two),dx:20,dy:0,dw:-20,dh:0}]});
 const completed=await until(()=>wm.get(one)?.w===f.w+20&&wm.get(two)?.x===other.x+20&&wm.get(two)?.w===other.w-20);
 f=wm.frame(wm.get(one));press(f.x-3,f.y+100);globalThis.__lordWm('nativeEnd',{node:wm.previewNode(one)});
 globalThis.__lordWm('end',{node:wm.previewNode(one),dx:0,dy:0,dw:30,dh:0,links:[]});
 const nativeEndClears=wm.get(one)?.w===f.w;
 mode='real';wm.focus(two);await sleep(80);
 let ranFacts=false;const stopFacts=windowViews.subscribe(()=>{if(!ranFacts&&wm.focused()===one){ranFacts=true;configure([320,180],[280,170]);}});
 let prior=fallbackCalls;press(f.x-3,f.y+100);stopFacts();
 const reentrantFacts=ranFacts&&fallbackCalls===prior+1&&grabs.at(-1)?.opts?.minW===320;
 wm.focus(two);await sleep(80);
 let ranWindows=false;const stopWindows=windowViews.subscribe(()=>{if(!ranWindows&&wm.focused()===one){ranWindows=true;wm.minimize(two);}});
 prior=fallbackCalls;press(f.x-3,f.y+100);stopWindows();
 const reentrantWindows=ranWindows&&fallbackCalls===prior+1&&!grabs.at(-1)?.opts?.links?.length;
 const image=lord.media.screenshot('screenshots'),saved=await media.saveImage(image,@IMAGE@);media.close(image);
 console.log('window_resize_atomic-observation '+JSON.stringify({drawn:!!drawn,snapped,capability,noButton,compact:compact&&seen>=5,
 nativePath,completed,nativeEndClears,reentrantFacts,reentrantWindows,saved:!!saved?.ok,debug:{calls,seen,fallbackCalls,firstResult,ranFacts,ranWindows}}));
}
setTimeout(()=>run().catch(error=>console.error('atomic resize: '+(error.stack||error))),200);
"#;
