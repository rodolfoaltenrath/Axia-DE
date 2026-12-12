//! The session's disk-temperature adapter and compatibility fallback.
#![cfg(target_os = "linux")]
#[path = "support/ui.rs"]
mod ui;

#[test]
#[ignore = "requires built axia-server, axia-media and npm dependencies"]
fn native_disk_alerts_follow_settings_without_temperature_polling() {
    let repo = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).ancestors().nth(2).unwrap();
    let report = ui::run_ui_with_timeout(repo, "disk_alert", DRIVER, "light", 640, "disk-alert.png", 25);
    for flag in ["native", "enabled", "disabled", "reenabled", "noPoll", "displayed", "suppressed", "saved"] {
        assert_eq!(report[flag], true, "{flag}: {report}");
    }
}

#[test]
#[ignore = "requires built axia-server, axia-media and npm dependencies"]
fn older_host_keeps_disk_temperature_polling() {
    let repo = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).ancestors().nth(2).unwrap();
    let report = ui::run_ui_with_timeout(repo, "disk_alert_legacy", LEGACY, "light", 640, "legacy.png", 25);
    for flag in ["watching", "timer", "displayed", "saved"] {
        assert_eq!(report[flag], true, "{flag}: {report}");
    }
}

const DRIVER: &str = r#"
import {createElement as h} from 'react';
import {render,View} from '@lordos/runtime';
import {settings} from '@ROOT@/sdk/settings.js';
import {notifyHistory} from '@ROOT@/sdk/notify.js';
import {startDiskWatch} from '@ROOT@/sdk/diskwatch.js';
import {media} from '@ROOT@/sdk/media.js';
const sleep=ms=>new Promise(resolve=>setTimeout(resolve,ms));
let polls=0,intervals=0,watch=[];
const oldPoll=lord.monitor.diskTemps;lord.monitor.diskTemps=(...args)=>{polls++;return oldPoll(...args);};
const oldWatch=lord.monitor.thermalWatch;lord.monitor.thermalWatch=(value)=>{watch.push(value);return oldWatch(value);};
const interval=globalThis.setInterval;globalThis.setInterval=(fn,ms,...args)=>{if(ms===30000)intervals++;return interval(fn,ms,...args);};
render(h(View,{style:{width:640,height:700,backgroundColor:'#e8e8e8'}}));
async function run(){
 settings.set({monitor:{diskAlerts:true}});startDiskWatch();
 const native=lord.monitor.thermalNative===true,enabled=watch.join(',')==='true';
 // Synthetic event tests presentation; the worker itself is tested with fake sysfs in Rust.
 globalThis.__lordDiskAlerts([{name:'nvme9n1',model:'Fixture disk',temp:82,max:75,critical:true}]);
 await sleep(100);
 const notice=notifyHistory.get().find(n=>n.app==='monitor'&&n.title.includes('Fixture disk'));
 const displayed=!!notice&&notice.sticky===true&&notice.body.includes('82');
 settings.set({monitor:{diskAlerts:false}});const disabled=watch.join(',')==='true,false';
 const count=notifyHistory.get().length;
 globalThis.__lordDiskAlerts([{name:'sda',model:'Muted disk',temp:80,max:55,critical:false}]);
 await sleep(100);const suppressed=notifyHistory.get().length===count;
 settings.set({monitor:{diskAlerts:true}});const reenabled=watch.join(',')==='true,false,true';
 const noPoll=polls===0&&intervals===0;
 settings.set({monitor:{diskAlerts:false}});
 const image=lord.media.screenshot('screenshots'),saved=await media.saveImage(image,@IMAGE@);media.close(image);
 console.log('disk_alert-observation '+JSON.stringify({native,enabled,disabled,reenabled,noPoll,displayed,suppressed,saved:!!saved?.ok}));
}
setTimeout(()=>run().catch(error=>console.error('disk_alert driver: '+(error.stack||error))),100);
"#;

const LEGACY: &str = r#"
import {createElement as h} from 'react';
import {render,View} from '@lordos/runtime';
import {settings} from '@ROOT@/sdk/settings.js';
import {notifyHistory} from '@ROOT@/sdk/notify.js';
import {startDiskWatch} from '@ROOT@/sdk/diskwatch.js';
import {media} from '@ROOT@/sdk/media.js';
const sleep=ms=>new Promise(resolve=>setTimeout(resolve,ms));
let polls=0,intervals=0,watch=[];
lord.monitor.thermalNative=false;
lord.monitor.watchDisks=value=>watch.push(value);
lord.monitor.diskTemps=()=>{polls++;return {disks:[{name:'sda',model:'Old disk',temp:60,sensor:'drivetemp',rota:true}]};};
const interval=globalThis.setInterval;globalThis.setInterval=(fn,ms,...args)=>{if(ms===30000)intervals++;return interval(fn,ms,...args);};
render(h(View,{style:{width:640,height:700,backgroundColor:'#e8e8e8'}}));
async function run(){
 settings.set({monitor:{diskAlerts:true}});startDiskWatch();await sleep(100);
 const watching=watch.join(',')==='true'&&polls===1,timer=intervals===1;
 const notice=notifyHistory.get().find(n=>n.app==='monitor'&&n.title.includes('Old disk'));
 const displayed=!!notice&&notice.body.includes('60');
 const image=lord.media.screenshot('screenshots'),saved=await media.saveImage(image,@IMAGE@);media.close(image);
 console.log('disk_alert_legacy-observation '+JSON.stringify({watching,timer,displayed,saved:!!saved?.ok}));
}
setTimeout(()=>run().catch(error=>console.error('disk_alert_legacy driver: '+(error.stack||error))),100);
"#;
