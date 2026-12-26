//! Session-owned window visibility and the compatibility path on old hosts.
#![cfg(target_os = "linux")]
#[path = "support/ui.rs"]
mod ui;

#[test]
#[ignore = "requires built axia-server/axia-media and npm ci"]
fn visibility_tracks_minimize_animation_and_desktop_without_js_styles() {
    let repo = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).ancestors().nth(2).unwrap();
    for variant in ["native", "legacy"] {
        let driver = DRIVER.replace("@VARIANT@",variant);
        let report = ui::run_ui_with_capture(repo,"window_visibility",&driver,"dark",1000,"window-visibility.png",|path| {
            let pixels = image::open(path).unwrap().into_rgb8();
            assert_eq!(pixels.get_pixel(400,330).0,[240,32,48],"{variant}: the non-interactive window must remain visible during the minimize animation");
        });
        for flag in ["capability","shown","minimized","animationEnded","restored","parked","returned","correctPath","saved"] {
            assert_eq!(report[flag],true,"{variant}/{flag}: {report}");
        }
    }
}

const DRIVER: &str = r#"
import {createElement as h,useState} from 'react';
import {render,View,Text} from '@lordos/runtime';
import {Window} from '@ROOT@/themes/default/components/Window.jsx';
import {configureWindows,wm,useWindows,getApp,setDesktops,setActiveDesktop} from '@ROOT@/sdk/windows.js';
import {settings,useSettings} from '@ROOT@/sdk/settings.js';
import {ThemeProvider} from '@ROOT@/sdk/theme.js';
import {makeTheme} from '@ROOT@/themes/default/tokens.js';
import {media} from '@ROOT@/sdk/media.js';
const sleep=ms=>new Promise(resolve=>setTimeout(resolve,ms));
async function until(fn){for(let i=0;i<150&&!fn();i++)await sleep(20);return!!fn();}
const capability=!!lord.windowList.frameVisibility?.();
if('@VARIANT@'==='legacy')lord.windowList.frameVisibility=()=>false;
const writes=[],setStyle=lord.setStyle.bind(lord);
lord.setStyle=(node,key,value)=>{if(key==='display')writes.push({node,value});return setStyle(node,key,value);};
const Body=()=>h(View,{style:{flex:1,backgroundColor:'#f02030'}},h(Text,null,'Visibility probe'));
configureWindows({apps:[{id:'probe',name:'Probe',Component:Body}],workArea:{x:10,y:28,w:980,h:650},chrome:{w:2,h:43}});
settings.set({language:'en',nativeAppearance:'axia',effects:false,titleBarNativeView:false,reduceMotion:true,mode:'@MODE@'});
const theme=makeTheme({mode:'@MODE@',accent:'azul',effects:false});
const id=wm.open('probe',{new:true,frame:{x:300,y:200,w:400,h:260}});
let setLeaving;
function App(){useSettings();const [leaving,set]=useState(false);setLeaving=set;const{mounted,focused}=useWindows();
 return h(ThemeProvider,{tokens:theme},h(View,{style:{width:1000,height:700,backgroundColor:theme.windowBg}},
 mounted.map(win=>h(Window,{key:win.id,win,app:getApp(win.id),t:theme,focused:win.id===focused,leaving}))));}
render(h(App));
async function run(){
 await until(()=>wm.previewNode(id));await sleep(300);
 const outer=wm.previewNode(id), target=lord.nativeViews.hitTest(400,330);
 const isShown=()=>lord.nativeViews.hitTest(400,330)===target;
 const shown=!!outer&&!!target&&isShown();
 wm.minimize(id);const minimized=await until(()=>!isShown());
 setLeaving(true);await sleep(300);
 const image=lord.media.screenshot('screenshots'),saved=await media.saveImage(image,@IMAGE@);media.close(image);
 setLeaving(false);await sleep(100);const animationEnded=await until(()=>!isShown());
 wm.focus(id);const restored=await until(isShown);
 setDesktops([1,2],1);setActiveDesktop(2);const parked=await until(()=>!isShown());
 setActiveDesktop(1);const returned=await until(isShown);
 const count=writes.filter(write=>write.node===outer).length;
 const correctPath='@VARIANT@'==='native'?count===0:count>0;
 console.log('window_visibility-observation '+JSON.stringify({capability,shown,minimized,animationEnded,restored,parked,returned,correctPath,count,saved:!!saved?.ok}));
}
setTimeout(()=>run().catch(error=>console.error('window visibility: '+(error.stack||error))),200);
"#;
