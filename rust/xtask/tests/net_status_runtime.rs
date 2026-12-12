//! Exercise the Rust network indicator through a real headless session.
#![cfg(target_os = "linux")]
#[path = "support/ui.rs"]
mod ui;

#[test]
#[ignore = "requires built axia-server, axia-media and npm dependencies"]
fn indicator_samples_only_while_enabled_and_rearms() {
    let repo = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .nth(2)
        .unwrap();
    let report = ui::run_ui_with_timeout(
        repo,
        "net_status",
        DRIVER,
        "light",
        640,
        "net-status.png",
        30,
    );
    for flag in [
        "native",
        "samples",
        "panelWake",
        "stopped",
        "reset",
        "rearmed",
        "noTimers",
        "saved",
    ] {
        assert_eq!(report[flag], true, "{flag}: {report}");
    }
}

#[test]
#[ignore = "requires built axia-server, axia-media and npm dependencies"]
fn older_hosts_keep_the_network_indicator_fallback() {
    let repo = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .ancestors().nth(2).unwrap();
    let report = ui::run_ui_with_timeout(repo, "net_status_legacy", LEGACY, "light", 640, "legacy.png", 20);
    for flag in ["timer", "samples", "stopped", "saved"] {
        assert_eq!(report[flag], true, "{flag}: {report}");
    }
}

const DRIVER: &str = r#"
import {createElement as h} from 'react';
import {render,View} from '@lordos/runtime';
import {settings} from '@ROOT@/sdk/settings.js';
import {startNetStatus} from '@ROOT@/sdk/netstatus.jsx';
import {media} from '@ROOT@/sdk/media.js';
const sleep=ms=>new Promise(resolve=>setTimeout(resolve,ms));
let intervals=0,wakes=0;
const interval=globalThis.setInterval;globalThis.setInterval=(fn,ms,...args)=>{if(ms===1000)intervals++;return interval(fn,ms,...args);};
const ready=globalThis.__lordNetStatusReady;globalThis.__lordNetStatusReady=(...args)=>{wakes++;return ready(...args);};
render(h(View,{style:{width:640,height:700,backgroundColor:'#e8e8e8'}}));
async function run(){
 const native=lord.monitor.statusNative===true;
 settings.set({monitor:{menuItem:true}}); startNetStatus();
 lord.monitor.statusPanel(true);
 for(let i=0;i<60&&(lord.monitor.statusSnapshot().n<1||wakes<2);i++)await sleep(100);
 const first=lord.monitor.statusSnapshot();
 const samples=first.n>=1&&first.hist.length===first.n&&Number.isFinite(first.rx)&&Number.isFinite(first.tx);
 const panelWake=wakes>=2;
 settings.set({monitor:{menuItem:false}});await sleep(200);
 const after=lord.monitor.statusSnapshot(),count=wakes;
 await sleep(1300);const stopped=wakes===count&&lord.monitor.statusSnapshot().n===0;
 const reset=after.n===0&&after.hist.length===0&&after.bar_rx==='0'&&after.bar_tx==='0';
 settings.set({monitor:{menuItem:true}});
 for(let i=0;i<60&&(lord.monitor.statusSnapshot().n<1||wakes<=count);i++)await sleep(100);
 const rearmed=lord.monitor.statusSnapshot().n>=1&&wakes>count;
 lord.monitor.statusPanel(false);settings.set({monitor:{menuItem:false}});
 const image=lord.media.screenshot('screenshots'),saved=await media.saveImage(image,@IMAGE@);media.close(image);
 console.log('net_status-observation '+JSON.stringify({native,samples,panelWake,stopped,reset,rearmed,noTimers:intervals===0,saved:!!saved?.ok}));
}
setTimeout(()=>run().catch(error=>console.error('net_status driver: '+(error.stack||error))),100);
"#;

const LEGACY: &str = r#"
import {createElement as h} from 'react';
import {render,View} from '@lordos/runtime';
import {settings} from '@ROOT@/sdk/settings.js';
import {startNetStatus,netStatus} from '@ROOT@/sdk/netstatus.jsx';
import {media} from '@ROOT@/sdk/media.js';
const sleep=ms=>new Promise(resolve=>setTimeout(resolve,ms));
let intervals=0,reads=0;
lord.monitor.statusNative=false;
lord.monitor.netTotals=()=>({rx:++reads*2000,tx:reads*3000,t:reads*1000});
const interval=globalThis.setInterval;globalThis.setInterval=(fn,ms,...args)=>{if(ms===1000)intervals++;return interval(fn,ms,...args);};
render(h(View,{style:{width:640,height:700,backgroundColor:'#e8e8e8'}}));
async function run(){
 settings.set({monitor:{menuItem:true}});startNetStatus();await sleep(2300);
 const timer=intervals===1,samples=reads>=3&&netStatus.get().rx==='2K'&&netStatus.get().tx==='3K';
 settings.set({monitor:{menuItem:false}});const count=reads;await sleep(1200);
 const stopped=reads===count&&netStatus.get().rx==='0';
 const image=lord.media.screenshot('screenshots'),saved=await media.saveImage(image,@IMAGE@);media.close(image);
 console.log('net_status_legacy-observation '+JSON.stringify({timer,samples,stopped,saved:!!saved?.ok}));
}
setTimeout(()=>run().catch(error=>console.error('net_status_legacy driver: '+(error.stack||error))),100);
"#;
