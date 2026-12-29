//! Real scene captures use the same pixels and refresh behavior in both hosts.
#![cfg(target_os = "linux")]
#[path = "support/ui.rs"]
mod ui;
use image::GenericImageView;

#[test]
#[ignore = "requires built axia-server/axia-media and npm ci"]
fn rust_capture_rotation_matches_the_previous_adapter() {
    let repo=std::path::Path::new(env!("CARGO_MANIFEST_DIR")).ancestors().nth(2).unwrap();
    for mode in ["light","dark"] {
        let mut pixels = Vec::new();
        let mut screenshots = Vec::new();
        for variant in ["native","old","custom","nativeapp","scheduled","scheduled-old-inside","scheduled-old-outside","scheduled-old-escape"] {
            let mut image = None;
            let report=ui::run_ui_with_capture(repo,"dock_preview_capture",&DRIVER.replace("@VARIANT@",variant),mode,1000,
                &format!("dock-preview-capture-{variant}.png"),|path|image=Some(image::open(path).unwrap()));
            for flag in ["opened","hoverTiming","bothCaptured","refreshed","correctPath","quiet","resizeChanged","resizeRestored","unbound","rebound","fallbackResumed","nativeView","protectedHidden","restored","guardKept","closed","paging","pageReturn","nativeInside","insideHeld","insideFallback","leftClosed","focusClick","outsideClick","escapeKey","nativeActions","saved"] {
                assert_eq!(report[flag],true,"{mode}/{variant}/{flag}: {report}");
            }
            let image=image.unwrap();
            let point = |name:&str| {
                let p=report[name].as_array().unwrap();
                image.get_pixel(p[0].as_u64().unwrap() as u32,p[1].as_u64().unwrap() as u32).0
            };
            let first=point("first");
            let second=point("second");
            assert!(first[2]>180 && first[0]<80,"first window did not refresh to blue: {first:?} {report}");
            assert!(second[0]>180 && second[1]<80,"second window was not captured red: {second:?} {report}");
            pixels.push((first,second));
            screenshots.push(image.to_rgba8());
        }
        assert_eq!(pixels[0],pixels[1],"{mode}: native capture changed preview pixels");
        let different=screenshots[0].pixels().zip(screenshots[1].pixels()).filter(|(a,b)|a!=b).count();
        eprintln!("{mode}: {different} differing pixels between preview renderers");
        assert!(different <= (screenshots[0].width() as usize * screenshots[0].height() as usize) / 1000,
            "{mode}: preview rendering diverged in {different} pixels");
    }
}

const DRIVER:&str=r#"
import {createElement as h,useState} from 'react';
import {render,View,addListener,setKeyFilter} from '@lordos/runtime';
import {configureWindows,wm} from '@ROOT@/sdk/windows.js';
import {useDockPreviews} from '@ROOT@/sdk/dockpreviews.jsx';
import {settings} from '@ROOT@/sdk/settings.js';
import {enableShellLayers} from '@ROOT@/sdk/layers.js';
import {makeTheme} from '@ROOT@/themes/default/tokens.js';
import {media} from '@ROOT@/sdk/media.js';
import {nativeApp} from '@ROOT@/sdk/nativeapps.js';
const sleep=ms=>new Promise(resolve=>setTimeout(resolve,ms));
async function until(fn){for(let i=0;i<150&&!fn();i++)await sleep(20);return!!fn();}
const capability=typeof lord.wm.previewCapture==='function';
if('@VARIANT@'==='old'){lord.wm.previewCapture=undefined;lord.wm.previewHoverTake=undefined;}
if('@VARIANT@'==='native')lord.wm.previewNativeSchedule=undefined;
if('@VARIANT@'==='scheduled-old-inside')lord.wm.previewNativeInside=undefined;
if('@VARIANT@'==='scheduled-old-outside')lord.wm.previewOutside=undefined;
if('@VARIANT@'==='scheduled-old-escape')lord.wm.previewEscape=undefined;
const scheduled=['scheduled','nativeapp','scheduled-old-inside','scheduled-old-outside','scheduled-old-escape'].includes('@VARIANT@');
const nativeInsideSupported=scheduled&&'@VARIANT@'!=='scheduled-old-inside';
const nativeOutsideSupported=scheduled&&'@VARIANT@'!=='scheduled-old-outside';
const nativeEscapeSupported=scheduled&&'@VARIANT@'!=='scheduled-old-escape';
let native=0,legacy=0,panel=null,mounts=0,pageOps=0,focusCalls=0,pollCount=0,dismissOps=0,hoverArms=0,pendingSchedules=0,lastPending=false;const capture=lord.wm.previewCapture,thumbnail=lord.wm.thumbnail,preview=lord.wm.preview,view=lord.wm.previewView,mount=lord.nativeViews.mount,take=lord.nativeViews.take;
lord.nativeViews.take=(...args)=>{const effects=take(...args);for(const effect of effects||[])if(effect.kind==='dockPreview'&&effect.action==='nativeState'&&effect.state?.open)panel=effect.state;return effects;};
lord.nativeViews.mount=(node,app,...args)=>{const handle=mount(node,app,...args);if(app==='shell:dock-preview'&&handle)mounts++;return handle;};
if(capture)lord.wm.previewCapture=(id)=>{const ok=capture(id);if(ok)native++;return ok;};
lord.wm.thumbnail=(...args)=>{const ok=thumbnail(...args);if(ok)legacy++;return ok;};
lord.wm.preview=(input)=>{const op=JSON.parse(input).op;if(op==='page')pageOps++;if(op==='poll')pollCount++;if(op==='dismiss')dismissOps++;if(op==='hoverArm')hoverArms++;if(op==='schedule'&&lastPending)pendingSchedules++;const out=preview(input);if(op==='poll')lastPending=!!out?.pending;if(out?.open)panel=out;return out;};
const CustomIcon=({size})=>h(View,{style:{width:size,height:size,backgroundColor:'#884499'}});
const app='@VARIANT@'==='nativeapp'?nativeApp({id:'notes',name:'Notes',nativeView:'rust'}):{id:'notes',name:'Notes',native:'@VARIANT@'==='custom',Component:()=>null,Icon:'@VARIANT@'==='custom'?CustomIcon:undefined};
configureWindows({apps:[app],workArea:{x:0,y:28,w:1000,h:672}});
settings.set({language:'en',nativeAppearance:'axia',effects:false,reduceMotion:true,mode:'@MODE@'});
const first=wm.open('notes',{new:true}),second=wm.open('notes',{new:true});
const theme=makeTheme({mode:'@MODE@',accent:'azul',effects:false});let open=false,change,setHovered,setSize,setBound;
function App(){const[color,set]=useState('#00d000');change=set;const[size,setFrameSize]=useState(160);setSize=setFrameSize;const[bound,setFrameBound]=useState(true);setBound=setFrameBound;
 const[hit,setHit]=useState(null);setHovered=setHit;
 const p=useDockPreviews({hit,anchor:{x:500,y:620},area:{x:0,y:0,w:1000,h:700},position:'bottom',disabled:false,theme});open=p.open;
 return h(View,{style:{width:1000,height:700,backgroundColor:theme.windowBg}},
  bound?h(View,{ref:wm.frameRef(first),style:{position:'absolute',left:10,top:50,width:size,height:100,backgroundColor:color}}):null,
  h(View,{ref:wm.frameRef(second),style:{position:'absolute',left:10,top:180,width:160,height:100,backgroundColor:'#d00000'}}),
  h(View,{keepFocus:true,style:{position:'absolute',left:940,top:20,width:50,height:70,backgroundColor:theme.windowBg}}),p.panel);}
enableShellLayers();render(h(App));
async function run(){
 setHovered({id:'app:notes'});await sleep(45);const notEarly=!open;setHovered(null);await sleep(180);const cancelled=!open;
 setHovered({id:'app:notes'});
 const opened=await until(()=>open), hoverTiming=notEarly&&cancelled&&('@VARIANT@'==='old'?hoverArms===0&&pendingSchedules>0:hoverArms>0&&pendingSchedules===0), count=()=>native+legacy;
 const bothCaptured=scheduled?(await sleep(400),true):await until(()=>count()>=2);change('#0000d0');
 const refreshed=scheduled?(await sleep(400),true):await until(()=>count()>=3);await sleep(100);
 const correctPath=capability&&(scheduled?native<=1&&legacy===0:('@VARIANT@'==='old'?legacy>=3&&native===0:native>=3&&legacy===0));
 const originalWidth=panel.cards.find(card=>card.id===first).width;
 setSize(120);const resizeChanged=await until(()=>panel?.cards?.find(card=>card.id===first)?.width<originalWidth-10);
 setSize(160);const resizeRestored=await until(()=>Math.abs((panel?.cards?.find(card=>card.id===first)?.width||0)-originalWidth)<0.01);
 setBound(false);const unbound=await until(()=>panel?.cards?.find(card=>card.id===first)?.node===0);
 setBound(true);const rebound=await until(()=>panel?.cards?.find(card=>card.id===first)?.node>0);
 await sleep(150);const beforePolls=pollCount;await sleep(1250);const quiet=!scheduled||pollCount===beforePolls;
 let fallbackResumed=true;
 if(scheduled){const beforeFallback=count();lord.wm.previewView=undefined;setHovered({id:'app:notes'});change('#0044e0');
  fallbackResumed=await until(()=>count()>beforeFallback);lord.wm.previewView=view;setHovered({id:'app:notes'});change('#0000d0');await sleep(300);}
 let x=panel.left+8;const points={},buttons={};for(const card of panel.cards){points[card.id]=[Math.round(x+card.width/2),Math.round(panel.top+8+30+card.imageHeight/2)];buttons[card.id]=[Math.round(x+card.width-13),Math.round(panel.top+8+15)];x+=card.width+8;}
 const nativeView=('@VARIANT@'==='native'||scheduled)?mounts>0:mounts===0;
 wm.setProtected(first,true);const protectedHidden=await until(()=>panel?.cards?.find(card=>card.id===first)?.protected===true);
 await sleep(80);const beforeRestore=count();wm.setProtected(first,false);
 const restored=await until(()=>panel?.cards?.find(card=>card.id===first)?.protected===false&&(scheduled||count()>beforeRestore));
 await sleep(700);
 const image=lord.media.screenshot('screenshots'),saved=await media.saveImage(image,@IMAGE@);media.close(image);
 const click=(x,y)=>{for(const type of ['down','up']){const target=lord.nativeViews.pointer(type,lord.nativeViews.hitTest(x,y),x,y,0);__lordEvent(type,target,x,y,0);globalThis.__lordNativeView();}};
 let guardCalls=0;const releaseGuard=wm.setCloseGuard(second,()=>{guardCalls++;return false;});
 const [bx,by]=buttons[second];click(bx,by);const guardKept=await until(()=>guardCalls===1&&!!wm.get(second)&&!open);releaseGuard();
 setHovered(null);await sleep(50);setHovered({id:'app:notes'});await until(()=>open);await sleep(80);click(bx,by);
 const closed=await until(()=>!wm.get(second));
 for(let i=0;i<4;i++)wm.open('notes',{new:true});
 const pages=await until(()=>panel?.pages>1);await sleep(100);
 let paging=false,pageReturn=false;
 if(pages){let px=panel.left+panel.width/2,py=panel.top+panel.height-14;click(px+42,py);paging=await until(()=>panel?.page===1);
  if(paging){await sleep(100);px=panel.left+panel.width/2;py=panel.top+panel.height-14;click(px-42,py);pageReturn=await until(()=>panel?.page===0);}}
 const move=(x,y)=>{const target=lord.nativeViews.pointer('move',lord.nativeViews.hitTest(x,y),x,y,0);__lordEvent('move',target,x,y,0);globalThis.__lordNativeView();};
 await sleep(100);
 const beforeInside=pollCount;move(panel.left+20,panel.top+20);await sleep(50);const nativeInside=nativeInsideSupported?pollCount===beforeInside:pollCount>beforeInside;
 setHovered(null);await sleep(100);const insidePolls=pollCount;
 await sleep(1250);const insideHeld=open&&(!scheduled||pollCount===insidePolls);
 let insideFallback=true;
 if(nativeInsideSupported){const beforeMounts=mounts;lord.wm.previewView=undefined;setSize(159);await sleep(550);insideFallback=open;
  lord.wm.previewView=view;setSize(160);insideFallback=insideFallback&&await until(()=>mounts>beforeMounts);
  move(panel.left+20,panel.top+20);await sleep(80);}
 const leftAt=lord.now();move(950,50);const leftClosed=await until(()=>!open)&&lord.now()-leftAt<800;
 setHovered({id:'app:notes'});const reopened=await until(()=>open&&panel?.cards?.length>1);let focusClick=false;
 const focus=wm.focus;wm.focus=id=>{focusCalls++;return focus(id);};
 if(reopened){await sleep(80);const [a,b]=panel.cards,target=b.id;click(panel.left+8+a.width+8+b.width/2,panel.top+8+30+b.imageHeight/2);
  focusClick=await until(()=>wm.focused()===target&&!open);}
 setHovered(null);await sleep(50);setHovered({id:'app:notes'});const outsideOpen=await until(()=>open);await sleep(100);
 click(panel.left+2,panel.top+2);await sleep(40);const insideClick=open;
 click(960,45);await sleep(40);const keptFocus=open;
 const beforeDismiss=dismissOps;click(800,50);const outsideClosed=await until(()=>!open);
 const outsideClick=outsideOpen&&insideClick&&keptFocus&&outsideClosed&&(nativeOutsideSupported?dismissOps===beforeDismiss:dismissOps>beforeDismiss);
 setHovered(null);await sleep(50);setHovered({id:'app:notes'});const escapeOpen=await until(()=>open);await sleep(100);
 let keyListeners=0;const offKey=addListener('keydown',e=>{if(e.key==='Escape')keyListeners++;});
 setKeyFilter(()=>true);__lordKey(1,1,'Escape','','Escape',0);await sleep(40);const filtered=open&&keyListeners===0;setKeyFilter(null);
 __lordKey(1,0,'Escape','','Escape',0);await sleep(40);const released=open;
 const beforeEscape=dismissOps;__lordKey(1,1,'Escape','','Escape',0);const escapeClosed=await until(()=>!open);offKey();
 const escapeKey=escapeOpen&&filtered&&released&&escapeClosed&&keyListeners===1&&(nativeEscapeSupported?dismissOps===beforeEscape:dismissOps>beforeEscape);
 const nativeActions=('@VARIANT@'==='native'||scheduled)?pageOps===0&&focusCalls===0:pageOps===2&&focusCalls===1;
 console.log('dock_preview_capture-observation '+JSON.stringify({opened,hoverTiming,bothCaptured,refreshed,correctPath,quiet,resizeChanged,resizeRestored,unbound,rebound,fallbackResumed,nativeView,protectedHidden,restored,guardKept,closed,paging,pageReturn,nativeInside,insideHeld,insideFallback,leftClosed,focusClick,outsideClick,escapeKey,nativeActions,saved:!!saved?.ok,first:points[first],second:points[second],native,legacy,mounts,pageOps,focusCalls,panel}));
}
setTimeout(()=>run().catch(error=>console.error('dock preview capture: '+(error.stack||error))),200);
"#;
