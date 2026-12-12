//! Document helper completion delivery through the real session.
#![cfg(target_os = "linux")]
#[path = "support/ui.rs"]
mod ui;

#[test]
#[ignore = "requires built axia-server, axia-doc, axia-media and npm dependencies"]
fn real_document_helper_delivers_without_session_polling() {
    let repo = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).ancestors().nth(2).unwrap();
    let report = ui::run_ui_with_timeout(repo, "doc_ready", DRIVER, "light", 640, "doc-ready.png", 45);
    for flag in ["available", "capability", "blobs", "opened", "rendered", "partial", "cancelled", "error", "idle", "rearmed", "noTimers", "saved"] {
        assert_eq!(report[flag], true, "{flag}: {report}");
    }
    assert!(report["wakes"].as_u64().unwrap_or(0) > 0, "{report}");
}

#[test]
#[ignore = "requires built compositor and npm dependencies"]
fn older_document_host_keeps_polling_and_releases_orphans() {
    let repo = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).ancestors().nth(2).unwrap();
    let report = ui::run_ui_with_timeout(repo, "doc_legacy", LEGACY, "light", 640, "legacy.png", 20);
    for flag in ["done", "parts", "progress", "error", "orphan", "fallback", "saved"] {
        assert_eq!(report[flag], true, "{flag}: {report}");
    }
}

const DRIVER: &str = r#"
import {createElement as h} from 'react';
import {render,View} from '@lordos/runtime';
import {docAvailable,makeTextPdf,releaseBlob,releaseImage} from '@ROOT@/sdk/doc.js';
import {pdf} from '@ROOT@/sdk/pdf.js';
import {media} from '@ROOT@/sdk/media.js';
const sleep=ms=>new Promise(resolve=>setTimeout(resolve,ms));
let polls=0,wakes=0,intervals=0;
const poll=lord.doc.poll;lord.doc.poll=(...args)=>{polls++;return poll(...args);};
const ready=globalThis.__lordDocReady;globalThis.__lordDocReady=(...args)=>{wakes++;return ready(...args);};
const interval=globalThis.setInterval;globalThis.setInterval=(fn,ms,...args)=>{if(ms===8)intervals++;return interval(fn,ms,...args);};
render(h(View,{style:{width:640,height:700,backgroundColor:'#e8e8e8'}}));
async function run(){
 const available=docAvailable(),capability=lord.doc.eventDriven===true;
 const made=await Promise.all(Array.from({length:4},(_,i)=>makeTextPdf({text:'Axia readiness test '+i,title:'Test'})));
 const blobs=made.length===4&&made.every(x=>x.blob>0&&x.size>0);
 const doc=await pdf.open({blob:made[0].blob});const opened=doc.info.pages>=1;
 const img=await doc.render(0,200);const rendered=img.image>0&&img.w>0&&img.h>0;releaseImage(img.image);
 let parts=0;const found=await doc.find('Axia',{},()=>parts++);const partial=parts>0&&found.total>0;
 const pending=Array.from({length:8},()=>doc.render(0,120));
 const cancelledResult=pending[7].then(x=>{releaseImage(x.image);return false;},e=>e.code==='cancelled');doc.cancel(pending[7]);
 const others=await Promise.all(pending.slice(0,7));for(const image of others)releaseImage(image.image);
 const cancelled=await cancelledResult;
 let error=false;try{await doc.render(9999,200);}catch(e){error=!!e.code;}
 const before=polls;await sleep(700);const idle=before===polls;
 const previous=wakes;const sizes=await doc.sizes();const rearmed=wakes>previous&&!!sizes;
 doc.close();for(const b of made)releaseBlob(b.blob);
 const image=lord.media.screenshot('screenshots'),saved=await media.saveImage(image,@IMAGE@);media.close(image);
 console.log('doc_ready-observation '+JSON.stringify({available,capability,blobs,opened,rendered,partial,cancelled,error,idle,rearmed,noTimers:intervals===0,wakes,polls,saved:!!saved?.ok}));
}
setTimeout(()=>run().catch(error=>console.error('doc_ready driver: '+(error.stack||error))),100);
"#;

const LEGACY: &str = r#"
import {createElement as h} from 'react';
import {render,View} from '@lordos/runtime';
import {waitFor} from '@ROOT@/sdk/doc.js';
import {media} from '@ROOT@/sdk/media.js';
let sent=false,intervals=0,released=[];
lord.doc={pending:()=>0,release:id=>released.push(id),blobRelease:id=>released.push(id),poll:()=>{
 if(sent)return null;sent=true;return [{sid:1,req:1,type:'part',data:{n:2}},{sid:1,req:1,type:'prog',data:{n:3}},{sid:1,req:1,type:'done',data:{ok:true}},{sid:1,req:2,type:'err',data:{error:'corrupt'}},{sid:1,req:3,type:'img',image:12},{sid:1,req:4,type:'blob',blob:13}];}};
const interval=globalThis.setInterval;globalThis.setInterval=(fn,ms,...args)=>{if(ms===8)intervals++;return interval(fn,ms,...args);};
render(h(View,{style:{width:640,height:700,backgroundColor:'#e8e8e8'}}));
async function run(){
 let parts=0,progress=0;
 const good=waitFor(1,1,{onPart:d=>parts=d.n,onProgress:d=>progress=d.n});
 const bad=waitFor(1,2).then(()=>false,e=>e.code==='corrupt');
 const value=await good,error=await bad,done=value.ok===true,orphan=released.includes(12)&&released.includes(13),fallback=intervals===1;
 const image=lord.media.screenshot('screenshots'),saved=await media.saveImage(image,@IMAGE@);media.close(image);
 console.log('doc_legacy-observation '+JSON.stringify({done,parts:parts===2,progress:progress===3,error,orphan,fallback,saved:!!saved?.ok}));
}
setTimeout(()=>run().catch(error=>console.error('doc_legacy driver: '+(error.stack||error))),100);
"#;
