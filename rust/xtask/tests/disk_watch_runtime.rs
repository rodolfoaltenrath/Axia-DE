//! Resident disk notifications against the compositor and a simulated sampler.
#![cfg(target_os = "linux")]
#[path = "support/ui.rs"]
mod ui;

const DRIVER: &str = r#"
import {createElement as h} from 'react';
import {render,View} from '@lordos/runtime';
import {notifyHistory} from '@ROOT@/sdk/notify.js';
import {notificationBridge} from '@ROOT@/sdk/nativenotifications.js';
import {settings} from '@ROOT@/sdk/settings.js';
import {smart,smartSummaries} from '@ROOT@/sdk/smart.js';
import {admin} from '@ROOT@/sdk/admin.js';
import {wm} from '@ROOT@/sdk/windows.js';
import '@ROOT@/sdk/nativeview.js';
import {media} from '@ROOT@/sdk/media.js';
render(h(View,{style:{width:@WIDTH@,height:700,backgroundColor:'#eeeeee'}}));
const request=v=>lord.nativeApps.request(JSON.stringify(v));
const sleep=ms=>new Promise(r=>setTimeout(r,ms));
async function until(f){for(let i=0;i<150;i++){if(f())return true;await sleep(20)}return false}
async function run(){
 let timers=0,watches=0,reads=0;
 const oldInterval=globalThis.setInterval,oldTimeout=globalThis.setTimeout,oldWatch=lord.monitor.watchDisks,oldTemps=lord.monitor.diskTemps;
 globalThis.setInterval=(fn,ms,...args)=>{if(ms===30000||ms===21600000)timers++;return oldInterval(fn,ms,...args)};
 globalThis.setTimeout=(fn,ms,...args)=>{if(ms===180000)timers++;return oldTimeout(fn,ms,...args)};
 lord.monitor.watchDisks=(...a)=>{watches++;return oldWatch(...a)};
 lord.monitor.diskTemps=(...a)=>{reads++;return oldTemps(...a)};
 settings.set({monitor:{diskAlerts:true}});
 const noTimer=timers===0,noLegacyReads=watches===0&&reads===0;
 const result=request({cmd:'diskWatchTest',disks:[
  {name:'nvme0n1',model:'Test disk',sensor:'nvme',temp:75,tempCrit:80},
  {name:'sda',model:'Hot disk',sensor:'ata',temp:85,tempCrit:80}]});
 @CHECK@
 globalThis.setInterval=oldInterval;globalThis.setTimeout=oldTimeout;lord.monitor.watchDisks=oldWatch;lord.monitor.diskTemps=oldTemps;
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

#[test]
#[ignore = "requires a compositor built with disk-watch-test"]
fn simulated_health_results_persist_and_deliver_native_alerts() {
    let report = run(r#"
 const disk={name:'sda',model:'Health drive',serial:'S'};
 const savedHealth=()=>settings.get().monitor?.diskHealth?.['Health drive|S'];
 const submit=health=>{const reply=request({cmd:'diskHealthTest',disk,summary:{health,standby:false}});for(const e of reply.effects||[])notificationBridge.perform(e);return reply.ok===true;};
 const accepted=submit('ok');const baseline=await until(()=>savedHealth()==='ok');
 submit('warning');const warning=await until(()=>savedHealth()==='warning'&&notifyHistory.get().some(n=>n.title.includes('Health drive')));
 const count=notifyHistory.get().length;submit('warning');await sleep(50);const repeated=notifyHistory.get().length===count;
 submit('failing');const failing=await until(()=>savedHealth()==='failing'&&notifyHistory.get().some(n=>n.title.includes('Health drive')&&n.sticky));
 const notice=notifyHistory.get().find(n=>n.title.includes('Health drive')&&n.sticky);let opened=null;
 const oldOpen=wm.open;wm.open=(app,options)=>{opened={app,options};return 'test';};
 const reply=request({cmd:'notifications',action:'act',id:notice?.id,index:0,history:true});
 for(const e of reply.effects||[])notificationBridge.perform(e);wm.open=oldOpen;
 const action=opened?.app==='disks'&&opened?.options?.args?.disk==='sda';
 const checks={accepted,baseline,warning,repeated,failing,action};
 "#);
    for flag in ["noTimer", "noLegacyReads", "saved", "accepted", "baseline", "warning", "repeated", "failing", "action"] {
        assert_eq!(report[flag], true, "{flag}: {report}");
    }
}

#[test]
#[ignore = "requires a normal built compositor"]
fn production_health_publication_ignores_stale_results() {
    let report = run(r#"
 const normalOnly=result.error==='app.invalidRequest'&&request({cmd:'diskHealthTest',disk:{name:'sda'},summary:{health:'ok'}}).error==='app.invalidRequest';
 const oldTake=lord.nativeApps.takeServices;let pending=true;
 lord.nativeApps.takeServices=()=>pending?(pending=false,[{kind:'diskHealthNative',disk:{name:'sda'},summary:{health:'ok',t:123}}]):null;
 globalThis.__lordNativeView();lord.nativeApps.takeServices=oldTake;
 const nativePublished=smartSummaries.get().sda?.health==='ok'&&smartSummaries.get().sda?.t===123;
 smartSummaries.set({sda:{health:'warning',t:124}});pending=true;
 lord.nativeApps.takeServices=()=>pending?(pending=false,[{kind:'diskHealthNative',disk:{name:'sda'},summary:{health:'ok',t:123}}]):null;
 globalThis.__lordNativeView();lord.nativeApps.takeServices=oldTake;
 const newestPreserved=smartSummaries.get().sda?.health==='warning';
 const checks={normalOnly,nativePublished,newestPreserved};
 "#);
    for flag in ["noTimer", "noLegacyReads", "saved", "normalOnly", "nativePublished", "newestPreserved"] {
        assert_eq!(report[flag], true, "{flag}: {report}");
    }
}

#[test]
#[ignore = "requires a normal built compositor"]
fn production_smart_refresh_preserves_cache_and_sleeping_disks() {
    let report = run(r#"
 const oldInstalled=smart.installed,oldHealth=smart.health,oldRun=admin.run;
 let calls=0;smart.installed=()=>false;
 admin.run=async(action,name,write)=>{calls++;write('smart '+JSON.stringify({kind:'ata',health:'ok',temp:31,hours:42}));return 'ok';};
 const sleeping={name:'sda',rotational:true};
 smartSummaries.set({});
 const idle=await smart.refresh(sleeping);
 const noWake=idle?.idle===true&&idle?.t===0&&calls===0;
 const retried=await smart.refresh(sleeping,{awake:true});
 const ownRead=retried?.health==='ok'&&retried?.temp===31&&calls===1;
 const cached=await smart.refresh(sleeping);
 const cache=cached===retried&&calls===1;
 smart.installed=()=>true;
 smart.health=async()=>({standby:true,health:'unknown'});
 const preserved=await smart.refresh(sleeping,{force:true});
 const standby=preserved?.health==='ok'&&preserved?.temp===31&&preserved?.standby===true;
 smart.health=async()=>{throw {code:'admin.unavailable'};};
 const failed=await smart.refresh(sleeping,{force:true});
 const error=failed?.health==='unknown'&&failed?.supported===false&&failed?.error==='admin.unavailable';
 smart.health=async()=>({standby:true,health:'unknown'});
 const standbyError=await smart.refresh(sleeping,{force:true});
 const errorPreserved=standbyError?.standby===true&&standbyError?.error==='admin.unavailable';
 smart.installed=oldInstalled;smart.health=oldHealth;admin.run=oldRun;
 const checks={noWake,ownRead,cache,standby,error,errorPreserved};
 "#);
    for flag in ["noTimer", "noLegacyReads", "saved", "noWake", "ownRead", "cache", "standby", "error", "errorPreserved"] {
        assert_eq!(report[flag], true, "{flag}: {report}");
    }
}
