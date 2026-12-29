//! Compare the print-dialog adapter over the real Rust bridge and older hosts.
#![cfg(target_os = "linux")]
#[path = "support/ui.rs"] mod ui;

#[test]
#[ignore = "requires built axia-server and npm ci"]
fn print_dialog_model_keeps_ranges_capabilities_and_submission_options() {
    let repo=std::path::Path::new(env!("CARGO_MANIFEST_DIR")).ancestors().nth(2).unwrap();
    for variant in ["native", "compat"] {
        let report=ui::run_ui(repo,"print_model",&DRIVER.replace("@VARIANT@",variant),"light",640,"print-model.png");
        for flag in ["paper","ranges","capabilities","options","dialog","routing","saved"] {
            assert_eq!(report[flag],true,"{variant}/{flag}: {report}");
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
const original=lord.launcher.request,calls=[],inputs=[];
lord.launcher.request=raw=>{const input=JSON.parse(raw);if(input.op==='printDialog'){
 calls.push(input.cmd);inputs.push(input);if('@VARIANT@'==='compat')return {error:'unknown operation'};
 }return original.call(lord.launcher,raw);};
let printerCalls=0,openedDocs=0;
print.printers=async()=>{printerCalls++;return {printers:[{name:'Office',color:false,sides:['one-sided']}],default:'Office'};};
pdf.open=async()=>{openedDocs++;return {info:{pages:3,sizes:[[595,842],[595,842],[595,842]]},render:async()=>{throw Error('no preview needed');},close(){}};};
render(h(View,{style:{width:640,height:700,backgroundColor:'#eee'}},h(PrintDialog)));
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
 const routing='@VARIANT@'==='native'?calls.filter(c=>c==='plan').length>5&&calls.filter(c=>c==='capabilities').length===1:
  same(calls,['capabilities']);
 printRequest.set({source:{title:'From dialog',path:'/tmp/example.pdf'},resolve() {}});
 for(let i=0;i<100&&!(printerCalls===1&&openedDocs===1&&('@VARIANT@'==='compat'||inputs.some(i=>i.cmd==='plan'&&i.count===3&&i.printer?.name==='Office')));i++)
  await new Promise(resolve=>setTimeout(resolve,30));
 const dialog=!!printRequest.get()&&printerCalls===1&&openedDocs===1&&('@VARIANT@'==='compat'||inputs.some(i=>i.cmd==='plan'&&i.count===3&&i.title==='From dialog'&&i.printer?.name==='Office'));
 printRequest.set(null);
 const id=lord.media.screenshot('screenshots'),saved=await media.saveImage(id,@IMAGE@);media.close(id);
 console.log('print_model-observation '+JSON.stringify({paper,ranges,capabilities,options,dialog,routing,saved:!!saved?.ok}));
}
run().catch(e=>console.error('print model: '+(e.stack||e)));
"#;
