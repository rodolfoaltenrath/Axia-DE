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
