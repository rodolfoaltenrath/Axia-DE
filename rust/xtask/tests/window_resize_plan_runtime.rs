//! A real grip prepares resize limits from the session, compared with the old adapter.
#![cfg(target_os = "linux")]
#[path = "support/ui.rs"]
mod ui;

#[test]
#[ignore = "requires built axia-server/axia-media and npm ci"]
fn native_resize_plans_match_the_compatibility_adapter() {
    let repo=std::path::Path::new(env!("CARGO_MANIFEST_DIR")).ancestors().nth(2).unwrap();
    for mode in ["light","dark"] {
        let mut captures=Vec::new();
        for variant in ["native","compat","legacy"] {
            let report=ui::run_ui(repo,"window_resize_plan",&DRIVER.replace("@VARIANT@",variant),mode,1000,"resize-plan.png");
            for flag in ["drawn","snapped","correctPath","updated","completed","nativeEndClears","staleFallback","reentrantFacts","reentrantWindows","nativeStarts","saved"] {
                assert_eq!(report[flag],true,"{mode}/{variant}/{flag}: {report}");
            }
            captures.push(report["plans"].clone());
        }
        assert_eq!(captures[0],captures[1],"{mode}: native and previous host limits and linked windows differ");
        assert_eq!(captures[0],captures[2],"{mode}: native and compatibility limits and linked windows differ");
    }
}

const DRIVER:&str=r#"
import {createElement as h} from 'react';
import {render,View} from '@lordos/runtime';
import {Window} from '@ROOT@/themes/default/components/Window.jsx';
import {configureWindows,wm,useWindows,getApp,beginNativeResize,windowViews} from '@ROOT@/sdk/windows.js';
import {settings,useSettings} from '@ROOT@/sdk/settings.js';
import {ThemeProvider} from '@ROOT@/sdk/theme.js';
import {makeTheme} from '@ROOT@/themes/default/tokens.js';
import {media} from '@ROOT@/sdk/media.js';
const sleep=ms=>new Promise(resolve=>setTimeout(resolve,ms));
async function until(fn){for(let i=0;i<150&&!fn();i++)await sleep(20);return!!fn();}
const Body=()=>null;
lord.windowList.startFrameResize=undefined;
function configure(first,second){configureWindows({apps:[{id:'one',name:'One',Component:Body,minSize:first},
 {id:'two',name:'Two',Component:Body,minSize:second}],workArea:{x:10,y:28,w:980,h:650},chrome:{w:2,h:43},snap:true,nativeSnap:'@VARIANT@'!=='legacy'});}
configure([180,120],[250,160]);
settings.set({language:'en',nativeAppearance:'axia',effects:false,titleBarNativeView:false,reduceMotion:true,mode:'@MODE@'});
const theme=makeTheme({mode:'@MODE@',accent:'azul',effects:false});
const one=wm.open('one',{new:true,frame:{x:100,y:80,w:300,h:260}}),two=wm.open('two',{new:true,frame:{x:600,y:80,w:300,h:260}});
const raw=[],fallback=wm.beginResize;
let fallbackCalls=0,acceptGrab=false;wm.beginResize=(id,edges)=>{fallbackCalls++;return fallback(id,edges);};
lord.wm.grab=(node,edges,opts)=>{raw.push(JSON.parse(JSON.stringify({node,edges,opts})));return acceptGrab;};
const nativeBegin=lord.windowList.beginFrameResize?.bind(lord.windowList);
let nativeCalls=0,lastPlan=null;
const takeServices=lord.nativeApps.takeServices.bind(lord.nativeApps);
lord.nativeApps.takeServices=()=>{const list=takeServices();for(const effect of list||[])if(effect.kind==='shellResize')lastPlan=effect.plan;return list;};
if('@VARIANT@'==='compat')lord.windowList.beginFrameResize=undefined;
else lord.windowList.beginFrameResize=(id,edges)=>{nativeCalls++;return !!lastPlan&&lord.wm.grab(lastPlan.node,edges,lastPlan.opts);};
function App(){useSettings();const{mounted,focused}=useWindows();return h(ThemeProvider,{tokens:theme},h(View,{style:{width:1000,height:700,backgroundColor:theme.windowBg}},
 mounted.map(win=>h(Window,{key:win.id,win,app:getApp(win.id),t:theme,focused:win.id===focused}))));}
render(h(App));
const press=(x,y)=>{const node=lord.nativeViews.hitTest(x,y);for(const type of ['down','up']){const target=lord.nativeViews.pointer(type,node,x,y,0);__lordEvent(type,target,x,y,0);globalThis.__lordNativeView();}};
function normalized(r){return {node:r.node===wm.previewNode(one),edges:r.edges,opts:{...r.opts,
 links:r.opts.links?.map(l=>({...l,node:l.node===wm.previewNode(l.id)}))}};}
async function run(){
 const drawn=await until(()=>wm.previewNode(one)&&wm.previewNode(two));
 wm.snap(one,'left');wm.snap(two,'right');wm.focus(one);
 const snapped=await until(()=>wm.get(one)?.snapped==='left'&&wm.get(two)?.snapped==='right');await sleep(300);
 const f=wm.frame(wm.get(one));press(f.x+f.w-1,f.y+100);await sleep(100);
 const noButton=nativeBegin?.(one,8)===false;
 configure([210,130],[280,170]);press(f.x+f.w-1,f.y+100);await sleep(100);
 const plans=raw.slice(0,2).map(normalized);
 const correctPath=raw.length===2&&('@VARIANT@'!=='legacy'?fallbackCalls===0:fallbackCalls===2);
 const updated=plans[0]?.opts?.minW===180&&plans[0]?.opts?.links?.[0]?.minW===250
  &&plans[1]?.opts?.minW===210&&plans[1]?.opts?.links?.[0]?.minW===280;
 const other=wm.frame(wm.get(two));acceptGrab=true;press(f.x+f.w-1,f.y+100);
 globalThis.__lordWm('end',{node:wm.previewNode(one),dx:0,dy:0,dw:20,dh:0,
  links:[{node:wm.previewNode(two),dx:20,dy:0,dw:-20,dh:0}]});
 const completed=await until(()=>wm.get(one)?.w===f.w+20&&wm.get(two)?.x===other.x+20&&wm.get(two)?.w===other.w-20);
 const beforeNativeEnd=wm.get(one).w;const current=wm.frame(wm.get(one));
 press(current.x-3,current.y+100);
 globalThis.__lordWm('nativeEnd',{node:wm.previewNode(one)});
 globalThis.__lordWm('end',{node:wm.previewNode(one),dx:0,dy:0,dw:30,dh:0,links:[]});
 const nativeEndClears=wm.get(one).w===beforeNativeEnd;
 acceptGrab=false;
 const before=fallbackCalls;beginNativeResize(one,8,{node:-123,frame:wm.frame(wm.get(one)),opts:{inset:6}});
 const staleFallback=fallbackCalls===before+1;
 wm.focus(two);await sleep(100);
 let ranFacts=false;const stopFacts=windowViews.subscribe(()=>{if(!ranFacts&&wm.focused()===one){ranFacts=true;configure([320,180],[280,170]);}});
 const oldFallback=fallbackCalls;const firstCount=raw.length;
 const next=wm.frame(wm.get(one));press(next.x-3,next.y+100);stopFacts();
 const reentrantFacts=ranFacts&&fallbackCalls===oldFallback+1&&raw[firstCount]?.opts?.minW===320;
 wm.focus(two);await sleep(100);
 let ranWindows=false;const stopWindows=windowViews.subscribe(()=>{if(!ranWindows&&wm.focused()===one){ranWindows=true;wm.minimize(two);}});
 const oldFallback2=fallbackCalls;const secondCount=raw.length;
 press(next.x-3,next.y+100);stopWindows();
 const reentrantWindows=ranWindows&&fallbackCalls===oldFallback2+1&&!raw[secondCount]?.opts?.links?.length;
 const nativeStarts=noButton&&('@VARIANT@'==='native'?nativeCalls===4:nativeCalls===0);
 const image=lord.media.screenshot('screenshots'),saved=await media.saveImage(image,@IMAGE@);media.close(image);
 console.log('window_resize_plan-observation '+JSON.stringify({drawn:!!drawn,snapped,correctPath,updated,completed,nativeEndClears,staleFallback,reentrantFacts,reentrantWindows,nativeStarts,plans,saved:!!saved?.ok,debug:{ranFacts,ranWindows,nativeCalls,oldFallback,oldFallback2,fallbackCalls,firstCount,secondCount,afterFirst:raw[firstCount],afterSecond:raw[secondCount],focus:wm.focused(),next}}));
}
setTimeout(()=>run().catch(error=>console.error('resize plan: '+(error.stack||error))),200);
"#;
