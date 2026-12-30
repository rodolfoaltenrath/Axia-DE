//! Compare the print-dialog adapter over the real Rust bridge and older hosts.
#![cfg(target_os = "linux")]
#[path = "support/ui.rs"] mod ui;

#[test]
#[ignore = "requires built axia-server and npm ci"]
fn print_dialog_model_keeps_ranges_capabilities_and_submission_options() {
    let repo=std::path::Path::new(env!("CARGO_MANIFEST_DIR")).ancestors().nth(2).unwrap();
    for mode in ["light", "dark"] {
        for variant in ["native", "state", "panel", "previous", "compat"] {
            let driver=DRIVER.replace("@VARIANT@",variant).replace("@MODE@",mode);
            let report=ui::run_ui(repo,"print_model",&driver,mode,1000,&format!("print-model-{variant}.png"));
            for flag in ["paper","ranges","capabilities","options","dialog","preview","controls","stateRouting","routing","saved"] {
                assert_eq!(report[flag],true,"{mode}/{variant}/{flag}: {report}");
            }
        }
    }
}

const DRIVER: &str = r#"
import {createElement as h} from 'react';
import {render,View} from '@lordos/runtime';
import {defaultPaper,printPlan} from '@ROOT@/sdk/printmodel.js';
import {PrintDialog} from '@ROOT@/sdk/printdialog.jsx';
import {print,printRequest} from '@ROOT@/sdk/print.js';
import {pdf} from '@ROOT@/sdk/pdf.js';
import {media} from '@ROOT@/sdk/media.js';
import {t} from '@ROOT@/sdk/i18n.js';
import {ThemeProvider} from '@ROOT@/sdk/theme.js';
import {makeTheme} from '@ROOT@/themes/default/tokens.js';
const original=lord.launcher.request,calls=[],inputs=[];
lord.launcher.request=raw=>{const input=JSON.parse(raw);if(input.op==='printDialog'){
 calls.push(input.cmd);inputs.push(input);if('@VARIANT@'==='compat')return {error:'unknown operation'};
 const result=original.call(lord.launcher,raw);
 if(input.cmd==='capabilities'){result.nativeFrame=false;result.nativeResidentDocument=false;result.nativePrepare=false;result.nativePrinters=false;result.nativeSubmit=false;result.nativeOpenPath=false;}
 if(input.cmd==='capabilities'&&'@VARIANT@'==='previous')return {...result,nativeOptions:false,nativeOptionState:false,nativePreview:false};
 if(input.cmd==='capabilities'&&'@VARIANT@'==='panel')return {...result,nativeOptionState:false,nativePreview:false};
 if(input.cmd==='capabilities'&&'@VARIANT@'==='state')return {...result,nativePreview:false};return result;
 }return original.call(lord.launcher,raw);};
let printerCalls=0,openedDocs=0,submitted=null,answer=null,handle=0,previewHandle=0,lastFacts='',rendered=[];
const mount=lord.nativeViews.mount;
lord.nativeViews.mount=(node,id,...rest)=>{const result=mount(node,id,...rest);if(id==='shell:print-options'){handle=result;lastFacts=rest[0];}if(id==='shell:print-preview')previewHandle=result;return result;};
const facts=lord.nativeViews.facts;
lord.nativeViews.facts=(h,raw)=>{if(h===handle)lastFacts=raw;return facts(h,raw);};
const take=lord.nativeViews.take,events=[];
lord.nativeViews.take=h=>{const list=take(h);if(h===handle)for(const event of list||[])events.push(event);return list;};
print.printers=async()=>{printerCalls++;return {printers:[{name:'Office',color:false,sides:['one-sided']},
 {name:'ColorPrinter',color:true,sides:['one-sided','two-sided-long-edge']}],default:'Office'};};
pdf.open=async()=>{openedDocs++;return {info:{pages:3,sizes:[[595,842],[595,842],[595,842]]},render:async(page)=>{rendered.push(page);throw Error('no preview needed');},close(){}};};
print.submit=async(printer,source,options)=>{submitted={printer,source,options};return {job:42};};
render(h(ThemeProvider,{tokens:makeTheme({mode:'@MODE@',accent:'#3489bd',effects:false})},h(View,{style:{width:1000,height:700,backgroundColor:'#eee'}},h(PrintDialog))));
async function run(){
 const paper=defaultPaper('en_US')==='letter'&&defaultPaper('pt_BR')==='a4'&&defaultPaper('es_MX')==='letter';
 const base={range:'some',pagesText:'1-3, 2, 7-12',count:8,printer:{colorModes:['color'],sides:['one-sided','two-sided-long-edge']},
  title:'Report',copies:2,paper:'letter',color:'color',duplex:'two-sided-long-edge'};
 const plan=printPlan(base),same=(a,b)=>JSON.stringify(a)===JSON.stringify(b);
 const invalid=['0','3-2','1-','a','1.5'].every(s=>printPlan({...base,pagesText:s}).badPages);
 const ranges=same(plan.pages,[0,1,2,1,6,7])&&!plan.badPages&&invalid&&printPlan({...base,pagesText:'9-12'}).badPages;
 const mono=printPlan({...base,range:'all',printer:{color:false,sides:['one-sided']},paper:'a4'});
 const pdf=printPlan({...base,range:'all',printer:null,paper:'a5'});
 const capabilities=plan.hasColor&&plan.hasDuplex&&!mono.hasColor&&!mono.hasDuplex&&pdf.hasColor&&!pdf.hasDuplex;
 const options=plan.options.name==='Report'&&plan.options.copies===2&&plan.options.color==='color'
  &&plan.options.media==='na_letter_8.5x11in'&&plan.options.pages===base.pagesText&&plan.options.sides===base.duplex
  &&mono.options.color==='monochrome'&&!('pages' in mono.options)&&!('sides' in mono.options)&&pdf.options.media==='iso_a5_148x210mm';
 const routing='@VARIANT@'!=='compat'?calls.filter(c=>c==='plan').length>5&&calls.filter(c=>c==='capabilities').length===1:
  same(calls,['capabilities']);
 printRequest.set({source:{title:'From dialog',path:'/tmp/example.pdf'},resolve(value) {answer=value;}});
 for(let i=0;i<100&&!(printerCalls===1&&openedDocs===1&&('@VARIANT@'==='compat'||inputs.some(i=>i.cmd==='plan'&&i.count===3&&i.printer?.name==='Office')));i++)
  await new Promise(resolve=>setTimeout(resolve,30));
 const dialog=!!printRequest.get()&&printerCalls===1&&openedDocs===1&&('@VARIANT@'==='compat'||inputs.some(i=>i.cmd==='plan'&&i.count===3&&i.title==='From dialog'&&i.printer?.name==='Office'));
 const nativePanel=['native','state','panel'].includes('@VARIANT@');
 for(let i=0;i<100&&(nativePanel&&!handle||'@VARIANT@'==='native'&&!previewHandle);i++)await new Promise(resolve=>setTimeout(resolve,30));
 await new Promise(resolve=>setTimeout(resolve,80));
 const id=lord.media.screenshot('screenshots'),saved=await media.saveImage(id,@IMAGE@);media.close(id);
 let preview='@VARIANT@'!=='native'&&!previewHandle;
 if('@VARIANT@'==='native'){
  for(let i=0;i<75&&!lord.nativeViews.findText(previewHandle,'›');i++)await new Promise(resolve=>setTimeout(resolve,40));
  const node=lord.nativeViews.findText(previewHandle,'›');if(!node)throw Error('missing native preview navigation');
  const [x,y,w,h]=lord.getLayout(node);for(const type of ['down','up']){const target=lord.nativeViews.pointer(type,lord.nativeViews.hitTest(x+w/2,y+h/2),x+w/2,y+h/2,0);__lordEvent(type,target,x+w/2,y+h/2,0);}globalThis.__lordNativeView();
  for(let i=0;i<75&&(!rendered.includes(1)||!lord.nativeViews.findText(previewHandle,t('print.pageOf',{page:2,count:3})));i++)await new Promise(resolve=>setTimeout(resolve,40));
  preview=rendered.includes(0)&&rendered.includes(1)&&!!lord.nativeViews.findText(previewHandle,t('print.pageOf',{page:2,count:3}));
 }
 let controls=!nativePanel&&!handle;
 if(nativePanel){
  const sleep=()=>new Promise(resolve=>setTimeout(resolve,40));
  const click=async label=>{for(let i=0;i<75&&!lord.nativeViews.findText(handle,label);i++)await sleep();
   const node=lord.nativeViews.findText(handle,label);if(!node)throw Error('missing control '+label);
   const [x,y,w,h]=lord.getLayout(node);if(!(w>0&&h>0))throw Error('control has no layout '+label);
   for(const type of ['down','up']){const target=lord.nativeViews.pointer(type,lord.nativeViews.hitTest(x+w/2,y+h/2),x+w/2,y+h/2,0);__lordEvent(type,target,x+w/2,y+h/2,0);}globalThis.__lordNativeView();await sleep();};
  for(let i=0;i<75&&!handle;i++)await sleep();
  await click(t('print.saveAsPdf'));await click('ColorPrinter');
  await click(t('print.bw'));await click(t('print.longEdge'));
  await click(t('print.range'));
  await click('1-3, 5');
  for(const ch of '2-3'){if(!lord.nativeViews.key(ch,ch,0))throw Error('native page field did not accept '+ch);globalThis.__lordNativeView();await sleep();}
  if('@VARIANT@'==='native'){
   for(let i=0;i<75&&!lord.nativeViews.findText(previewHandle,t('print.pageOf',{page:1,count:2}));i++)await sleep();
   preview=preview&&!!lord.nativeViews.findText(previewHandle,t('print.pageOf',{page:1,count:2}));
  }
  await click('+');
  if(['native','state'].includes('@VARIANT@')){
   const stale=lastFacts;
   lord.nativeViews.action(handle,{action:['set','paper','legal']});
   lord.nativeViews.facts(handle,stale);
  }
  await click(t('print.print'));
  for(let i=0;i<75&&!answer;i++)await sleep();
  controls=answer?.job===42&&submitted?.printer==='ColorPrinter'&&submitted?.options?.pages==='2-3'&&submitted?.options?.copies===2
   &&submitted?.options?.color==='monochrome'&&submitted?.options?.sides==='two-sided-long-edge'
   &&(!['native','state'].includes('@VARIANT@')||submitted?.options?.media==='na_legal_8.5x14in');
 }
 const stateRouting=!nativePanel||(['native','state'].includes('@VARIANT@')?events.some(e=>e.kind==='printOptionState')&&!events.some(e=>e.kind==='printOption'&&['range','copies','paper','pagesText'].includes(e.field)):
  events.some(e=>e.kind==='printOption'&&e.field==='range')&&!events.some(e=>e.kind==='printOptionState'));
 printRequest.set(null);
 console.log('print_model-observation '+JSON.stringify({paper,ranges,capabilities,options,dialog,preview,controls,stateRouting,routing,saved:!!saved?.ok}));
}
run().catch(e=>console.error('print model: '+e.message+' '+(e.stack||e)));
"#;
