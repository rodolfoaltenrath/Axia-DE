//! A window's resize zones: the invisible 6 px outside and 3 px inside its frame, on 4 sides and 4
//! corners, each asking for its own xdg edge (`wm.beginResize(id, edges)`) when pressed, and nothing
//! in the middle of the window, in a maximized window or in a window of the overview. The zones are
//! found by hit-testing the real scene and pressing with the pointer, so this holds however they are
//! built.
#![cfg(target_os = "linux")]
#[path = "support/ui.rs"]
mod ui;
use std::path::Path;

#[test]
#[ignore = "requires built axia-server/axia-media and npm ci"]
fn window_edges_ask_for_the_resize_of_their_side_and_corner() {
    let repo = Path::new(env!("CARGO_MANIFEST_DIR")).ancestors().nth(2).unwrap();
    for mode in ["light", "dark"] {
      for variant in ["native","legacy"] {
        let report = ui::run_ui(repo, "window_grips", &DRIVER.replace("@VARIANT@",variant), mode, 1000, "window-grips.png");
        for flag in ["drawn", "sides", "corners", "outside", "centre", "focusedFirst", "focusAtGrab", "bubbles", "maximizedHasNone", "correctPath", "saved"] {
            assert_eq!(report[flag], true, "{mode}/{variant}/{flag}: {report}");
        }
      }
    }
}

const DRIVER: &str = r#"
import {createElement as h} from 'react';
import {render,View,Text,addListener} from '@lordos/runtime';
import {Window} from '@ROOT@/themes/default/components/Window.jsx';
import {configureWindows,wm,useWindows,getApp} from '@ROOT@/sdk/windows.js';
import {settings,useSettings} from '@ROOT@/sdk/settings.js';
import {ThemeProvider} from '@ROOT@/sdk/theme.js';
import {makeTheme} from '@ROOT@/themes/default/tokens.js';
import {media} from '@ROOT@/sdk/media.js';
const sleep=ms=>new Promise(resolve=>setTimeout(resolve,ms));
async function until(fn){for(let i=0;i<150&&!fn();i++)await sleep(20);return!!fn();}
const nativeAvailable=!!lord.windowList.frameGrips?.();
if('@VARIANT@'==='legacy')lord.windowList.frameGrips=()=>false;
let cursorWrites=0;const setStyle=lord.setStyle.bind(lord);
lord.setStyle=(id,key,value)=>{if(key==='cursor'&&['ns-resize','ew-resize','nwse-resize','nesw-resize'].includes(value))cursorWrites++;return setStyle(id,key,value);};
const Body=()=>h(View,{style:{flex:1,padding:20}},h(Text,{style:{fontSize:14}},'Window body'));
configureWindows({apps:[{id:'probe',name:'Probe',Component:Body,minSize:[180,120]}],workArea:{x:10,y:28,w:980,h:650},chrome:{w:2,h:43}});
settings.set({language:'en',nativeAppearance:'axia',effects:false,titleBarNativeView:false,reduceMotion:true,mode:'@MODE@'});
const theme=makeTheme({mode:'@MODE@',accent:'azul',effects:false});
const calls=[],order=[];let ups=0,clicks=0,moves=0,focusAtGrab=true;
const beginResize=wm.beginResize,focus=wm.focus;
wm.beginResize=(id,edges)=>{focusAtGrab&&=wm.focused()===id;calls.push({id,edges});order.push('resize');return false;};
wm.focus=id=>{order.push('focus');return focus(id);};
addListener('pointerdown',()=>order.push('global'));
const id=wm.open('probe',{new:true,frame:{x:300,y:200,w:400,h:260}});wm.setTitle(id,'Probe');
const other=wm.open('probe',{new:true,frame:{x:730,y:480,w:200,h:140}});
function App(){useSettings();const{mounted,focused}=useWindows();return h(ThemeProvider,{tokens:theme},h(View,{onMouseUp:()=>ups++,onClick:()=>clicks++,onMouseMove:()=>moves++,style:{width:1000,height:700,backgroundColor:theme.windowBg}},
 mounted.map(win=>h(Window,{key:win.id,win,app:getApp(win.id),t:theme,focused:win.id===focused}))));}
render(h(App));
const pointer=(type,node,x,y)=>{const target=lord.nativeViews.pointer(type,node,x,y,0);__lordEvent(type,target,x,y,0);globalThis.__lordNativeView();};
// presses at (x, y) and returns the edges asked for, or null when nothing asked for a resize
async function press(x,y){const before=calls.length;order.length=0;const node=lord.nativeViews.hitTest(x,y);pointer('down',node,x,y);pointer('up',node,x,y);await sleep(30);return calls.length>before?calls[calls.length-1].edges:null;}
async function run(){
 const drawn=await until(()=>wm.get(id)&&wm.get(other));await sleep(400);
 const initiallyOther=wm.focused()===other;
 const f=wm.frame(wm.get(id)),mx=f.x+f.w/2,my=f.y+f.h/2,r=f.x+f.w,b=f.y+f.h;
 const sides=[await press(mx,f.y-3),await press(mx,b+3),await press(f.x-3,my),await press(r+3,my)];
 const focusedFirst=initiallyOther&&order.join() === ('@VARIANT@'==='native'?'resize,global':'focus,resize,global');
 pointer('move',lord.nativeViews.hitTest(mx,f.y-3),mx,f.y-3);
 const bubbles=ups>=4&&clicks>=4&&moves>0;
 const corners=[await press(f.x-3,f.y-3),await press(r+3,b+3),await press(r+3,f.y-3),await press(f.x-3,b+3)];
 const inside=[await press(f.x+2,my),await press(r-2,my)];
 const outside=[await press(mx,f.y-12),await press(r+12,my)];
 const centre=(await press(mx,my+40))===null;
 const sidesOk=JSON.stringify(sides)===JSON.stringify([1,2,4,8])&&inside.join()==='4,8';
 const cornersOk=JSON.stringify(corners)===JSON.stringify([5,10,9,6]);
 const outsideOk=outside.every(v=>v===null);
 wm.toggleMaximize(id);await until(()=>wm.get(id)?.maximized);await sleep(300);
 const g=wm.frame(wm.get(id));
 const maximizedHasNone=[await press(g.x+g.w/2,g.y+2),await press(g.x+2,g.y+g.h/2),await press(g.x+g.w-2,g.y+g.h-2)].every(v=>v===null);
 const image=lord.media.screenshot('screenshots'),saved=await media.saveImage(image,@IMAGE@);media.close(image);
 const correctPath=nativeAvailable&&('@VARIANT@'==='native'?cursorWrites===0:cursorWrites>=8);
 console.log('window_grips-observation '+JSON.stringify({drawn:!!drawn,sides:sidesOk,corners:cornersOk,outside:outsideOk,centre,focusedFirst,focusAtGrab,bubbles,maximizedHasNone,correctPath,cursorWrites,saved:!!saved?.ok,raw:{sides,corners,inside,outside},frame:f}));
}
setTimeout(()=>run().catch(error=>console.error('window_grips driver: '+(error.stack||error))),200);
"#;
