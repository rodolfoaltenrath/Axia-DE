//! Path-based print previews open and close a confined PDF session in Rust.
#![cfg(target_os = "linux")]
#[path = "support/ui.rs"] mod ui;

#[test]
#[ignore = "requires built axia-server, axia-doc and npm ci"]
fn native_open_preserves_preview_sdk_requests_and_session_lifetime() {
    let repo=std::path::Path::new(env!("CARGO_MANIFEST_DIR")).ancestors().nth(2).unwrap();
    for mode in ["light","dark"] {
      for variant in ["native","previous"] {
        let driver=DRIVER.replace("@VARIANT@",variant);
        let report=ui::run_ui_with_capture_timeout(repo,"print_document",&driver,mode,1000,"second.png",60,|path| {
            let first=image::open(path.parent().unwrap().join("first.png")).unwrap().to_rgba8();
            let second=image::open(path).unwrap().to_rgba8();
            assert!(first.pixels().filter(|p|p[0]>180&&p[1]<80&&p[2]<80).count()>1000,"{mode}/{variant} first page");
            assert!(second.pixels().filter(|p|p[1]>150&&p[0]<80&&p[2]<80).count()>1000,"{mode}/{variant} second page");
        });
        for flag in ["opened","coexist","navigation","written","closed","cancelled","invalid","routing","saved"] {
            assert_eq!(report[flag],true,"{mode}/{variant}/{flag}: {report}");
        }
      }
    }
}

const DRIVER:&str=r#"
import {createElement as h} from 'react';
import {render,View} from '@lordos/runtime';
import {PrintDialog} from '@ROOT@/sdk/printdialog.jsx';
import {print,printRequest} from '@ROOT@/sdk/print.js';
import {pdf} from '@ROOT@/sdk/pdf.js';
import {request as docRequest} from '@ROOT@/sdk/doc.js';
import {media} from '@ROOT@/sdk/media.js';
import {locale,t} from '@ROOT@/sdk/i18n.js';
const sleep=ms=>new Promise(resolve=>setTimeout(resolve,ms));
locale.set({...locale.get(),lang:'en'});
const home=lord.fs.home(),path=home+'/native-open.pdf';
{
 const page=c=>c+' rg 60 200 400 400 re f\n',stream=c=>'<</Length '+c.length+'>>\nstream\n'+c+'endstream';
 const objects=['<</Type/Catalog/Pages 2 0 R>>','<</Type/Pages/Kids[3 0 R 5 0 R]/Count 2>>',
  '<</Type/Page/Parent 2 0 R/MediaBox[0 0 612 792]/Resources<<>>/Contents 4 0 R>>',stream(page('0.9 0.1 0.1')),
  '<</Type/Page/Parent 2 0 R/MediaBox[0 0 612 500]/Resources<<>>/Contents 6 0 R>>',stream(page('0.1 0.8 0.1'))];
 let data='%PDF-1.4\n',offsets=[];for(let i=0;i<objects.length;i++){offsets.push(data.length);data+=(i+1)+' 0 obj\n'+objects[i]+'\nendobj\n';}
 const xref=data.length;data+='xref\n0 '+(objects.length+1)+'\n0000000000 65535 f \n'+offsets.map(o=>String(o).padStart(10,'0')+' 00000 n \n').join('')+'trailer\n<</Size '+(objects.length+1)+'/Root 1 0 R>>\nstartxref\n'+xref+'\n%%EOF\n';
 lord.fs.write(path,data);lord.fs.write(home+'/broken.pdf','not a pdf');
}
let options=0,preview=0,sid=0,jsOpens=0,failed=false,answer=null,unmounted=new Set();
const launcher=lord.launcher.request;lord.launcher.request=raw=>{const input=JSON.parse(raw),reply=launcher.call(lord.launcher,raw);
 if(input.op==='printDialog'&&input.cmd==='capabilities'){reply.nativeFrame=false;reply.nativeResidentDocument=false;reply.nativePrepare=false;reply.nativePrinters=false;if('@VARIANT@'==='previous')reply.nativeOpenPath=false;}return reply;};
const mount=lord.nativeViews.mount;lord.nativeViews.mount=(node,id,...args)=>{const h=mount(node,id,...args);if(id==='shell:print-options')options=h;if(id==='shell:print-preview')preview=h;return h;};
const unmount=lord.nativeViews.unmount;lord.nativeViews.unmount=h=>{unmounted.add(h);return unmount(h);};
const take=lord.nativeViews.take;lord.nativeViews.take=h=>{const events=take(h);if(h===options)for(const event of events||[])if(event.kind==='printDocument'&&!event.pending){if(event.ok)sid=event.sid;else failed=true;}return events;};
const open=pdf.open;pdf.open=async(...args)=>{jsOpens++;const doc=await open(...args);sid=doc.sid;return doc;};
print.printers=async()=>({printers:[],default:null});
render(h(View,{style:{width:1000,height:700,backgroundColor:'#eee'}},h(PrintDialog)));
const show=(p)=>{answer=null;printRequest.set({source:{path:p,title:'Native open'},resolve(value){answer=value;}});};
async function until(fn,name){for(let i=0;i<800&&!fn();i++)await sleep(25);if(!fn())throw Error('timeout '+name+' '+JSON.stringify({options,preview,sid,jsOpens,failed,stats:lord.doc.stats()}));}
async function snapshot(path){await sleep(150);const id=lord.media.screenshot('screenshots'),saved=await media.saveImage(id,path);media.close(id);return !!saved?.ok;}
async function run(){
 show(path);await until(()=>sid&&preview&&lord.doc.stats().imageBytes>0&&lord.nativeViews.findText(preview,'1 of 2'),'open');
 const opened=true,first=await snapshot(home+'/first.png'),firstBytes=lord.doc.stats().imageBytes,info=await docRequest(sid,'pageinfo',{page:0}),coexist=!!info,oldSid=sid;
 const node=lord.nativeViews.findText(preview,'›'),[x,y,w,h]=lord.getLayout(node);
 for(const type of ['down','up']){const target=lord.nativeViews.pointer(type,lord.nativeViews.hitTest(x+w/2,y+h/2),x+w/2,y+h/2,0);__lordEvent(type,target,x+w/2,y+h/2,0);}__lordNativeView();
 await until(()=>lord.nativeViews.findText(preview,'2 of 2')&&lord.doc.stats().imageBytes>0&&lord.doc.stats().imageBytes<firstBytes,'second page');
 const second=await snapshot(@IMAGE@),navigation=!!lord.nativeViews.findText(preview,'2 of 2'),oldOptions=options;
 lord.nativeViews.action(options,{action:['go']});__lordNativeView();await until(()=>answer?.saved,'save from opened session');
 const written=lord.fs.read(answer.saved).startsWith('%PDF-');
 await until(()=>unmounted.has(oldOptions)&&lord.doc.stats().imageBytes===0&&lord.doc.stats().pending===0,'close');
 const closed=lord.doc.request(oldSid,'pageinfo','{}',0,1000)<0,routing='@VARIANT@'==='native'?jsOpens===0:jsOpens===1;
 show(path);await until(()=>options!==oldOptions,'reopen');const cancelOptions=options;printRequest.set(null);
 await until(()=>unmounted.has(cancelOptions)&&lord.doc.stats().pending===0&&lord.doc.stats().imageBytes===0,'cancel while opening');const cancelled=true;
 await sleep(100);const before=options;failed=false;show(home+'/broken.pdf');
 await until(()=>options!==before&&lord.nativeViews.findText(options,t('print.cantPrepare')),'invalid PDF');const invalid=true;
 printRequest.set(null);await until(()=>lord.doc.stats().pending===0,'invalid cleanup');
 console.log('print_document-observation '+JSON.stringify({opened,coexist,navigation,written,closed,cancelled,invalid,routing,saved:first&&second}));
}
setTimeout(()=>run().catch(e=>console.error('print document: '+e.message+' '+(e.stack||e))),100);
"#;
