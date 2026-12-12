//! Real-session check of the native identification scene.
#![cfg(target_os = "linux")]
#[path = "support/ui.rs"]
mod ui;

const DRIVER: &str = r#"
import {createElement as h} from 'react';
import {render,View} from '@lordos/runtime';
import {identifyDisplays} from '@ROOT@/sdk/displaysui.js';
import {media} from '@ROOT@/sdk/media.js';
import {nativeApp} from '@ROOT@/runtime/nativeapps.js';
import {AppWindowContext} from '@ROOT@/sdk/components.jsx';
import {configureWindows,wm} from '@ROOT@/sdk/windows.js';
const sleep=ms=>new Promise(r=>setTimeout(r,ms));
const request=v=>lord.nativeApps.request(JSON.stringify(v));
const status=()=>request({cmd:'displayIdentifyStatus'});
async function until(f){for(let i=0;i<150;i++){if(f())return true;await sleep(20);}return false;}
const manifest=lord.nativeApps.request(JSON.stringify({cmd:'catalog'})).find(a=>a.id==='settings');
const app=nativeApp({...manifest,process:'session'});
configureWindows({apps:[app],workArea:{x:0,y:0,w:@WIDTH@,h:700}});
const windowId=wm.open('settings');let settingsHandle=0;const mount=lord.nativeViews.mount;
lord.nativeViews.mount=(node,id,...args)=>{const result=mount(node,id,...args);if(id==='settings')settingsHandle=result;return result;};
render(h(View,{style:{width:@WIDTH@,height:700,backgroundColor:'@MODE@'==='light'?'#eeeeee':'#222222'}},
 h(AppWindowContext.Provider,{value:{id:windowId,args:{},focused:true}},h(View,{style:{width:500,height:400}},h(app.Component)))));
async function run(){
 const settingsMounted=await until(()=>settingsHandle>0);
 let bridgeCalls=0;const start=lord.nativeAsync.start;
 lord.nativeAsync.start=(owner,method,args)=>{if(method==='desktop.call'&&['display.identify','display.apply'].includes(args?.[0]))bridgeCalls++;return start(owner,method,args);};
 lord.nativeViews.action(settingsHandle,{action:['do',JSON.stringify({op:'call',name:'display.identify',args:[]})]});
 const settingsDirect=await until(()=>status().handle>0);await sleep(50);
 lord.nativeViews.action(settingsHandle,{action:['do',JSON.stringify({op:'call',name:'display.apply',args:[{id:123,mode:{w:1920,h:1080,refresh:60000},rotation:0,scale:100},{w:1280,h:720}]})]});
 await sleep(50);
 const noHardwareRollback=request({cmd:'displayConfirmCommand',action:'status'}).state===null;
 const noSettingsTransport=bridgeCalls===0;
 lord.nativeAsync.start=start;
 let timers=0;const original=globalThis.setTimeout;
 globalThis.setTimeout=(f,ms,...args)=>{if(ms===2000)timers++;return original(f,ms,...args);};
 const invalid=!identifyDisplays([999999]);
 const shown=identifyDisplays();
 const mounted=await until(()=>status().handle>0);
 const first=status().handle;
 const number=lord.nativeViews.text(first)?.includes('1');
 await sleep(120);
 const source=lord.media.screenshot('screenshots'),saved=await media.saveImage(source,@IMAGE@);media.close(source);
 await sleep(900);const stillFirst=status().handle===first;
 const repeated=identifyDisplays()&&status().handle!==first;
 globalThis.setTimeout=original;const noTimer=timers===0;
 await sleep(1200);const extended=status().handle>0;
 const closed=await until(()=>status().handle===0);
 console.log('display_identify-observation '+JSON.stringify({settingsMounted,settingsDirect,noSettingsTransport,noHardwareRollback,invalid,shown,mounted,number,stillFirst,repeated,extended,noTimer,closed,saved:!!saved?.ok}));
}
setTimeout(()=>run().catch(e=>console.error('display_identify driver: '+(e.stack||e))),50);
"#;

#[test]
#[ignore = "requires built desktop and bundles; native display identification"]
fn display_identification_is_resident_and_expires_without_js_timers() {
    let repo = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .nth(2)
        .unwrap();
    for mode in ["light", "dark"] {
        for width in [640, 1000] {
            let report = ui::run_ui(repo, "display_identify", DRIVER, mode, width, "display.png");
            for flag in [
                "settingsMounted",
                "settingsDirect",
                "noSettingsTransport",
                "noHardwareRollback",
                "invalid",
                "shown",
                "mounted",
                "number",
                "stillFirst",
                "repeated",
                "extended",
                "noTimer",
                "closed",
                "saved",
            ] {
                assert_eq!(report[flag], true, "{mode}/{width}/{flag}: {report}");
            }
        }
    }
}
