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
import '@ROOT@/sdk/nativeview.js';
import {media} from '@ROOT@/sdk/media.js';
render(h(View,{style:{width:@WIDTH@,height:700,backgroundColor:'#eeeeee'}}));
async function run(){
 let timers=0,watches=0,reads=0;
 const oldInterval=globalThis.setInterval,oldWatch=lord.monitor.watchDisks,oldTemps=lord.monitor.diskTemps;
 globalThis.setInterval=(fn,ms,...args)=>{if(ms===30000)timers++;return oldInterval(fn,ms,...args)};
 lord.monitor.watchDisks=(...a)=>{watches++;return oldWatch(...a)};
 lord.monitor.diskTemps=(...a)=>{reads++;return oldTemps(...a)};
 settings.set({monitor:{diskAlerts:true}});startDiskWatch();
 const noTimer=timers===0,noLegacyReads=watches===0&&reads===0;
 const oldTake=lord.nativeApps.takeServices;
 const deliver=(temp,critical)=>{
  let once=true;lord.nativeApps.takeServices=()=>once?(once=false,[{kind:'diskTemperatureAlerts',alerts:[{disk:{name:'nvme0n1',model:'Test disk',temp},max:75,critical}]}]):null;
  globalThis.__lordNativeView();lord.nativeApps.takeServices=oldTake;
 };
 deliver(75,false);const first=notifyHistory.get().length===1;
 deliver(80,true);const second=notifyHistory.get().length===2,critical=notifyHistory.get()[0]?.sticky===true;
 globalThis.setInterval=oldInterval;lord.monitor.watchDisks=oldWatch;lord.monitor.diskTemps=oldTemps;
 const source=lord.media.screenshot('screenshots'),saved=await media.saveImage(source,@IMAGE@);media.close(source);
 console.log('disk_watch-observation '+JSON.stringify({first,second,critical,noTimer,noLegacyReads,saved:!!saved?.ok}));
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
        "second",
        "critical",
        "noTimer",
        "noLegacyReads",
        "saved",
    ] {
        assert_eq!(report[flag], true, "{flag}: {report}");
    }
}
