//! Printing and scanner completion delivery in a real headless session.
#![cfg(target_os = "linux")]
#[path = "support/ui.rs"]
mod ui;

#[test]
#[ignore = "requires built axia-server, axia-media and npm dependencies"]
fn real_print_workers_deliver_without_session_polling_timers() {
    let repo = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).ancestors().nth(2).unwrap();
    let report = ui::run_ui_with_timeout(repo, "print_ready", DRIVER, "light", 640, "print-ready.png", 35);
    for flag in ["capability", "replies", "idle", "rearmed", "noTimers", "saved"] {
        assert_eq!(report[flag], true, "{flag}: {report}");
    }
    assert!(report["wakes"].as_u64().unwrap_or(0) > 0, "{report}");
}

#[test]
#[ignore = "requires built axia-server, axia-media and npm dependencies"]
fn older_print_host_retains_polling_fallback() {
    let repo = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).ancestors().nth(2).unwrap();
    let report = ui::run_ui_with_timeout(repo, "print_legacy", LEGACY, "light", 640, "legacy.png", 20);
    for flag in ["reply", "error", "fallback", "saved"] {
        assert_eq!(report[flag], true, "{flag}: {report}");
    }
}

const DRIVER: &str = r#"
import {createElement as h} from 'react';
import {render,View} from '@lordos/runtime';
import {print} from '@ROOT@/sdk/print.js';
import {media} from '@ROOT@/sdk/media.js';
const sleep=ms=>new Promise(resolve=>setTimeout(resolve,ms));
let polls=0,wakes=0,intervals=0;
const poll=lord.print.poll;lord.print.poll=(...args)=>{polls++;return poll(...args);};
const ready=globalThis.__lordPrintReady;globalThis.__lordPrintReady=(...args)=>{wakes++;return ready(...args);};
const interval=globalThis.setInterval;globalThis.setInterval=(fn,ms,...args)=>{if(ms===50)intervals++;return interval(fn,ms,...args);};
render(h(View,{style:{width:640,height:700,backgroundColor:'#e8e8e8'}}));
const settled=p=>p.then(data=>({done:true,data}),error=>({done:true,error:!!error}));
async function run(){
 const capability=lord.print.eventDriven===true;
 const values=await Promise.all([settled(print.printers()),settled(print.jobs()),settled(print.printers()),settled(print.jobs()),settled(print.printers()),settled(print.jobs())]);
 const replies=values.length===6&&values.every(v=>v.done&&(v.data!=null||v.error));
 const before=polls;await sleep(700);const idle=polls===before;
 const previous=wakes;const again=await settled(print.jobs());const rearmed=again.done&&wakes>previous;
 const image=lord.media.screenshot('screenshots'),saved=await media.saveImage(image,@IMAGE@);media.close(image);
 console.log('print_ready-observation '+JSON.stringify({capability,replies,idle,rearmed,noTimers:intervals===0,wakes,polls,saved:!!saved?.ok}));
}
setTimeout(()=>run().catch(error=>console.error('print_ready driver: '+(error.stack||error))),100);
"#;

const LEGACY: &str = r#"
import {createElement as h} from 'react';
import {render,View} from '@lordos/runtime';
import {print} from '@ROOT@/sdk/print.js';
import {media} from '@ROOT@/sdk/media.js';
let next=0,queue=[],intervals=0;
lord.print={printers:()=>{queue.push({id:++next,ok:true,data:{printers:[]}});return next;},jobs:()=>{queue.push({id:++next,ok:false,data:{error:'no-cups'}});return next;},poll:()=>queue.splice(0)};
const interval=globalThis.setInterval;globalThis.setInterval=(fn,ms,...args)=>{if(ms===50)intervals++;return interval(fn,ms,...args);};
render(h(View,{style:{width:640,height:700,backgroundColor:'#e8e8e8'}}));
async function run(){
 const p=print.printers(),j=print.jobs().then(()=>false,e=>e.code==='no-cups');
 const data=await p;const reply=Array.isArray(data.printers),error=await j,fallback=intervals===1;
 const image=lord.media.screenshot('screenshots'),saved=await media.saveImage(image,@IMAGE@);media.close(image);
 console.log('print_legacy-observation '+JSON.stringify({reply,error,fallback,saved:!!saved?.ok}));
}
setTimeout(()=>run().catch(error=>console.error('print_legacy driver: '+(error.stack||error))),100);
"#;
