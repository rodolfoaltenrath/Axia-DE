//! Restart… and Shut Down… (rust/axia-shell/src/power_dialog.rs, sdk/power.jsx) in the compositor.
//! The session's power calls are replaced: nothing is ever asked of the machine.
#![cfg(target_os = "linux")]
#[path = "support/ui.rs"]
mod ui;

#[test]
#[ignore = "requires built desktop and npm ci; the Restart and Shut Down sheet with captures"]
fn the_power_sheet_is_native_keeps_the_keyboard_and_reports_what_the_host_says() {
    let repo = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).ancestors().nth(2).unwrap();
    for language in ["en", "pt"] {
        let mut driver = DRIVER.replace("@LANG@",language);
        if language == "pt" {
            for (english,portuguese) in [
                ("Restart your computer?","Reiniciar o computador?"),
                ("Shut down your computer?","Desligar o computador?"),
                ("Restarting automatically in ","Reinício automático em "),
                ("Shutting down","Desligando"),("was not authorized","não foi autorizada"),
                ("restart or shut down the computer","reiniciar nem desligar o computador"),
                ("'Restart'","'Reiniciar'"),("'Cancel'","'Cancelar'"),
            ] { driver = driver.replace(english,portuguese); }
        }
        for action in ["reboot", "poweroff"] {
            let kind = format!("power_dialog_{language}_{action}");
            if let Some(base) = std::env::var_os("AXIA_POWER_DIALOG_OUTPUT") {
                std::env::set_var(format!("AXIA_{}_OUTPUT",kind.to_ascii_uppercase()),std::path::PathBuf::from(base).join(language).join(action));
            }
            let driver = if action == "poweroff" {
                driver.replace("askPower('reboot');const shown=", "askPower('poweroff');const shown=")
                    .replace("const shown=await shows('Restart your computer?')&&await shows('Restarting automatically in ')","const shown=await shows('Shut down your computer?')&&await shows('Shutting down automatically in ')")
                    .replace("const shown=await shows('Reiniciar o computador?')&&await shows('Reinício automático em ')","const shown=await shows('Desligar o computador?')&&await shows('Desligamento automático em ')")
            } else { driver.clone() }.replace("@KIND@",&kind);
            for mode in ["light", "dark"] {
                for width in [640, 1000] {
                    let report = ui::run_ui(repo, &kind, &driver, mode, width, "power.png");
                    for flag in ["nativeSavedBeforeHost", "nativeResumedOnRefusal", "noJsCheckpoint", "staleSendIgnored", "duplicateSendIgnored", "noSourceTransport", "nativeMount", "nativeSources", "nativeRevision", "staleFacts", "headless", "offered", "shown", "apps", "escaped", "outside", "sheetClick", "sent", "kept",
                        "refused", "closed", "clicked", "refusedAtOnce", "withdrawn", "saved"] {
                        assert_eq!(report[flag], true, "{language}/{mode}/{width}/{flag}: {report}");
                    }
                    assert_eq!(report["requests"], serde_json::json!(["poweroff", "reboot"]), "{report}");
                }
            }
        }
    }
}

const DRIVER: &str = r#"
import {createElement as h} from 'react';
import {render,View,screen} from '@lordos/runtime';
import {askPower,canPower,PowerDialog,powerAsk} from '@ROOT@/sdk/power.jsx';
import {configureWindows,wm} from '@ROOT@/sdk/windows.js';
import {ThemeProvider} from '@ROOT@/sdk/theme.js';
import {makeTheme} from '@ROOT@/themes/default/tokens.js';
import {enableShellLayers,Layer} from '@ROOT@/sdk/layers.js';
import {settings} from '@ROOT@/sdk/settings.js';
import {startSessionRestore} from '@ROOT@/sdk/sessionrestore.jsx';
import {media} from '@ROOT@/sdk/media.js';
import {nativeCatalogFacts} from '@ROOT@/sdk/nativecatalog.js';
import {powerBridge} from '@ROOT@/sdk/nativepower.js';
const sleep=ms=>new Promise(resolve=>setTimeout(resolve,ms));
async function until(fn){for(let i=0;i<150&&!fn();i++)await sleep(20);return!!fn();}
const headless=typeof lord.session.hostPower==='function'&&!lord.session.hostPower();
screen.displays=screen.displays.map(display=>({...display,x:9000,y:9000,w:10,h:10}));
const real=lord.session,requests=[];let answer=true,nativeSavedBeforeHost=true,noJsCheckpoint=true;
const checkpoint=()=>lord.settings.state({cmd:'snapshot'});
const savedWindows=()=>checkpoint().state.sessionSaved;
const request=lord.nativeApps.request;
lord.nativeApps.request=raw=>{const input=JSON.parse(raw);if(input.cmd==='sessionRestore'&&['flush','resume'].includes(input.action)){noJsCheckpoint=false;throw Error('JS checkpoint');}return request.call(lord.nativeApps,raw);};
lord.session={...real,hostPower:()=>true,power:action=>{const profile=checkpoint();nativeSavedBeforeHost&&=profile.state.sessionSaved?.clean===true&&profile.state.sessionSaved.windows.some(w=>w.id==='app:sample')&&!profile.dirty&&!profile.pending&&!profile.saveError;requests.push(action);return answer;}};
let nativeMount=true,noSourceTransport=true,lastFacts={focused:true},factCount=0;let handle=0;const mount=lord.nativeViews.mount,unmount=lord.nativeViews.unmount;
lord.nativeViews.mount=(node,id,raw,...source)=>{const view=mount(node,id,raw,...source);if(id==='shell:power'){nativeMount=false;handle=view;lastFacts=JSON.parse(raw);const input=lastFacts;noSourceTransport&&=!('apps'in(input.args||{}))&&!('display'in(input.args||{}))&&!('registry'in input)&&!('catalog'in input);}return view;};
const facts=lord.nativeViews.facts;
lord.nativeViews.facts=(view,raw)=>{if(view===handle){lastFacts=JSON.parse(raw);factCount++;}return facts(view,raw);};
lord.nativeViews.unmount=view=>{if(view===handle)handle=0;return unmount(view);};
configureWindows({apps:[{id:'sample',name:'Sample App',Component:()=>null}],workArea:{x:0,y:0,w:@WIDTH@,h:700}});
settings.set({language:'@LANG@',mode:'@MODE@',effects:false,sessionRestore:'always',sessionBrowsers:false,sessionSaved:null});
startSessionRestore();
const theme=makeTheme({mode:'@MODE@',accent:'azul',effects:false});
wm.open('sample');
enableShellLayers();
render(h(ThemeProvider,{tokens:theme},h(View,{style:{width:@WIDTH@,height:700,backgroundColor:theme.windowBg}},null)));
const status=()=>{const state=lord.nativeApps.request(JSON.stringify({cmd:'powerCommand',action:'status'}));handle=state.handle;return state;};
const text=()=>{status();return handle?lord.nativeViews.text(handle)||'':'';};
const shows=part=>until(()=>text().includes(part));
const key=name=>{__lordKey(0,1,name,'',name,0);__lordKey(0,0,name,'',name,0);globalThis.__lordNativeView();};
const press=(x,y)=>{for(const type of ['down','up']){const target=lord.nativeViews.pointer(type,lord.nativeViews.hitTest(x,y),x,y,0);__lordEvent(type,target,x,y,0);globalThis.__lordNativeView();}};
const click=label=>{const [x,y,w,height]=lord.getLayout(lord.nativeViews.findText(handle,label));press(x+w/2,y+height/2);};
const gone=()=>until(()=>!status().opened&&!status().handle&&!powerAsk.get());
async function run(){
 const offered=canPower();
 askPower('reboot');const shown=await shows('Restart your computer?')&&await shows('Restarting automatically in ');
 powerBridge.perform({kind:'powerSend',nonce:-1,action:'poweroff'});const staleSendIgnored=requests.length===0;
 const apps=await shows('Sample App');const nativeSources=apps&&screen.displays[0].x===9000;
 const metadata=nativeCatalogFacts(true).get(),beforeFacts=factCount;
 const publish=name=>lord.nativeApps.request(JSON.stringify({cmd:'metadata',...metadata,registry:metadata.registry.map(app=>app.id==='sample'?{...app,name}:app)}));
 publish('Native Sample');const nativeRevision=await shows('Native Sample')&&factCount===beforeFacts;
 facts(handle,JSON.stringify({...lastFacts,args:{...lastFacts.args,apps:['Forged'],display:{x:9000,y:9000,w:10,h:10}}}));globalThis.__lordNativeView();
 const staleFacts=text().includes('Native Sample')&&!text().includes('Forged');
 publish('Sample App');await shows('Sample App');
 await sleep(330);const image=lord.media.screenshot('screenshots'),saved=await media.saveImage(image,@IMAGE@);media.close(image);
 key('Escape');const escaped=await gone()&&requests.length===0;
 // a click on the sheet stays there; beside it, it cancels
 askPower('poweroff');await shows('Shut down your computer?');await sleep(100);
 click('Shut down your computer?');await sleep(100);const sheetClick=!!handle&&text().includes('Shut down your computer?');
 press(5,5);const outside=await gone()&&requests.length===0;
 // Enter sends it; the sheet then waits, and no key or new question takes it away
 askPower('poweroff');await shows('Shut down your computer?');await sleep(100);key('Enter');
 const sent=await shows('Shutting down')&&requests.join()==='poweroff';
 powerBridge.perform({kind:'powerSend',nonce:status().nonce,action:'reboot'});const duplicateSendIgnored=requests.join()==='poweroff';
 key('Escape');askPower('reboot');await sleep(150);const kept=!!handle&&text().includes('Shutting down');
 globalThis.__lordHw('session-power',{ok:false,why:'denied'});const refused=await shows('was not authorized');
 let nativeResumedOnRefusal=savedWindows()?.clean===false&&savedWindows().windows.some(w=>w.id==='app:sample');
 key('Escape');const closed=await gone();
 // the button asks too; a host that cannot even be asked says so
 answer=false;askPower('reboot');await shows('Restart your computer?');await sleep(100);click('Restart');
 const clicked=await until(()=>requests.length===2);const refusedAtOnce=await shows('restart or shut down the computer');
 nativeResumedOnRefusal&&=savedWindows()?.clean===false&&savedWindows().windows.some(w=>w.id==='app:sample');
 click('Cancel');await gone();
 lord.session={...real,hostPower:()=>false,power:()=>{throw new Error('asked without host power');}};
 const withdrawn=!canPower();
 lord.session=real;
 console.log('@KIND@-observation '+JSON.stringify({nativeSavedBeforeHost,nativeResumedOnRefusal,noJsCheckpoint,staleSendIgnored,duplicateSendIgnored,nativeMount,noSourceTransport,nativeSources,nativeRevision,staleFacts,headless,offered,shown,apps,escaped,outside,sheetClick,sent,kept,refused,closed,clicked,refusedAtOnce,withdrawn,requests,saved:!!saved?.ok}));
}
setTimeout(()=>run().catch(error=>console.error('power_dialog driver: '+(error.stack||error))),200);
"#;
