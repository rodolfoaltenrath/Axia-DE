//! The session's transitional disk watcher calls the Rust alert policy.
#![cfg(target_os = "linux")]
#[path = "support/ui.rs"]
mod ui;

const DRIVER: &str = r#"
import {createElement as h} from 'react';
import {render,View} from '@lordos/runtime';
import {startDiskWatch} from '@ROOT@/sdk/diskwatch.js';
import {notifyHistory} from '@ROOT@/sdk/notify.js';
import {settings} from '@ROOT@/sdk/settings.js';
import {media} from '@ROOT@/sdk/media.js';
render(h(View,{style:{width:@WIDTH@,height:700,backgroundColor:'#eeeeee'}}));
async function run(){
 let now=1800001, temp=75, interval, watch=[];
 const oldNow=Date.now, oldInterval=globalThis.setInterval;
 const oldTemps=lord.monitor.diskTemps, oldWatch=lord.monitor.watchDisks;
 const oldList=lord.disks.list, oldDiskWatch=lord.disks.watch;
 Date.now=()=>now;
 globalThis.setInterval=(fn,ms,...args)=>ms===30000?(interval=fn,1):oldInterval(fn,ms,...args);
 lord.monitor.watchDisks=v=>watch.push(v);
 lord.monitor.diskTemps=()=>({disks:[{name:'nvme0n1',model:'Test disk',sensor:'nvme',temp,tempCrit:80}]});
 lord.disks.list=()=>[];lord.disks.watch=()=>{};
 settings.set({monitor:{diskAlerts:true}});
 startDiskWatch();
 const first=notifyHistory.get().length===1;
 interval();const once=notifyHistory.get().length===1;
 now+=1800001;temp=72;interval();temp=80;interval();
 const hysteresis=notifyHistory.get().length===1;
 temp=71;interval();temp=80;interval();
 const second=notifyHistory.get().length===2;
 const critical=notifyHistory.get()[0]?.sticky===true;
 settings.set({monitor:{diskAlerts:false}});interval();const disabled=watch.join(',')==='true,false';
 Date.now=oldNow;globalThis.setInterval=oldInterval;
 lord.monitor.diskTemps=oldTemps;lord.monitor.watchDisks=oldWatch;lord.disks.list=oldList;lord.disks.watch=oldDiskWatch;
 const source=lord.media.screenshot('screenshots'),saved=await media.saveImage(source,@IMAGE@);media.close(source);
 console.log('disk_watch-observation '+JSON.stringify({first,once,hysteresis,second,critical,disabled,saved:!!saved?.ok}));
}
setTimeout(()=>run().catch(e=>console.error('disk watch: '+(e.stack||e))),50);
"#;

#[test]
#[ignore = "requires a built compositor and bundles"]
fn session_disk_temperature_alerts_use_the_rust_policy() {
    let repo = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .nth(2)
        .unwrap();
    let report = ui::run_ui(repo, "disk_watch", DRIVER, "light", 1000, "disk-watch.png");
    for flag in [
        "first",
        "once",
        "hysteresis",
        "second",
        "critical",
        "disabled",
        "saved",
    ] {
        assert_eq!(report[flag], true, "{flag}: {report}");
    }
}
