//! The native print preview copies real pixels from the confined PDF helper.
#![cfg(target_os = "linux")]
#[path = "support/ui.rs"] mod ui;

#[test]
#[ignore = "requires built axia-server, axia-doc and npm ci"]
fn native_print_preview_renders_and_releases_real_pdf_pages() {
    let repo=std::path::Path::new(env!("CARGO_MANIFEST_DIR")).ancestors().nth(2).unwrap();
    for mode in ["light","dark"] {
      for variant in ["native","render","previous"] {
        let driver=DRIVER.replace("@VARIANT@",variant);
        let report=ui::run_ui_with_capture_timeout(repo,"print_preview",&driver,mode,1000,"second.png",45,|path| {
            let first=image::open(path.parent().unwrap().join("first.png")).unwrap().to_rgba8();
            let second=image::open(path).unwrap().to_rgba8();
            let red=first.pixels().filter(|p|p[0]>180&&p[1]<80&&p[2]<80).count();
            let green=second.pixels().filter(|p|p[1]>150&&p[0]<80&&p[2]<80).count();
            assert!(red>1000,"{mode}/{variant}: first page not visible ({red})");
            assert!(green>1000,"{mode}/{variant}: second page not visible ({green})");
        });
        for flag in ["opened","first","second","released","closed","cancelled","coexist","routing","geometry","saved"] {
            assert_eq!(report[flag],true,"{mode}/{variant}/{flag}: {report}");
        }
      }
    }
}

#[test]
#[ignore = "requires built axia-server, axia-doc and npm ci"]
fn native_frame_navigates_and_resizes_real_pdf_pages() {
    let repo=std::path::Path::new(env!("CARGO_MANIFEST_DIR")).ancestors().nth(2).unwrap();
    for mode in ["light","dark"] {
        let driver=DRIVER.replace("@VARIANT@","native").replace("reply.nativeFrame=false;", "")
            .replace("id==='shell:print-preview'", "id==='shell:print-dialog'")
            .replace("firstHeight=lord.getLayout(mountNode)[3]", "firstHeight=lord.getLayout(lord.nativeViews.findText(handle,'›'))[1]")
            .replace("secondHeight=lord.getLayout(mountNode)[3]", "secondHeight=lord.getLayout(lord.nativeViews.findText(handle,'›'))[1]")
            .replace("firstHeight>300&&secondHeight>200&&firstHeight-secondHeight>70", "Math.abs(firstHeight-secondHeight)>20");
        let report=ui::run_ui_with_capture_timeout(repo,"print_preview",&driver,mode,1000,"frame-second.png",45,|path| {
            let first=image::open(path.parent().unwrap().join("first.png")).unwrap().to_rgba8();
            let second=image::open(path).unwrap().to_rgba8();
            assert!(first.pixels().filter(|p|p[0]>180&&p[1]<80&&p[2]<80).count()>1000,"{mode}: first page");
            assert!(second.pixels().filter(|p|p[1]>150&&p[0]<80&&p[2]<80).count()>1000,"{mode}: second page");
        });
        for flag in ["opened","first","second","released","closed","cancelled","coexist","routing","geometry","saved"] {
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
import {locale} from '@ROOT@/sdk/i18n.js';
const sleep=ms=>new Promise(resolve=>setTimeout(resolve,ms));
locale.set({...locale.get(),lang:'en'});
const home=lord.fs.home(),pdfPath=home+'/print-fixture.pdf';
{
 const page=c=>c+' rg 60 200 400 400 re f\n';
 const stream=c=>'<</Length '+c.length+'>>\nstream\n'+c+'endstream';
 const objects=['<</Type/Catalog/Pages 2 0 R>>','<</Type/Pages/Kids[3 0 R 5 0 R]/Count 2>>',
  '<</Type/Page/Parent 2 0 R/MediaBox[0 0 612 792]/Resources<<>>/Contents 4 0 R>>',stream(page('0.9 0.1 0.1')),
  '<</Type/Page/Parent 2 0 R/MediaBox[0 0 612 500]/Resources<<>>/Contents 6 0 R>>',stream(page('0.1 0.8 0.1'))];
 let data='%PDF-1.4\n';const offsets=[];for(let i=0;i<objects.length;i++){offsets.push(data.length);data+=(i+1)+' 0 obj\n'+objects[i]+'\nendobj\n';}
 const xref=data.length;data+='xref\n0 '+(objects.length+1)+'\n0000000000 65535 f \n'+offsets.map(o=>String(o).padStart(10,'0')+' 00000 n \n').join('')+'trailer\n<</Size '+(objects.length+1)+'/Root 1 0 R>>\nstartxref\n'+xref+'\n%%EOF\n';
 lord.fs.write(pdfPath,data);
}
let handle=0,mountNode=0,jsRenders=0,closedCount=0,coexist=false,navigationEffects=0;
const launcher=lord.launcher.request;lord.launcher.request=raw=>{const input=JSON.parse(raw),reply=launcher.call(lord.launcher,raw);
 if(input.op==='printDialog'&&input.cmd==='capabilities'){
  reply.nativeFrame=false;reply.nativeResidentDocument=false;reply.nativePrepare=false;reply.nativePrinters=false;reply.nativeOpenPath=false;
  if('@VARIANT@'==='previous')return {...reply,nativePreviewRender:false,nativePreviewNavigation:false};
  if('@VARIANT@'==='render')return {...reply,nativePreviewNavigation:false};
 }return reply;};
const mount=lord.nativeViews.mount;lord.nativeViews.mount=(node,id,...args)=>{const h=mount(node,id,...args);if(id==='shell:print-preview'){handle=h;mountNode=node;}return h;};
const take=lord.nativeViews.take;lord.nativeViews.take=h=>{const events=take(h);if(h===handle)navigationEffects+=(events||[]).filter(e=>e.kind==='printPreviewPage').length;return events;};
const open=pdf.open;pdf.open=async(...args)=>{const doc=await open(...args),renderPage=doc.render.bind(doc),close=doc.close.bind(doc);
 doc.pageInfo(0).then(value=>{if(value)coexist=true;}).catch(()=>{});
 doc.render=(page,...rest)=>{jsRenders++;return renderPage(page,...rest);};
 doc.close=()=>{closedCount++;return close();};return doc;};
print.printers=async()=>({printers:[],default:null});
render(h(View,{style:{width:1000,height:700,backgroundColor:'#eee'}},h(PrintDialog)));
printRequest.set({source:{path:pdfPath,title:'Preview'},resolve(){}});
async function until(fn,name){for(let i=0;i<400&&!fn();i++)await sleep(25);if(!fn())throw Error('timeout '+name+' '+JSON.stringify({handle,jsRenders,stats:lord.doc.stats()}));}
async function snapshot(path){await sleep(200);const id=lord.media.screenshot('screenshots'),saved=await media.saveImage(id,path);media.close(id);return !!saved?.ok;}
async function run(){
 await until(()=>handle&&lord.doc.stats().imageBytes>0&&lord.nativeViews.findText(handle,'1 of 2'),'first page');
 await until(()=>coexist,'parallel SDK request');
 const opened=!!handle,first=await snapshot(home+'/first.png'),firstBytes=lord.doc.stats().imageBytes,firstHeight=lord.getLayout(mountNode)[3];
 const node=lord.nativeViews.findText(handle,'›'),[x,y,w,h]=lord.getLayout(node);
 for(const type of ['down','up']){const target=lord.nativeViews.pointer(type,lord.nativeViews.hitTest(x+w/2,y+h/2),x+w/2,y+h/2,0);__lordEvent(type,target,x+w/2,y+h/2,0);}__lordNativeView();
 await until(()=>lord.doc.stats().imageBytes>0&&lord.doc.stats().imageBytes<firstBytes&&lord.nativeViews.findText(handle,'2 of 2'),'second page');
 const second=await snapshot(@IMAGE@),secondHeight=lord.getLayout(mountNode)[3];
 const geometry=firstHeight>300&&secondHeight>200&&firstHeight-secondHeight>70;
 printRequest.set(null);await until(()=>closedCount>0&&lord.doc.stats().imageBytes===0,'close document and release images');
 const released=lord.doc.stats().imageBytes===0,oldHandle=handle;
 printRequest.set({source:{path:pdfPath,title:'Cancel'},resolve(){}});
 await until(()=>handle!==oldHandle&&lord.doc.stats().imageBytes>0,'reopened');
 const next=lord.nativeViews.findText(handle,'›'),[nx,ny,nw,nh]=lord.getLayout(next);
 for(const type of ['down','up']){const target=lord.nativeViews.pointer(type,lord.nativeViews.hitTest(nx+nw/2,ny+nh/2),nx+nw/2,ny+nh/2,0);__lordEvent(type,target,nx+nw/2,ny+nh/2,0);}__lordNativeView();
 printRequest.set(null);await until(()=>closedCount===2&&lord.doc.stats().imageBytes===0&&lord.doc.stats().pending===0,'close during render');
 const cancelled=lord.doc.stats().imageBytes===0,closed=closedCount===2,saved=first&&second;
 const routing='@VARIANT@'==='native'?jsRenders===0&&navigationEffects===0:'@VARIANT@'==='render'?jsRenders===0&&navigationEffects>=1:jsRenders>=3&&navigationEffects>=1;
 console.log('print_preview-observation '+JSON.stringify({opened,first,second,released,closed,cancelled,coexist,routing,geometry,firstHeight,secondHeight,saved}));
}
setTimeout(()=>run().catch(e=>console.error('print preview: '+(e.stack||e))),100);
"#;
