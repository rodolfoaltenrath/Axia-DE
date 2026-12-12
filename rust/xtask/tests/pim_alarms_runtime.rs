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
        "savedEvent",
        "ring",
        "persisted",
        "deduplicated",
        "snoozed",
        "saved",
    ] {
        assert_eq!(report[flag], true, "{flag}: {report}");
    }
}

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
 const original=lord.mail.alarmSchedule;
 lord.mail.alarmSchedule=(input)=>{const result=original(input);calls.push({cmd:JSON.parse(input).cmd,result});return result;};
 lord.mail.start();startReminders();
 const created=await mailRequest('cal-create',{name:'PIM alarm fixture'}),cal=created.uid;
 const start=Date.now()-2000;
 const item=await mailRequest('ev-save',{cal,event:{uid:'rust-alarm-fixture',title:'PIM alarm fixture',start,end:start+3600000,alarms:[0]}});
 const savedEvent=item.ok===true;
 const ring=await until(()=>notifyHistory.get().some(n=>n.title==='PIM alarm fixture'));
 const persisted=Object.keys(settings.get().pimAlarms?.fired||{}).some(k=>k.startsWith(`${cal}|rust-alarm-fixture|`));
 await mailRequest('cal-update',{id:cal,name:'PIM alarm fixture updated'});await sleep(700);
 const hits=notifyHistory.get().filter(n=>n.title==='PIM alarm fixture');
 const deduplicated=hits.length===1;
 const notice=hits[0],snooze=notice?.actions?.find(a=>a.id==='snooze');
 if(snooze)runAction(notice,snooze);
 const snoozed=await until(()=>calls.some(c=>c.cmd==='snooze'))&&calls.some(c=>c.cmd==='arm'&&c.result?.wait<=60000);
 const image=lord.media.screenshot('screenshots'),saved=await media.saveImage(image,@IMAGE@);media.close(image);
 console.log('pim_alarm-observation '+JSON.stringify({native,savedEvent,ring,persisted,deduplicated,snoozed,saved:!!saved?.ok}));
}
setTimeout(()=>run().catch(error=>console.error('pim_alarm driver: '+(error.stack||error))),100);
"#;
