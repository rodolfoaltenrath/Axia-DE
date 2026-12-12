//! Session mail/PIM requests with the real helper and its readiness descriptor.
#![cfg(target_os = "linux")]
#[path = "support/ui.rs"]
mod ui;

#[test]
#[ignore = "requires built axia-server, axia-maild, axia-media and npm dependencies"]
fn mail_session_drains_real_helper_responses_without_polling_timers() {
    let repo = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).ancestors().nth(2).unwrap();
    let report = ui::run_ui_with_timeout(repo, "mail_wake", DRIVER, "light", 640, "mail-wake.png", 40);
    for flag in ["available", "capability", "lateListener", "replies", "error", "events", "noTimers", "idle", "rearmed", "saved"] {
        assert_eq!(report[flag], true, "{flag}: {report}");
    }
    assert!(report["wakes"].as_u64().unwrap_or(0) > 0, "{report}");
}

#[test]
#[ignore = "requires built compositor and npm dependencies"]
fn isolated_mail_keeps_its_compatibility_transport() {
    let repo = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).ancestors().nth(2).unwrap();
    let report = ui::run_ui_with_timeout(repo, "mail_legacy", LEGACY_DRIVER, "light", 640, "legacy.png", 20);
    for flag in ["reply", "event", "fallback", "saved"] {
        assert_eq!(report[flag], true, "{flag}: {report}");
    }
}

const DRIVER: &str = r#"
import {createElement as h} from 'react';
import {render,View} from '@lordos/runtime';
import {mailAvailable,mailRequest,onMailEvent} from '@ROOT@/sdk/mail.js';
import {media} from '@ROOT@/sdk/media.js';
const sleep=ms=>new Promise(resolve=>setTimeout(resolve,ms));
let polls=0,wakes=0,intervals=0,events=[];
const poll=lord.mail.poll;lord.mail.poll=(...args)=>{polls++;return poll(...args);};
const ready=globalThis.__lordMailReady;globalThis.__lordMailReady=(...args)=>{wakes++;return ready(...args);};
const interval=globalThis.setInterval;globalThis.setInterval=(fn,ms,...args)=>{if(ms===12||ms===500)intervals++;return interval(fn,ms,...args);};
render(h(View,{style:{width:640,height:700,backgroundColor:'#e8e8e8'}}));
async function run(){
 const available=mailAvailable(),capability=lord.mail.eventDriven===true;
 lord.mail.start();await sleep(250);const beforeListener=polls===0;
 const stop=onMailEvent(event=>events.push(event.ev));
 const requests=Array.from({length:40},()=>mailRequest('status'));
 requests.push(mailRequest('cal-list'),mailRequest('book-list'),mailRequest('todo-list'));
 const result=await Promise.all(requests);
 const replies=result.length===43&&result.every(x=>x&&typeof x==='object');
 let error=false;try{await mailRequest('not-a-real-operation');}catch(e){error=!!e.code;}
 await sleep(100);const before=polls;await sleep(700);
 const idle=polls===before,noTimers=intervals===0,gotEvents=events.includes('ready'),lateListener=beforeListener&&gotEvents;
 const lastWakes=wakes;const pong=await mailRequest('ping');const rearmed=pong.ok===true&&wakes>lastWakes;
 stop();const image=lord.media.screenshot('screenshots'),saved=await media.saveImage(image,@IMAGE@);media.close(image);
 console.log('mail_wake-observation '+JSON.stringify({available,capability,lateListener,replies,error,events:gotEvents,noTimers,idle,rearmed,wakes,polls,saved:!!saved?.ok}));
}
setTimeout(()=>run().catch(error=>console.error('mail_wake driver: '+(error.stack||error))),100);
"#;

const LEGACY_DRIVER: &str = r#"
import {createElement as h} from 'react';
import {render,View} from '@lordos/runtime';
import {mailRequest,onMailEvent} from '@ROOT@/sdk/mail.js';
import {media} from '@ROOT@/sdk/media.js';
let emitted=false,events=[],intervals=[];
lord.mail={appMode:true,request:()=>17,poll:()=>{if(emitted)return null;emitted=true;return [{id:17,type:'done',data:{ok:true}},{type:'evt',data:{ev:'pim-changed'}}];}};
const set=globalThis.setInterval;globalThis.setInterval=(fn,ms,...args)=>{intervals.push(ms);return set(fn,ms,...args);};
render(h(View,{style:{width:640,height:700,backgroundColor:'#e8e8e8'}}));
async function run(){
 const stop=onMailEvent(event=>events.push(event.ev));
 const value=await mailRequest('status');stop();
 const image=lord.media.screenshot('screenshots'),saved=await media.saveImage(image,@IMAGE@);media.close(image);
 console.log('mail_legacy-observation '+JSON.stringify({reply:value.ok===true,event:events.includes('pim-changed'),fallback:intervals.includes(12)&&intervals.includes(500),saved:!!saved?.ok}));
}
setTimeout(()=>run().catch(error=>console.error('mail_legacy driver: '+(error.stack||error))),100);
"#;
