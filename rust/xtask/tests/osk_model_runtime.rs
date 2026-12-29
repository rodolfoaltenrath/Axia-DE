//! The public SDK adapter must keep its object shape over the real Rust bridge.
#![cfg(target_os = "linux")]
#[path = "support/ui.rs"] mod ui;

#[test]
#[ignore = "requires built axia-server and npm ci"]
fn osk_sdk_adapter_preserves_the_public_contract() {
    let repo = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).ancestors().nth(2).unwrap();
    let report = ui::run_ui(repo, "osk_model", DRIVER, "light", 640, "osk-model.png");
    for flag in ["constants", "labels", "keys", "rows", "placement", "layout", "actions", "lift", "errors", "saved"] {
        assert_eq!(report[flag], true, "{flag}: {report}");
    }
}

#[test]
#[ignore = "requires built axia-server and npm ci"]
fn complete_placement_matches_the_previous_path() {
    let repo = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).ancestors().nth(2).unwrap();
    for variant in ["native", "compat"] {
        let report = ui::run_ui(repo, "osk_placement", &PLACEMENT_DRIVER.replace("@VARIANT@", variant), "light", 640, "osk-placement.png");
        for flag in ["parity", "routing", "saved"] { assert_eq!(report[flag], true, "{variant} {flag}: {report}"); }
    }
}

#[test]
#[ignore = "requires built axia-server and npm ci"]
fn remote_fields_follow_focused_windows_in_native_and_previous_hosts() {
    let repo=std::path::Path::new(env!("CARGO_MANIFEST_DIR")).ancestors().nth(2).unwrap();
    for variant in ["native","previous","service","compat"] {
        let report=ui::run_ui(repo,"osk_fields",&FIELDS_DRIVER.replace("@FIELDS@",variant),"light",640,"osk-fields.png");
        for flag in ["refused","app","priority","fallback","focus","staleMirror","routing","displayRouting","saved"] {
            assert_eq!(report[flag],true,"{variant}/{flag}: {report}");
        }
    }
}

const FIELDS_DRIVER: &str = r#"
import {createElement as h} from 'react';
import {render,View} from '@lordos/runtime';
import {enableShellLayers} from '@ROOT@/sdk/layers.js';
import {wm,windows} from '@ROOT@/sdk/windows.js';
import {osk,oskState,startOsk} from '@ROOT@/sdk/osk.js';
import {media} from '@ROOT@/sdk/media.js';
let focused='linux#1',update,lastRemote,nativeCalls=0,oldCalls=0,empty=0,supplied=0,needs=0,forceFallback=false;
const nativeHost=['native','previous'].includes('@FIELDS@'),win={id:'linux#1',args:{pkg:true,appId:'notes'},minimized:false};
const frame={x:0,y:30,w:600,h:500};wm.focused=()=>focused;wm.get=id=>id===win.id?win:null;wm.frame=()=>frame;
wm.liftForKeyboard=()=>{};wm.dropFromKeyboard=()=>{};windows.subscribe=fn=>{update=fn;return ()=>{};};
const call=lord.windowList.call,request=lord.launcher.request;
lord.windowList.call=(op,raw)=>{if(op==='oskLiftNative'||op==='oskPlaceNative')throw Error('field test uses a fixed frame');
 if(op==='oskFieldsNative'){nativeCalls++;if(!nativeHost)throw Error('old host');
  const [facts,input]=JSON.parse(raw);
  if(input.on){if(facts.displays?.length)supplied++;else empty++;
   if(forceFallback&&!facts.displays?.length){forceFallback=false;needs++;return JSON.stringify({result:{needDisplayFacts:true}});}}
  const result=call.call(lord.windowList,op,raw);
  if('@FIELDS@'==='previous'&&input.cmd==='status'){const data=JSON.parse(result);delete data.result.residentDisplayFacts;return JSON.stringify(data);}
  return result;}
 if(op==='oskFields'){oldCalls++;if('@FIELDS@'==='compat')throw Error('old host');}return call.call(lord.windowList,op,raw);};
lord.launcher.request=raw=>{const data=JSON.parse(raw);if(data.cmd==='avoidPlacement')lastRemote=data.remote;return request.call(lord.launcher,raw);};
if(nativeHost)call.call(lord.windowList,'open',JSON.stringify([{}, {app:'linux',instance:1,args:{pkg:true,appId:'notes'},frame}]));
enableShellLayers();render(h(View,{style:{width:640,height:700,backgroundColor:'#eee'}}));startOsk();
oskState.set({visible:true,dock:'bottom',box:{x:0,y:0,w:640,h:700}});
const current=()=>{lastRemote=undefined;osk.reposition();return lastRemote;};
async function run(){
 osk.linuxField('linux#2',true,10,20);osk.appField('other',true,10,20);const refused=current()===null;
 if(nativeHost)focused='stale';osk.appField('notes',true,100,20);focused='linux#1';
 const a=current(),app=a?.id==='linux#1'&&a.y===100&&a.fw===600&&a.fh===500;
 const staleMirror=!nativeHost||app;
 osk.linuxField('linux#1',true,200,10);const l=current(),priority=l?.y===200;
 osk.linuxField('linux#1',true,210,10);const moved=current()?.y===210;
 osk.linuxField('linux#1',false,0,0);const fallback=moved&&current()?.y===100;
 osk.linuxField('linux#1',true,220,10);
 if(nativeHost)call.call(lord.windowList,'open',JSON.stringify([{}, {app:'linux',instance:2,args:{pkg:true,appId:'mail'},frame}]));
 focused='linux#2';update();const focus=current()===null;
 const routing=nativeHost?nativeCalls>6&&oldCalls===0:'@FIELDS@'==='service'?nativeCalls===1&&oldCalls>6:nativeCalls===1&&oldCalls===1;
 let displayRouting=true;
 if('@FIELDS@'==='native'){const before=supplied;forceFallback=true;osk.linuxField('linux#2',true,230,10);displayRouting=empty>0&&!forceFallback&&needs===1&&supplied>before;}
 else if('@FIELDS@'==='previous')displayRouting=supplied>0&&empty===0;
 osk.hide();const id=lord.media.screenshot('screenshots'),saved=await media.saveImage(id,@IMAGE@);media.close(id);
 console.log('osk_fields-observation '+JSON.stringify({refused,app,priority,fallback,focus,staleMirror,routing,displayRouting,nativeCalls,oldCalls,saved:!!saved?.ok}));
}
run().catch(e=>console.error('osk fields: '+(e.stack||e)));
"#;

const PLACEMENT_DRIVER: &str = r#"
import {createElement as h} from 'react';
import {render,View} from '@lordos/runtime';
import {avoidPlacement,panelSize,caretOnScreen,planAvoid,TOP_GAP} from '@ROOT@/sdk/oskmodel.js';
import {media} from '@ROOT@/sdk/media.js';
const original=lord.launcher.request,calls=[];
lord.launcher.request=raw=>{const cmd=JSON.parse(raw).cmd;calls.push(cmd);const result=original.call(lord.launcher,raw);
 return cmd==='constants'&&'@VARIANT@'==='compat'?{...result,nativePlacement:false}:result;};
render(h(View,{style:{width:640,height:700,backgroundColor:'#eee'}}));
async function run(){
 const base={box:{x:0,y:0,w:1280,h:800},frame:{x:100,y:200,w:600,h:500},area:{x:0,y:30,w:1280,h:770},
   windowId:'app',fieldActive:true,caret:{y:690,h:20},remote:null,contentTop:40,lifted:null,liftAsked:0};
 const scenarios=[base,{...base,remote:{y:450,h:20,fw:600,fh:500}},
  {...base,remote:{y:450,h:20,fw:600,fh:400},lifted:'app',liftAsked:450},
  {...base,remote:{y:450,h:20,fw:600,fh:500},lifted:'app',liftAsked:450},
  {...base,fieldActive:false},{...base,fieldActive:false,windowId:'linux#1',caret:null},
  {...base,windowId:null,frame:null,area:null},{...base,box:{x:-800,y:120,w:800,h:480}}];
 const old=f=>{const height=panelSize(f.box).height,caret=f.remote?caretOnScreen(f.remote,f.frame,f.contentTop):f.caret;
  const refused=!!f.windowId&&f.lifted===f.windowId&&f.liftAsked>0&&f.frame.h>f.liftAsked;
  return f.fieldActive||f.windowId?.startsWith('linux#')?planAvoid({caret,frame:f.frame,area:f.area,
   top:f.box.y+f.box.h-height,panelBottom:f.box.y+TOP_GAP+height,refused}):{dock:'bottom'};};
 const expected=scenarios.map(old);calls.length=0;const actual=scenarios.map(avoidPlacement);
 const parity=JSON.stringify(expected)===JSON.stringify(actual);
 const routing='@VARIANT@'==='native'?calls.filter(c=>c==='avoidPlacement').length===scenarios.length&&!calls.includes('panelSize')&&!calls.includes('planAvoid'):
  !calls.includes('avoidPlacement')&&calls.includes('panelSize')&&calls.includes('planAvoid');
 const id=lord.media.screenshot('screenshots'),saved=await media.saveImage(id,@IMAGE@);media.close(id);
 console.log('osk_placement-observation '+JSON.stringify({parity,routing,saved:!!saved?.ok}));
}
run().catch(e=>console.error('osk placement: '+(e.stack||e)));
"#;

const DRIVER: &str = r#"
import {createElement as h} from 'react';
import {render,View} from '@lordos/runtime';
import {media} from '@ROOT@/sdk/media.js';
import {KEY,TOP_GAP,fallbackLabels,keyFor,letterRows,symbolRows,punctuation,panelSize,panelLayout,caretOnScreen,planAvoid} from '@ROOT@/sdk/oskmodel.js';
import {osk,oskState} from '@ROOT@/sdk/osk.js';
import {oskLift} from '@ROOT@/sdk/osk.jsx';
render(h(View,{style:{width:640,height:700,backgroundColor:'#eeeeee'}}));
async function run(){
 const eq=(a,b)=>JSON.stringify(a)===JSON.stringify(b);
 const constants=TOP_GAP===30&&KEY.SPACE===57&&KEY.ESC===1;
 const us=fallbackLabels(),labels=us.altgr===false&&eq(us.keys[16],['q','Q','','']);
 const dead=fallbackLabels();dead.altgr=true;dead.keys[27]=['+','*','dead:~',''];dead.keys[41]=['|','°','',''];
 const keys=eq(keyFor(us,'@'),{code:3,level:1,label:'@'})&&keyFor(us,'€')===null
  &&eq(keyFor(dead,'~'),{code:27,level:2,label:'~',after:KEY.SPACE});
 const rows=letterRows(us,2)[0][0].label==='Q'&&eq(Object.keys(letterRows(us,2)[0][0]),['code','level','label'])
  &&eq(Object.keys(symbolRows(us,2)[2][0]),['code','level','name'])&&punctuation(us)[0].code===51;
 const frame={x:100,y:200,w:600,h:500},area={x:0,y:30,w:1280,h:770};
 const placement=eq(Object.keys(panelSize({w:1280,h:800})),['width','height','gap','pad','keyH'])
  &&eq(planAvoid({caret:{y:690,h:20},frame,area,top:480}),{dock:'bottom',frame:{...frame,y:30,h:450}})
  &&eq(caretOnScreen({y:20,h:10,fw:600,fh:500},frame,40),{y:260,h:10})
  &&caretOnScreen(null,frame)===null;
 const layoutData=panelLayout({x:-800,y:120,w:800,h:480},'top',15);
 const layout=layoutData.left===-780&&layoutData.top===150&&layoutData.radius===15&&layoutData.size.height===236&&layoutData.font===20&&layoutData.small===14;
 const tap=lord.input.tap,taps=[];lord.input.tap=(code,level)=>taps.push([code,level]);
 let actions=false,lift=false;
 try {
  oskState.set({shift:0,page:0,visible:false});
  const first=osk.shift(0,500);const one=oskState.get().shift===1;
  osk.press({code:27,level:2,after:57});const released=oskState.get().shift===0;
  osk.shift(first,800);const locked=oskState.get().shift===2;osk.press({code:30,level:1});
  const kept=oskState.get().shift===2;osk.setPage(1);const page=oskState.get().page===1&&oskState.get().shift===0;
  osk.setShift(2);actions=one&&released&&locked&&kept&&page&&oskState.get().shift===2&&eq(taps,[[27,2],[57,0],[30,1]]);
  const hidden=oskLift(600,800)===0;oskState.set({visible:true});lift=hidden&&oskLift(600,800)===140&&oskLift(300,800)===0;
 } finally {lord.input.tap=tap;oskState.set({visible:false,shift:0,page:0});}
 const request=lord.launcher.request;let errors=false;
 try {lord.launcher.request=()=>({error:'test'});try {fallbackLabels();}catch(e){errors=String(e.message)==='osk: test';}} finally {lord.launcher.request=request;}
 const id=lord.media.screenshot('screenshots'),saved=await media.saveImage(id,@IMAGE@);media.close(id);
 console.log('osk_model-observation '+JSON.stringify({constants,labels,keys,rows,placement,layout,actions,lift,errors,saved:!!saved?.ok}));
}
run().catch(e=>console.error('osk model: '+(e.stack||e)));
"#;
