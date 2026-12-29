//! Native on-screen keys retain focus, repeat correctly and are capture protected.
#![cfg(target_os = "linux")]
#[path = "support/ui.rs"] mod ui;

#[test]
#[ignore = "requires built axia-server and npm ci"]
fn native_keyboard_preserves_pointer_focus_and_capture_privacy() {
    let repo = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).ancestors().nth(2).unwrap();
    for (mode, variant) in [("light","native"), ("dark","native"), ("light","compat")] {
        let report = ui::run_ui_with_capture(repo, "osk_native", &DRIVER.replace("@VARIANT@",variant), mode, 640, "osk-native.png", |path| {
            let image = image::open(path).unwrap().into_rgb8();
            let center = image.get_pixel(40, 455).0;
            assert!(center.iter().all(|v| *v <= 8), "{mode}: protected keyboard was visible in capture: {center:?}");
        });
        for flag in ["mounted", "focused", "typed", "keptFocus", "shift", "caps", "page", "symbols", "repeat", "timers", "cancel", "leaveRepeat", "hide", "unmountRepeat", "saved"] {
            assert_eq!(report[flag], true, "{mode}/{variant}/{flag}: {report}");
        }
    }
}
const DRIVER: &str = r#"
import {createElement as h,useState} from 'react';
import {render,View,addListener} from '@lordos/runtime';
import {TextInput} from '@ROOT@/sdk/components.jsx';
import {textFieldActive} from '@ROOT@/sdk/textfocus.js';
import {ThemeProvider} from '@ROOT@/sdk/theme.js';
import {makeTheme} from '@ROOT@/themes/default/tokens.js';
import {osk,oskState} from '@ROOT@/sdk/osk.js';
import {OskPanel} from '@ROOT@/sdk/osk.jsx';
import {fallbackLabels} from '@ROOT@/sdk/oskmodel.js';
import {media} from '@ROOT@/sdk/media.js';
const sleep=ms=>new Promise(r=>setTimeout(r,ms));
async function until(f){for(let i=0;i<150;i++){globalThis.__lordNativeView?.();if(f())return true;await sleep(20);}return false;}
const taps=[];let handle=0, outside=0, underlay=0, inputValue='';const mount=lord.nativeViews.mount,tap=lord.input.tap;
const request=lord.launcher.request;lord.launcher.request=raw=>{const result=request.call(lord.launcher,raw);return JSON.parse(raw).cmd==='constants'?{...result,nativeTap:false,...('@VARIANT@'==='compat'?{nativeRepeat:false}:{})}:result;};
const timeout=globalThis.setTimeout,interval=globalThis.setInterval;let tracking=false,repeatTimers=0;
globalThis.setTimeout=(fn,ms,...args)=>{if(tracking&&ms===420)repeatTimers++;return timeout(fn,ms,...args);};
globalThis.setInterval=(fn,ms,...args)=>{if(tracking&&ms===70)repeatTimers++;return interval(fn,ms,...args);};
lord.nativeViews.mount=(node,id,...rest)=>{const h=mount(node,id,...rest);if(id==='shell:osk')handle=h;return h;};
lord.input.tap=(code,level)=>{taps.push([code,level]);if(taps.length===1)return tap(code,level);};
addListener('pointerdown',()=>outside++);
function App(){const [text,setText]=useState('');return h(ThemeProvider,{tokens:makeTheme({mode:'@MODE@',accent:'#3489bd',effects:false})},
 h(View,{style:{width:640,height:700,backgroundColor:'#cccccc'}},h(View,{onClick:()=>underlay++,style:{position:'absolute',left:570,top:630,width:70,height:70}}),h(View,{style:{width:240,height:40}},h(TextInput,{value:text,onChange:value=>{inputValue=value;setText(value);},autoFocus:true})),h(OskPanel)));}
render(h(App));
oskState.set({visible:true,labels:fallbackLabels(),page:0,shift:0,dock:'bottom',box:{x:0,y:0,w:640,h:700}});
const node=label=>lord.nativeViews.findText(handle,label);
const point=label=>{const [x,y,w,h]=lord.getLayout(node(label));return [x+w/2,y+h/2];};
function event(kind,x,y){const target=lord.nativeViews.pointer(kind,lord.nativeViews.hitTest(x,y),x,y,0);__lordEvent(kind,target,x,y,0);globalThis.__lordNativeView?.();}
async function click(label){const [x,y]=point(label);event('down',x,y);event('up',x,y);await sleep(70);}
async function run(){
 const mounted=await until(()=>handle>0&&node('q'));const focused=await until(textFieldActive);await sleep(200);
 const shot=lord.media.screenshot('screenshots'),saved=await media.saveImage(shot,@IMAGE@);media.close(shot);
 await click('q');const typed=taps.length===1&&taps[0][0]===16&&await until(()=>inputValue==='q');const keptFocus=textFieldActive()&&outside===0;
 await click('⇧');const shift=await until(()=>oskState.get().shift===1&&node('Q'));await click('Q');
 const single=oskState.get().shift===0;
 await click('⇧');await click('⇧');const caps=single&&oskState.get().shift===2;
 await click('?123');const page=await until(()=>oskState.get().page===1&&oskState.get().shift===0&&node('ABC'));
 await click('1/2');const symbolsShown=await until(()=>oskState.get().page===2&&node('tab'));await click('tab');const symbols=symbolsShown&&taps.at(-1)?.[0]===15;
 await click('ABC');await until(()=>node('q'));
 const before=taps.length,[sx,sy]=point('space');tracking=true;event('down',sx,sy);await sleep(590);event('up',sx,sy);tracking=false;await sleep(100);
 const n=taps.length;await sleep(140);const repeatCount=n-before,repeatStable=taps.length===n;const repeat=repeatCount>=3&&repeatStable&&taps.slice(before).every(t=>t[0]===57);
 const timers=repeatTimers===('@VARIANT@'==='compat'?2:0);
 const prior=taps.length,[qx,qy]=point('q');event('move',qx,qy);event('down',qx,qy);event('move',630,30);event('move',qx,qy);event('up',qx,qy);await sleep(80);const cancel=taps.length===prior;
 event('move',sx,sy);event('down',sx,sy);await sleep(500);event('move',630,30);const left=taps.length;await sleep(200);const leaveRepeat=taps.length===left;event('up',630,30);
 event('down',605,660);event('up',605,660);const hide=await until(()=>!oskState.get().visible)&&underlay===0;
 oskState.set({visible:true});await until(()=>node('space'));const [ux,uy]=point('space');event('down',ux,uy);await sleep(100);osk.hide();const unmounted=taps.length;await sleep(500);const unmountRepeat=taps.length===unmounted;event('up',ux,uy);
 lord.input.tap=tap;
 console.log('osk_native-observation '+JSON.stringify({mounted,focused,typed,keptFocus,shift,caps,page,symbols,repeat,timers,repeatTimers,repeatCount,repeatStable,cancel,leaveRepeat,hide,unmountRepeat,saved:!!saved?.ok}));
}
setTimeout(()=>run().catch(error=>console.error('osk native: '+(error.stack||error))),200);
"#;


#[test]
#[ignore = "requires built axia-server and npm ci"]
fn older_hosts_keep_the_react_keyboard() {
    let repo = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).ancestors().nth(2).unwrap();
    let report = ui::run_ui(repo, "osk_legacy", LEGACY_DRIVER, "light", 640, "osk-legacy.png");
    for flag in ["legacy", "focused", "typed", "repeat", "keptFocus", "actions", "lift", "saved"] {
        assert_eq!(report[flag], true, "{flag}: {report}");
    }
}
const LEGACY_DRIVER: &str = r#"
import {createElement as h,useState} from 'react';
import {render,View,addListener} from '@lordos/runtime';
import {TextInput} from '@ROOT@/sdk/components.jsx';
import {textFieldActive} from '@ROOT@/sdk/textfocus.js';
import {ThemeProvider} from '@ROOT@/sdk/theme.js';
import {makeTheme} from '@ROOT@/themes/default/tokens.js';
import {osk,oskState} from '@ROOT@/sdk/osk.js';
import {OskPanel,oskLift} from '@ROOT@/sdk/osk.jsx';
import {fallbackLabels} from '@ROOT@/sdk/oskmodel.js';
import {media} from '@ROOT@/sdk/media.js';
const sleep=ms=>new Promise(r=>setTimeout(r,ms));let mounts=0,outside=0;const taps=[];
const request=lord.launcher.request,mount=lord.nativeViews.mount,tap=lord.input.tap;
lord.launcher.request=raw=>{const cmd=JSON.parse(raw).cmd;if(cmd==='constants')return {topGap:30};if(cmd==='transition'||cmd==='loginLift')return {error:'unknown osk command'};return request.call(lord.launcher,raw);};
lord.nativeViews.mount=(node,id,...args)=>{if(id==='shell:osk')mounts++;return mount(node,id,...args);};
lord.input.tap=(code,level)=>taps.push([code,level]);addListener('pointerdown',()=>outside++);
function App(){const [text,setText]=useState('');return h(ThemeProvider,{tokens:makeTheme({mode:'light',accent:'#3489bd',effects:false})},
 h(View,{style:{width:640,height:700,backgroundColor:'#ccc'}},h(View,{style:{width:240,height:40}},h(TextInput,{value:text,onChange:setText,autoFocus:true})),h(OskPanel)));}
render(h(App));oskState.set({visible:true,labels:fallbackLabels(),page:0,shift:0,dock:'bottom',box:{x:0,y:0,w:640,h:700}});
function event(kind,x,y){const id=lord.nativeViews.pointer(kind,lord.nativeViews.hitTest(x,y),x,y,0);__lordEvent(kind,id,x,y,0);globalThis.__lordNativeView?.();}
async function run(){await sleep(400);const focused=textFieldActive();event('down',38,460);await sleep(50);event('up',38,460);await sleep(80);
 const typed=taps.length===1&&taps[0][0]===16,keptFocus=textFieldActive()&&outside===0;
 const before=taps.length;event('down',320,660);await sleep(590);event('up',320,660);await sleep(150);const n=taps.length;await sleep(100);
 const repeat=n-before>=3&&taps.length===n&&taps.slice(before).every(t=>t[0]===57);
 const first=osk.shift(0,500);osk.press({code:30,level:1});const actions=first===500&&oskState.get().shift===0;
 const lift=oskLift(600,800)===140;
 const shot=lord.media.screenshot('screenshots'),saved=await media.saveImage(shot,@IMAGE@);media.close(shot);
 lord.input.tap=tap;console.log('osk_legacy-observation '+JSON.stringify({legacy:mounts===0,focused,typed,repeat,keptFocus,actions,lift,saved:!!saved?.ok}));}
setTimeout(()=>run().catch(e=>console.error('osk legacy: '+(e.stack||e))),100);
"#;

#[test]
#[ignore = "requires built axia-server and npm ci"]
fn native_keys_enter_the_focused_field_without_the_js_tap_bridge() {
    let repo = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).ancestors().nth(2).unwrap();
    for (mode, variant) in [("light","native"), ("dark","native"), ("light","compat"), ("light","legacyActions")] {
        let report = ui::run_ui(repo, "osk_native_tap", &DIRECT_DRIVER.replace("@AVOID@",variant), mode, 640, "osk-native-tap.png");
        for flag in ["mounted", "typed", "avoidScheduling", "shift", "altgr", "repeat", "backspace", "cancel", "remountAvoid", "unmounted", "bridgeUnused", "controlBridge", "saved"] {
            assert_eq!(report[flag], true, "{mode}/{variant}/{flag}: {report}");
        }
    }
}
const DIRECT_DRIVER: &str = r#"
import {createElement as h,useState} from 'react';
import {render,View} from '@lordos/runtime';
import {TextInput} from '@ROOT@/sdk/components.jsx';
import {textFieldActive} from '@ROOT@/sdk/textfocus.js';
import {ThemeProvider} from '@ROOT@/sdk/theme.js';
import {makeTheme} from '@ROOT@/themes/default/tokens.js';
import {osk,oskState} from '@ROOT@/sdk/osk.js';
import {OskPanel} from '@ROOT@/sdk/osk.jsx';
import {fallbackLabels} from '@ROOT@/sdk/oskmodel.js';
import {media} from '@ROOT@/sdk/media.js';
const sleep=ms=>new Promise(r=>setTimeout(r,ms));
async function until(f){for(let i=0;i<150;i++){globalThis.__lordNativeView?.();if(f())return true;await sleep(20);}return false;}
let handle=0,value='',tapCalls=0,transitionCalls=0,remount,avoidCalls=0,trackingAvoid=false,avoidTimers=0;const mount=lord.nativeViews.mount,tap=lord.input.tap;
const request=lord.launcher.request;lord.launcher.request=raw=>{const cmd=JSON.parse(raw).cmd;if(cmd==='transition')transitionCalls++;const r=request.call(lord.launcher,raw);return cmd==='constants'?{...r,...('@AVOID@'==='compat'?{nativeAvoid:false}:{}),...('@AVOID@'==='legacyActions'?{nativeActions:false}:{})}:r;};
const timeout=globalThis.setTimeout;globalThis.setTimeout=(fn,ms,...args)=>{if(trackingAvoid&&ms===60)avoidTimers++;return timeout(fn,ms,...args);};
const reposition=osk.reposition;osk.reposition=()=>{avoidCalls++;return reposition();};
lord.nativeViews.mount=(node,id,...rest)=>{const result=mount(node,id,...rest);if(id==='shell:osk')handle=result;return result;};
lord.input.tap=(...args)=>{tapCalls++;return tap(...args);};
function App(){const [text,setText]=useState(''),[epoch,setEpoch]=useState(0);remount=()=>setEpoch(n=>n+1);return h(ThemeProvider,{tokens:makeTheme({mode:'@MODE@',accent:'#3489bd',effects:false})},
 h(View,{style:{width:640,height:700,backgroundColor:'#cccccc'}},h(View,{style:{width:240,height:40}},h(TextInput,{value:text,onChange:v=>{value=v;setText(v);},autoFocus:true})),h(OskPanel,{key:epoch})));}
render(h(App));oskState.set({visible:true,labels:fallbackLabels(),page:0,shift:0,dock:'bottom',box:{x:0,y:0,w:640,h:700}});
const node=label=>lord.nativeViews.findText(handle,label);
const point=label=>{const [x,y,w,h]=lord.getLayout(node(label));return [x+w/2,y+h/2];};
function event(kind,x,y){const target=lord.nativeViews.pointer(kind,lord.nativeViews.hitTest(x,y),x,y,0);__lordEvent(kind,target,x,y,0);globalThis.__lordNativeView?.();}
async function click(label){const [x,y]=point(label);event('down',x,y);event('up',x,y);await sleep(100);}
async function run(){
 const mounted=await until(()=>handle>0&&node('q')&&textFieldActive());trackingAvoid=true;await click('q');trackingAvoid=false;const typed=await until(()=>value==='q');
 const avoidScheduling='@AVOID@'==='compat'?avoidTimers===1&&avoidCalls===0:avoidTimers===0&&avoidCalls>0;
 await click('⇧');await until(()=>node('Q'));await click('Q');const released=await until(()=>value==='qQ'&&oskState.get().shift===0);
 await click('?123');const firstPage=await until(()=>oskState.get().page===1&&node('1/2'));
 await click('1/2');const secondPage=await until(()=>oskState.get().page===2&&node('ABC'));
 await click('ABC');const letters=await until(()=>oskState.get().page===0&&node('q'));
 await sleep(450);await click('⇧');await click('⇧');const caps=oskState.get().shift===2;
 await click('⇪');const shift=released&&firstPage&&secondPage&&letters&&caps&&oskState.get().shift===0;
 // A layout without AltGr must reject level 2 exactly like lord.input.tap;
 // a dead-key follow-up is still queued separately, as in the old SDK.
 const us=lord.keyboard.set('us','')===true,jsRejected=tap.call(lord.input,16,2)===false;
 const synth=(cmd,key)=>{lord.nativeViews.action(handle,{action:[cmd,key]});globalThis.__lordNativeView?.();};
 const fake={id:'key:0:0',data:{code:16,level:2},repeat:false},old=value;
 synth('down',fake);synth('up',fake.id);synth('click',fake);await sleep(120);const unchanged=value===old;
 const dead={...fake,data:{...fake.data,after:57}};synth('down',dead);synth('up',dead.id);synth('click',dead);
 const followed=await until(()=>value===old+' ');const latam=lord.keyboard.set('latam','')===true;
 synth('down',fake);synth('up',fake.id);synth('click',fake);const accepted=await until(()=>value===old+' @');
 const altgr=us&&jsRejected&&unchanged&&followed&&latam&&accepted;
 const [sx,sy]=point('space');event('down',sx,sy);await sleep(600);event('up',sx,sy);await sleep(160);
 const repeat=value.startsWith('qQ')&&value.length>=5;const stable=value;await sleep(170);const stopped=value===stable;
 const [bx,by]=point('⌫');event('down',bx,by);await sleep(80);event('up',bx,by);const backspace=await until(()=>value.length===stable.length-1);
 const before=value,[qx,qy]=point('q');event('move',qx,qy);event('down',qx,qy);event('move',630,30);event('move',qx,qy);event('up',qx,qy);await sleep(120);const cancel=value===before;
 const priorAvoid=avoidCalls;event('down',qx,qy);event('up',qx,qy);await sleep(10);remount();await sleep(180);const remountAvoid='@AVOID@'==='compat'||avoidCalls>priorAvoid;await until(()=>node('space'));
 const [ux,uy]=point('space');event('down',ux,uy);await sleep(100);osk.hide();await sleep(150);const final=value;await sleep(500);const unmounted=value===final&&stopped;event('up',ux,uy);
 const shot=lord.media.screenshot('screenshots'),saved=await media.saveImage(shot,@IMAGE@);media.close(shot);lord.input.tap=tap;
 const controlBridge='@AVOID@'==='legacyActions'?transitionCalls>0:transitionCalls===0;
 console.log('osk_native_tap-observation '+JSON.stringify({mounted,typed,avoidScheduling,shift,altgr,repeat,backspace,cancel,remountAvoid,unmounted,controlBridge,transitionCalls,bridgeUnused:tapCalls===0,saved:!!saved?.ok}));
}
setTimeout(()=>run().catch(e=>console.error('osk native tap: '+(e.stack||e))),200);
"#;

#[test]
#[ignore = "requires built axia-server and npm ci"]
fn native_caret_deadline_repositions_the_panel_after_fast_typing() {
    let repo = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).ancestors().nth(2).unwrap();
    let report = ui::run_ui(repo, "osk_avoid", AVOID_DRIVER, "light", 640, "osk-avoid.png");
    for flag in ["mounted", "raised", "lowered", "trailing", "noJsTimer", "saved"] {
        assert_eq!(report[flag], true, "{flag}: {report}");
    }
}
const AVOID_DRIVER: &str = r#"
import {createElement as h} from 'react';
import {render,View} from '@lordos/runtime';
import {ThemeProvider} from '@ROOT@/sdk/theme.js';
import {makeTheme} from '@ROOT@/themes/default/tokens.js';
import {enableShellLayers} from '@ROOT@/sdk/layers.js';
import {noteTextField} from '@ROOT@/sdk/textfocus.js';
import {osk,oskState} from '@ROOT@/sdk/osk.js';
import {OskPanel} from '@ROOT@/sdk/osk.jsx';
import {fallbackLabels} from '@ROOT@/sdk/oskmodel.js';
import {media} from '@ROOT@/sdk/media.js';
const sleep=ms=>new Promise(r=>setTimeout(r,ms));
async function until(f){for(let i=0;i<200;i++){globalThis.__lordNativeView?.();if(f())return true;await sleep(5);}return false;}
let handle=0,caret=580,checks=0,timers=0,tracking=false;const mount=lord.nativeViews.mount,timeout=globalThis.setTimeout,position=osk.reposition;
lord.nativeViews.mount=(node,id,...rest)=>{const h=mount(node,id,...rest);if(id==='shell:osk')handle=h;return h;};
globalThis.setTimeout=(fn,ms,...args)=>{if(tracking&&ms===60)timers++;return timeout(fn,ms,...args);};
osk.reposition=()=>{checks++;return position();};
enableShellLayers();noteTextField('ime',()=>({y:caret,h:20}));
render(h(ThemeProvider,{tokens:makeTheme({mode:'light',accent:'#3489bd',effects:false})},h(View,{style:{width:640,height:700,backgroundColor:'#ddd'}},h(OskPanel))));
oskState.set({visible:true,labels:fallbackLabels(),page:0,shift:0,dock:'bottom',box:{x:0,y:0,w:640,h:700}});
function click(){const node=lord.nativeViews.findText(handle,'q'),[x,y,w,h]=lord.getLayout(node),px=x+w/2,py=y+h/2;
 for(const kind of ['down','up']){const target=lord.nativeViews.pointer(kind,lord.nativeViews.hitTest(px,py),px,py,0);__lordEvent(kind,target,px,py,0);globalThis.__lordNativeView?.();}}
async function run(){
 const mounted=await until(()=>handle>0&&lord.nativeViews.findText(handle,'q'));await sleep(100);tracking=true;
 click();const raised=await until(()=>oskState.get().dock==='top');await sleep(50);
 caret=100;click();const lowered=await until(()=>oskState.get().dock==='bottom');await sleep(50);
 caret=580;const initial=checks;click();await sleep(40);caret=100;click();
 const first=await until(()=>checks>initial);caret=580;const trailing=first&&await until(()=>oskState.get().dock==='top');
 tracking=false;const noJsTimer=timers===0;noteTextField('ime',null);
 const shot=lord.media.screenshot('screenshots'),saved=await media.saveImage(shot,@IMAGE@);media.close(shot);
 console.log('osk_avoid-observation '+JSON.stringify({mounted,raised,lowered,trailing,noJsTimer,saved:!!saved?.ok}));
}
setTimeout(()=>run().catch(e=>console.error('osk avoid: '+(e.stack||e))),200);
"#;

#[test]
#[ignore = "requires built axia-server and npm ci"]
fn native_keyboard_frame_matches_previous_key_geometry() {
    let repo = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).ancestors().nth(2).unwrap();
    for (mode,width) in [("light",640),("dark",640),("light",1000),("dark",1000)] {
        let mut reports = Vec::new();
        for variant in ["native", "compat"] {
            let report=ui::run_ui_with_capture(repo,"osk_frame",&FRAME_DRIVER.replace("@FRAME@",variant),mode,width,"osk-frame.png",|path| {
                let image=image::open(path).unwrap().into_rgb8();
                let x=if width==1000 {140} else {40};
                assert!(image.get_pixel(x,455).0.iter().all(|v|*v<=8),"protected frame visible: {mode}/{variant}");
                let mut top_path=path.as_os_str().to_owned();top_path.push(".top.png");
                let top=image::open(std::path::PathBuf::from(top_path)).unwrap().into_rgb8();
                assert!(top.get_pixel(x,65).0.iter().all(|v|*v<=8),"protected top frame visible: {mode}/{variant}");
            });
            for flag in ["mounted","top","bottom","saved","topSaved"] {assert_eq!(report[flag],true,"{mode}/{variant}/{flag}: {report}");}
            reports.push(report);
        }
        for edge in ["topFrames","bottomFrames"] {
            for (native,old) in reports[0][edge].as_array().unwrap().iter().zip(reports[1][edge].as_array().unwrap()) {
                for (a,b) in native.as_array().unwrap().iter().zip(old.as_array().unwrap()) {
                    let (a,b)=(a.as_f64().unwrap(),b.as_f64().unwrap());
                    assert!((a-b).abs()<=1.,"{mode}/{edge}: native={a}, old={b}; {reports:?}");
                }
            }
        }
    }
}
const FRAME_DRIVER: &str = r#"
import {createElement as h} from 'react';
import {render,View} from '@lordos/runtime';
import {ThemeProvider} from '@ROOT@/sdk/theme.js';
import {makeTheme} from '@ROOT@/themes/default/tokens.js';
import {oskState} from '@ROOT@/sdk/osk.js';
import {OskPanel} from '@ROOT@/sdk/osk.jsx';
import {fallbackLabels} from '@ROOT@/sdk/oskmodel.js';
import {media} from '@ROOT@/sdk/media.js';
const sleep=ms=>new Promise(r=>setTimeout(r,ms));
async function until(f){for(let i=0;i<150;i++){globalThis.__lordNativeView?.();if(f())return true;await sleep(20);}return false;}
let handle=0;const mount=lord.nativeViews.mount,request=lord.launcher.request;
if('@FRAME@'==='compat')lord.launcher.request=raw=>{const result=request.call(lord.launcher,raw);return JSON.parse(raw).cmd==='constants'?{...result,nativeFrame:false,nativeGeometry:false}:result;};
lord.nativeViews.mount=(node,id,...rest)=>{const h=mount(node,id,...rest);if(id==='shell:osk')handle=h;return h;};
render(h(ThemeProvider,{tokens:makeTheme({mode:'@MODE@',accent:'#3489bd',effects:false})},h(View,{style:{width:@WIDTH@,height:700,backgroundColor:'#ccc'}},h(OskPanel))));
oskState.set({visible:true,labels:fallbackLabels(),page:0,shift:0,dock:'bottom',box:{x:0,y:0,w:@WIDTH@,h:700}});
const frames=()=>['q','⇧','space','return'].map(label=>lord.getLayout(lord.nativeViews.findText(handle,label)));
async function run(){const mounted=await until(()=>handle&&lord.nativeViews.findText(handle,'q'));await sleep(150);const bottomFrames=frames(),bottom=bottomFrames.every(f=>f[2]>0&&f[3]>0);
 const shot=lord.media.screenshot('screenshots'),saved=await media.saveImage(shot,@IMAGE@);media.close(shot);
 oskState.set({dock:'top'});await sleep(150);const topFrames=frames(),top=topFrames.every(f=>f[2]>0&&f[3]>0)&&topFrames[0][1]<bottomFrames[0][1];
 const topShot=lord.media.screenshot('screenshots'),topSaved=await media.saveImage(topShot,@IMAGE@+'.top.png');media.close(topShot);
 console.log('osk_frame-observation '+JSON.stringify({mounted,bottom,top,bottomFrames,topFrames,saved:!!saved?.ok,topSaved:!!topSaved?.ok}));}
setTimeout(()=>run().catch(e=>console.error('osk frame: '+(e.stack||e))),200);
"#;

#[test]
#[ignore = "requires built axia-server and npm ci"]
fn native_commit_replanning_coalesces_and_survives_remount() {
    let repo=std::path::Path::new(env!("CARGO_MANIFEST_DIR")).ancestors().nth(2).unwrap();
    for variant in ["native","compat"] {
        let report=ui::run_ui(repo,"osk_replan",&REPLAN_DRIVER.replace("@REPLAN@",variant),"light",640,"osk-replan.png");
        for flag in ["mounted","raised","coalesced","lowered","staleIgnored","saved"] {
            assert_eq!(report[flag],true,"{variant}/{flag}: {report}");
        }
    }
}
const REPLAN_DRIVER: &str = r#"
import {createElement as h,useState} from 'react';
import {render,View,Text} from '@lordos/runtime';
import {ThemeProvider} from '@ROOT@/sdk/theme.js';
import {makeTheme} from '@ROOT@/themes/default/tokens.js';
import {enableShellLayers} from '@ROOT@/sdk/layers.js';
import {noteTextField} from '@ROOT@/sdk/textfocus.js';
import {osk,oskState,startOsk} from '@ROOT@/sdk/osk.js';
import {OskPanel} from '@ROOT@/sdk/osk.jsx';
import {fallbackLabels} from '@ROOT@/sdk/oskmodel.js';
import {media} from '@ROOT@/sdk/media.js';
const sleep=ms=>new Promise(r=>setTimeout(r,ms));
async function until(f){for(let i=0;i<200;i++){globalThis.__lordNativeView?.();if(f())return true;await sleep(10);}return false;}
let handle=0,caret=100,commit,remount,tracking=false,timers=0;const tokens=[];
const mount=lord.nativeViews.mount,action=lord.nativeViews.action,request=lord.launcher.request,timeout=globalThis.setTimeout;
if('@REPLAN@'==='compat')lord.launcher.request=raw=>{const r=request.call(lord.launcher,raw);return JSON.parse(raw).cmd==='constants'?{...r,nativeReplan:false}:r;};
lord.nativeViews.mount=(node,id,...rest)=>{const h=mount(node,id,...rest);if(id==='shell:osk')handle=h;return h;};
lord.nativeViews.action=(h,spec)=>{if(tracking&&spec.action?.[0]==='replan')tokens.push(spec.action[1]);return action(h,spec);};
globalThis.setTimeout=(fn,ms,...args)=>{if(tracking&&ms>70&&ms<=80)timers++;return timeout(fn,ms,...args);};
function App(){const [n,setN]=useState(0),[epoch,setEpoch]=useState(0);commit=()=>setN(n=>n+1);remount=()=>setEpoch(n=>n+1);
 return h(ThemeProvider,{tokens:makeTheme({mode:'light',accent:'#3489bd',effects:false})},h(View,{style:{width:640,height:700,backgroundColor:'#ddd'}},h(Text,null,String(n)),h(OskPanel,{key:epoch})));}
enableShellLayers();noteTextField('ime',()=>({y:caret,h:20}));startOsk();render(h(App));
oskState.set({visible:true,labels:fallbackLabels(),page:0,shift:0,dock:'bottom',box:{x:0,y:0,w:640,h:700}});
async function run(){const mounted=await until(()=>handle>0&&lord.nativeViews.findText(handle,'q'));await sleep(450);
 tracking=true;caret=580;for(let i=0;i<5;i++){commit();await sleep(8);}
 const coalesced='@REPLAN@'==='native'?timers===0&&tokens.length===1:timers===1&&tokens.length===0;
 const raised=await until(()=>oskState.get().dock==='top');
 tracking=false;await sleep(220);tracking=true;caret=100;const oldCount=tokens.length;commit();await sleep(20);
 const oldToken=tokens.at(-1);remount();
 if('@REPLAN@'==='native')await until(()=>tokens.length>oldCount+1);
 if('@REPLAN@'==='native')osk.nativeReplanned(oldToken);
 const staleIgnored=oskState.get().dock==='top';const lowered=await until(()=>oskState.get().dock==='bottom');tracking=false;noteTextField('ime',null);
 const shot=lord.media.screenshot('screenshots'),saved=await media.saveImage(shot,@IMAGE@);media.close(shot);
 console.log('osk_replan-observation '+JSON.stringify({mounted,raised,coalesced,lowered,staleIgnored,saved:!!saved?.ok}));}
setTimeout(()=>run().catch(e=>console.error('osk replan: '+(e.stack||e))),200);
"#;

#[test]
#[ignore = "requires built axia-server and npm ci"]
fn opening_and_resize_checks_survive_panel_remount() {
    let repo=std::path::Path::new(env!("CARGO_MANIFEST_DIR")).ancestors().nth(2).unwrap();
    for variant in ["native","compat"] {
        let report=ui::run_ui(repo,"osk_checks",&CHECK_DRIVER.replace("@CHECKS@",variant),"light",640,"osk-checks.png");
        for flag in ["mounted","opening","resizeScheduled","remounted","staleIgnored","resizeVerified","reopened","routing","saved"] {
            assert_eq!(report[flag],true,"{variant}/{flag}: {report}");
        }
    }
}
const CHECK_DRIVER: &str = r#"
import {createElement as h,useState} from 'react';
import {render,View} from '@lordos/runtime';
import {ThemeProvider} from '@ROOT@/sdk/theme.js';
import {makeTheme} from '@ROOT@/themes/default/tokens.js';
import {enableShellLayers} from '@ROOT@/sdk/layers.js';
import {noteTextField} from '@ROOT@/sdk/textfocus.js';
import {wm} from '@ROOT@/sdk/windows.js';
import {osk,oskState} from '@ROOT@/sdk/osk.js';
import {OskPanel} from '@ROOT@/sdk/osk.jsx';
import {fallbackLabels} from '@ROOT@/sdk/oskmodel.js';
import {media} from '@ROOT@/sdk/media.js';
const sleep=ms=>new Promise(r=>setTimeout(r,ms));
async function until(f){for(let i=0;i<200;i++){globalThis.__lordNativeView?.();if(f())return true;await sleep(5);}return false;}
let handle=0,remount,lifts=0,tracking=false,jsChecks=0;const scheduled=[];
const mount=lord.nativeViews.mount,action=lord.nativeViews.action,request=lord.launcher.request,timeout=globalThis.setTimeout;
if('@CHECKS@'==='compat')lord.launcher.request=raw=>{const r=request.call(lord.launcher,raw);return JSON.parse(raw).cmd==='constants'?{...r,nativeChecks:false}:r;};
const windowCall=lord.windowList.call;lord.windowList.call=(op,raw)=>{if(op==='oskLiftNative'||op==='oskPlaceNative')throw Error('window test uses legacy fake');return windowCall.call(lord.windowList,op,raw);};
lord.nativeViews.mount=(node,id,...rest)=>{const h=mount(node,id,...rest);if(id==='shell:osk')handle=h;return h;};
lord.nativeViews.action=(h,spec)=>{if(tracking&&spec.action?.[0]==='check')scheduled.push([spec.action[1],spec.action[2]]);return action(h,spec);};
globalThis.setTimeout=(fn,ms,...args)=>{if(tracking&&((ms>30&&ms<=40)||(ms>380&&ms<=400)))jsChecks++;return timeout(fn,ms,...args);};
const frame={x:30,y:200,w:500,h:400},win={id:'test',args:{},minimized:false};
wm.focused=()=>win.id;wm.get=()=>win;wm.frame=()=>frame;wm.liftForKeyboard=()=>{lifts++;};wm.dropFromKeyboard=()=>{};
function App(){const [epoch,setEpoch]=useState(0);remount=()=>setEpoch(n=>n+1);
 return h(ThemeProvider,{tokens:makeTheme({mode:'light',accent:'#3489bd',effects:false})},h(View,{style:{width:640,height:700,backgroundColor:'#ddd'}},h(OskPanel,{key:epoch})));}
enableShellLayers();noteTextField('ime',()=>({y:650,h:20}));render(h(App));
oskState.set({visible:true,labels:fallbackLabels(),page:0,shift:0,dock:'bottom',box:{x:0,y:0,w:640,h:700}});
async function run(){const mounted=await until(()=>handle>0&&lord.nativeViews.findText(handle,'q'));await sleep(200);
 tracking=true;osk.show();osk.show();const opening='@CHECKS@'==='native'?scheduled.filter(x=>x[1]<=40).length===2:jsChecks===2;
 const resizeScheduled=await until(()=>lifts>=2);const initial=lifts,initialJs=jsChecks;
 const old=scheduled.find(x=>x[1]>300)?.[0],before=scheduled.length;remount();
 const remounted='@CHECKS@'==='compat'||await until(()=>scheduled.length>=before+2);
 if('@CHECKS@'==='native')osk.nativeChecked(old);
 const staleIgnored=lifts===initial;const resizeVerified=await until(()=>lifts>=initial+2);
 const routing='@CHECKS@'==='native'?initialJs===0&&scheduled.some(x=>x[1]>300):jsChecks>=4;
 tracking=false;osk.hide();await sleep(20);const beforeReopen=lifts;osk.show();
 const reopened=await until(()=>lifts>beforeReopen);osk.hide();noteTextField('ime',null);
 const shot=lord.media.screenshot('screenshots'),saved=await media.saveImage(shot,@IMAGE@);media.close(shot);
 console.log('osk_checks-observation '+JSON.stringify({mounted,opening,resizeScheduled,remounted,staleIgnored,resizeVerified,reopened,routing,jsChecks,scheduled,saved:!!saved?.ok}));}
setTimeout(()=>run().catch(e=>console.error('osk checks: '+(e.stack||e))),100);
"#;

#[test]
#[ignore = "requires built axia-server and npm ci"]
fn keyboard_window_lift_uses_session_and_restores_user_geometry() {
    let repo=std::path::Path::new(env!("CARGO_MANIFEST_DIR")).ancestors().nth(2).unwrap();
    for variant in ["native","place","lift","compat"] {
        let report=ui::run_ui(repo,"osk_window_lift",&LIFT_DRIVER.replace("@LIFT@",variant),"light",640,"osk-window-lift.png");
        for flag in ["opened","lifted","restored","manualMove","focusChange","staleMirror","displaySize","routing","geometryRouting","saved"] {
            assert_eq!(report[flag],true,"{variant}/{flag}: {report}");
        }
    }
}
const LIFT_DRIVER: &str = r#"
import {createElement as h} from 'react';
import {render,View} from '@lordos/runtime';
import {enableShellLayers} from '@ROOT@/sdk/layers.js';
import {noteTextField} from '@ROOT@/sdk/textfocus.js';
import {wm,registerBuiltinApp} from '@ROOT@/sdk/windows.js';
import {osk,oskState} from '@ROOT@/sdk/osk.js';
import {media} from '@ROOT@/sdk/media.js';
const call=lord.windowList.call;let resident=0,supplied=0,needs=0,forceFallback=false;
lord.windowList.call=(op,raw)=>{if(op==='oskPlaceNative'&&'@LIFT@'!=='native'&&'@LIFT@'!=='place')throw Error('old host');
 if(op==='oskLiftNative'&&'@LIFT@'==='compat')throw Error('old host');
 if(op==='oskPlaceNative') {const [facts,input]=JSON.parse(raw);
  if(input.cmd!=='capabilities'&&forceFallback&&!facts.displays){forceFallback=false;needs++;return JSON.stringify({result:{needDisplayFacts:true}});}
  const rawReply=call.call(lord.windowList,op,raw),reply=JSON.parse(rawReply);
  if(input.cmd==='capabilities'&&'@LIFT@'==='place'){delete reply.result.residentDisplayFacts;return JSON.stringify(reply);}
  if(input.cmd!=='capabilities'){if(facts.displays)supplied++;if(reply.result?.residentDisplays)resident++;if(reply.result?.needDisplayFacts)needs++;}
  return rawReply;
 }return call.call(lord.windowList,op,raw);};
let plans=0;const request=lord.launcher.request;lord.launcher.request=raw=>{if(JSON.parse(raw).cmd==='avoidPlacement')plans++;return request.call(lord.launcher,raw);};
let lifts=0,drops=0;const lift=wm.liftForKeyboard,drop=wm.dropFromKeyboard;
wm.liftForKeyboard=(...args)=>{lifts++;return lift(...args);};wm.dropFromKeyboard=(...args)=>{drops++;return drop(...args);};
enableShellLayers();render(h(View,{style:{width:640,height:700,backgroundColor:'#ddd'}}));
registerBuiltinApp({id:'sample'});registerBuiltinApp({id:'other'});
const id=wm.open('sample',{frame:{x:30,y:200,w:500,h:400}});
noteTextField('ime',()=>({y:650,h:20}));
const show=()=>oskState.set({visible:true,dock:'bottom',box:{x:0,y:0,w:640,h:700}});
async function run(){
 const nativePlace='@LIFT@'==='native'||'@LIFT@'==='place';
 const opened=!!id&&wm.get(id)?.y===200;show();if(nativePlace)oskState.set({box:{x:0,y:0,w:1,h:1}});const focused=wm.focused;
 if(nativePlace)wm.focused=()=>null;osk.reposition();wm.focused=focused;
 const moved=wm.get(id),lifted=moved?.y<200&&moved.oskFrame?.y===200;
 const staleMirror=!nativePlace||lifted;
 const displaySize=!nativePlace||(oskState.get().box?.w===640&&oskState.get().box?.h===700);
 osk.hide();const restored=wm.get(id)?.y===200&&!wm.get(id)?.oskFrame;
 show();osk.reposition();wm.move(id,50,100);osk.hide();const manualMove=wm.get(id)?.y===100&&!wm.get(id)?.oskFrame;
 wm.setFrame(id,{x:30,y:200,w:500,h:400});show();osk.reposition();
 const other=wm.open('other',{frame:{x:40,y:100,w:400,h:400}});osk.reposition();
 const focusChange=!!other&&wm.get(id)?.y===200&&!wm.get(id)?.oskFrame&&wm.get(other)?.oskFrame?.y===100;
 const routing=nativePlace?lifts===0&&drops===0&&plans===0:'@LIFT@'==='lift'?lifts===0&&drops===0&&plans>0:lifts>0&&drops>0&&plans>0;
 let geometryRouting=true;
 if('@LIFT@'==='native'){const before=supplied;forceFallback=true;osk.reposition();geometryRouting=resident>0&&!forceFallback&&supplied>before&&needs>0;}
 else if('@LIFT@'==='place')geometryRouting=supplied>0&&resident===0;
 osk.hide();noteTextField('ime',null);
 const shot=lord.media.screenshot('screenshots'),saved=await media.saveImage(shot,@IMAGE@);media.close(shot);
 console.log('osk_window_lift-observation '+JSON.stringify({opened,lifted,restored,manualMove,focusChange,staleMirror,displaySize,routing,geometryRouting,resident,supplied,needs,lifts,drops,plans,saved:!!saved?.ok}));
}
run().catch(e=>console.error('osk window lift: '+(e.stack||e)));
"#;
