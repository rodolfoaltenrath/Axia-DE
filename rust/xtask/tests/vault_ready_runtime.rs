//! Session vault readiness and a real isolated keyring client. No real user data is used.
#![cfg(target_os = "linux")]
#[path = "support/ui.rs"]
mod ui;
use std::{fs, os::unix::fs::PermissionsExt, path::Path};

fn prepare(home: &Path) {
    let app = home.join(".local/share/axia/apps/vault-wake-probe");
    fs::create_dir_all(&app).unwrap();
    fs::create_dir_all(home.join(".local/share/axia/appdata/vault-wake-probe")).unwrap();
    fs::write(app.join("manifest.json"), serde_json::json!({"id":"vault-wake-probe","name":"Vault probe","version":"1","permissions":[],"size":[320,180]}).to_string()).unwrap();
    fs::write(app.join("app.js"), CHILD).unwrap();
    fn own_tree(path: &Path) {
        fs::set_permissions(path, fs::Permissions::from_mode(0o700)).unwrap();
        if unsafe { libc::geteuid() } == 0 {
            let p = std::ffi::CString::new(path.as_os_str().as_encoded_bytes()).unwrap();
            assert_eq!(unsafe { libc::chown(p.as_ptr(),65534,65534) }, 0);
        }
        if path.is_dir() { for e in fs::read_dir(path).unwrap() { own_tree(&e.unwrap().path()); } }
    }
    own_tree(&home.join(".local"));
}

#[test]
#[ignore = "requires axia-server, axia-vault, axia-media, app-host bundle and npm dependencies"]
fn session_vault_wakes_on_results_and_keeps_broker_replies_private() {
    let repo = Path::new(env!("CARGO_MANIFEST_DIR")).ancestors().nth(2).unwrap();
    let report = ui::run_ui_with_home_and_capture(repo, "vault_ready", DRIVER, "light", 640, "vault.png", 50, prepare, |_| {});
    for flag in ["available", "capability", "replies", "error", "created", "event", "isolated", "private", "idle", "rearmed", "noTimers", "saved"] {
        assert_eq!(report[flag], true, "{flag}: {report}");
    }
}

#[test]
#[ignore = "requires built compositor and npm dependencies"]
fn isolated_and_older_vault_hosts_keep_polling_fallback() {
    let repo = Path::new(env!("CARGO_MANIFEST_DIR")).ancestors().nth(2).unwrap();
    let report = ui::run_ui_with_timeout(repo, "vault_legacy", LEGACY, "light", 640, "legacy.png", 20);
    for flag in ["reply", "event", "error", "fallback", "saved"] { assert_eq!(report[flag], true, "{flag}: {report}"); }
}

const CHILD: &str = r#"
globalThis.__lordosApp={default:function Probe(){
 const React=__lordos.require('react'),sdk=__lordos.require('@lordos/sdk');
 React.useEffect(()=>{(async()=>{
  let ok=false,privateApi=!lord.vault&&!!lord.keyring;
  try { await sdk.keyring.set('ignored',{service:'fixture.example',account:'tester',secret:'fixture-private-value-482'});
   const item=await sdk.keyring.get('ignored',{service:'fixture.example',account:'tester'});
   ok=item?.secret==='fixture-private-value-482'&&item?.owner==='app.vault-wake-probe';
  } catch(e) { /* the parent receives only the success flag */ }
  lord.fs.write('result.json',JSON.stringify({ok,privateApi}));
 })();},[]);
 return React.createElement(sdk.Text,null,'Isolated keyring probe');
}};
"#;

const DRIVER: &str = r#"
import {createElement as h} from 'react';
import {render,View} from '@lordos/runtime';
import {media} from '@ROOT@/sdk/media.js';
const sleep=ms=>new Promise(resolve=>setTimeout(resolve,ms));
let polls=0,wakes=0,intervals=0,leaked=false;
const poll=lord.vault.poll;lord.vault.poll=(...args)=>{polls++;const s=poll(...args);if(s&&s.includes('fixture-private-value-482'))leaked=true;return s;};
const interval=globalThis.setInterval;globalThis.setInterval=(fn,ms,...args)=>{if(ms===8||ms===600)intervals++;return interval(fn,ms,...args);};
render(h(View,{style:{width:640,height:700,backgroundColor:'#e8e8e8'}}));
async function run(){
 const {vaultAvailable,vaultRequest,onVaultEvent}=await import('@ROOT@/sdk/vault.js');
 const ready=globalThis.__lordVaultReady;globalThis.__lordVaultReady=(...args)=>{wakes++;return ready(...args);};
 const available=vaultAvailable(),capability=lord.vault.eventDriven===true;
 const results=await Promise.all(Array.from({length:24},()=>vaultRequest('status')));
 const replies=results.length===24&&results.every(r=>r.ok===true);
 let error=false;try{await vaultRequest('not-a-valid-op');}catch(e){error=!!e.code;}
 let events=[];const stop=onVaultEvent(e=>events.push(e.ev));
 const login=await vaultRequest('create',{v:'login',method:'password',password:'fixture-password-not-real',targetMs:100});
 const created=login.ok===true,event=events.includes('unlocked');
 let child=null,isolated=false;
 try {
  if(!lord.apps.launchPackage('vault-wake-probe'))throw Error('isolated probe did not start');
  for(let i=0;i<400&&!child;i++) { await sleep(25);try{child=JSON.parse(lord.fs.read('.local/share/axia/appdata/vault-wake-probe/result.json'));}catch(_){} }
  isolated=child?.ok===true&&child?.privateApi===true;
 } finally { lord.broker.quit('vault-wake-probe'); }
 await sleep(300);const before=polls;await sleep(700);const idle=before===polls;
 const previous=wakes;const status=await vaultRequest('status');const rearmed=wakes>previous&&status.ok===true;
 const priv=!leaked;stop();
 const image=lord.media.screenshot('screenshots'),saved=await media.saveImage(image,@IMAGE@);media.close(image);
 console.log('vault_ready-observation '+JSON.stringify({available,capability,replies,error,created,event,isolated,private:priv,idle,rearmed,noTimers:intervals===0,saved:!!saved?.ok}));
}
setTimeout(()=>run().catch(error=>console.error('vault_ready driver: '+(error.stack||error))),100);
"#;

const LEGACY: &str = r#"
import {createElement as h} from 'react';
import {render,View} from '@lordos/runtime';
import {media} from '@ROOT@/sdk/media.js';
let queue=[],sequence=0,intervals=[];
lord.vault={appMode:true,available:()=>true,request:()=>++sequence,poll:()=>{if(!queue.length)return null;const q=queue;queue=[];return JSON.stringify(q);}};
const interval=globalThis.setInterval;globalThis.setInterval=(fn,ms,...args)=>{intervals.push(ms);return interval(fn,ms,...args);};
render(h(View,{style:{width:640,height:700,backgroundColor:'#e8e8e8'}}));
async function run(){
 const {vaultRequest,onVaultEvent}=await import('@ROOT@/sdk/vault.js');
 let events=[];const stop=onVaultEvent(e=>events.push(e.ev));
 const good=vaultRequest('status'),bad=vaultRequest('bad').then(()=>false,e=>e.code==='locked');
 queue.push({id:1,kind:'rep',data:{ok:true}},{id:2,kind:'rep',data:{error:'locked'}},{id:0,kind:'evt',data:{ev:'changed'}});
 const reply=(await good).ok===true,error=await bad,event=events.includes('changed'),fallback=intervals.includes(8)&&intervals.includes(600);stop();
 const image=lord.media.screenshot('screenshots'),saved=await media.saveImage(image,@IMAGE@);media.close(image);
 console.log('vault_legacy-observation '+JSON.stringify({reply,error,event,fallback,saved:!!saved?.ok}));
}
setTimeout(()=>run().catch(error=>console.error('vault_legacy driver: '+(error.stack||error))),100);
"#;
