//! Night Light scheduling in the compositor with the hardware boundary simulated.
#![cfg(target_os = "linux")]
#[path = "support/ui.rs"]
mod ui;
const DRIVER: &str = r#"
import {createElement as h} from 'react';
import {render,View} from '@lordos/runtime';
import {settings} from '@ROOT@/sdk/settings.js';
import {nightActive} from '@ROOT@/sdk/hardware.jsx';
import {media} from '@ROOT@/sdk/media.js';
import {nativeApp} from '@ROOT@/runtime/nativeapps.js';
import {AppWindowContext} from '@ROOT@/sdk/components.jsx';
import {configureWindows,wm} from '@ROOT@/sdk/windows.js';
const sleep=ms=>new Promise(r=>setTimeout(r,ms));
const request=v=>lord.nativeApps.request(JSON.stringify(v));
const status=()=>request({cmd:'nightCommand',action:'testStatus'});
async function until(f){for(let i=0;i<160;i++){if(f())return true;await sleep(20);}return false;}
const manifest=request({cmd:'catalog'}).find(a=>a.id==='settings');
const app=nativeApp({...manifest,process:'session'});
configureWindows({apps:[app],workArea:{x:0,y:0,w:@WIDTH@,h:700}});
settings.set({mode:'@MODE@',effects:false});
const windowId=wm.open('settings');let handle=0;const mount=lord.nativeViews.mount;
lord.nativeViews.mount=(node,id,...args)=>{const result=mount(node,id,...args);if(id==='settings')handle=result;return result;};
render(h(View,{style:{width:@WIDTH@,height:700,backgroundColor:'@MODE@'==='light'?'#eeeeee':'#222222'}},
 h(AppWindowContext.Provider,{value:{id:windowId,args:{},focused:true}},h(View,{style:{width:500,height:400}},h(app.Component)))));
async function run(){
 const mounted=await until(()=>handle>0);
 const solar=lord.display.sun('Europe/London',2026,6,21);
 const solarValid=!!solar&&Math.abs(solar.rise-223)<4&&Math.abs(solar.set-1221)<4;
 const solarInvalid=lord.display.sun('Mars/Olympus',2026,6,21)===null&&lord.display.sun('Europe/London',2026,13,21)===null;
 let timers=0,jsWrites=0,transport=0;
 const setTimer=globalThis.setTimeout, setTemp=lord.display.setTemperature, start=lord.nativeAsync.start;
 globalThis.setTimeout=(f,ms,...args)=>{if(ms===30000||ms===300000)timers++;return setTimer(f,ms,...args);};
 lord.display.setTemperature=(...args)=>{jsWrites++;return setTemp(...args);};
 lord.nativeAsync.start=(owner,method,args)=>{if(method==='desktop.call'&&String(args?.[0]||'').startsWith('night.'))transport++;return start(owner,method,args);};
 settings.set({night:{schedule:'off',from:1320,to:420,temp:3200,manual:{on:true,until:Date.now()+1800}}});
 const warm=await until(()=>status().temperature===3200);const active=nightActive();
 const before=status().writes.length;settings.set({showHiddenFiles:true});await sleep(80);
 const unrelated=status().writes.length===before;
 lord.nativeViews.action(handle,{action:['do',JSON.stringify({op:'call',name:'night.preview',args:[2700]})]});
 const preview=await until(()=>status().temperature===2700);
 const noTransport=transport===0;
 const source=lord.media.screenshot('screenshots'),saved=await media.saveImage(source,@IMAGE@);media.close(source);
 const expired=await until(()=>status().temperature===6500);
 const inactive=!nightActive();
 globalThis.setTimeout=setTimer;lord.display.setTemperature=setTemp;lord.nativeAsync.start=start;
 console.log('night_light-observation '+JSON.stringify({mounted,solarValid,solarInvalid,warm,active,unrelated,preview,noTransport,expired,inactive,noTimer:timers===0,noJsWrites:jsWrites===0,saved:!!saved?.ok}));
}
setTimeout(()=>run().catch(e=>console.error('night_light driver: '+(e.stack||e))),50);
"#;
#[test]
#[ignore = "requires a compositor built with night-test and bundles"]
fn schedule_runs_without_js_timers_or_hardware_transport() {
    let repo = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .nth(2)
        .unwrap();
    let report = ui::run_ui(
        repo,
        "night_light",
        DRIVER,
        "light",
        1000,
        "night-light.png",
    );
    for flag in [
        "mounted",
        "solarValid",
        "solarInvalid",
        "warm",
        "active",
        "unrelated",
        "preview",
        "noTransport",
        "expired",
        "inactive",
        "noTimer",
        "noJsWrites",
        "saved",
    ] {
        assert_eq!(report[flag], true, "{flag}: {report}");
    }
}

#[test]
#[ignore = "requires a normal built compositor and bundles"]
fn actual_headless_backend_accepts_reentrant_display_observers() {
    let repo = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .nth(2)
        .unwrap();
    let driver = DRIVER
        .replace("import {nightActive} from", "import {nightActive,displays} from")
        .replace("const status=()=>request({cmd:'nightCommand',action:'testStatus'});", "const status=()=>({temperature:lord.display.temperature(),writes:[]});")
        .replace(" let timers=0,jsWrites=0,transport=0;", " let timers=0,jsWrites=0,transport=0,observed=0;displays.subscribe(()=>{observed++;nightActive();});")
        .replace("const unrelated=status().writes.length===before;", "const unrelated=status().temperature===3200;")
        .replace("inactive,noTimer:timers===0", "inactive,observed:observed>=2,normalOnly:request({cmd:'nightCommand',action:'testStatus'}).error==='app.invalidRequest',noTimer:timers===0");
    let report = ui::run_ui(
        repo,
        "night_light",
        &driver,
        "light",
        1000,
        "night-light-real.png",
    );
    for flag in [
        "mounted",
        "solarValid",
        "solarInvalid",
        "warm",
        "active",
        "unrelated",
        "preview",
        "noTransport",
        "expired",
        "inactive",
        "observed",
        "normalOnly",
        "noTimer",
        "noJsWrites",
        "saved",
    ] {
        assert_eq!(report[flag], true, "{flag}: {report}");
    }
}
