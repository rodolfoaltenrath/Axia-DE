//! Restart… and Shut Down… (rust/axia-shell/src/power_dialog.rs, sdk/power.jsx) in the compositor.
//! The session's power calls are replaced: nothing is ever asked of the machine.
#![cfg(target_os = "linux")]
#[path = "support/ui.rs"]
mod ui;

#[test]
#[ignore = "requires built desktop and npm ci; the Restart and Shut Down sheet with captures"]
fn the_power_sheet_is_native_keeps_the_keyboard_and_reports_what_the_host_says() {
    let repo = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).ancestors().nth(2).unwrap();
    for mode in ["light", "dark"] {
        for width in [640, 1000] {
            let report = ui::run_ui(repo, "power_dialog", DRIVER, mode, width, "power.png");
            for flag in ["headless", "offered", "shown", "apps", "escaped", "outside", "sheetClick", "sent", "kept",
                "refused", "closed", "clicked", "refusedAtOnce", "withdrawn", "saved"] {
                assert_eq!(report[flag], true, "{mode}/{width}/{flag}: {report}");
            }
            assert_eq!(report["requests"], serde_json::json!(["poweroff", "reboot"]), "{report}");
        }
    }
}

const DRIVER: &str = r#"
import {createElement as h} from 'react';
import {render,View} from '@lordos/runtime';
import {askPower,canPower,PowerDialog,powerAsk} from '@ROOT@/sdk/power.jsx';
import {configureWindows,wm,registerBuiltinApp} from '@ROOT@/sdk/windows.js';
import {ThemeProvider} from '@ROOT@/sdk/theme.js';
import {makeTheme} from '@ROOT@/themes/default/tokens.js';
import {enableShellLayers,Layer} from '@ROOT@/sdk/layers.js';
import {settings} from '@ROOT@/sdk/settings.js';
import {media} from '@ROOT@/sdk/media.js';
const sleep=ms=>new Promise(resolve=>setTimeout(resolve,ms));
async function until(fn){for(let i=0;i<150&&!fn();i++)await sleep(20);return!!fn();}
const headless=typeof lord.session.hostPower==='function'&&!lord.session.hostPower();
const real=lord.session,requests=[];let answer=true;
lord.session={...real,hostPower:()=>true,power:action=>{requests.push(action);return answer;}};
let handle=0;const mount=lord.nativeViews.mount,unmount=lord.nativeViews.unmount;
lord.nativeViews.mount=(node,id,raw,...source)=>{const view=mount(node,id,raw,...source);if(id==='shell:power')handle=view;return view;};
lord.nativeViews.unmount=view=>{if(view===handle)handle=0;return unmount(view);};
configureWindows({apps:[],workArea:{x:0,y:0,w:@WIDTH@,h:700}});
registerBuiltinApp({id:'sample',name:'Sample App',builtin:true});
settings.set({language:'en',mode:'@MODE@',effects:false});
const theme=makeTheme({mode:'@MODE@',accent:'azul',effects:false});
wm.open('sample');
enableShellLayers();
render(h(ThemeProvider,{tokens:theme},h(View,{style:{width:@WIDTH@,height:700,backgroundColor:theme.windowBg}},h(Layer,{name:'modal'},h(PowerDialog)))));
const text=()=>handle?lord.nativeViews.text(handle)||'':'';
const shows=part=>until(()=>text().includes(part));
const key=name=>{__lordKey(0,1,name,'',name,0);__lordKey(0,0,name,'',name,0);globalThis.__lordNativeView();};
const press=(x,y)=>{for(const type of ['down','up']){const target=lord.nativeViews.pointer(type,lord.nativeViews.hitTest(x,y),x,y,0);__lordEvent(type,target,x,y,0);globalThis.__lordNativeView();}};
const click=label=>{const [x,y,w,height]=lord.getLayout(lord.nativeViews.findText(handle,label));press(x+w/2,y+height/2);};
const gone=()=>until(()=>!handle&&!powerAsk.get());
async function run(){
 const offered=canPower();
 askPower('reboot');const shown=await shows('Restart the computer now?')&&await shows('the computer will restart in ');
 const apps=await shows('Sample App');
 await sleep(150);const image=lord.media.screenshot('screenshots'),saved=await media.saveImage(image,@IMAGE@);media.close(image);
 key('Escape');const escaped=await gone()&&requests.length===0;
 // a click on the sheet stays there; beside it, it cancels
 askPower('poweroff');await shows('Shut down the computer now?');await sleep(100);
 click('Shut down the computer now?');await sleep(100);const sheetClick=!!handle&&text().includes('Shut down the computer now?');
 press(5,5);const outside=await gone()&&requests.length===0;
 // Enter sends it; the sheet then waits, and no key or new question takes it away
 askPower('poweroff');await shows('Shut down the computer now?');await sleep(100);key('Enter');
 const sent=await shows('Shutting down')&&requests.join()==='poweroff';
 key('Escape');askPower('reboot');await sleep(150);const kept=!!handle&&text().includes('Shutting down');
 globalThis.__lordHw('session-power',{ok:false,why:'denied'});const refused=await shows('was not authorized');
 key('Escape');const closed=await gone();
 // the button asks too; a host that cannot even be asked says so
 answer=false;askPower('reboot');await shows('Restart the computer now?');await sleep(100);click('Restart');
 const clicked=await until(()=>requests.length===2);const refusedAtOnce=await shows('restart or shut down the computer');
 click('Cancel');await gone();
 lord.session={...real,hostPower:()=>false,power:()=>{throw new Error('asked without host power');}};
 const withdrawn=!canPower();
 lord.session=real;
 console.log('power_dialog-observation '+JSON.stringify({headless,offered,shown,apps,escaped,outside,sheetClick,sent,kept,refused,closed,clicked,refusedAtOnce,withdrawn,requests,saved:!!saved?.ok}));
}
setTimeout(()=>run().catch(error=>console.error('power_dialog driver: '+(error.stack||error))),200);
"#;
