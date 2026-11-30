//! Resident disk notifications against the compositor and a simulated sampler.
#![cfg(target_os = "linux")]
#[path = "support/ui.rs"]
mod ui;

const DRIVER: &str = r#"
import {createElement as h} from 'react';
import {render,View} from '@lordos/runtime';
import {startDiskWatch} from '@ROOT@/sdk/diskwatch.js';
import {notifyHistory} from '@ROOT@/sdk/notify.js';
import {notificationBridge} from '@ROOT@/sdk/nativenotifications.js';
import {settings} from '@ROOT@/sdk/settings.js';
import {wm} from '@ROOT@/sdk/windows.js';
import '@ROOT@/sdk/nativeview.js';
import {media} from '@ROOT@/sdk/media.js';
render(h(View,{style:{width:@WIDTH@,height:700,backgroundColor:'#eeeeee'}}));
const request=v=>lord.nativeApps.request(JSON.stringify(v));
const sleep=ms=>new Promise(r=>setTimeout(r,ms));
async function until(f){for(let i=0;i<150;i++){if(f())return true;await sleep(20)}return false}
async function run(){
 let timers=0,watches=0,reads=0;
 const oldInterval=globalThis.setInterval,oldWatch=lord.monitor.watchDisks,oldTemps=lord.monitor.diskTemps;
 globalThis.setInterval=(fn,ms,...args)=>{if(ms===30000)timers++;return oldInterval(fn,ms,...args)};
 lord.monitor.watchDisks=(...a)=>{watches++;return oldWatch(...a)};
 lord.monitor.diskTemps=(...a)=>{reads++;return oldTemps(...a)};
 settings.set({monitor:{diskAlerts:true}});startDiskWatch();
 const noTimer=timers===0,noLegacyReads=watches===0&&reads===0;
 const result=request({cmd:'diskWatchTest',disks:[
  {name:'nvme0n1',model:'Test disk',sensor:'nvme',temp:75,tempCrit:80},
  {name:'sda',model:'Hot disk',sensor:'ata',temp:85,tempCrit:80}]});
 @CHECK@
 globalThis.setInterval=oldInterval;lord.monitor.watchDisks=oldWatch;lord.monitor.diskTemps=oldTemps;
 const source=lord.media.screenshot('screenshots'),saved=await media.saveImage(source,@IMAGE@);media.close(source);
 console.log('disk_watch-observation '+JSON.stringify({noTimer,noLegacyReads,saved:!!saved?.ok,...checks}));
}
setTimeout(()=>run().catch(e=>console.error('disk watch: '+(e.stack||e))),50);
"#;

fn run(check: &str) -> serde_json::Value {
    let repo = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .nth(2)
        .unwrap();
    ui::run_ui(
        repo,
        "disk_watch",
        &DRIVER.replace("@CHECK@", check),
        "light",
        1000,
        "disk-watch.png",
    )
}

#[test]
#[ignore = "requires a compositor built with disk-watch-test"]
fn simulated_disk_alerts_are_delivered_and_open_the_monitor() {
    let report = run(r#"
 const injected=result.ok===true;
 const delivered=await until(()=>notifyHistory.get().filter(n=>n.app==='monitor').length===2);
 const notices=notifyHistory.get().filter(n=>n.app==='monitor');
 const critical=notices.some(n=>n.sticky===true&&n.title.includes('Hot disk'));
 const warm=notices.some(n=>n.title.includes('Test disk')&&n.body.includes('75'));
 const target=notices.find(n=>n.title.includes('Test disk'));let opened=null;
 const oldOpen=wm.open;wm.open=(app,options)=>{opened={app,options};return 'test';};
 const reply=request({cmd:'notifications',action:'act',id:target?.id,index:0,history:true});
 for(const e of reply.effects||[])notificationBridge.perform(e);wm.open=oldOpen;
 const action=opened?.app==='monitor'&&opened?.options?.args?.disk==='nvme0n1'&&opened?.options?.args?.tab==='disks';
 const checks={injected,delivered,critical,warm,action};
 "#);
    for flag in [
        "noTimer",
        "noLegacyReads",
        "saved",
        "injected",
        "delivered",
        "critical",
        "warm",
        "action",
    ] {
        assert_eq!(report[flag], true, "{flag}: {report}");
    }
}

#[test]
#[ignore = "requires a normal built compositor"]
fn production_compositor_does_not_expose_the_test_sampler() {
    let report = run("const checks={normalOnly:result.error==='app.invalidRequest'};");
    for flag in ["noTimer", "noLegacyReads", "saved", "normalOnly"] {
        assert_eq!(report[flag], true, "{flag}: {report}");
    }
}
