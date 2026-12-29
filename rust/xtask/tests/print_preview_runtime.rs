//! The native print preview copies real pixels from the confined PDF helper.
#![cfg(target_os = "linux")]
#[path = "support/ui.rs"] mod ui;

#[test]
#[ignore = "requires built axia-server, axia-doc and npm ci"]
fn native_print_preview_renders_and_releases_real_pdf_pages() {
    let repo=std::path::Path::new(env!("CARGO_MANIFEST_DIR")).ancestors().nth(2).unwrap();
    for mode in ["light","dark"] {
        let report=ui::run_ui_with_capture_timeout(repo,"print_preview",DRIVER,mode,1000,"second.png",45,|path| {
            let first=image::open(path.parent().unwrap().join("first.png")).unwrap().to_rgba8();
            let second=image::open(path).unwrap().to_rgba8();
            let red=first.pixels().filter(|p|p[0]>180&&p[1]<80&&p[2]<80).count();
            let green=second.pixels().filter(|p|p[1]>150&&p[0]<80&&p[2]<80).count();
            assert!(red>1000,"{mode}: first page not visible ({red})");
            assert!(green>1000,"{mode}: second page not visible ({green})");
        });
        for flag in ["opened","first","second","released","closed","saved"] {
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
  '<</Type/Page/Parent 2 0 R/MediaBox[0 0 612 792]/Resources<<>>/Contents 6 0 R>>',stream(page('0.1 0.8 0.1'))];
 let data='%PDF-1.4\n';const offsets=[];for(let i=0;i<objects.length;i++){offsets.push(data.length);data+=(i+1)+' 0 obj\n'+objects[i]+'\nendobj\n';}
 const xref=data.length;data+='xref\n0 '+(objects.length+1)+'\n0000000000 65535 f \n'+offsets.map(o=>String(o).padStart(10,'0')+' 00000 n \n').join('')+'trailer\n<</Size '+(objects.length+1)+'/Root 1 0 R>>\nstartxref\n'+xref+'\n%%EOF\n';
 lord.fs.write(pdfPath,data);
}
let handle=0,rendered=[],releases=[],closedCount=0;
const mount=lord.nativeViews.mount;lord.nativeViews.mount=(node,id,...args)=>{const h=mount(node,id,...args);if(id==='shell:print-preview')handle=h;return h;};
const release=lord.doc.release;lord.doc.release=id=>{releases.push(id);return release(id);};
const open=pdf.open;pdf.open=async(...args)=>{const doc=await open(...args),renderPage=doc.render.bind(doc),close=doc.close.bind(doc);
 doc.render=(page,...rest)=>renderPage(page,...rest).then(result=>{rendered.push({page,image:result.image});return result;});
 doc.close=()=>{closedCount++;return close();};return doc;};
print.printers=async()=>({printers:[],default:null});
render(h(View,{style:{width:1000,height:700,backgroundColor:'#eee'}},h(PrintDialog)));
printRequest.set({source:{path:pdfPath,title:'Preview'},resolve(){}});
async function until(fn,name){for(let i=0;i<400&&!fn();i++)await sleep(25);if(!fn())throw Error('timeout '+name+' '+JSON.stringify({handle,rendered,releases}));}
async function snapshot(path){await sleep(200);const id=lord.media.screenshot('screenshots'),saved=await media.saveImage(id,path);media.close(id);return !!saved?.ok;}
async function run(){
 await until(()=>handle&&rendered.some(r=>r.page===0)&&lord.nativeViews.findText(handle,'1 of 2'),'first page');
 const opened=!!handle,first=await snapshot(home+'/first.png');
 const node=lord.nativeViews.findText(handle,'›'),[x,y,w,h]=lord.getLayout(node);
 for(const type of ['down','up']){const target=lord.nativeViews.pointer(type,lord.nativeViews.hitTest(x+w/2,y+h/2),x+w/2,y+h/2,0);__lordEvent(type,target,x+w/2,y+h/2,0);}__lordNativeView();
 await until(()=>rendered.some(r=>r.page===1)&&lord.nativeViews.findText(handle,'2 of 2'),'second page');
 const second=await snapshot(@IMAGE@),old=rendered.find(r=>r.page===0)?.image;
 await until(()=>releases.includes(old),'release first image');
 const last=rendered.find(r=>r.page===1)?.image;
 printRequest.set(null);await until(()=>closedCount>0&&releases.includes(last),'close document and release last image');
 const released=releases.includes(old)&&releases.includes(last),closed=closedCount===1,saved=first&&second;
 console.log('print_preview-observation '+JSON.stringify({opened,first,second,released,closed,saved}));
}
setTimeout(()=>run().catch(e=>console.error('print preview: '+(e.stack||e))),100);
"#;
