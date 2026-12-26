//! The minimized Linux window placeholder, compared with the compatibility component.
#![cfg(target_os = "linux")]
#[path = "support/ui.rs"]
mod ui;

#[test]
#[ignore = "requires built axia-server/axia-media and npm ci"]
fn minimized_surface_placeholder_matches_the_compatibility_view() {
    let repo = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).ancestors().nth(2).unwrap();
    for mode in ["light","dark"] {
        let mut captures = Vec::new();
        for variant in ["native","fallback","fallback-icon","fallback-color"] {
            let report = ui::run_ui_with_capture(repo,"overview_placeholder",&DRIVER.replace("@VARIANT@",variant),mode,1000,"placeholder.png",|path| {
                if let Some(dir) = std::env::var_os("AXIA_CAPTURE_DIR") {
                    std::fs::copy(path,std::path::Path::new(&dir).join(format!("placeholder-{mode}-{variant}.png"))).unwrap();
                }
                captures.push(image::open(path).unwrap().into_rgb8());
            });
            for flag in ["opened","placeholder","correctPath","titleUpdate","dynamicTheme","closed","saved"] {
                assert_eq!(report[flag],true,"{mode}/{variant}/{flag}: {report}");
            }
        }
        assert_eq!(captures[0],captures[1],"{mode}: native and compatibility placeholders must render identically");
        assert_eq!(captures[0],captures[2],"{mode}: custom icons must keep the compatibility placeholder");
    }
}

const DRIVER: &str = r#"
import {createElement as h} from 'react';
import {render,View} from '@lordos/runtime';
import {Window} from '@ROOT@/themes/default/components/Window.jsx';
import {configureWindows,wm,useWindows,getApp,windowViews} from '@ROOT@/sdk/windows.js';
import {openOverview,closeOverview,overview,OverviewBackdrop,OverviewChrome} from '@ROOT@/sdk/overview.jsx';
import {settings,useSettings} from '@ROOT@/sdk/settings.js';
import {ThemeProvider} from '@ROOT@/sdk/theme.js';
import {makeTheme} from '@ROOT@/themes/default/tokens.js';
import {media} from '@ROOT@/sdk/media.js';
import {nativeCatalogFacts} from '@ROOT@/sdk/nativecatalog.js';
const sleep=ms=>new Promise(resolve=>setTimeout(resolve,ms));
async function until(fn){for(let i=0;i<150&&!fn();i++)await sleep(20);return!!fn();}
settings.set({language:'en',nativeAppearance:'axia',effects:false,titleBarNativeView:false,reduceMotion:true,mode:'@MODE@'});
const theme=makeTheme({mode:'@MODE@',accent:'azul',effects:false});
if('@VARIANT@'==='fallback')theme.wallpapers=[...theme.wallpapers];
if('@VARIANT@'==='fallback-color')theme.windowBg='#123456';
const Body=()=>null;
configureWindows({apps:[{id:'linux',name:'Linux',Component:Body}],workArea:{x:10,y:28,w:980,h:650},chrome:{w:2,h:43},snap:true,nativeSnap:true});
const id=wm.open('linux',{instance:'7',args:{surface:7,appId:'org.example'},frame:{x:60,y:120,w:340,h:230}});
wm.setTitle(id,'Example Linux');wm.minimize(id);
let handle=0,mounts=0;
const mount=lord.nativeViews.mount.bind(lord.nativeViews),unmount=lord.nativeViews.unmount.bind(lord.nativeViews);
lord.nativeViews.mount=(node,name,...args)=>{const result=mount(node,name,...args);if(name==='shell:overview-placeholder'&&result){handle=result;mounts++;}return result;};
lord.nativeViews.unmount=value=>{if(value===handle)handle=0;return unmount(value);};
function App(){useSettings();const{mounted,focused}=useWindows();return h(ThemeProvider,{tokens:theme},h(View,{style:{width:1000,height:700,backgroundColor:theme.windowBg}},
 h(OverviewBackdrop),mounted.map(win=>h(Window,{key:win.id,win,app:getApp(win.id),t:theme,focused:win.id===focused})),h(OverviewChrome)));}
render(h(App));
async function run(){
 await sleep(400);openOverview();
 const opened=await until(()=>!!overview.get()?.places.has(id));
 const placeholder=await until(()=>windowViews.get().sets.placeholder.has(id));
 if('@VARIANT@'==='fallback-icon'){
  const metadata=nativeCatalogFacts(true).get();
  const app={id:'org.example',name:'org.example',package:true,icon:true,nativeIcon:false,iconData:{kind:'app',id:'org.example',name:'org.example'}};
  lord.nativeApps.request(JSON.stringify({cmd:'metadata',...metadata,registry:[...metadata.registry,app]}));
  await until(()=>overview.get()?.nativeChrome?.find(w=>w.id===id)?.icon?.kind==='app');
 }
 const resident=()=>lord.nativeApps.request(JSON.stringify({cmd:'shellPlaceholderStatus',id})).handle;
 await sleep(350);
 const correctPath='@VARIANT@'==='native'?await until(()=>resident()&&lord.nativeViews.findText(resident(),'Example Linux'))&&!handle&&mounts===0:!resident()&&!handle&&mounts===0&&!!overview.get()?.nativePlaceholder;
 const image=lord.media.screenshot('screenshots'),saved=await media.saveImage(image,@IMAGE@);media.close(image);
 wm.setTitle(id,'Updated Linux');
 const titleUpdate='@VARIANT@'==='native'?await until(()=>resident()&&lord.nativeViews.findText(resident(),'Updated Linux')):await until(()=>wm.get(id)?.title==='Updated Linux');
 let dynamicTheme=true;
 if('@VARIANT@'==='native'){
  const prior=theme.windowBg;theme.windowBg='#123456';settings.set({reduceMotion:false});
  const removed=await until(()=>!resident());
  theme.windowBg=prior;settings.set({reduceMotion:true});
  dynamicTheme=removed&&await until(()=>resident()&&lord.nativeViews.findText(resident(),'Updated Linux'));
 }
 closeOverview();const closed=await until(()=>!overview.get()&&!handle&&!resident())&&!!wm.get(id)?.minimized;
 console.log('overview_placeholder-observation '+JSON.stringify({opened,placeholder,correctPath,titleUpdate,dynamicTheme,closed,mounts,saved:!!saved?.ok}));
}
setTimeout(()=>run().catch(error=>console.error('overview placeholder driver: '+(error.stack||error))),200);
"#;
