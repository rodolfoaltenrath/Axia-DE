//! Real system Passwords process, its dedicated vault channel and Rust app loop.
#![cfg(target_os = "linux")]
#[path = "support/ui.rs"]
mod ui;
use std::{fs, path::{Path, PathBuf}, time::{SystemTime, UNIX_EPOCH}};

struct Fixture(PathBuf);
impl Drop for Fixture { fn drop(&mut self) { let _ = fs::remove_dir_all(&self.0); } }
fn fixture(repo: &Path) -> Fixture {
    let stamp=SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
    let root=std::env::temp_dir().join(format!("axia-vault-app-{}-{stamp}",std::process::id()));
    let assets=root.join("assets");let fonts=assets.join("fonts");let app=assets.join("sysapps/passwords");
    fs::create_dir_all(root.join("server")).unwrap();fs::create_dir_all(&fonts).unwrap();fs::create_dir_all(&app).unwrap();
    for entry in fs::read_dir(repo.join("assets/fonts")).unwrap() {
        let entry=entry.unwrap();if entry.file_type().unwrap().is_file() { fs::copy(entry.path(),fonts.join(entry.file_name())).unwrap(); }
    }
    let host=fs::read_to_string(repo.join("assets/app-host.bundle.js")).unwrap();
    fs::write(assets.join("app-host.bundle.js"),format!("{INSTRUMENT}\n{host}")).unwrap();
    fs::write(app.join("manifest.json"),serde_json::json!({"id":"passwords","name":"Vault probe","version":"1","permissions":[],"size":[320,180]}).to_string()).unwrap();
    fs::write(app.join("app.js"),CHILD).unwrap();
    Fixture(root)
}

#[test]
#[ignore = "requires a development build, axia-vault, axia-media, app-host bundle and npm dependencies"]
fn isolated_passwords_uses_its_real_channel_without_js_polling() {
    let repo=Path::new(env!("CARGO_MANIFEST_DIR")).ancestors().nth(2).unwrap();
    let fixture=fixture(repo);
    let report=ui::run_ui_with_assets(repo,"vault_isolated_ready",DRIVER,640,"isolated.png",50,&fixture.0.join("server"),&fixture.0.join("assets/fonts"));
    for flag in ["launched","appMode","capability","replies","error","created","event","idle","rearmed","noTimers","private","sessionEvents","saved"] {
        assert_eq!(report[flag],true,"{flag}: {report}");
    }
}

const INSTRUMENT: &str = r#"
globalThis.__vaultProbeIntervals=0;globalThis.__vaultProbePolls=0;
const oldInterval=globalThis.setInterval;globalThis.setInterval=(fn,ms,...args)=>{if(ms===8||ms===600)globalThis.__vaultProbeIntervals++;return oldInterval(fn,ms,...args);};
if(lord.vault){const oldPoll=lord.vault.poll;lord.vault.poll=(...args)=>{globalThis.__vaultProbePolls++;return oldPoll(...args);};}
"#;
const CHILD: &str = r#"
globalThis.__lordosApp={default:function Probe(){
 const React=__lordos.require('react'),sdk=__lordos.require('@lordos/sdk');
 React.useEffect(()=>{(async()=>{
  const sleep=ms=>new Promise(resolve=>setTimeout(resolve,ms));let wakes=0,events=[];
  const ready=globalThis.__lordVaultReady;globalThis.__lordVaultReady=(...args)=>{wakes++;return ready(...args);};
  const appMode=lord.vault?.appMode===true,capability=lord.vault?.eventDriven===true;
  const stop=sdk.onVaultEvent(e=>events.push(e.ev));
  const results=await Promise.all(Array.from({length:20},()=>sdk.vaultRequest('status')));
  const replies=results.length===20&&results.every(r=>r.ok===true);
  let error=false;try{await sdk.vaultRequest('list');}catch(e){error=e.code==='locked';}
  const made=await sdk.vaultRequest('create',{method:'password',password:'fixture-isolated-password',targetMs:100});
  const created=made.ok===true&&typeof made.recovery==='string'&&made.recovery.length>0;
  await sdk.vaultRequest('lock');const event=events.includes('unlocked')&&events.includes('locked');
  await sleep(200);const before=globalThis.__vaultProbePolls;await sleep(700);const idle=globalThis.__vaultProbePolls===before;
  const previous=wakes;const status=await sdk.vaultRequest('status');const rearmed=wakes>previous&&status.ok===true;
  stop();lord.fs.write('readiness.json',JSON.stringify({appMode,capability,replies,error,created,event,idle,rearmed,noTimers:globalThis.__vaultProbeIntervals===0}));
 })().catch(e=>lord.fs.write('readiness.json',JSON.stringify({failed:true,code:e.code||'error'})));},[]);
 return React.createElement(sdk.Text,null,'Isolated vault readiness probe');
}};
"#;
const DRIVER: &str = r#"
import {createElement as h} from 'react';
import {render,View} from '@lordos/runtime';
import {media} from '@ROOT@/sdk/media.js';
const sleep=ms=>new Promise(resolve=>setTimeout(resolve,ms));
render(h(View,{style:{width:640,height:700,backgroundColor:'#e8e8e8'}}));
async function run(){
 let leaked=false,report=null;const poll=lord.vault.poll;
 lord.vault.poll=(...args)=>{const raw=poll(...args);if(raw&&raw.includes('"recovery":'))leaked=true;return raw;};
 const {onVaultEvent}=await import('@ROOT@/sdk/vault.js');let events=[];const stop=onVaultEvent(e=>events.push(e.ev));
 let launched=false;
 try {
  launched=!!lord.apps.launchPackage('passwords');
  for(let i=0;i<1000&&!report;i++){await sleep(25);try{report=JSON.parse(lord.fs.read('.local/share/axia/appdata/passwords/readiness.json'));}catch(_){}}
 } finally { lord.broker.quit('passwords'); }
 const image=lord.media.screenshot('screenshots'),saved=await media.saveImage(image,@IMAGE@);media.close(image);
 stop();console.log('vault_isolated_ready-observation '+JSON.stringify({...report,launched,private:!leaked,sessionEvents:events.includes('unlocked')&&events.includes('locked'),saved:!!saved?.ok}));
}
setTimeout(()=>run().catch(error=>console.error('vault_isolated_ready driver: '+(error.stack||error))),100);
"#;
