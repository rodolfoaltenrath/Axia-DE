//! Physical launch and close shortcuts use native preferences before the JS dispatcher.
#![cfg(target_os = "linux")]
#[path = "support/ui.rs"]
mod ui;

#[test]
#[ignore = "requires built axia-server and npm ci; required by GPU=1 desktop CI"]
fn physical_shortcuts_ignore_the_stale_js_profile_and_respect_close_guards() {
    let repo = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .ancestors().nth(2).unwrap();
    for mode in ["light", "dark"] {
        for width in [640, 1000] {
            let report = ui::run_ui(repo,"shell_launch",DRIVER,mode,width,"shell-launch.png");
            for flag in ["staleProfile","files","settings","monitor","noRepeat","closeGuard","closeAllowed","snapGeometry","snapAssist","nativeSnap","nativeAssistOpen","nativeAssistDisabled","nativeOverviewKeys","nativeAppOverview","nativeOverviewPref","fallbackSnap",
                "nativeOwnership","macosPasses","saved"] {
                assert_eq!(report[flag],true,"{mode}/{width}/{flag}: {report}");
            }
        }
    }
}

const DRIVER: &str = r#"
import {createElement as h} from 'react';
import {render,View} from '@lordos/runtime';
import {configureWindows,wm,setSnapAssistHook} from '@ROOT@/sdk/windows.js';
import {overview,closeOverview} from '@ROOT@/sdk/overview.jsx';
import {useShortcuts,resetShortcuts,shortcutTaken} from '@ROOT@/sdk/shortcuts.js';
import {ThemeProvider} from '@ROOT@/sdk/theme.js';
import {makeTheme} from '@ROOT@/themes/default/tokens.js';
import {settings} from '@ROOT@/sdk/settings.js';
import {settingsBridge} from '@ROOT@/sdk/nativesettings.js';
import {media} from '@ROOT@/sdk/media.js';
settings.set({shortcutProfile:'macos'});
configureWindows({apps:['files','settings','monitor'].map(id=>({id,name:id,Component:()=>null,Icon:()=>null}))});
const sleep=ms=>new Promise(resolve=>setTimeout(resolve,ms));
async function until(fn){for(let i=0;i<80&&!fn();i++)await sleep(20);return!!fn();}
let probing=false,superTaps=0;const jsKeys=[],requests=[],opened=[];
const dispatch=globalThis.__lordKey;
globalThis.__lordKey=(...args)=>{if(probing)jsKeys.push([args[0],args[1]]);return dispatch(...args);};
const request=lord.nativeApps.request.bind(lord.nativeApps);
lord.nativeApps.request=text=>{if(probing)requests.push(JSON.parse(text));return request(text);};
const open=wm.open;wm.open=(...args)=>{if(probing)opened.push(args[0]);return open(...args);};
const input=(code,value)=>{if(!lord.nativeViews.inputKey(code,value))throw Error('physical input rejected');};
async function chord(mods,code){for(const mod of mods)input(mod,1);input(code,1);input(code,2);input(code,0);for(const mod of [...mods].reverse())input(mod,0);await sleep(60);}
function Harness(){useShortcuts({grabs:'flow',onSuperTap:()=>superTaps++});return h(ThemeProvider,{tokens:makeTheme({mode:'@MODE@'})},h(View,{style:{width:@WIDTH@,height:700,backgroundColor:'@MODE@'==='dark'?'#222':'#eee'}}));}
resetShortcuts();
render(h(Harness));
async function run(){
 const perform=settingsBridge.perform;settingsBridge.perform=()=>{};
 lord.settings.state({cmd:'patch',patch:{shortcutProfile:'linux'}});
 const staleProfile=settings.get().shortcutProfile==='macos';probing=true;
 await chord([125],18);const files=await until(()=>!!wm.get('files'));
 await chord([125],23);const preferences=await until(()=>!!wm.get('settings'));
 await chord([29,42],1);const monitor=await until(()=>!!wm.get('monitor'));
 const noRepeat=JSON.stringify(opened)===JSON.stringify(['files','settings','monitor']);
 let checks=0;const removeGuard=wm.setCloseGuard('monitor',()=>{checks++;return checks>1;});
 await chord([56],62);const closeGuard=checks===1&&!!wm.get('monitor');
 await chord([56],62);const closeAllowed=checks===2&&await until(()=>!wm.get('monitor'));
 removeGuard();
 let assist=null,snapCalls=0;
 setSnapAssistHook(value=>{assist=value;});
 configureWindows({apps:['files','settings','monitor'].map(id=>({id,name:id,minSize:id==='files'?[340,100]:undefined,Component:()=>null,Icon:()=>null})),
   workArea:()=>({x:20,y:30,w:600,h:500}),snap:true,nativeSnap:true});
 wm.setFrame('files',{x:30,y:40,w:400,h:300});wm.focus('files');
 const oldSnapKey=wm.snapKey;wm.snapKey=(...args)=>{snapCalls++;return oldSnapKey(...args);};
 await chord([125],105);
 const win=wm.get('files'),snapGeometry=win?.snapped==='left'&&win.x===20&&win.y===30&&win.w===340&&win.h===500;
 const snapAssist=assist?.id==='files'&&assist.zone==='left';
 const nativeSnap=snapCalls===0&&!jsKeys.some(([code])=>code===105);wm.snapKey=oldSnapKey;
 // Opening a window refreshes the compatibility keyboard capture. It does
 // not send the physical key or ask JS to select the launch command.
 const nativeOwnership=superTaps===0&&jsKeys.every(([code,value])=>[125,29,42,56].includes(code)&&value===1)&&requests.every(input=>['shellKeyboard','shellSnapFacts'].includes(input.cmd));
 setSnapAssistHook(()=>{},true);wm.snap('files','restore');wm.focus('files');
 const opensBefore=requests.filter(input=>input.cmd==='snapAssistOpen').length;
 await chord([125],105);
 const nativeAssistOpen=await until(()=>overview.get()?.assist?.id==='files')&&requests.filter(input=>input.cmd==='snapAssistOpen').length===opensBefore;
 closeOverview();
 configureWindows({apps:['files','settings','monitor'].map(id=>({id,name:id,Component:()=>null,Icon:()=>null})),snapAssist:false});wm.snap('files','restore');wm.focus('files');await chord([125],105);
 const nativeAssistDisabled=!overview.get()&&wm.get('files')?.snapped==='left';
 configureWindows({apps:['files','settings','monitor'].map(id=>({id,name:id,Component:()=>null,Icon:()=>null})),snapAssist:true});setSnapAssistHook(value=>{assist=value;});
 lord.settings.state({cmd:'patch',patch:{shortcutProfile:'macos'}});
 const count=opened.length;await chord([125],18);await chord([125],23);await chord([29,42],1);
 const macosPasses=opened.length===count&&jsKeys.some(([code,value])=>code===18&&value===1);
 setSnapAssistHook(()=>{},true);wm.focus('files');
 const oldCall=lord.windowList.call.bind(lord.windowList);let overviewCalls=0;
 lord.windowList.call=(op,...args)=>{if(op==='overviewOpen'||op==='overviewClose')overviewCalls++;return oldCall(op,...args);};
 const keysBefore=jsKeys.length;await chord([29],103);const openedNative=await until(()=>!!overview.get());
 await chord([29],103);const closedNative=await until(()=>!overview.get());
 const nativeOverviewKeys=openedNative&&closedNative&&overviewCalls===0&&!jsKeys.slice(keysBefore).some(([code])=>code===103);
 await chord([29],108);const nativeAppOverview=await until(()=>overview.get()?.app==='files');await chord([29],108);
 lord.settings.state({cmd:'patch',patch:{desktopArrows:false}});await chord([29],103);const nativeOverviewPref=!overview.get();
 lord.settings.state({cmd:'patch',patch:{desktopArrows:true}});lord.windowList.call=oldCall;setSnapAssistHook(value=>{assist=value;});
 settings.set({shortcutProfile:'linux'});await until(()=>shortcutTaken('Meta+ArrowRight'));
 configureWindows({apps:['files','settings','monitor'].map(id=>({id,name:id,Component:()=>null,Icon:()=>null})),nativeSnap:false});
 wm.snapKey=(...args)=>{snapCalls++;return oldSnapKey(...args);};
 await chord([125],106);const fallbackSnap=snapCalls>0&&jsKeys.some(([code,value])=>code===106&&value===1);
 wm.snapKey=oldSnapKey;
 probing=false;settingsBridge.perform=perform;
 const image=lord.media.screenshot('screenshots'),saved=await media.saveImage(image,@IMAGE@);media.close(image);
 console.log('shell_launch-observation '+JSON.stringify({staleProfile,files,settings:preferences,monitor,noRepeat,closeGuard,closeAllowed,snapGeometry,snapAssist,nativeSnap,nativeAssistOpen,nativeAssistDisabled,nativeOverviewKeys,nativeAppOverview,nativeOverviewPref,fallbackSnap,nativeOwnership,macosPasses,saved:!!saved?.ok,jsKeys,requests,opened}));
}
setTimeout(()=>run().catch(error=>console.error('shell_launch driver: '+(error.stack||error))),200);
"#;
