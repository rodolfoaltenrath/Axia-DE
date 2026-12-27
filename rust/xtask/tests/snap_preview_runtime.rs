//! Pixel and hit-test comparison for the session-owned snap preview.
#![cfg(target_os = "linux")]
#[path = "support/ui.rs"]
mod ui;

#[test]
#[ignore = "requires axia-server built with snap-preview-test and npm ci"]
fn native_preview_matches_theme_pixels_and_preserves_hit_testing() {
    let repo=std::path::Path::new(env!("CARGO_MANIFEST_DIR")).ancestors().nth(2).unwrap();
    for mode in ["light","dark"] {
        let mut images=Vec::new();
        for variant in ["native","legacy"] {
            let mut capture=None;
            let report=ui::run_ui_with_capture(repo,"snap_preview",&DRIVER.replace("@VARIANT@",variant),mode,1000,&format!("snap-preview-{variant}.png"),
                |path|capture=Some(image::open(path).unwrap().into_rgba8()));
            for flag in ["drawn","capability","previewed","transparentInput","cleared","saved"] {
                assert_eq!(report[flag],true,"{mode}/{variant}/{flag}: {report}");
            }
            images.push(capture.unwrap());
        }
        assert_eq!(images[0],images[1],"{mode}: native and theme previews differ");
    }
}

const DRIVER:&str=r#"
import {createElement as h,Fragment,useState} from 'react';
import {render,View} from '@lordos/runtime';
import {Window} from '@ROOT@/themes/default/components/Window.jsx';
import {configureWindows,wm,useWindows,getApp,windowModelFacts} from '@ROOT@/sdk/windows.js';
import {settings,useSettings} from '@ROOT@/sdk/settings.js';
import {ThemeProvider} from '@ROOT@/sdk/theme.js';
import {makeTheme} from '@ROOT@/themes/default/tokens.js';
import {media} from '@ROOT@/sdk/media.js';
const sleep=ms=>new Promise(resolve=>setTimeout(resolve,ms));
async function until(fn){for(let i=0;i<150&&!fn();i++)await sleep(20);return!!fn();}
const request=input=>lord.nativeApps.request(JSON.stringify(input));
const Body=()=>h(View,{style:{flex:1,backgroundColor:'#663322'}});
configureWindows({apps:[{id:'probe',name:'Probe',Component:Body,minSize:[600,120]}],
 workArea:{x:0,y:28,w:1000,h:672},chrome:{w:2,h:43},snap:true,nativeSnap:true,nativeSnapPreview:true});
settings.set({language:'en',nativeAppearance:'axia',effects:false,reduceMotion:true,mode:'@MODE@',accent:'violeta'});
const theme=makeTheme({mode:'@MODE@',accent:'violeta',effects:false});
const id=wm.open('probe',{new:true,frame:{x:650,y:150,w:300,h:250}});
let show=()=>{};
function App(){useSettings();const{mounted,focused}=useWindows();const[preview,setPreview]=useState(null);show=setPreview;
 return h(ThemeProvider,{tokens:theme},h(View,{style:{width:1000,height:700,backgroundColor:'#335577'}},
 mounted.map(win=>h(Fragment,{key:win.id},preview&&h(View,{style:{position:'absolute',left:preview.x+6,top:preview.y+6,
 width:preview.w-12,height:preview.h-12,borderRadius:8,pointerEvents:'none',backgroundColor:theme.mode==='dark'?'rgba(255,255,255,0.10)':'rgba(255,255,255,0.35)',border:`2px solid ${theme.accent}`}}),
 h(Window,{win,app:getApp(win.id),t:theme,focused:win.id===focused})))));}
render(h(App));
async function run(){
 const drawn=await until(()=>wm.previewNode(id));await sleep(250);
 const node=wm.previewNode(id),raw={x:0,y:28,w:500,h:672};
 const model=JSON.parse(lord.windowList.call('snapPreview',JSON.stringify([windowModelFacts(),id,'left',0])));
 const rect=model.result,background=lord.nativeViews.hitTest(30,300);
 let previewed=false,previewNode=null;
 if('@VARIANT@'==='native'){const r=request({cmd:'shellSnapPreviewTest',id,node,zone:0,rect:raw});previewed=!!r.ok;previewNode=r.node;}
 else {show(rect);previewed=!!rect;}
 await sleep(200);
 const transparentInput=lord.nativeViews.hitTest(30,300)===background;
 const image=lord.media.screenshot('screenshots'),saved=await media.saveImage(image,@IMAGE@);media.close(image);
 let cleared;
 if('@VARIANT@'==='native'){const r=request({cmd:'shellSnapPreviewTest',id,node,zone:-1,rect:raw});cleared=!!r.ok&&r.node===null&&!!previewNode;}
 else {show(null);await sleep(50);cleared=lord.nativeViews.hitTest(30,300)===background;}
 console.log('snap_preview-observation '+JSON.stringify({drawn:!!drawn,capability:typeof lord.windowList.frameSnapPreview==='function',
 previewed,transparentInput,cleared,saved:!!saved?.ok,rect}));
}
setTimeout(()=>run().catch(error=>console.error('snap preview: '+(error.stack||error))),200);
"#;
