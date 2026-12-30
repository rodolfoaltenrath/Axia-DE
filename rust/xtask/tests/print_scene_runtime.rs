//! The session owns print-dialog mounts and returns results to SDK callers.
#![cfg(target_os = "linux")]
#[path = "support/ui.rs"] mod ui;

#[test]
#[ignore = "requires built axia-server, axia-doc and npm ci"]
fn session_print_dialog_owns_mount_keyboard_and_results() {
    let repo=std::path::Path::new(env!("CARGO_MANIFEST_DIR")).ancestors().nth(2).unwrap();
    for mode in ["light","dark"] {for source in ["text","image","path","doc"] {
        let driver=DRIVER.replace("@SOURCE@",source);
        let report=ui::run_ui_with_home_and_capture(repo,"print_scene",&driver,mode,1000,"print-scene.png",60,|home| {
            image::RgbImage::from_pixel(64,64,image::Rgb([230,20,20])).save(home.join("picture.png")).unwrap();
        },|_|{});
        for flag in ["native","busy","keyboard","savedFile","closed","cancelled","rootCancelled","original","saved"] {
            assert_eq!(report[flag],true,"{mode}/{source}/{flag}: {report}");
        }
    }}
}

const DRIVER:&str=r#"
import {createElement as h} from 'react';
import {render,View} from '@lordos/runtime';
import {PrintDialog} from '@ROOT@/sdk/printdialog.jsx';
import {print,printRequest} from '@ROOT@/sdk/print.js';
import {pdf} from '@ROOT@/sdk/pdf.js';
import {settings} from '@ROOT@/sdk/settings.js';
import {media} from '@ROOT@/sdk/media.js';
const sleep=ms=>new Promise(r=>setTimeout(r,ms)),home=lord.fs.home(),source='@SOURCE@';
async function until(fn,label){for(let i=0;i<1000&&!fn();i++)await sleep(25);if(!fn())throw Error('timeout '+label+' '+JSON.stringify(status()));}
const command=q=>lord.nativeApps.request(JSON.stringify(q));
const status=()=>command({cmd:'shellPrint',action:'status'});
settings.set({language:'en',mode:'@MODE@',effects:false});
let jsMounts=0;const mount=lord.nativeViews.mount;lord.nativeViews.mount=(node,id,...args)=>{if(id==='shell:print-dialog')jsMounts++;return mount(node,id,...args);};
const page='0.2 0.2 0.2 rg 10 10 100 100 re f\n';
const objects=['<</Type/Catalog/Pages 2 0 R>>','<</Type/Pages/Kids[3 0 R]/Count 1>>',
 '<</Type/Page/Parent 2 0 R/MediaBox[0 0 612 792]/Resources<<>>/Contents 4 0 R>>','<</Length '+page.length+'>>\nstream\n'+page+'endstream'];
let data='%PDF-1.4\n',offsets=[];for(let i=0;i<objects.length;i++){offsets.push(data.length);data+=(i+1)+' 0 obj\n'+objects[i]+'\nendobj\n';}
const xref=data.length;data+='xref\n0 '+(objects.length+1)+'\n0000000000 65535 f \n'+offsets.map(o=>String(o).padStart(10,'0')+' 00000 n \n').join('')+'trailer\n<</Size '+(objects.length+1)+'/Root 1 0 R>>\nstartxref\n'+xref+'\n%%EOF\n';lord.fs.write(home+'/source.pdf',data);
const tree=()=>h(View,{style:{width:1000,height:700,backgroundColor:'#444'}},h(PrintDialog));
render(tree());
async function run(){
 let originalDoc=null,src={title:'Scene'};
 if(source==='text')src.text='Native scene document';
 else if(source==='image')src.image=home+'/picture.png';
 else if(source==='path')src.path=home+'/source.pdf';
 else {originalDoc=await pdf.open(home+'/source.pdf');await originalDoc.annot({page:0,type:'note',r:[30,30,28,28],text:'Original'});src.doc=originalDoc;}
 const promise=print.open(src);
 await until(()=>status().handle>0&&lord.doc.stats().imageBytes>0&&lord.nativeViews.findText(status().handle,'Save as PDF'),'native preview');
 const first=status(),native=jsMounts===0&&!printRequest.get(),keyboard=command({cmd:'shellKeyboard'}).busy===true;
 const busy=await print.open({text:'second'})===null;
 const image=lord.media.screenshot('screenshots'),saved=!!(await media.saveImage(image,@IMAGE@))?.ok;media.close(image);
 lord.nativeViews.action(first.handle,{action:['go']});const result=await promise;
 await until(()=>!status().open&&lord.doc.stats().imageBytes===0,'close');
 const output=await pdf.open(result.saved),savedPage=await output.pageInfo(0),savedFile=output.info.pages>0&&(source!=='doc'||savedPage.notes?.some(n=>n.text==='Original'));output.close();
 let original=true;if(originalDoc){const page=await originalDoc.pageInfo(0);original=!!page.notes?.some(n=>n.text==='Original');originalDoc.close();}
 const closed=!printRequest.get()&&!command({cmd:'shellKeyboard'}).busy;
 const cancelPromise=print.open({text:'Cancel'});await until(()=>status().open,'cancel opening');
 lord.nativeViews.inputKey(1,1);lord.nativeViews.inputKey(1,0);const cancelled=await cancelPromise===null;
 const rootPromise=print.open({text:'Root change'});await until(()=>status().open,'root opening');render(tree());
 const rootCancelled=await rootPromise===null;await until(()=>!status().open,'root close');
 console.log('print_scene-observation '+JSON.stringify({native,busy,keyboard,savedFile,closed,cancelled,rootCancelled,original,saved}));
}
setTimeout(()=>run().catch(e=>console.error('print scene: '+e.message)),100);
"#;
