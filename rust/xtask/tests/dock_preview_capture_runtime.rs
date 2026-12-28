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
        for variant in ["native","old"] {
            let mut image = None;
            let report=ui::run_ui_with_capture(repo,"dock_preview_capture",&DRIVER.replace("@VARIANT@",variant),mode,1000,
                &format!("dock-preview-capture-{variant}.png"),|path|image=Some(image::open(path).unwrap()));
            for flag in ["opened","bothCaptured","refreshed","correctPath","saved"] {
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
        }
        assert_eq!(pixels[0],pixels[1],"{mode}: native capture changed preview pixels");
    }
}

const DRIVER:&str=r#"
import {createElement as h,useState} from 'react';
import {render,View} from '@lordos/runtime';
import {configureWindows,wm} from '@ROOT@/sdk/windows.js';
import {useDockPreviews} from '@ROOT@/sdk/dockpreviews.jsx';
import {settings} from '@ROOT@/sdk/settings.js';
import {enableShellLayers} from '@ROOT@/sdk/layers.js';
import {makeTheme} from '@ROOT@/themes/default/tokens.js';
import {media} from '@ROOT@/sdk/media.js';
const sleep=ms=>new Promise(resolve=>setTimeout(resolve,ms));
async function until(fn){for(let i=0;i<150&&!fn();i++)await sleep(20);return!!fn();}
const capability=typeof lord.wm.previewCapture==='function';
if('@VARIANT@'==='old')lord.wm.previewCapture=undefined;
let native=0,legacy=0,panel=null;const capture=lord.wm.previewCapture,thumbnail=lord.wm.thumbnail,preview=lord.wm.preview;
if(capture)lord.wm.previewCapture=(id)=>{const ok=capture(id);if(ok)native++;return ok;};
lord.wm.thumbnail=(...args)=>{const ok=thumbnail(...args);if(ok)legacy++;return ok;};
lord.wm.preview=(input)=>{const out=preview(input);if(out?.open)panel=out;return out;};
configureWindows({apps:[{id:'notes',name:'Notes',Component:()=>null}],workArea:{x:0,y:28,w:1000,h:672}});
settings.set({language:'en',nativeAppearance:'axia',effects:false,reduceMotion:true,mode:'@MODE@'});
const first=wm.open('notes',{new:true}),second=wm.open('notes',{new:true});
const theme=makeTheme({mode:'@MODE@',accent:'azul',effects:false});let open=false,change;
function App(){const[color,set]=useState('#00d000');change=set;
 const p=useDockPreviews({hit:{id:'app:notes'},anchor:{x:500,y:620},area:{x:0,y:0,w:1000,h:700},position:'bottom',disabled:false,theme});open=p.open;
 return h(View,{style:{width:1000,height:700,backgroundColor:theme.windowBg}},
  h(View,{ref:wm.frameRef(first),style:{position:'absolute',left:10,top:50,width:160,height:100,backgroundColor:color}}),
  h(View,{ref:wm.frameRef(second),style:{position:'absolute',left:10,top:180,width:160,height:100,backgroundColor:'#d00000'}}),p.panel);}
enableShellLayers();render(h(App));
async function run(){
 const opened=await until(()=>open), count=()=>native+legacy;
 const bothCaptured=await until(()=>count()>=2);change('#0000d0');
 const refreshed=await until(()=>count()>=3);await sleep(100);
 const correctPath=capability&&('@VARIANT@'==='native'?native>=3&&legacy===0:legacy>=3&&native===0);
 let x=panel.left+8;const points={};for(const card of panel.cards){points[card.id]=[Math.round(x+card.width/2),Math.round(panel.top+8+30+card.imageHeight/2)];x+=card.width+8;}
 const image=lord.media.screenshot('screenshots'),saved=await media.saveImage(image,@IMAGE@);media.close(image);
 console.log('dock_preview_capture-observation '+JSON.stringify({opened,bothCaptured,refreshed,correctPath,saved:!!saved?.ok,first:points[first],second:points[second],native,legacy}));
}
setTimeout(()=>run().catch(error=>console.error('dock preview capture: '+(error.stack||error))),200);
"#;
