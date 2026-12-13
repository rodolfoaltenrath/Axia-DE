//! Real mail helper, native PIM scheduling and the session notification adapter.
#![cfg(target_os = "linux")]
#[path = "support/ui.rs"]
mod ui;

#[test]
#[ignore = "requires built axia-server, axia-maild, axia-media and npm dependencies"]
fn native_pim_alarms_ring_once_persist_and_snooze() {
    let repo = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .nth(2)
        .unwrap();
    let report =
        ui::run_ui_with_timeout(repo, "pim_alarm", DRIVER, "light", 640, "pim-alarm.png", 35);
    for flag in [
        "native",
        "nativeTimer",
        "timerWake",
        "noJsTimer",
        "savedEvent",
        "ring",
        "persisted",
        "onDisk",
        "mirrored",
        "noJsWrites",
        "deduplicated",
        "snoozed",
        "saved",
    ] {
        assert_eq!(report[flag], true, "{flag}: {report}");
    }
}

#[test]
#[ignore = "requires built compositor and npm dependencies"]
fn native_timer_failure_uses_the_compatibility_timer() {
    let repo = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .nth(2)
        .unwrap();
    let report = ui::run_ui_with_timeout(
        repo,
        "pim_alarm_fallback",
        FALLBACK,
        "light",
        640,
        "fallback.png",
        20,
    );
    for flag in ["fallback", "retry", "saved"] {
        assert_eq!(report[flag], true, "{flag}: {report}");
    }
}

const FALLBACK: &str = r#"
import {createElement as h} from 'react';
import {render,View} from '@lordos/runtime';
import {startReminders} from '@ROOT@/sdk/calendar.js';
import {media} from '@ROOT@/sdk/media.js';
render(h(View,{style:{width:640,height:700,backgroundColor:'#e8e8e8'}}));
const sleep=ms=>new Promise(resolve=>setTimeout(resolve,ms));
async function run(){
 let starts=0,begins=0,timers=0;const old=globalThis.setTimeout;
 globalThis.setTimeout=(fn,ms,...args)=>{if(ms===30)timers++;return old(fn,ms,...args);};
 lord.mail.available=()=>true;
 lord.mail.alarmSchedule=input=>{const command=JSON.parse(input).cmd;if(command==='start'){starts++;return {wait:30,armed:false};}if(command==='begin'){begins++;return null;}return null;};
 startReminders();await sleep(100);
 const image=lord.media.screenshot('screenshots'),saved=await media.saveImage(image,@IMAGE@);media.close(image);
 console.log('pim_alarm_fallback-observation '+JSON.stringify({fallback:starts===1&&timers===1,retry:begins===1,saved:!!saved?.ok}));
}
setTimeout(()=>run().catch(error=>console.error('pim_alarm_fallback driver: '+(error.stack||error))),100);
"#;

const DRIVER: &str = r#"
import {createElement as h} from 'react';
import {render,View} from '@lordos/runtime';
import {mailRequest} from '@ROOT@/sdk/mail.js';
import {startReminders} from '@ROOT@/sdk/calendar.js';
import {settings} from '@ROOT@/sdk/settings.js';
import {notifyHistory,runAction} from '@ROOT@/sdk/notify.js';
import {media} from '@ROOT@/sdk/media.js';
const sleep=ms=>new Promise(resolve=>setTimeout(resolve,ms));
const until=async fn=>{for(let i=0;i<160;i++){if(fn())return true;await sleep(50);}return false;};
render(h(View,{style:{width:640,height:700,backgroundColor:'#e8e8e8'}}));
async function run(){
 const native=typeof lord.mail.alarmSchedule==='function',calls=[];
 let jsInitialTimers=0, timerWakes=0, jsPimWrites=0;
 const settingsState=lord.settings.state;
 lord.settings.state=(input)=>{if(input?.cmd==='patch'&&input.patch?.pimAlarms)jsPimWrites++;return settingsState(input);};
 const oldTimeout=globalThis.setTimeout;
 globalThis.setTimeout=(fn,ms,...args)=>{if(ms===1500)jsInitialTimers++;return oldTimeout(fn,ms,...args);};
 const original=lord.mail.alarmSchedule;
 lord.mail.alarmSchedule=(input)=>{const result=original(input);calls.push({cmd:JSON.parse(input).cmd,result});return result;};
 lord.mail.start();startReminders();
 const wake=globalThis.__lordPimAlarmWake;
 globalThis.__lordPimAlarmWake=(...args)=>{timerWakes++;return wake(...args);};
 const created=await mailRequest('cal-create',{name:'PIM alarm fixture'}),cal=created.uid;
 const start=Date.now()+3000;
 const item=await mailRequest('ev-save',{cal,event:{uid:'rust-alarm-fixture',title:'PIM alarm fixture',start,end:start+3600000,alarms:[0]}});
 const savedEvent=item.ok===true;
 const nativeTimer=calls.some(c=>c.cmd==='start'&&c.result?.armed===true),noJsTimer=jsInitialTimers===0;
 const priorWakes=timerWakes;
 const ring=await until(()=>notifyHistory.get().some(n=>n.title==='PIM alarm fixture'));
 const timerWake=timerWakes>priorWakes;
 const hasFired=state=>Object.keys(state.pimAlarms?.fired||{}).some(k=>k.startsWith(`${cal}|rust-alarm-fixture|`));
 const persisted=hasFired(settingsState({cmd:'snapshot'}).state);
 const onDisk=await until(()=>{try{return hasFired(JSON.parse(lord.settings.load()||'{}'));}catch(_){return false;}});
 const mirrored=await until(()=>hasFired(settings.get()));
 const oldGet=settings.get;
 settings.get=()=>({...oldGet(),pimAlarms:{fired:{}}});
 await mailRequest('cal-update',{id:cal,name:'PIM alarm fixture updated'});await sleep(700);
 settings.get=oldGet;
 const noJsWrites=jsPimWrites===0;
 const hits=notifyHistory.get().filter(n=>n.title==='PIM alarm fixture');
 const deduplicated=hits.length===1;
 const notice=hits[0],snooze=notice?.actions?.find(a=>a.id==='snooze');
 if(snooze)runAction(notice,snooze);
 const snoozed=await until(()=>calls.some(c=>c.cmd==='snooze'))&&calls.some(c=>c.cmd==='arm'&&c.result?.wait<=60000);
 const image=lord.media.screenshot('screenshots'),saved=await media.saveImage(image,@IMAGE@);media.close(image);
 console.log('pim_alarm-observation '+JSON.stringify({native,nativeTimer,timerWake,noJsTimer,savedEvent,ring,persisted,onDisk,mirrored,noJsWrites,deduplicated,snoozed,saved:!!saved?.ok}));
}
setTimeout(()=>run().catch(error=>console.error('pim_alarm driver: '+(error.stack||error))),100);
"#;
