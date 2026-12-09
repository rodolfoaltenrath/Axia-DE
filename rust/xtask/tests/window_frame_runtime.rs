//! How a window frame looks: the border, radius, shadow and background of the theme's frames, for a
//! focused, an inactive, a transparent-app, a client-drawn and an own-frame window, and a maximized one,
//! in both appearances and both modes. The captures are what a frame must keep looking like; with
//! AXIA_CAPTURE_DIR they are kept (window-frame-<appearance>-<mode>-<scene>.png) so two builds can be
//! compared byte for byte.
#![cfg(target_os = "linux")]
#[path = "support/ui.rs"]
mod ui;
use std::path::Path;

#[test]
#[ignore = "requires built axia-server/axia-media and npm ci"]
fn window_frames_keep_their_border_radius_shadow_and_background() {
    let repo = Path::new(env!("CARGO_MANIFEST_DIR")).ancestors().nth(2).unwrap();
    for appearance in ["axia", "adwaita"] {
        for scene in ["frames", "maximized"] {
            let kind = format!("window_frame_{appearance}_{scene}");
            let driver = DRIVER.replace("@APPEARANCE@", appearance).replace("@SCENE@", scene).replace("@KIND@", &kind);
            for mode in ["light", "dark"] {
                let report = ui::run_ui_with_capture(repo, &kind, &driver, mode, 1000, "window-frame.png", |path| {
                    let pixels = image::open(path).unwrap().into_rgb8();
                    assert!(pixels.width() >= 1000, "a real capture for {appearance}/{mode}/{scene}");
                    if let Some(dir) = std::env::var_os("AXIA_CAPTURE_DIR") {
                        std::fs::copy(path, Path::new(&dir).join(format!("window-frame-{appearance}-{mode}-{scene}.png"))).unwrap();
                    }
                });
                for flag in ["drawn", "saved"] {
                    assert_eq!(report[flag], true, "{appearance}/{mode}/{scene}/{flag}: {report}");
                }
            }
        }
    }
}

const DRIVER: &str = r#"
import {createElement as h} from 'react';
import {render,View,Text} from '@lordos/runtime';
import {Window} from '@ROOT@/themes/default/components/Window.jsx';
import {configureWindows,wm,useWindows,getApp} from '@ROOT@/sdk/windows.js';
import {settings,useSettings} from '@ROOT@/sdk/settings.js';
import {ThemeProvider} from '@ROOT@/sdk/theme.js';
import {makeTheme} from '@ROOT@/themes/default/tokens.js';
import {media} from '@ROOT@/sdk/media.js';
const sleep=ms=>new Promise(resolve=>setTimeout(resolve,ms));
async function until(fn){for(let i=0;i<150&&!fn();i++)await sleep(20);return!!fn();}
const Body=()=>h(View,{style:{flex:1,padding:20}},h(Text,{style:{fontSize:14}},'Window body'));
configureWindows({apps:[{id:'probe',name:'Probe',Component:Body,minSize:[180,120]},{id:'clear',name:'Clear',Component:Body,transparent:true,minSize:[180,120]},
 {id:'own-probe',name:'Own frame',Component:Body,ownFrame:true,minSize:[180,120]}],workArea:{x:10,y:28,w:980,h:650},chrome:{w:2,h:43}});
settings.set({language:'en',nativeAppearance:'@APPEARANCE@',effects:false,titleBarNativeView:false,reduceMotion:true,mode:'@MODE@'});
const theme=makeTheme({mode:'@MODE@',accent:'azul',effects:false});
const ids=[];
if('@SCENE@'==='frames'){
 const open=(app,frame,title,args)=>{const id=wm.open(app,{new:true,frame,args});if(title)wm.setTitle(id,title);ids.push(id);return id;};
 open('probe',{x:30,y:60,w:300,h:200},'Inactive window');
 open('clear',{x:360,y:60,w:300,h:200},'Transparent app');
 open('probe',{x:690,y:60,w:260,h:200},'Client drawn',{csd:true});
 open('own-probe',{x:30,y:330,w:300,h:200});
 open('probe',{x:360,y:330,w:400,h:260},'Active window');
}else{
 const id=wm.open('probe',{new:true,frame:{x:60,y:80,w:500,h:300}});wm.setTitle(id,'Maximizing');ids.push(id);
}
function App(){useSettings();const{mounted,focused}=useWindows();return h(ThemeProvider,{tokens:theme},h(View,{style:{width:1000,height:700,backgroundColor:theme.windowBg}},
 mounted.map(win=>h(Window,{key:win.id,win,app:getApp(win.id),t:theme,focused:win.id===focused}))));}
render(h(App));
async function run(){
 if('@SCENE@'==='maximized'){await sleep(200);wm.toggleMaximize(ids[0]);await until(()=>wm.get(ids[0])?.maximized);}
 const drawn=await until(()=>ids.every(id=>wm.get(id)));
 await sleep(500);
 const image=lord.media.screenshot('screenshots'),saved=await media.saveImage(image,@IMAGE@);media.close(image);
 console.log('@KIND@-observation '+JSON.stringify({drawn,saved:!!saved?.ok}));
}
setTimeout(()=>run().catch(error=>console.error('@KIND@ driver: '+(error.stack||error))),200);
"#;
