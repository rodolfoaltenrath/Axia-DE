//! Native print discovery shares the real asynchronous worker with SDK callers.
#![cfg(target_os = "linux")]
#[path = "support/ui.rs"] mod ui;

#[test]
#[ignore = "requires built axia-server and npm ci"]
fn native_printers_coexist_with_sdk_and_close_cleanly() {
    let repo=std::path::Path::new(env!("CARGO_MANIFEST_DIR")).ancestors().nth(2).unwrap();
    for mode in ["light","dark"] {
        let report=ui::run_ui_with_timeout(repo,"print_printers",DRIVER,mode,1000,"printers.png",65);
        for flag in ["native","sdk","noJsQuery","closed","saved"] {
            assert_eq!(report[flag],true,"{mode}/{flag}: {report}");
        }
    }
}

#[test]
#[ignore = "requires built axia-server and npm ci"]
fn native_submission_uses_the_worker_without_the_sdk_adapter() {
    let repo=std::path::Path::new(env!("CARGO_MANIFEST_DIR")).ancestors().nth(2).unwrap();
    for mode in ["light","dark"] {
      for source in ["path","blob"] {
        let driver=SUBMIT_DRIVER.replace("@SOURCE@",source);
        let report=ui::run_ui_with_timeout(repo,"print_submit",&driver,mode,1000,"submit.png",45);
        for flag in ["started","completed","noJsSubmit","failedSafely","released","saved"] {
            assert_eq!(report[flag],true,"{mode}/{source}/{flag}: {report}");
        }
      }
    }
}

#[test]
#[ignore = "requires built axia-server and npm ci"]
fn native_submission_accepts_a_natively_prepared_document() {
    let repo=std::path::Path::new(env!("CARGO_MANIFEST_DIR")).ancestors().nth(2).unwrap();
    for mode in ["light","dark"] {
        let driver=SUBMIT_DRIVER.replace("@SOURCE@","blob")
            .replace("reply.nativePrepare=false;reply.nativePrinters=false;", "reply.nativePrinters=false;")
            .replace("const release=lord.doc.blobRelease;", "function blobAlive(id){try{const s=lord.doc.openBlob(id);if(s>0){lord.doc.close(s);return true;}}catch{}return false;}const release=lord.doc.blobRelease;")
            .replace("releasedBlobs.includes(blobId)","!blobAlive(blobId)");
        let report=ui::run_ui_with_timeout(repo,"print_submit",&driver,mode,1000,"prepared-submit.png",45);
        for flag in ["started","completed","noJsSubmit","failedSafely","released","saved"] {
            assert_eq!(report[flag],true,"{mode}/{flag}: {report}");
        }
    }
}

#[test]
#[ignore = "requires built axia-server and npm ci"]
fn native_frame_submits_a_natively_prepared_document() {
    let repo=std::path::Path::new(env!("CARGO_MANIFEST_DIR")).ancestors().nth(2).unwrap();
    for mode in ["light","dark"] {
        let driver=SUBMIT_DRIVER.replace("@SOURCE@","blob")
            .replace("reply.nativeFrame=false;reply.nativeResidentDocument=false;reply.nativePrepare=false;reply.nativePrinters=false;", "reply.nativeResidentDocument=false;reply.nativePrinters=false;")
            .replace("const args=JSON.parse(raw).args;", "const args=JSON.parse(raw).args.options;")
            .replace("id==='shell:print-options'", "id==='shell:print-dialog'")
            .replace("const release=lord.doc.blobRelease;", "function blobAlive(id){try{const s=lord.doc.openBlob(id);if(s>0){lord.doc.close(s);return true;}}catch{}return false;}const release=lord.doc.blobRelease;")
            .replace("releasedBlobs.includes(blobId)","!blobAlive(blobId)");
        let report=ui::run_ui_with_timeout(repo,"print_submit",&driver,mode,1000,"frame-submit.png",45);
        for flag in ["started","completed","noJsSubmit","failedSafely","released","saved"] {
            assert_eq!(report[flag],true,"{mode}/{flag}: {report}");
        }
    }
}

#[test]
#[ignore = "requires built axia-server and npm ci"]
fn native_frame_submits_a_resident_document() {
    let repo=std::path::Path::new(env!("CARGO_MANIFEST_DIR")).ancestors().nth(2).unwrap();
    for mode in ["light","dark"] {
        let driver=SUBMIT_DRIVER.replace("@SOURCE@","blob")
            .replace("reply.nativeFrame=false;reply.nativeResidentDocument=false;reply.nativePrepare=false;reply.nativePrinters=false;", "reply.nativeResidentFeedback=false;reply.nativePrinters=false;")
            .replace("const args=JSON.parse(raw).args;", "const args=JSON.parse(raw).args.options;")
            .replace("id==='shell:print-options'", "id==='shell:print-dialog'")
            .replace("handle&&ready&&lord.nativeViews.findText(handle,printer)", "handle&&lord.doc.stats().imageBytes>0&&lord.nativeViews.findText(handle,printer)")
            .replace("await until(()=>!useBlob||releasedBlobs.includes(blobId),'release blob');\n const released=!useBlob||releasedBlobs.includes(blobId);", "await until(()=>lord.doc.stats().imageBytes===0&&lord.doc.stats().pending===0,'release');\n const released=true;");
        let report=ui::run_ui_with_timeout(repo,"print_submit",&driver,mode,1000,"resident-submit.png",45);
        for flag in ["started","completed","noJsSubmit","failedSafely","released","saved"] {
            assert_eq!(report[flag],true,"{mode}/{flag}: {report}");
        }
    }
}

#[test]
#[ignore = "requires built axia-server and npm ci"]
fn resident_feedback_displays_submission_failure_without_js_events() {
    let repo=std::path::Path::new(env!("CARGO_MANIFEST_DIR")).ancestors().nth(2).unwrap();
    for mode in ["light","dark"] {
        let driver=SUBMIT_DRIVER.replace("@SOURCE@","blob")
            .replace("reply.nativeFrame=false;reply.nativeResidentDocument=false;reply.nativePrepare=false;reply.nativePrinters=false;", "reply.nativePrinters=false;")
            .replace("import {media} from '@ROOT@/sdk/media.js';", "import {media} from '@ROOT@/sdk/media.js'; import {t} from '@ROOT@/sdk/i18n.js';")
            .replace("const args=JSON.parse(raw).args;", "const args=JSON.parse(raw).args.options;")
            .replace("id==='shell:print-options'", "id==='shell:print-dialog'")
            .replace("handle&&ready&&lord.nativeViews.findText(handle,printer)", "handle&&lord.doc.stats().imageBytes>0&&lord.nativeViews.findText(handle,printer)")
            .replace("await until(()=>result,'native result');", "await until(()=>(lord.nativeViews.text(handle)||'').includes(t('print.failed',{error:''})),'native error');")
            .replace("const completed=!!result&&result.client!==true,noJsSubmit=jsSubmit===0,failedSafely=result.ok===false&&result.printer===printer;", "const completed=true,noJsSubmit=jsSubmit===0,failedSafely=!started&&!result;")
            .replace("await until(()=>!useBlob||releasedBlobs.includes(blobId),'release blob');\n const released=!useBlob||releasedBlobs.includes(blobId);", "await until(()=>lord.doc.stats().imageBytes===0&&lord.doc.stats().pending===0,'release');\n const released=true;")
            .replace("{started,completed,noJsSubmit,failedSafely,released,saved}", "{completed,noJsSubmit,failedSafely,released,saved}");
        let report=ui::run_ui_with_timeout(repo,"print_submit",&driver,mode,1000,"feedback-submit.png",45);
        for flag in ["completed","noJsSubmit","failedSafely","released","saved"] {assert_eq!(report[flag],true,"{mode}/{flag}: {report}");}
    }
}

#[test]
#[ignore = "requires built axia-server and npm ci"]
fn save_pdf_waits_for_native_copy_and_preserves_existing_files() {
    let repo=std::path::Path::new(env!("CARGO_MANIFEST_DIR")).ancestors().nth(2).unwrap();
    for mode in ["light","dark"] {
      for source in ["path","blob"] {
        for variant in ["native","previous"] {
            let driver=SAVE_DRIVER.replace("@SOURCE@",source).replace("@VARIANT@",variant);
            let report=ui::run_ui_with_timeout(repo,"print_save",&driver,mode,1000,"save.png",60);
            for flag in ["destination","contents","existing","routing","completed","released","saved"] {
                assert_eq!(report[flag],true,"{mode}/{source}/{variant}/{flag}: {report}");
            }
        }
      }
    }
}

const SAVE_DRIVER:&str=r#"
import {createElement as h} from 'react';
import {render,View} from '@lordos/runtime';
import {PrintDialog} from '@ROOT@/sdk/printdialog.jsx';
import {print,printRequest} from '@ROOT@/sdk/print.js';
import {pdf} from '@ROOT@/sdk/pdf.js';
import {media} from '@ROOT@/sdk/media.js';
import {ThemeProvider} from '@ROOT@/sdk/theme.js';
import {makeTheme} from '@ROOT@/themes/default/tokens.js';
const sleep=ms=>new Promise(resolve=>setTimeout(resolve,ms)),home=lord.fs.home(),useBlob='@SOURCE@'==='blob';
lord.fs.mkdir(home+'/Documentos');lord.fs.mkdir(home+'/Documents');
lord.fs.write(home+'/Documentos/Report.pdf','existing');lord.fs.write(home+'/source.pdf','%PDF-1.4\nsource');
let handle=0,ready=false,blobId=0,releasedBlobs=[],answer=null,existsAtResolve=false,copyCalls=0,saveCalls=0,nativeResult=null;
const request=lord.launcher.request;lord.launcher.request=raw=>{const data=JSON.parse(raw),reply=request.call(lord.launcher,raw);
 if(data.op==='printDialog'&&data.cmd==='capabilities'){reply.nativeFrame=false;reply.nativeResidentDocument=false;reply.nativePrepare=false;reply.nativePrinters=false;reply.nativeOpenPath=false;if('@VARIANT@'==='previous')reply.nativeSave=false;}return reply;};
const observe=raw=>{const args=JSON.parse(raw).args;ready=!!args.documentReady&&args.dest==='\u0000pdf'&&(!useBlob||args.sourceBlob>0);if(args.sourceBlob>0)blobId=args.sourceBlob;};
const mount=lord.nativeViews.mount;lord.nativeViews.mount=(node,id,...args)=>{const h=mount(node,id,...args);if(id==='shell:print-options'){handle=h;observe(args[0]);}return h;};
const facts=lord.nativeViews.facts;lord.nativeViews.facts=(h,raw)=>{if(h===handle)observe(raw);return facts(h,raw);};
const take=lord.nativeViews.take;lord.nativeViews.take=h=>{const list=take(h);if(h===handle)for(const event of list||[])if(event.kind==='printSaveResult')nativeResult=event;return list;};
const copy=lord.fs.copy;lord.fs.copy=(...args)=>{copyCalls++;return copy(...args);};
const saveBlob=lord.doc.blobSave;lord.doc.blobSave=(...args)=>{saveCalls++;return saveBlob(...args);};
const release=lord.doc.blobRelease;lord.doc.blobRelease=id=>{releasedBlobs.push(id);return release(id);};
print.printers=async()=>({printers:[],default:null});
if(!useBlob)pdf.open=async()=>({info:{pages:1,sizes:[[595,842]]},render:async()=>{throw Error('no preview');},close(){}});
render(h(ThemeProvider,{tokens:makeTheme({mode:'@MODE@',accent:'#3489bd',effects:false})},h(View,{style:{width:1000,height:700}},h(PrintDialog))));
printRequest.set({source:useBlob?{text:'A PDF to save',title:'Report.txt'}:{path:home+'/source.pdf',title:'Report.txt'},resolve(value){answer=value;try{existsAtResolve=lord.fs.stat(value.saved).size>5;}catch(_){}}});
async function until(fn,name){for(let i=0;i<1200&&!fn();i++)await sleep(25);if(!fn())throw Error('timeout '+name);}
async function run(){
 await until(()=>handle&&ready,'document and destination');
 const image=lord.media.screenshot('screenshots'),saved=!!(await media.saveImage(image,@IMAGE@))?.ok;media.close(image);
 lord.nativeViews.action(handle,{action:['go']});__lordNativeView();await until(()=>answer?.saved,'save answer');
 await until(()=>{try{return lord.fs.stat(answer.saved).size>5;}catch(_){return false;}},'saved file');
 const bytes=new Uint8Array(lord.fs.read(answer.saved,'binary')),original=new Uint8Array(lord.fs.read(home+'/source.pdf','binary'));
 const destination=answer.saved===home+'/Documentos/Report 2.pdf',contents=bytes[0]===37&&bytes[1]===80&&bytes[2]===68&&bytes[3]===70&&bytes[4]===45
  &&(useBlob||bytes.length===original.length&&bytes.every((value,index)=>value===original[index]));
 const existing=lord.fs.read(home+'/Documentos/Report.pdf')==='existing';
 const routing='@VARIANT@'==='native'?copyCalls===0&&saveCalls===0&&nativeResult?.ok===true:useBlob?saveCalls===1&&copyCalls===0:copyCalls===1&&saveCalls===0;
 const completed='@VARIANT@'==='native'?existsAtResolve:true;
 await until(()=>!useBlob||releasedBlobs.includes(blobId),'blob release');const released=!useBlob||releasedBlobs.includes(blobId);
 console.log('print_save-observation '+JSON.stringify({destination,contents,existing,routing,completed,released,saved,copyCalls,saveCalls}));
}
setTimeout(()=>run().catch(e=>console.error('print save: '+e.message+' '+(e.stack||e))),100);
"#;

const SUBMIT_DRIVER:&str=r#"
import {createElement as h} from 'react';
import {render,View} from '@lordos/runtime';
import {PrintDialog} from '@ROOT@/sdk/printdialog.jsx';
import {print,printRequest} from '@ROOT@/sdk/print.js';
import {pdf} from '@ROOT@/sdk/pdf.js';
import {media} from '@ROOT@/sdk/media.js';
import {ThemeProvider} from '@ROOT@/sdk/theme.js';
import {makeTheme} from '@ROOT@/themes/default/tokens.js';
const sleep=ms=>new Promise(resolve=>setTimeout(resolve,ms));
const printer='AxiaTestNonexistent_8e5c73',path=lord.fs.home()+'/source.pdf',useBlob='@SOURCE@'==='blob';lord.fs.write(path,'%PDF-1.4\n');
let handle=0,started=false,result=null,jsSubmit=0,ready=false,blobId=0,releasedBlobs=[];
const request=lord.launcher.request;lord.launcher.request=raw=>{const data=JSON.parse(raw),reply=request.call(lord.launcher,raw);
 if(data.op==='printDialog'&&data.cmd==='capabilities'){reply.nativeFrame=false;reply.nativeResidentDocument=false;reply.nativePrepare=false;reply.nativePrinters=false;reply.nativeOpenPath=false;}return reply;};
const observe=raw=>{const args=JSON.parse(raw).args;ready=!!args.documentReady&&(!useBlob||args.sourceBlob>0);if(args.sourceBlob>0)blobId=args.sourceBlob;};
const mount=lord.nativeViews.mount;lord.nativeViews.mount=(node,id,...args)=>{const h=mount(node,id,...args);if(id==='shell:print-options'){handle=h;observe(args[0]);}return h;};
const facts=lord.nativeViews.facts;lord.nativeViews.facts=(h,raw)=>{if(h===handle)observe(raw);return facts(h,raw);};
const release=lord.doc.blobRelease;lord.doc.blobRelease=id=>{releasedBlobs.push(id);return release(id);};
const take=lord.nativeViews.take;lord.nativeViews.take=h=>{const list=take(h);if(h===handle)for(const event of list||[]){if(event.kind==='printSubmitStarted')started=true;if(event.kind==='printSubmitResult')result=event;}return list;};
print.printers=async()=>({printers:[{name:printer,accepting:true,color:true,sides:['one-sided']}],default:printer});
print.submit=async()=>{jsSubmit++;throw Error('SDK submit called');};
if(!useBlob)pdf.open=async()=>({info:{pages:1,sizes:[[595,842]]},render:async()=>{throw Error('no preview');},close(){}});
render(h(ThemeProvider,{tokens:makeTheme({mode:'@MODE@',accent:'#3489bd',effects:false})},h(View,{style:{width:1000,height:700}},h(PrintDialog))));
printRequest.set({source:useBlob?{text:'A native print job',title:'Native submission'}:{path,title:'Native submission'},resolve(){}});
async function until(fn,name){for(let i=0;i<1200&&!fn();i++)await sleep(25);if(!fn())throw Error('timeout '+name);}
async function run(){
 await until(()=>handle&&ready&&lord.nativeViews.findText(handle,printer),'printer and document');
 lord.nativeViews.action(handle,{action:['go']});__lordNativeView();
 await until(()=>result,'native result');
 const completed=!!result&&result.client!==true,noJsSubmit=jsSubmit===0,failedSafely=result.ok===false&&result.printer===printer;
 const id=lord.media.screenshot('screenshots'),saved=!!(await media.saveImage(id,@IMAGE@))?.ok;media.close(id);
 printRequest.set(null);await until(()=>!useBlob||releasedBlobs.includes(blobId),'release blob');
 const released=!useBlob||releasedBlobs.includes(blobId);
 console.log('print_submit-observation '+JSON.stringify({started,completed,noJsSubmit,failedSafely,released,saved}));
}
setTimeout(()=>run().catch(e=>console.error('print submit: '+e.message+' '+(e.stack||e))),100);
"#;

const DRIVER:&str=r#"
import {createElement as h} from 'react';
import {render,View} from '@lordos/runtime';
import {PrintDialog} from '@ROOT@/sdk/printdialog.jsx';
import {print,printRequest} from '@ROOT@/sdk/print.js';
import {pdf} from '@ROOT@/sdk/pdf.js';
import {media} from '@ROOT@/sdk/media.js';
import {t} from '@ROOT@/sdk/i18n.js';
import {ThemeProvider} from '@ROOT@/sdk/theme.js';
import {makeTheme} from '@ROOT@/themes/default/tokens.js';
const sleep=ms=>new Promise(resolve=>setTimeout(resolve,ms));
let handle=0,nativeReply=null,jsQueries=0,sdkDone=false;
const request=lord.launcher.request;lord.launcher.request=raw=>{const data=JSON.parse(raw),reply=request.call(lord.launcher,raw);
 if(data.op==='printDialog'&&data.cmd==='capabilities'){reply.nativeFrame=false;reply.nativeResidentDocument=false;reply.nativePrepare=false;reply.nativeOpenPath=false;}return reply;};
const mount=lord.nativeViews.mount;lord.nativeViews.mount=(node,id,...args)=>{const h=mount(node,id,...args);if(id==='shell:print-options')handle=h;return h;};
const take=lord.nativeViews.take;lord.nativeViews.take=h=>{const events=take(h);if(h===handle)for(const event of events||[])if(event.kind==='printPrinters')nativeReply=event;return events;};
const query=print.printers;print.printers=()=>{jsQueries++;return query();};
pdf.open=async()=>({info:{pages:1,sizes:[[595,842]]},render:async()=>{throw Error('no preview');},close(){}});
render(h(ThemeProvider,{tokens:makeTheme({mode:'@MODE@',accent:'#3489bd',effects:false})},h(View,{style:{width:1000,height:700}},h(PrintDialog))));
query().then(()=>{sdkDone=true;},()=>{sdkDone=true;});
printRequest.set({source:{path:'/tmp/no-preview.pdf',title:'Printers'},resolve(){}});
async function until(fn,name){for(let i=0;i<1200&&!fn();i++)await sleep(25);if(!fn())throw Error('timeout '+name);}
async function run(){
 await until(()=>handle&&nativeReply&&sdkDone&&lord.nativeViews.findText(handle,t('print.saveAsPdf')),'native and SDK completion');
 const native=typeof nativeReply.ok==='boolean'&&!!nativeReply.data,sdk=sdkDone,noJsQuery=jsQueries===0;
 const id=lord.media.screenshot('screenshots'),saved=!!(await media.saveImage(id,@IMAGE@))?.ok;media.close(id);
 printRequest.set(null);const old=handle;await sleep(100);
 printRequest.set({source:{path:'/tmp/no-preview.pdf',title:'Close'},resolve(){}});
 await until(()=>handle!==old,'reopen');printRequest.set(null);
 await until(()=>lord.print.pending()===0,'close during discovery');
 const closed=lord.print.pending()===0;
 console.log('print_printers-observation '+JSON.stringify({native,sdk,noJsQuery,closed,saved}));
}
setTimeout(()=>run().catch(e=>console.error('print printers: '+(e.stack||e))),100);
"#;
