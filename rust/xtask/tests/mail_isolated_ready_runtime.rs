//! Real isolated Mail/PIM processes, broker routing and axia-maild readiness.
#![cfg(target_os = "linux")]
#[path = "support/ui.rs"]
mod ui;
use std::{fs, path::{Path, PathBuf}, time::{SystemTime, UNIX_EPOCH}};

struct Fixture(PathBuf);
impl Drop for Fixture { fn drop(&mut self) { let _ = fs::remove_dir_all(&self.0); } }
fn fixture(repo: &Path) -> Fixture {
    let stamp=SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
    let root=std::env::temp_dir().join(format!("axia-mail-app-{}-{stamp}",std::process::id()));
    let assets=root.join("assets");let fonts=assets.join("fonts");
    fs::create_dir_all(root.join("server")).unwrap();fs::create_dir_all(&fonts).unwrap();
    for entry in fs::read_dir(repo.join("assets/fonts")).unwrap() {
        let entry=entry.unwrap();if entry.file_type().unwrap().is_file() { fs::copy(entry.path(),fonts.join(entry.file_name())).unwrap(); }
    }
    let host=fs::read_to_string(repo.join("assets/app-host.bundle.js")).unwrap();
    fs::write(assets.join("app-host.bundle.js"),format!("{INSTRUMENT}\n{host}")).unwrap();
    for id in ["mail","calendar","contacts","reminders"] {
        let app=assets.join("sysapps").join(id);fs::create_dir_all(&app).unwrap();
        fs::write(app.join("manifest.json"),serde_json::json!({"id":id,"name":"Mail probe","version":"1","permissions":[],"size":[320,180]}).to_string()).unwrap();
        fs::write(app.join("app.js"),CHILD).unwrap();
    }
    Fixture(root)
}

#[test]
#[ignore = "requires a development build, axia-maild, axia-media, app-host bundle and npm dependencies"]
fn isolated_pim_apps_receive_only_their_results_without_js_polling() {
    let repo=Path::new(env!("CARGO_MANIFEST_DIR")).ancestors().nth(2).unwrap();
    let fixture=fixture(repo);
    let report=ui::run_ui_with_assets(repo,"mail_isolated_ready",DRIVER,1000,"isolated-mail.png",60,&fixture.0.join("server"),&fixture.0.join("assets/fonts"));
    for flag in ["launched","ready","broadcast","saved"] { assert_eq!(report[flag],true,"{flag}: {report}"); }
    for app in ["mail","calendar","contacts","reminders"] {
        for flag in ["appMode","capability","replies","denied","event","lateListener","private","idle","rearmed","noTimers"] {
            assert_eq!(report[app][flag],true,"{app}/{flag}: {report}");
        }
    }
}
const INSTRUMENT: &str = r#"
globalThis.__mailProbeIntervals=0;globalThis.__mailProbePolls=0;globalThis.__mailProbeLeak=false;
const seenIds=new Set(),oldInterval=globalThis.setInterval;
globalThis.setInterval=(fn,ms,...args)=>{if(ms===12||ms===500)globalThis.__mailProbeIntervals++;return oldInterval(fn,ms,...args);};
if(lord.mail){const request=lord.mail.request,poll=lord.mail.poll;
 lord.mail.request=(...args)=>{const id=request(...args);if(id>0)seenIds.add(id);return id;};
 lord.mail.poll=(...args)=>{globalThis.__mailProbePolls++;const rows=poll(...args);for(const m of rows||[])if((m.type==='done'||m.type==='err')&&m.id>0&&!seenIds.has(m.id))globalThis.__mailProbeLeak=true;return rows;};}
"#;
const CHILD: &str = r#"
globalThis.__lordosApp={default:function Probe(){
 const React=__lordos.require('react'),sdk=__lordos.require('@lordos/sdk');
 React.useEffect(()=>{(async()=>{
  const sleep=ms=>new Promise(resolve=>setTimeout(resolve,ms)),app=lord.appId;let wakes=0,events=[];
  const ready=globalThis.__lordMailReady;globalThis.__lordMailReady=(...args)=>{wakes++;return ready(...args);};
  const appMode=lord.mail?.appMode===true,capability=lord.mail?.eventDriven===true;
  let stop=()=>{};if(app!=='contacts')stop=sdk.onMailEvent(e=>events.push(e));lord.mail.start();
  const choices={mail:['status','ping'],calendar:['cal-list','todo-list'],contacts:['book-list','ping'],reminders:['todo-list','cal-list']}[app];
  const tasks=Array.from({length:24},(_,i)=>sdk.mailRequest(choices[i%choices.length]));
  // Broker replies can be received while another synchronous RPC is still active.
  for(let i=0;i<40;i++)lord.mail.available();
  const results=await Promise.all(tasks),replies=results.length===24&&results.every(x=>x&&typeof x==='object');
  let denied=false;try{await sdk.mailRequest(app==='mail'?'not-a-real-op':app==='contacts'?'cal-list':'book-list');}catch(e){denied=!!e.code;}
  lord.fs.write('ready.json',JSON.stringify({ok:true}));
  let lateNoPoll=true;
  if(app==='contacts'){
   const before=globalThis.__mailProbePolls;let released=false;
   for(let i=0;i<600&&!released;i++){await sleep(25);try{released=lord.fs.read('release')==='go';}catch(_){}}
   lateNoPoll=released&&before===globalThis.__mailProbePolls;
   stop=sdk.onMailEvent(e=>events.push(e));
  }
  for(let i=0;i<600&&!events.some(e=>e.ev==='pim-changed');i++)await sleep(25);
  const event=events.some(e=>e.ev==='pim-changed'),lateListener=app!=='contacts'||(lateNoPoll&&event),privateEvents=events.every(e=>!JSON.stringify(e).includes('private-calendar-name'));
  await sleep(200);const before=globalThis.__mailProbePolls;await sleep(700);const idle=before===globalThis.__mailProbePolls;
  const previous=wakes;const pong=await sdk.mailRequest('ping');const rearmed=wakes>previous&&pong.ok===true;
  stop();lord.fs.write('result.json',JSON.stringify({appMode,capability,replies,denied,event,lateListener,private:!globalThis.__mailProbeLeak&&privateEvents,idle,rearmed,noTimers:globalThis.__mailProbeIntervals===0}));
 })().catch(e=>lord.fs.write('result.json',JSON.stringify({failed:true,code:e.code||'error'})));},[]);
 return React.createElement(sdk.Text,null,'Isolated PIM readiness probe');
}};
"#;
const DRIVER: &str = r#"
import {createElement as h} from 'react';
import {render,View} from '@lordos/runtime';
import {mailRequest} from '@ROOT@/sdk/mail.js';
import {media} from '@ROOT@/sdk/media.js';
const sleep=ms=>new Promise(resolve=>setTimeout(resolve,ms));
render(h(View,{style:{width:1000,height:700,backgroundColor:'#e8e8e8'}}));
async function run(){
 const names=['mail','calendar','contacts','reminders'],report={};let launched=true,ready=false,broadcast=false;
 const read=(id,file)=>{try{return JSON.parse(lord.fs.read('.local/share/axia/appdata/'+id+'/'+file));}catch(_){return null;}};
 try{
  lord.mail.start();for(const id of names)launched=!!lord.apps.launchPackage(id)&&launched;
  for(let i=0;i<800&&!ready;i++){await sleep(25);ready=names.every(id=>read(id,'ready.json')?.ok===true);}
  if(ready){const created=await mailRequest('cal-create',{name:'private-calendar-name'});broadcast=created.ok===true;await sleep(350);lord.fs.write('.local/share/axia/appdata/contacts/release','go');}
  for(let i=0;i<800;i++){await sleep(25);if(names.every(id=>read(id,'result.json')))break;}
  for(const id of names)report[id]=read(id,'result.json');
 }finally{for(const id of names)lord.broker.quit(id);}
 const image=lord.media.screenshot('screenshots'),saved=await media.saveImage(image,@IMAGE@);media.close(image);
 console.log('mail_isolated_ready-observation '+JSON.stringify({...report,launched,ready,broadcast,saved:!!saved?.ok}));
}
setTimeout(()=>run().catch(error=>console.error('mail_isolated_ready driver: '+(error.stack||error))),100);
"#;
