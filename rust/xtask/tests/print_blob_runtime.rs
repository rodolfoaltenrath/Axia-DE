//! Generated and already-open print documents use a native PDF session.
#![cfg(target_os = "linux")]
#[path = "support/ui.rs"] mod ui;

#[test]
#[ignore = "requires built axia-server, axia-doc and npm ci"]
fn native_blob_open_preserves_sources_paper_changes_and_resources() {
    let repo=std::path::Path::new(env!("CARGO_MANIFEST_DIR")).ancestors().nth(2).unwrap();
    for mode in ["light","dark"] {
      for source in ["text","image","doc"] {
        for variant in ["native","previous"] {
          let driver=DRIVER.replace("@SOURCE@",source).replace("@VARIANT@",variant);
          let report=ui::run_ui_with_home_and_capture(repo,"print_blob",&driver,mode,1000,"blob.png",60,|home| {
              image::RgbImage::from_pixel(64,64,image::Rgb([230,20,20])).save(home.join("picture.png")).unwrap();
          },|path| {
              if source=="image" {
                  let image=image::open(path).unwrap().to_rgba8();
                  assert!(image.pixels().filter(|p|p[0]>180&&p[1]<80&&p[2]<80).count()>100,"{mode}/{variant} image preview");
              }
          });
          for flag in ["opened","routing","paper","preserved","savedFile","released","closed","cancelled","saved"] {
              assert_eq!(report[flag],true,"{mode}/{source}/{variant}/{flag}: {report}");
          }
        }
      }
    }
}

#[test]
#[ignore = "requires built axia-server, axia-doc and npm ci"]
fn native_preparation_opens_and_releases_text_and_images() {
    let repo=std::path::Path::new(env!("CARGO_MANIFEST_DIR")).ancestors().nth(2).unwrap();
    for mode in ["light","dark"] {
      for source in ["text","image"] {
        let driver=DRIVER.replace("@SOURCE@",source).replace("@VARIANT@","native")
          .replace("reply.nativePrepare=false;reply.nativePrinters=false;", "reply.nativePrinters=false;")
          .replace("const realOpen=pdf.open;", "let utilCalls=0;const util=lord.doc.util;lord.doc.util=(op,...args)=>{if(op==='maketext'||op==='makeimage')utilCalls++;return util(op,...args);};function blobAlive(id){try{const s=lord.doc.openBlob(id);if(s>0){lord.doc.close(s);return true;}}catch{}return false;}const realOpen=pdf.open;")
          .replace("releasedIds.includes(firstBlob)","!blobAlive(firstBlob)")
          .replace("releasedIds.includes(currentBlob)","!blobAlive(currentBlob)")
          .replace("jsOpens===0&&nativeOpens", "utilCalls===0&&jsOpens===0&&nativeOpens")
          .replace("}else printRequest.set(null);", "}else {lord.nativeViews.action(options,{action:['go']});__lordNativeView();await until(()=>answer?.saved,'save generated PDF');const output=await realOpen(answer.saved);const savedInfo=await docRequest(output.sid,'sizes');savedFile=!!savedInfo.sizes?.length;output.close();}")
          .replace("if(source==='text'&&native){", "if(false){");
        let report=ui::run_ui_with_home_and_capture(repo,"print_blob",&driver,mode,1000,"prepare.png",60,|home| {
            image::RgbImage::from_pixel(64,64,image::Rgb([230,20,20])).save(home.join("picture.png")).unwrap();
        },|path| {
            if source=="image" {let image=image::open(path).unwrap().to_rgba8();assert!(image.pixels().filter(|p|p[0]>180&&p[1]<80&&p[2]<80).count()>100,"{mode} image preview");}
        });
        for flag in ["opened","routing","paper","preserved","savedFile","released","closed","saved"] {
            assert_eq!(report[flag],true,"{mode}/{source}/{flag}: {report}");
        }
      }
    }
}

#[test]
#[ignore = "requires built axia-server, axia-doc and npm ci"]
fn native_preparation_borrows_annotated_pdf_without_using_the_sdk_blob_method() {
    let repo=std::path::Path::new(env!("CARGO_MANIFEST_DIR")).ancestors().nth(2).unwrap();
    for mode in ["light","dark"] {
        let driver=DRIVER.replace("@SOURCE@","doc").replace("@VARIANT@","native")
            .replace("reply.nativePrepareDocument=false;", "")
            .replace("const realOpen=pdf.open;", "function blobAlive(id){try{const s=lord.doc.openBlob(id);if(s>0){lord.doc.close(s);return true;}}catch{}return false;}const realOpen=pdf.open;")
            .replace("releasedIds.includes(firstBlob)","!blobAlive(firstBlob)")
            .replace("releasedIds.includes(currentBlob)","!blobAlive(currentBlob)")
            .replace("src={doc:sourceDoc,title:'Annotated'};", "sourceDoc.blob=()=>{throw Error('SDK blob method called');};src={doc:sourceDoc,title:'Annotated'};");
        let report=ui::run_ui_with_timeout(repo,"print_blob",&driver,mode,1000,"document.png",60);
        for flag in ["opened","routing","paper","preserved","savedFile","released","closed","cancelled","saved"] {
            assert_eq!(report[flag],true,"{mode}/{flag}: {report}");
        }
    }
}

#[test]
#[ignore = "requires built axia-server, axia-doc and npm ci"]
fn native_frame_composes_real_documents_and_owns_controls() {
    let repo=std::path::Path::new(env!("CARGO_MANIFEST_DIR")).ancestors().nth(2).unwrap();
    for mode in ["light","dark"] {
      for source in ["text","image","doc"] {
        let driver=DRIVER.replace("@SOURCE@",source).replace("@VARIANT@","native")
          .replace("reply.nativeFrame=false;", "").replace("reply.nativePrepareDocument=false;", "")
          .replace("reply.nativePrepare=false;reply.nativePrinters=false;", "reply.nativePrinters=false;")
          .replace("import {locale} from '@ROOT@/sdk/i18n.js';", "import {locale,t} from '@ROOT@/sdk/i18n.js';")
          .replace("const a=JSON.parse(raw).args;", "const a=JSON.parse(raw).args.options;")
          .replace("if(id==='shell:print-options'){options=h;observe(args[0]);}", "if(id==='shell:print-dialog'){options=h;preview=h;observe(args[0]);}")
          .replace("const realOpen=pdf.open;", "function blobAlive(id){try{const s=lord.doc.openBlob(id);if(s>0){lord.doc.close(s);return true;}}catch{}return false;}const realOpen=pdf.open;")
          .replace("releasedIds.includes(firstBlob)","!blobAlive(firstBlob)")
          .replace("releasedIds.includes(currentBlob)","!blobAlive(currentBlob)")
          .replace("lord.nativeViews.action(options,{action:['set','paper','letter']});__lordNativeView();", "const button=lord.nativeViews.findText(options,t('print.paper.letter'));if(!button)throw Error('missing paper control');const [x,y,w,h]=lord.getLayout(button);for(const type of ['down','up']){const target=lord.nativeViews.pointer(type,lord.nativeViews.hitTest(x+w/2,y+h/2),x+w/2,y+h/2,0);__lordEvent(type,target,x+w/2,y+h/2,0);}__lordNativeView();")
          .replace("}else printRequest.set(null);", "}else {lord.nativeViews.action(options,{action:['go']});__lordNativeView();await until(()=>answer?.saved,'save generated PDF');const output=await realOpen(answer.saved);const savedInfo=await docRequest(output.sid,'sizes');savedFile=!!savedInfo.sizes?.length;output.close();}")
          .replace("if(source==='text'&&native){", "if(false){");
        let report=ui::run_ui_with_home_and_capture(repo,"print_blob",&driver,mode,1000,"frame.png",60,|home| {
            image::RgbImage::from_pixel(64,64,image::Rgb([230,20,20])).save(home.join("picture.png")).unwrap();
        },|path| {
            if source=="image" {let image=image::open(path).unwrap().to_rgba8();assert!(image.pixels().filter(|p|p[0]>180&&p[1]<80&&p[2]<80).count()>100,"{mode} image preview");}
        });
        for flag in ["opened","routing","paper","preserved","savedFile","released","closed","saved"] {
            assert_eq!(report[flag],true,"{mode}/{source}/{flag}: {report}");
        }
      }
    }
}

#[test]
#[ignore = "requires built axia-server, axia-doc and npm ci"]
fn native_frame_preserves_the_previous_dialog_appearance() {
    let repo=std::path::Path::new(env!("CARGO_MANIFEST_DIR")).ancestors().nth(2).unwrap();
    for mode in ["light","dark"] {
        let mut captures=Vec::new();
        for native_frame in [false,true] {
            let mut driver=DRIVER.replace("@SOURCE@","image").replace("@VARIANT@","native")
                .replace("reply.nativePrepare=false;reply.nativePrinters=false;", "reply.nativePrinters=false;")
                .replace("const realOpen=pdf.open;", "function blobAlive(id){try{const s=lord.doc.openBlob(id);if(s>0){lord.doc.close(s);return true;}}catch{}return false;}const realOpen=pdf.open;")
                .replace("releasedIds.includes(firstBlob)","!blobAlive(firstBlob)")
                .replace("releasedIds.includes(currentBlob)","!blobAlive(currentBlob)");
            if native_frame {
                driver=driver.replace("reply.nativeFrame=false;", "")
                    .replace("const a=JSON.parse(raw).args;", "const a=JSON.parse(raw).args.options;")
                    .replace("if(id==='shell:print-options'){options=h;observe(args[0]);}", "if(id==='shell:print-dialog'){options=h;preview=h;observe(args[0]);}");
            }
            let report=ui::run_ui_with_home_and_capture(repo,"print_blob",&driver,mode,1000,"frame-comparison.png",60,|home| {
                image::RgbImage::from_pixel(64,64,image::Rgb([230,20,20])).save(home.join("picture.png")).unwrap();
            },|path| captures.push(image::open(path).unwrap().to_rgb8()));
            assert_eq!(report["saved"],true,"{mode}/{native_frame}: {report}");
        }
        assert_eq!(captures[0].dimensions(),captures[1].dimensions());
        let (sum,count)=captures[0].as_raw().iter().zip(captures[1].as_raw()).fold((0u64,0u64),|(sum,n),(a,b)|(sum+u64::from(a.abs_diff(*b)),n+1));
        let mean=sum as f64/count as f64;
        assert!(mean<5.,"{mode}: mean pixel difference {mean:.2}");
    }
}

#[test]
#[ignore = "requires built axia-server, axia-doc and npm ci"]
fn native_frame_observes_appearance_without_theme_facts() {
    let repo=std::path::Path::new(env!("CARGO_MANIFEST_DIR")).ancestors().nth(2).unwrap();
    for mode in ["light","dark"] {
        let report=ui::run_ui_with_capture(repo,"print_appearance",APPEARANCE_DRIVER,mode,1000,"print-appearance.png",|path| {
            let image=image::open(path).unwrap().to_rgb8();
            let green=image.pixels().filter(|p|p[0]==48&&p[1]==209&&p[2]==88).count();
            assert!(green>100,"{mode}: native accent not painted ({green} pixels)");
        });
        for flag in ["noThemeFacts","withoutFacts","staleMirror","selectionPreserved","saved"] {
            assert_eq!(report[flag],true,"{mode}/{flag}: {report}");
        }
    }
}

#[test]
#[ignore = "requires built axia-server, axia-doc and npm ci"]
fn previous_print_host_receives_appearance_facts() {
    let repo=std::path::Path::new(env!("CARGO_MANIFEST_DIR")).ancestors().nth(2).unwrap();
    let driver=APPEARANCE_DRIVER.replace("let handle=0,last,noThemeFacts=true,factsCount=0;",
        "const cap=lord.launcher.request;lord.launcher.request=raw=>{const q=JSON.parse(raw),r=cap.call(lord.launcher,raw);if(q.op==='printDialog'&&q.cmd==='capabilities')r.nativeAppearance=false;return r;};let handle=0,last,noThemeFacts=true,factsCount=0;");
    let report=ui::run_ui_with_timeout(repo,"print_appearance",&driver,"dark",1000,"print-appearance-previous.png",45);
    assert_eq!(report["noThemeFacts"],false,"previous host must receive the theme: {report}");
    for flag in ["selectionPreserved","saved"] {assert_eq!(report[flag],true,"{flag}: {report}");}
}

#[test]
#[ignore = "requires built axia-server, axia-doc and npm ci"]
fn native_frame_translates_labels_without_js_mirrors() {
    let repo=std::path::Path::new(env!("CARGO_MANIFEST_DIR")).ancestors().nth(2).unwrap();
    for mode in ["light","dark"] {
        let report=ui::run_ui_with_timeout(repo,"print_labels",LABELS_DRIVER,mode,1000,"print-labels.png",45);
        for flag in ["noLabelFacts","nativeLocale","withoutFacts","staleMirror","selectionPreserved","saved"] {
            assert_eq!(report[flag],true,"{mode}/{flag}: {report}");
        }
    }
}

#[test]
#[ignore = "requires built axia-server, axia-doc and npm ci"]
fn previous_print_host_receives_translated_labels() {
    let repo=std::path::Path::new(env!("CARGO_MANIFEST_DIR")).ancestors().nth(2).unwrap();
    let driver=LABELS_DRIVER.replace("let handle=0,last,noLabelFacts=true,factsCount=0;",
        "const cap=lord.launcher.request;lord.launcher.request=raw=>{const q=JSON.parse(raw),r=cap.call(lord.launcher,raw);if(q.op==='printDialog'&&q.cmd==='capabilities')r.nativeLabels=false;return r;};let handle=0,last,noLabelFacts=true,factsCount=0;")
        .replace("lord.locale.state({cmd:'patch',value:{lang:'pt'}});", "")
        .replace("lord.nativeViews.findText(handle,'Salvar como PDF')&&lord.nativeViews.findText(handle,'Imprimir “Report”')", "lord.nativeViews.findText(handle,'Save as PDF')&&lord.nativeViews.findText(handle,'Print “Report”')")
        .replace("&&!!lord.nativeViews.findText(handle,'Impressora')", "");
    let report=ui::run_ui_with_timeout(repo,"print_labels",&driver,"dark",1000,"print-labels-previous.png",45);
    assert_eq!(report["noLabelFacts"],false,"previous host must receive labels: {report}");
    for flag in ["selectionPreserved","saved"] {assert_eq!(report[flag],true,"{flag}: {report}");}
}

#[test]
#[ignore = "requires built axia-server, axia-doc and npm ci"]
fn resident_defaults_follow_native_region_and_keep_previous_host() {
    let repo=std::path::Path::new(env!("CARGO_MANIFEST_DIR")).ancestors().nth(2).unwrap();
    for (region,variant) in [("en_US","native"),("pt_BR","native"),("en_US","previous")] {
        let driver=DEFAULTS_DRIVER.replace("@REGION@",region).replace("@VARIANT@",variant);
        let report=ui::run_ui_with_timeout(repo,"print_defaults",&driver,"light",1000,"print-defaults.png",45);
        for flag in ["routing","facts","region","savedFile","saved"] {assert_eq!(report[flag],true,"{region}/{variant}/{flag}: {report}");}
    }
}

#[test]
#[ignore = "requires built axia-server, axia-doc and npm ci"]
fn untitled_pdf_uses_native_language_at_save_time() {
    let repo=std::path::Path::new(env!("CARGO_MANIFEST_DIR")).ancestors().nth(2).unwrap();
    for mode in ["light","dark"] {for variant in ["native","previous"] {
        let driver=DEFAULT_NAME_DRIVER.replace("@VARIANT@",variant);
        let report=ui::run_ui_with_timeout(repo,"print_default_name",&driver,mode,1000,"default-name.png",45);
        for flag in ["noNameFacts","mirrorStale","liveLanguage","filename","savedFile","saved"] {
            assert_eq!(report[flag],true,"{mode}/{variant}/{flag}: {report}");
        }
    }}
}

#[test]
#[ignore = "requires built axia-server, axia-doc and npm ci"]
fn native_completion_delivers_cancel_and_saved_pdf_once() {
    let repo=std::path::Path::new(env!("CARGO_MANIFEST_DIR")).ancestors().nth(2).unwrap();
    for mode in ["light","dark"] {for variant in ["native","previous"] {
        let driver=COMPLETION_DRIVER.replace("@VARIANT@",variant);
        let report=ui::run_ui_with_timeout(repo,"print_completion",&driver,mode,1000,"completion.png",45);
        for flag in ["cancelled","savedFile","routing","closed","saved"] {
            assert_eq!(report[flag],true,"{mode}/{variant}/{flag}: {report}");
        }
    }}
}

const COMPLETION_DRIVER:&str=r#"
import {createElement as h} from 'react';
import {render,View} from '@lordos/runtime';
import {PrintDialog} from '@ROOT@/sdk/printdialog.jsx';
import {print,printRequest} from '@ROOT@/sdk/print.js';
import {pdf} from '@ROOT@/sdk/pdf.js';
import {media} from '@ROOT@/sdk/media.js';
const sleep=ms=>new Promise(r=>setTimeout(r,ms)),native='@VARIANT@'==='native';
async function until(fn,label){for(let i=0;i<800&&!fn();i++)await sleep(25);if(!fn())throw Error('timeout '+label);}
const appRequest=lord.nativeApps.request;lord.nativeApps.request=raw=>{const q=JSON.parse(raw);return q.cmd==='shellPrint'&&q.action==='open'?{supported:false}:appRequest.call(lord.nativeApps,raw);};
const request=lord.launcher.request;
lord.launcher.request=raw=>{const q=JSON.parse(raw),r=request.call(lord.launcher,raw);if(q.op==='printDialog'&&q.cmd==='capabilities'&&!native)r.nativeCompletion=false;return r;};
let handle=0,unmounted=new Set(),complete=[],oldSave=0,oldCancel=0;
const mount=lord.nativeViews.mount;lord.nativeViews.mount=(node,id,...args)=>{const h=mount(node,id,...args);if(id==='shell:print-dialog')handle=h;return h;};
const unmount=lord.nativeViews.unmount;lord.nativeViews.unmount=h=>{unmounted.add(h);return unmount(h);};
const take=lord.nativeViews.take;lord.nativeViews.take=h=>{const list=take(h);for(const e of list||[]){if(e.kind==='printComplete')complete.push(e.result);if(e.kind==='printSaveResult')oldSave++;if(e.kind==='printOption'&&e.field==='cancel')oldCancel++;}return list;};
render(h(View,{style:{width:1000,height:700}},h(PrintDialog)));
async function ready(old){await until(()=>handle!==old&&lord.doc.stats().imageBytes>0&&lord.nativeViews.findText(handle,'Save as PDF'),'ready');return handle;}
async function run(){
 const cancelPromise=print.open({text:'Cancel print'}),first=await ready(0);
 lord.nativeViews.action(first,{action:['cancel']});if(native)lord.nativeViews.action(first,{action:['cancel']});__lordNativeView();
 const cancelled=await cancelPromise===null;await until(()=>unmounted.has(first),'cancel close');
 const savePromise=print.open({text:'Save print',title:'Completed'}),second=await ready(first);
 const image=lord.media.screenshot('screenshots'),saved=!!(await media.saveImage(image,@IMAGE@))?.ok;media.close(image);
 lord.nativeViews.action(second,{action:['go']});__lordNativeView();const result=await savePromise;
 await until(()=>unmounted.has(second),'save close');const output=await pdf.open(result.saved),savedFile=output.info.pages>0;output.close();
 const routing=native?complete.length===2&&complete[0]===null&&complete[1]?.saved===result.saved&&oldSave===0&&oldCancel===0:
  complete.length===0&&oldSave===1&&oldCancel===1;
 const closed=!printRequest.get()&&unmounted.has(first)&&unmounted.has(second);
 console.log('print_completion-observation '+JSON.stringify({cancelled,savedFile,routing,closed,saved}));
}
setTimeout(()=>run().catch(e=>console.error('print completion: '+e.message)),100);
"#;

const DEFAULT_NAME_DRIVER:&str=r#"
import {createElement as h} from 'react';
import {render,View} from '@lordos/runtime';
import {PrintDialog} from '@ROOT@/sdk/printdialog.jsx';
import {printRequest} from '@ROOT@/sdk/print.js';
import {locale} from '@ROOT@/sdk/i18n.js';
import {localeBridge} from '@ROOT@/sdk/nativelocale.js';
import {settings} from '@ROOT@/sdk/settings.js';
import {pdf} from '@ROOT@/sdk/pdf.js';
import {media} from '@ROOT@/sdk/media.js';
const sleep=ms=>new Promise(r=>setTimeout(r,ms)),native='@VARIANT@'==='native';
async function until(fn,label){for(let i=0;i<800&&!fn();i++)await sleep(25);if(!fn())throw Error('timeout '+label);}
settings.set({language:'en',mode:'@MODE@',effects:false});
let handle=0,answer=null,noNameFacts=true,last;
const request=lord.launcher.request;
lord.launcher.request=raw=>{const q=JSON.parse(raw),r=request.call(lord.launcher,raw);if(q.op==='printDialog'&&q.cmd==='capabilities'&&!native)r.nativeDefaultName=false;return r;};
const mount=lord.nativeViews.mount,send=lord.nativeViews.facts;
function inspect(raw){last=JSON.parse(raw);const args=last.args||{},absent=!('untitled' in (args.options||{}));noNameFacts&&=native?absent:!absent;}
lord.nativeViews.mount=(node,id,raw,...rest)=>{if(id==='shell:print-dialog'){inspect(raw);handle=mount(node,id,raw,...rest);return handle;}return mount(node,id,raw,...rest);};
lord.nativeViews.facts=(id,raw)=>{if(id===handle)inspect(raw);return send(id,raw);};
render(h(View,{style:{width:1000,height:700}},h(PrintDialog)));
printRequest.set({source:{text:'Untitled PDF'},resolve:value=>answer=value});
async function run(){
 await until(()=>handle&&lord.doc.stats().imageBytes>0&&lord.nativeViews.findText(handle,'Save as PDF'),'ready');
 const perform=localeBridge.perform;localeBridge.perform=()=>{};
 lord.locale.state({cmd:'patch',value:{lang:'pt'}});
 await until(()=>lord.nativeViews.findText(handle,'Salvar como PDF'),'language');
 send(handle,JSON.stringify({...last,context:{...last.context,nativeStrings:{'print.untitled':'stale'}}}));
 const mirrorStale=locale.get().lang==='en',liveLanguage=true;
 const image=lord.media.screenshot('screenshots'),saved=!!(await media.saveImage(image,@IMAGE@))?.ok;media.close(image);
 lord.nativeViews.action(handle,{action:['go']});__lordNativeView();await until(()=>answer?.saved,'save');
 const filename=answer.saved.endsWith(native?'/documento.pdf':'/document.pdf');
 const document=await pdf.open(answer.saved),savedFile=document.info.pages>0;document.close();localeBridge.perform=perform;
 console.log('print_default_name-observation '+JSON.stringify({noNameFacts,mirrorStale,liveLanguage,filename,savedFile,saved}));
}
setTimeout(()=>run().catch(e=>console.error('print default name: '+e.message)),100);
"#;

const DEFAULTS_DRIVER:&str=r#"
import {createElement as h} from 'react';
import {render,View} from '@lordos/runtime';
import {PrintDialog} from '@ROOT@/sdk/printdialog.jsx';
import {printRequest} from '@ROOT@/sdk/print.js';
import {locale} from '@ROOT@/sdk/i18n.js';
import {localeBridge} from '@ROOT@/sdk/nativelocale.js';
import {settings} from '@ROOT@/sdk/settings.js';
import {pdf} from '@ROOT@/sdk/pdf.js';
import {request as docRequest} from '@ROOT@/sdk/doc.js';
import {media} from '@ROOT@/sdk/media.js';
const sleep=ms=>new Promise(r=>setTimeout(r,ms));
async function until(fn,label){for(let i=0;i<800&&!fn();i++)await sleep(25);if(!fn())throw Error('timeout '+label);}
settings.set({language:'en',mode:'light',effects:false});
locale.set({...locale.get(),region:'@VARIANT@'==='native'?'pt_BR':'@REGION@'});
const perform=localeBridge.perform;localeBridge.perform=()=>{};
lord.locale.state({cmd:'patch',value:{region:'@REGION@'}});
let calls=0,handle=0,answer=null,facts=true;
const native='@VARIANT@'==='native',request=lord.launcher.request;
lord.launcher.request=raw=>{const q=JSON.parse(raw),r=request.call(lord.launcher,raw);if(q.op==='printDialog'){
 if(q.cmd==='defaultPaper')calls++;if(q.cmd==='capabilities'&&!native)r.nativeDefaults=false;}return r;};
const mount=lord.nativeViews.mount,send=lord.nativeViews.facts;
function inspect(raw){const a=JSON.parse(raw).args||{},o=a.options||{};const absent=['copies','range','pagesText','color','duplex','paper'].every(k=>!(k in o))&&!('paper' in (o.prepareSource||{}));facts&&=native?absent:!absent;}
lord.nativeViews.mount=(node,id,raw,...rest)=>{if(id==='shell:print-dialog'){inspect(raw);handle=mount(node,id,raw,...rest);return handle;}return mount(node,id,raw,...rest);};
lord.nativeViews.facts=(id,raw)=>{if(id===handle)inspect(raw);return send(id,raw);};
render(h(View,{style:{width:1000,height:700}},h(PrintDialog)));
printRequest.set({source:{text:'Regional paper',title:'Region'},resolve:value=>answer=value});
async function run(){
 await until(()=>handle&&lord.doc.stats().imageBytes>0&&lord.nativeViews.findText(handle,'Save as PDF'),'ready');
 const image=lord.media.screenshot('screenshots'),saved=!!(await media.saveImage(image,@IMAGE@))?.ok;media.close(image);
 lord.nativeViews.action(handle,{action:['go']});__lordNativeView();await until(()=>answer?.saved,'save');
 const result=await pdf.open(answer.saved),info=await docRequest(result.sid,'sizes');result.close();
 const size=info.sizes[0],letter='@REGION@'==='en_US';
 const region=letter?Math.abs(size[0]-612)<2&&Math.abs(size[1]-792)<2:Math.abs(size[0]-595)<2&&Math.abs(size[1]-842)<2;
 const routing=native?calls===0:calls>0,savedFile=!!answer.saved;localeBridge.perform=perform;
 console.log('print_defaults-observation '+JSON.stringify({routing,facts,region,savedFile,saved}));
}
setTimeout(()=>run().catch(e=>console.error('print defaults: '+e.message)),100);
"#;

const LABELS_DRIVER:&str=r#"
import {createElement as h} from 'react';
import {render,View} from '@lordos/runtime';
import {PrintDialog} from '@ROOT@/sdk/printdialog.jsx';
import {printRequest} from '@ROOT@/sdk/print.js';
import {settings} from '@ROOT@/sdk/settings.js';
import {locale} from '@ROOT@/sdk/i18n.js';
import {localeBridge} from '@ROOT@/sdk/nativelocale.js';
import {media} from '@ROOT@/sdk/media.js';
const sleep=ms=>new Promise(r=>setTimeout(r,ms));
async function until(fn,label){for(let i=0;i<400&&!fn();i++)await sleep(25);if(!fn())throw Error('timeout '+label);}
settings.set({language:'en',mode:'@MODE@',accent:'azul',effects:false,nativeAppearance:'axia'});
let handle=0,last,noLabelFacts=true,factsCount=0;
const mount=lord.nativeViews.mount,send=lord.nativeViews.facts;
function inspect(raw){const f=JSON.parse(raw),a=f.args||{};noLabelFacts&&=!('title' in a)&&!('names' in (a.options||{}))&&!('preparing' in (a.preview||{}));last=f;}
lord.nativeViews.mount=(node,id,raw,...rest)=>{if(id==='shell:print-dialog'){inspect(raw);handle=mount(node,id,raw,...rest);return handle;}return mount(node,id,raw,...rest);};
lord.nativeViews.facts=(id,raw)=>{if(id===handle){inspect(raw);factsCount++;}return send(id,raw);};
render(h(View,{style:{width:1000,height:700}},h(PrintDialog)));
printRequest.set({source:{text:'Report',title:'Report'},resolve(){}});
async function run(){
 await until(()=>handle&&lord.nativeViews.findText(handle,'Save as PDF')&&lord.doc.stats().imageBytes>0,'dialog');
 lord.nativeViews.action(handle,{action:['set','copies','3']});__lordNativeView();await until(()=>lord.nativeViews.findText(handle,'3'),'selection');
 const perform=localeBridge.perform;localeBridge.perform=()=>{};const count=factsCount;
 lord.locale.state({cmd:'patch',value:{lang:'pt'}});
 await until(()=>lord.nativeViews.findText(handle,'Salvar como PDF')&&lord.nativeViews.findText(handle,'Imprimir “Report”'),'Portuguese labels');
 const nativeLocale=true,withoutFacts=factsCount===count,staleMirror=locale.get().lang==='en';
 send(handle,JSON.stringify({...last,args:{...last.args,title:'Wrong title',options:{...last.args.options,names:{printer:'Wrong label'}}}}));
 await sleep(150);const selectionPreserved=!!lord.nativeViews.findText(handle,'3')&&!!lord.nativeViews.findText(handle,'Impressora');
 const image=lord.media.screenshot('screenshots'),saved=!!(await media.saveImage(image,@IMAGE@))?.ok;media.close(image);localeBridge.perform=perform;
 printRequest.set(null);console.log('print_labels-observation '+JSON.stringify({noLabelFacts,nativeLocale,withoutFacts,staleMirror,selectionPreserved,saved}));
}
setTimeout(()=>run().catch(e=>console.error('print labels: '+e.message+'; text: '+(handle?lord.nativeViews.text(handle):'no handle'))),100);
"#;

const APPEARANCE_DRIVER:&str=r#"
import {createElement as h} from 'react';
import {render,View} from '@lordos/runtime';
import {PrintDialog} from '@ROOT@/sdk/printdialog.jsx';
import {printRequest} from '@ROOT@/sdk/print.js';
import {settings} from '@ROOT@/sdk/settings.js';
import {settingsBridge} from '@ROOT@/sdk/nativesettings.js';
import {media} from '@ROOT@/sdk/media.js';
import {t} from '@ROOT@/sdk/i18n.js';
const sleep=ms=>new Promise(r=>setTimeout(r,ms));
async function until(fn,label){for(let i=0;i<1200&&!fn();i++)await sleep(25);if(!fn())throw Error('timeout '+label);}
settings.set({language:'en',mode:'@MODE@',accent:'azul',effects:false,nativeAppearance:'axia'});
let handle=0,last,noThemeFacts=true,factsCount=0;
const mount=lord.nativeViews.mount,send=lord.nativeViews.facts;
function inspect(raw){const f=JSON.parse(raw),a=f.args||{};noThemeFacts&&=!('theme' in (f.context||{}))&&!('theme' in a)&&!('theme' in (a.options||{}))&&!('theme' in (a.preview||{}));last=f;}
lord.nativeViews.mount=(node,id,raw,...rest)=>{if(id==='shell:print-dialog'){inspect(raw);handle=mount(node,id,raw,...rest);return handle;}return mount(node,id,raw,...rest);};
lord.nativeViews.facts=(id,raw)=>{if(id===handle){inspect(raw);factsCount++;}return send(id,raw);};
render(h(View,{style:{width:1000,height:700}},h(PrintDialog)));
printRequest.set({source:{text:'Appearance',title:'Appearance'},resolve(){}});
async function run(){
 await until(()=>handle&&lord.nativeViews.findText(handle,t('print.saveAsPdf'))&&lord.doc.stats().imageBytes>0,'dialog');
 lord.nativeViews.action(handle,{action:['set','copies','3']});__lordNativeView();await until(()=>lord.nativeViews.findText(handle,'3'),'selection');
 const perform=settingsBridge.perform;settingsBridge.perform=()=>{};const count=factsCount;
 lord.settings.state({cmd:'patch',patch:{accent:'verde'}});await sleep(300);
 const withoutFacts=factsCount===count,staleMirror=settings.get().accent==='azul';
 send(handle,JSON.stringify({...last,args:{...last.args,theme:{windowBg:'#ff0000'},options:{...last.args.options,theme:{accent:'#ff0000'}},preview:{...last.args.preview,theme:{text:'#ff0000'}}}}));
 await sleep(150);const selectionPreserved=!!lord.nativeViews.findText(handle,'3');
 const image=lord.media.screenshot('screenshots'),saved=!!(await media.saveImage(image,@IMAGE@))?.ok;media.close(image);settingsBridge.perform=perform;
 printRequest.set(null);console.log('print_appearance-observation '+JSON.stringify({noThemeFacts,withoutFacts,staleMirror,selectionPreserved,saved}));
}
setTimeout(()=>run().catch(e=>console.error('print appearance: '+(e.stack||e))),100);
"#;

#[test]
#[ignore = "requires built axia-server, axia-doc and npm ci"]
fn native_document_snapshot_cancellation_preserves_original_session() {
    let repo=std::path::Path::new(env!("CARGO_MANIFEST_DIR")).ancestors().nth(2).unwrap();
    let report=ui::run_ui_with_timeout(repo,"print_snapshot_cancel",SNAPSHOT_CANCEL_DRIVER,"light",1000,"snapshot-cancel.png",60);
    for flag in ["cancelled","preserved","closedError","saved"] {assert_eq!(report[flag],true,"{flag}: {report}");}
}

const SNAPSHOT_CANCEL_DRIVER:&str=r#"
import {createElement as h} from 'react';
import {render,View} from '@lordos/runtime';
import {PrintDialog} from '@ROOT@/sdk/printdialog.jsx';
import {printRequest} from '@ROOT@/sdk/print.js';
import {pdf} from '@ROOT@/sdk/pdf.js';
import {media} from '@ROOT@/sdk/media.js';
import {t} from '@ROOT@/sdk/i18n.js';
const sleep=ms=>new Promise(r=>setTimeout(r,ms)),home=lord.fs.home();
const page='0.2 0.2 0.2 rg 10 10 100 100 re f\n';
const objects=['<</Type/Catalog/Pages 2 0 R>>','<</Type/Pages/Kids[3 0 R]/Count 1>>',
 '<</Type/Page/Parent 2 0 R/MediaBox[0 0 612 792]/Resources<<>>/Contents 4 0 R>>','<</Length '+page.length+'>>\nstream\n'+page+'endstream'];
let data='%PDF-1.4\n',offsets=[];for(let i=0;i<objects.length;i++){offsets.push(data.length);data+=(i+1)+' 0 obj\n'+objects[i]+'\nendobj\n';}
const xref=data.length;data+='xref\n0 '+(objects.length+1)+'\n0000000000 65535 f \n'+offsets.map(o=>String(o).padStart(10,'0')+' 00000 n \n').join('')+'trailer\n<</Size '+(objects.length+1)+'/Root 1 0 R>>\nstartxref\n'+xref+'\n%%EOF\n';lord.fs.write(home+'/source.pdf',data);
const cap=lord.launcher.request;lord.launcher.request=raw=>{const q=JSON.parse(raw),r=cap.call(lord.launcher,raw);if(q.op==='printDialog'&&q.cmd==='capabilities')r.nativeFrame=false;return r;};
let options=0,unmounted=new Set();
const mount=lord.nativeViews.mount;lord.nativeViews.mount=(node,id,...args)=>{const n=mount(node,id,...args);if(id==='shell:print-options')options=n;return n;};
const unmount=lord.nativeViews.unmount;lord.nativeViews.unmount=n=>{unmounted.add(n);return unmount(n);};
render(h(View,{style:{width:1000,height:700}},h(PrintDialog)));
async function until(fn,label){for(let i=0;i<1200&&!fn();i++)await sleep(25);if(!fn())throw Error('timeout '+label);}
async function run(){
 const doc=await pdf.open(home+'/source.pdf');await doc.annot({page:0,type:'note',r:[30,30,28,28],text:'Original survives'});
 doc.blob=()=>{throw Error('SDK blob method called');};
 for(let i=0;i<4;i++){
  const old=options;printRequest.set({source:{doc,title:'Cancel'},resolve(){}});
  await until(()=>options!==old,'mount');const current=options;const query=doc.pageInfo(0);printRequest.set(null);
  await until(()=>unmounted.has(current),'close');const info=await query;if(!info.notes?.some(n=>n.text==='Original survives'))throw Error('lost original annotation');
 }
 await until(()=>lord.doc.stats().pending===0,'pending');const cancelled=true;
 const info=await doc.pageInfo(0),preserved=!!info.notes?.some(n=>n.text==='Original survives');
 doc.close();const old=options;printRequest.set({source:{doc,title:'Closed'},resolve(){}});
 await until(()=>options!==old&&lord.nativeViews.findText(options,t('print.cantPrepare')),'closed source');const closedError=true;
 const img=lord.media.screenshot('screenshots'),saved=!!(await media.saveImage(img,@IMAGE@))?.ok;media.close(img);
 const current=options;printRequest.set(null);await until(()=>unmounted.has(current),'close error');
 console.log('print_snapshot_cancel-observation '+JSON.stringify({cancelled,preserved,closedError,saved}));
}
setTimeout(()=>run().catch(e=>console.error('print snapshot cancel: '+e.message)),100);
"#;

#[test]
#[ignore = "requires built axia-server, axia-doc and npm ci"]
fn native_preparation_handles_invalid_paths_and_cancellation() {
    let repo=std::path::Path::new(env!("CARGO_MANIFEST_DIR")).ancestors().nth(2).unwrap();
    let report=ui::run_ui(repo,"print_prepare_cancel",PREPARE_CANCEL_DRIVER,"light",1000,"cancel.png");
    for flag in ["invalid","cancelled","recovered","saved"] {assert_eq!(report[flag],true,"{flag}: {report}");}
}

const PREPARE_CANCEL_DRIVER:&str=r#"
import {createElement as h} from 'react';
import {render,View} from '@lordos/runtime';
import {PrintDialog} from '@ROOT@/sdk/printdialog.jsx';
import {printRequest} from '@ROOT@/sdk/print.js';
import {media} from '@ROOT@/sdk/media.js';
import {t} from '@ROOT@/sdk/i18n.js';
const cap=lord.launcher.request;lord.launcher.request=raw=>{const q=JSON.parse(raw),r=cap.call(lord.launcher,raw);if(q.op==='printDialog'&&q.cmd==='capabilities')r.nativeFrame=false;return r;};
const sleep=ms=>new Promise(r=>setTimeout(r,ms));let options=0,sid=0,unmounted=new Set();
const mount=lord.nativeViews.mount;lord.nativeViews.mount=(node,id,...args)=>{const n=mount(node,id,...args);if(id==='shell:print-options')options=n;return n;};
const unmount=lord.nativeViews.unmount;lord.nativeViews.unmount=n=>{unmounted.add(n);return unmount(n);};
const take=lord.nativeViews.take;lord.nativeViews.take=n=>{const events=take(n);for(const e of events||[])if(e.kind==='printDocument'&&e.ok)sid=e.sid;return events;};
render(h(View,{style:{width:1000,height:700}},h(PrintDialog)));
async function until(fn,label){for(let i=0;i<1200&&!fn();i++)await sleep(25);if(!fn())throw Error('timeout '+label);}
async function run(){
 printRequest.set({source:{image:'/etc/passwd',title:'Invalid'},resolve(){}});
 await until(()=>options&&lord.nativeViews.findText(options,t('print.cantPrepare')),'invalid path');const invalid=true;
 const bad=options;printRequest.set(null);await until(()=>unmounted.has(bad),'invalid close');
 for(let i=0;i<4;i++){
  const old=options;printRequest.set({source:{text:'Cancel preparation '.repeat(10000),title:'Cancel'},resolve(){}});
  await until(()=>options!==old,'mount');const current=options;printRequest.set(null);await until(()=>unmounted.has(current),'cancel close');
 }
 await until(()=>lord.doc.stats().pending===0,'cancel completion');const cancelled=true;
 const old=options;sid=0;printRequest.set({source:{text:'Recovery',title:'Recovery'},resolve(){}});
 await until(()=>options!==old&&sid>0&&lord.doc.stats().imageBytes>0,'recovery');const recovered=true;
 const img=lord.media.screenshot('screenshots'),saved=!!(await media.saveImage(img,@IMAGE@))?.ok;media.close(img);
 const last=options;printRequest.set(null);await until(()=>unmounted.has(last)&&lord.doc.stats().pending===0&&lord.doc.stats().imageBytes===0,'recovery close');
 console.log('print_prepare_cancel-observation '+JSON.stringify({invalid,cancelled,recovered,saved}));
}
setTimeout(()=>run().catch(e=>console.error('print prepare cancel: '+e.message)),100);
"#;

#[test]
#[ignore = "requires built axia-server and npm ci"]
fn invalid_blob_handle_is_rejected_without_releasing_other_documents() {
    let repo=std::path::Path::new(env!("CARGO_MANIFEST_DIR")).ancestors().nth(2).unwrap();
    let report=ui::run_ui(repo,"print_bad_blob",BAD_BLOB_DRIVER,"light",1000,"invalid.png");
    for flag in ["error","untouched","saved"] {assert_eq!(report[flag],true,"{flag}: {report}");}
}

const BAD_BLOB_DRIVER:&str=r#"
import {createElement as h} from 'react';
import {render,View} from '@lordos/runtime';
import {PrintDialog} from '@ROOT@/sdk/printdialog.jsx';
import {print,printRequest} from '@ROOT@/sdk/print.js';
import {media} from '@ROOT@/sdk/media.js';
import {t} from '@ROOT@/sdk/i18n.js';
const cap=lord.launcher.request;lord.launcher.request=raw=>{const q=JSON.parse(raw),r=cap.call(lord.launcher,raw);if(q.op==='printDialog'&&q.cmd==='capabilities')r.nativeFrame=false;return r;};
let handle=0,releases=0;
const mount=lord.nativeViews.mount;lord.nativeViews.mount=(node,id,...args)=>{const h=mount(node,id,...args);if(id==='shell:print-options')handle=h;return h;};
const release=lord.doc.blobRelease;lord.doc.blobRelease=id=>{releases++;return release(id);};
print.printers=async()=>({printers:[],default:null});
render(h(View,{style:{width:1000,height:700}},h(PrintDialog)));
printRequest.set({source:{doc:{blob:async()=>({blob:4294967297})},title:'Invalid'},resolve(){}});
async function run(){
 for(let i=0;i<400&&!(handle&&lord.nativeViews.findText(handle,t('print.cantPrepare')));i++)await new Promise(r=>setTimeout(r,25));
 const error=!!lord.nativeViews.findText(handle,t('print.cantPrepare'));
 const id=lord.media.screenshot('screenshots'),saved=!!(await media.saveImage(id,@IMAGE@))?.ok;media.close(id);
 printRequest.set(null);await new Promise(r=>setTimeout(r,100));
 console.log('print_bad_blob-observation '+JSON.stringify({error,untouched:releases===0,saved}));
}
setTimeout(()=>run().catch(e=>console.error('print bad blob: '+e.message)),100);
"#;

const DRIVER:&str=r#"
import {createElement as h} from 'react';
import {render,View} from '@lordos/runtime';
import {PrintDialog} from '@ROOT@/sdk/printdialog.jsx';
import {print,printRequest} from '@ROOT@/sdk/print.js';
import {pdf} from '@ROOT@/sdk/pdf.js';
import {request as docRequest} from '@ROOT@/sdk/doc.js';
import {media} from '@ROOT@/sdk/media.js';
import {locale} from '@ROOT@/sdk/i18n.js';
const sleep=ms=>new Promise(resolve=>setTimeout(resolve,ms)),home=lord.fs.home(),source='@SOURCE@',native='@VARIANT@'==='native';
locale.set({...locale.get(),lang:'en',region:'pt_BR'});
{
 const page='0.2 0.2 0.2 rg 10 10 100 100 re f\n';
 const objects=['<</Type/Catalog/Pages 2 0 R>>','<</Type/Pages/Kids[3 0 R]/Count 1>>',
  '<</Type/Page/Parent 2 0 R/MediaBox[0 0 612 792]/Resources<<>>/Contents 4 0 R>>','<</Length '+page.length+'>>\nstream\n'+page+'endstream'];
 let data='%PDF-1.4\n',offsets=[];for(let i=0;i<objects.length;i++){offsets.push(data.length);data+=(i+1)+' 0 obj\n'+objects[i]+'\nendobj\n';}
 const xref=data.length;data+='xref\n0 '+(objects.length+1)+'\n0000000000 65535 f \n'+offsets.map(o=>String(o).padStart(10,'0')+' 00000 n \n').join('')+'trailer\n<</Size '+(objects.length+1)+'/Root 1 0 R>>\nstartxref\n'+xref+'\n%%EOF\n';
 lord.fs.write(home+'/source.pdf',data);
}
let options=0,preview=0,sid=0,blob=0,documentBlob=0,jsOpens=0,nativeOpens=0,answer=null,unmounted=new Set(),releasedIds=[];
const launcher=lord.launcher.request;lord.launcher.request=raw=>{const input=JSON.parse(raw),reply=launcher.call(lord.launcher,raw);
 if(input.op==='printDialog'&&input.cmd==='capabilities'){reply.nativeFrame=false;reply.nativeResidentDocument=false;reply.nativePrepareDocument=false;reply.nativePrepare=false;reply.nativePrinters=false;if(!native)reply.nativeOpenBlob=false;}return reply;};
const observe=raw=>{const a=JSON.parse(raw).args;documentBlob=a.documentBlob||0;if(a.documentReady&&a.documentSid&&a.sourceBlob){sid=a.documentSid;blob=a.sourceBlob;}};
const mount=lord.nativeViews.mount;lord.nativeViews.mount=(node,id,...args)=>{const h=mount(node,id,...args);if(id==='shell:print-options'){options=h;observe(args[0]);}if(id==='shell:print-preview')preview=h;return h;};
const facts=lord.nativeViews.facts;lord.nativeViews.facts=(h,raw)=>{if(h===options)observe(raw);return facts(h,raw);};
const unmount=lord.nativeViews.unmount;lord.nativeViews.unmount=h=>{unmounted.add(h);return unmount(h);};
const take=lord.nativeViews.take;lord.nativeViews.take=h=>{const events=take(h);if(h===options)for(const e of events||[])if(e.kind==='printDocument'&&e.ok)nativeOpens++;return events;};
const release=lord.doc.blobRelease;lord.doc.blobRelease=id=>{releasedIds.push(id);return release(id);};
const realOpen=pdf.open;pdf.open=async(...args)=>{jsOpens++;return realOpen(...args);};
print.printers=async()=>({printers:[],default:null});
render(h(View,{style:{width:1000,height:700,backgroundColor:'#eee'}},h(PrintDialog)));
async function until(fn,name){for(let i=0;i<1200&&!fn();i++)await sleep(25);if(!fn())throw Error('timeout '+name+' '+JSON.stringify({options,preview,sid,blob,documentBlob,jsOpens,nativeOpens,stats:lord.doc.stats()}));}
async function run(){
 let sourceDoc=null,src;
 if(source==='doc'){
  sourceDoc=await realOpen(home+'/source.pdf');await sourceDoc.annot({page:0,type:'note',r:[30,30,28,28],text:'Native print annotation'});src={doc:sourceDoc,title:'Annotated'};
 }else src=source==='image'?{image:home+'/picture.png',title:'Image'}:{text:'Text prepared for native printing',title:'Text'};
 printRequest.set({source:src,resolve(value){answer=value;}});
 await until(()=>options&&preview&&sid&&blob&&lord.doc.stats().imageBytes>0,'preview');
 const firstSid=sid,firstBlob=blob,firstInfo=await docRequest(sid,'sizes'),opened=true;
 const firstPage=await docRequest(sid,'pageinfo',{page:0});
 const preserved=source!=='doc'||firstPage.notes?.some(note=>note.text==='Native print annotation');
 await sleep(200);const picture=lord.media.screenshot('screenshots'),saved=!!(await media.saveImage(picture,@IMAGE@))?.ok;media.close(picture);
 let paper=true;
 if(source!=='doc'){
  lord.nativeViews.action(options,{action:['set','paper','letter']});__lordNativeView();
  await until(()=>sid!==firstSid&&blob!==firstBlob&&releasedIds.includes(firstBlob)&&lord.doc.stats().imageBytes>0,'paper change');
  const secondInfo=await docRequest(sid,'sizes');paper=JSON.stringify(firstInfo.sizes)!==JSON.stringify(secondInfo.sizes)&&lord.doc.request(firstSid,'pageinfo','{}',0,1000)<0;
 }
 const currentSid=sid,currentBlob=blob,oldOptions=options;
 let savedFile=true;
 if(source==='doc'){
  lord.nativeViews.action(options,{action:['go']});__lordNativeView();await until(()=>answer?.saved,'save annotated PDF');
  const output=await realOpen(answer.saved);const info=await output.pageInfo(0);savedFile=!!info.notes?.some(note=>note.text==='Native print annotation');output.close();
 }else printRequest.set(null);
 await until(()=>unmounted.has(oldOptions)&&releasedIds.includes(currentBlob)&&lord.doc.stats().imageBytes===0&&lord.doc.stats().pending===0,'close');
 const closed=lord.doc.request(currentSid,'pageinfo','{}',0,1000)<0;
 const released=releasedIds.includes(firstBlob)&&releasedIds.includes(currentBlob);
 if(sourceDoc){const info=await sourceDoc.pageInfo(0);savedFile=savedFile&&!!info.notes?.some(note=>note.text==='Native print annotation');sourceDoc.close();}
 const routing=native?jsOpens===0&&nativeOpens>=(source==='doc'?1:2):jsOpens>=(source==='doc'?1:2)&&nativeOpens===0;
 let cancelled=true;
 if(source==='text'&&native){
  const previous=options;documentBlob=0;printRequest.set({source:{text:'Close during open',title:'Cancel'},resolve(){}});
  await until(()=>options!==previous&&documentBlob>0,'pending blob');const pending= documentBlob,cancelOptions=options;printRequest.set(null);
  await until(()=>unmounted.has(cancelOptions)&&releasedIds.includes(pending)&&lord.doc.stats().pending===0&&lord.doc.stats().imageBytes===0,'cancel blob');
  cancelled=releasedIds.includes(pending);
 }
 console.log('print_blob-observation '+JSON.stringify({opened,routing,paper,preserved,savedFile,released,closed,cancelled,saved}));
}
setTimeout(()=>run().catch(e=>console.error('print blob: '+e.message+' '+(e.stack||e))),100);
"#;

#[test]
#[ignore = "requires built axia-server, axia-doc and npm ci"]
fn resident_document_drives_preview_selection_and_save_without_js_mirrors() {
    let repo=std::path::Path::new(env!("CARGO_MANIFEST_DIR")).ancestors().nth(2).unwrap();
    for mode in ["light","dark"] {
      for source in ["path","text","image","doc"] {
        let driver=RESIDENT_DRIVER.replace("@SOURCE@",source);
        let report=ui::run_ui_with_home_and_capture(repo,"print_resident",&driver,mode,1000,"resident.png",60,|home| {
            image::RgbImage::from_pixel(64,64,image::Rgb([230,20,20])).save(home.join("picture.png")).unwrap();
        },|path| {
            if source=="image" {let image=image::open(path).unwrap().to_rgba8();assert!(image.pixels().filter(|p|p[0]>180&&p[1]<80&&p[2]<80).count()>100,"{mode} image");}
        });
        for flag in ["ready","selection","paper","routing","savedFile","closed","original","saved"] {
            assert_eq!(report[flag],true,"{mode}/{source}/{flag}: {report}");
        }
      }
    }
}

#[test]
#[ignore = "requires built axia-server, axia-doc and npm ci"]
fn previous_resident_host_keeps_mirroring_options() {
    let repo=std::path::Path::new(env!("CARGO_MANIFEST_DIR")).ancestors().nth(2).unwrap();
    let driver=RESIDENT_DRIVER.replace("@SOURCE@","text")
        .replace("return request.call(lord.launcher,raw);", "const r=request.call(lord.launcher,raw);if(q.op==='printDialog'&&q.cmd==='capabilities')r.nativeResidentOptions=false;return r;")
        .replace("a.residentOptions!==true||", "a.residentOptions!==false||")
        .replace("||['paper','range','pagesText','copies','color','duplex'].some(k=>k in a.options)||a.options.printers!==null", "")
        .replace("optionEvents===0&&printerEvents===0", "optionEvents>0&&printerEvents>0");
    let report=ui::run_ui_with_timeout(repo,"print_resident",&driver,"light",1000,"resident-previous.png",60);
    for flag in ["ready","selection","paper","routing","savedFile","closed","original","saved"] {assert_eq!(report[flag],true,"{flag}: {report}");}
}

const RESIDENT_DRIVER:&str=r#"
import {createElement as h} from 'react';
import {render,View} from '@lordos/runtime';
import {PrintDialog} from '@ROOT@/sdk/printdialog.jsx';
import {printRequest} from '@ROOT@/sdk/print.js';
import {pdf} from '@ROOT@/sdk/pdf.js';
import {media} from '@ROOT@/sdk/media.js';
import {locale,t} from '@ROOT@/sdk/i18n.js';
const sleep=ms=>new Promise(r=>setTimeout(r,ms)),home=lord.fs.home(),source='@SOURCE@';
locale.set({...locale.get(),lang:'en',region:'pt_BR'});
lord.locale.state({cmd:'patch',value:{region:'pt_BR'}});
{
 const page='0.2 0.2 0.2 rg 10 10 100 100 re f\n',stream='<</Length '+page.length+'>>\nstream\n'+page+'endstream';
 const objects=['<</Type/Catalog/Pages 2 0 R>>','<</Type/Pages/Kids[3 0 R 5 0 R]/Count 2>>',
  '<</Type/Page/Parent 2 0 R/MediaBox[0 0 612 792]/Resources<<>>/Contents 4 0 R>>',stream,
  '<</Type/Page/Parent 2 0 R/MediaBox[0 0 792 612]/Resources<<>>/Contents 6 0 R>>',stream];
 let data='%PDF-1.4\n',offsets=[];for(let i=0;i<objects.length;i++){offsets.push(data.length);data+=(i+1)+' 0 obj\n'+objects[i]+'\nendobj\n';}
 const xref=data.length;data+='xref\n0 '+(objects.length+1)+'\n0000000000 65535 f \n'+offsets.map(o=>String(o).padStart(10,'0')+' 00000 n \n').join('')+'trailer\n<</Size '+(objects.length+1)+'/Root 1 0 R>>\nstartxref\n'+xref+'\n%%EOF\n';lord.fs.write(home+'/source.pdf',data);
}
let handle=0,answer=null,documentEvents=0,optionEvents=0,printerEvents=0,plans=0,mirrored=false,unmounted=false;
const request=lord.launcher.request;lord.launcher.request=raw=>{const q=JSON.parse(raw);if(q.op==='printDialog'&&q.cmd==='plan')plans++;return request.call(lord.launcher,raw);};
const inspect=raw=>{const a=JSON.parse(raw).args;if(a.residentDocument!==true||a.residentOptions!==true||a.options.documentReady||a.options.documentSid||a.options.sourceBlob||a.options.count||['paper','range','pagesText','copies','color','duplex'].some(k=>k in a.options)||a.options.printers!==null)mirrored=true;};
const mount=lord.nativeViews.mount;lord.nativeViews.mount=(node,id,...args)=>{const h=mount(node,id,...args);if(id==='shell:print-dialog'){handle=h;inspect(args[0]);}return h;};
const facts=lord.nativeViews.facts;lord.nativeViews.facts=(h,raw)=>{if(h===handle)inspect(raw);return facts(h,raw);};
const take=lord.nativeViews.take;lord.nativeViews.take=h=>{const events=take(h);if(h===handle)for(const e of events||[]){if(e.kind==='printDocument')documentEvents++;if(e.kind==='printOptionState')optionEvents++;if(e.kind==='printPrinters')printerEvents++;}return events;};
const unmount=lord.nativeViews.unmount;lord.nativeViews.unmount=h=>{if(h===handle)unmounted=true;return unmount(h);};
render(h(View,{style:{width:1000,height:700,backgroundColor:'#eee'}},h(PrintDialog)));
async function until(fn,label){for(let i=0;i<1200&&!fn();i++)await sleep(25);if(!fn())throw Error('timeout '+label+' '+JSON.stringify({handle,answer,documentEvents,plans,mirrored,stats:lord.doc.stats()}));}
async function click(label){await until(()=>handle&&lord.nativeViews.findText(handle,label),'control '+label);const node=lord.nativeViews.findText(handle,label),[x,y,w,h]=lord.getLayout(node);for(const type of ['down','up']){const target=lord.nativeViews.pointer(type,lord.nativeViews.hitTest(x+w/2,y+h/2),x+w/2,y+h/2,0);__lordEvent(type,target,x+w/2,y+h/2,0);}__lordNativeView();await sleep(80);}
async function run(){
 let originalDoc=null,src;
 if(source==='doc'){originalDoc=await pdf.open(home+'/source.pdf');await originalDoc.annot({page:0,type:'note',r:[30,30,28,28],text:'Resident note'});originalDoc.blob=()=>{throw Error('SDK blob called');};src={doc:originalDoc,title:'Resident'};}
 else if(source==='path')src={path:home+'/source.pdf',title:'Resident'};
 else if(source==='image')src={image:home+'/picture.png',title:'Resident'};
 else src={text:'Resident text',title:'Resident'};
 printRequest.set({source:src,resolve(value){answer=value;}});
 const pages=source==='doc'||source==='path'?2:1;
 await until(()=>handle&&lord.doc.stats().imageBytes>0&&lord.nativeViews.findText(handle,t('print.pageOf',{page:1,count:pages}))&&lord.nativeViews.findText(handle,t('print.allPages',{count:pages})),'preview');const ready=true;
 let selection=true,paper=true;
 if(pages===2){
  await click(t('print.range'));await click('1-3, 5');
  if(!lord.nativeViews.key('2','2',0))throw Error('range input');__lordNativeView();
  await until(()=>lord.nativeViews.findText(handle,t('print.pageOf',{page:1,count:1})),'selection');
  selection=!!lord.nativeViews.findText(handle,t('print.pageOf',{page:1,count:1}));
 }
 if(source==='text'||source==='image'){
  const before=lord.doc.stats().imageBytes;await click(t('print.paper.letter'));
  await until(()=>lord.doc.stats().imageBytes>0&&lord.doc.stats().imageBytes!==before,'paper change');
  paper=lord.doc.stats().imageBytes!==before;
 }
 const id=lord.media.screenshot('screenshots'),saved=!!(await media.saveImage(id,@IMAGE@))?.ok;media.close(id);
 await click(t('print.save'));await until(()=>answer?.saved,'save');
 await until(()=>unmounted&&lord.doc.stats().imageBytes===0&&lord.doc.stats().pending===0,'close');
 const output=await pdf.open(answer.saved),page=await output.pageInfo(0),savedFile=output.info.pages===pages&&(source!=='doc'||!!page.notes?.some(n=>n.text==='Resident note'));output.close();
 let original=true;if(originalDoc){const info=await originalDoc.pageInfo(0);original=!!info.notes?.some(n=>n.text==='Resident note');originalDoc.close();}
 const routing=!mirrored&&documentEvents===0&&optionEvents===0&&printerEvents===0&&plans===0,closed=unmounted;
 console.log('print_resident-observation '+JSON.stringify({ready,selection,paper,routing,savedFile,closed,original,saved,documentEvents,optionEvents,printerEvents,plans,mirrored}));
}
setTimeout(()=>run().catch(e=>console.error('print resident: '+e.message+' '+(e.stack||''))),100);
"#;

#[test]
#[ignore = "requires built axia-server, axia-doc and npm ci"]
fn resident_document_reports_errors_and_cleans_up_when_cancelled() {
    let repo=std::path::Path::new(env!("CARGO_MANIFEST_DIR")).ancestors().nth(2).unwrap();
    let report=ui::run_ui_with_timeout(repo,"print_resident_error",RESIDENT_ERROR_DRIVER,"light",1000,"resident-error.png",60);
    for flag in ["pathError","imageError","cancelled","saved"] {assert_eq!(report[flag],true,"{flag}: {report}");}
}

const RESIDENT_ERROR_DRIVER:&str=r#"
import {createElement as h} from 'react';
import {render,View} from '@lordos/runtime';
import {PrintDialog} from '@ROOT@/sdk/printdialog.jsx';
import {printRequest} from '@ROOT@/sdk/print.js';
import {media} from '@ROOT@/sdk/media.js';
import {t} from '@ROOT@/sdk/i18n.js';
const sleep=ms=>new Promise(r=>setTimeout(r,ms));let handle=0,unmounted=new Set(),errors=0;
const mount=lord.nativeViews.mount;lord.nativeViews.mount=(node,id,...args)=>{const h=mount(node,id,...args);if(id==='shell:print-dialog')handle=h;return h;};
const unmount=lord.nativeViews.unmount;lord.nativeViews.unmount=h=>{unmounted.add(h);return unmount(h);};
const take=lord.nativeViews.take;lord.nativeViews.take=h=>{const list=take(h);for(const e of list||[])if(e.kind==='printDocument'&&e.ok===false)errors++;return list;};
render(h(View,{style:{width:1000,height:700}},h(PrintDialog)));
async function until(fn,label){for(let i=0;i<1200&&!fn();i++)await sleep(25);if(!fn())throw Error('timeout '+label);}
async function invalid(src){const old=handle;printRequest.set({source:src,resolve(){}});await until(()=>handle!==old&&lord.nativeViews.findText(handle,t('print.cantPrepare')),'error');const current=handle;printRequest.set(null);await until(()=>unmounted.has(current),'unmount');return errors===0;}
async function run(){
 const pathError=await invalid({path:lord.fs.home()+'/missing.pdf',title:'Missing'});
 const imageError=await invalid({image:'/etc/passwd',title:'Forbidden'});
 const old=handle;printRequest.set({source:{text:'Cancel '.repeat(20000),title:'Cancel'},resolve(){}});
 await until(()=>handle!==old,'mount');const current=handle;
 const id=lord.media.screenshot('screenshots'),saved=!!(await media.saveImage(id,@IMAGE@))?.ok;media.close(id);
 printRequest.set(null);await until(()=>unmounted.has(current)&&lord.doc.stats().pending===0&&lord.doc.stats().imageBytes===0,'cancel');
 console.log('print_resident_error-observation '+JSON.stringify({pathError,imageError,cancelled:true,saved}));
}
setTimeout(()=>run().catch(e=>console.error('print resident error: '+e.message)),100);
"#;
