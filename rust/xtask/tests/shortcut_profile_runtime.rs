//! Session and isolated-app coverage of native shortcut profiles.
#![cfg(target_os = "linux")]
#[path = "support/ui.rs"]
mod ui;
use std::{fs, os::unix::fs::PermissionsExt, path::Path};

fn prepare(home: &Path) {
    let id = "shortcut-profile-probe";
    let package = home.join(".local/share/axia/apps").join(id);
    fs::create_dir_all(&package).unwrap();
    fs::create_dir_all(home.join(".local/share/axia/appdata").join(id)).unwrap();
    fs::write(package.join("manifest.json"),serde_json::json!({"id":id,"name":"Shortcut profile probe","version":"1","permissions":[],"size":[320,180]}).to_string()).unwrap();
    fs::write(package.join("app.js"), CHILD.replace("@PROBE@", PROBE)).unwrap();
    fn own(path: &Path) {
        fs::set_permissions(path, fs::Permissions::from_mode(0o700)).unwrap();
        if unsafe { libc::geteuid() } == 0 {
            let name = std::ffi::CString::new(path.as_os_str().as_encoded_bytes()).unwrap();
            assert_eq!(unsafe { libc::chown(name.as_ptr(), 65534, 65534) }, 0);
        }
        if path.is_dir() {
            for entry in fs::read_dir(path).unwrap() {
                own(&entry.unwrap().path());
            }
        }
    }
    own(&home.join(".local"));
}

#[test]
#[ignore = "requires built compositor, app-host and npm dependencies"]
fn shortcut_profiles_preserve_sdk_contract_in_session_and_isolated_app() {
    let repo = Path::new(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .nth(2)
        .unwrap();
    let driver = DRIVER.replace("@PROBE@", PROBE);
    let report = ui::run_ui_with_home(
        repo,
        "shortcut_profile",
        &driver,
        "light",
        640,
        "shortcut-profile.png",
        prepare,
    );
    for host in ["session", "isolated"] {
        for flag in ["native", "normalized", "bindings", "preserved", "overridden", "cached", "glass"] {
            assert_eq!(report[host][flag], true, "{host}/{flag}: {report}");
        }
    }
    assert_eq!(report["saved"], true, "{report}");
}
const PROBE: &str = r#"
function probe(m, isSession){
 const req=lord.launcher.request.bind(lord.launcher);let calls=0;
 lord.launcher.request=x=>{calls++;return req(x);};
 const tables=req(JSON.stringify({op:'shortcutProfile',cmd:'bindings'}));
 const native=tables.linux.files[0]==='Meta+E'&&tables.macos.closeWindow.length===0;
 const normalized=m.shortcutProfile(null)==='macos'&&m.shortcutProfile('linux')==='linux'&&m.shortcutProfile('invalid')==='macos';
 let bindings=true,preserved=true,overridden=true,cached=true,glass=true;
 if(isSession){
  const action=()=>42, original={id:'search',keys:['Meta+Space'],run:action};
  preserved=m.profileEntry(original,'linux')===original&&original.run()===42;
  const selected=m.profileEntry({id:'switchApps',keys:[],show:['old'],run:action},'linux');
  bindings=selected.keys.join('|')==='Meta+Tab|Meta+Shift+Tab|Alt+Tab|Alt+Shift+Tab'&&selected.run===action;
  overridden=selected.show===undefined&&m.profileEntry({id:'quit',keys:['Meta+Q']},'linux').keys.length===0;
  cached=calls===1; m.profileEntry(original,'macos'); cached&&=calls===1;
  const style=dockGlass({mode:'dark',effects:true,dockBg:'#123456',dockBorder:'#abcdef',blur:18});
  const off=dockGlass({mode:'dark',effects:false,blur:18});
  glass=style.backgroundColor==='#123456'&&style.border==='1px solid #abcdef'&&style.backdropFilter==='blur(18px)'&&off.backdropFilter==='blur(0px)'&&off.backgroundColor===lord.settings.glassMaterial(true,false).backgroundColor;
 } else {
  bindings=tables.linux['capture.area'][0]==='Meta+Shift+S';
 }
 return {native,normalized,bindings,preserved,overridden,cached,glass};
}
"#;
const CHILD: &str = r#"
@PROBE@
globalThis.__lordosApp={default:function Probe(){
 const React=__lordos.require('react'),sdk=__lordos.require('@lordos/sdk');
 React.useEffect(()=>{try{lord.fs.write('profile.json',JSON.stringify(probe(sdk, false)));}catch(e){lord.fs.write('profile.json',JSON.stringify({error:String(e)}));}},[]);
 return React.createElement(sdk.Text,null,'Shortcut profile probe');
}};
"#;
const DRIVER: &str = r#"
import {createElement as h} from 'react';
import {render,View} from '@lordos/runtime';
import * as profile from '@ROOT@/sdk/shortcutprofile.js';
import {dockGlass} from '@ROOT@/sdk/glass.js';
import {media} from '@ROOT@/sdk/media.js';
@PROBE@
const sleep=ms=>new Promise(resolve=>setTimeout(resolve,ms));
async function run(){
 render(h(View,{style:{width:640,height:700,backgroundColor:'#e8e8e8'}}));
 const session=probe(profile, true),id='shortcut-profile-probe';let isolated=null;
 try{
  if(!lord.apps.launchPackage(id))throw Error('isolated app did not start');
  for(let i=0;i<200&&!isolated;i++){try{isolated=JSON.parse(lord.fs.read('.local/share/axia/appdata/'+id+'/profile.json'));}catch{}if(!isolated)await sleep(25);}
  const image=lord.media.screenshot('screenshots'),saved=await media.saveImage(image,@IMAGE@);media.close(image);
  console.log('shortcut_profile-observation '+JSON.stringify({session,isolated,saved:!!saved?.ok}));
 }finally{lord.broker.quit(id);}
}
setTimeout(()=>run().catch(error=>console.error('shortcut_profile driver: '+String(error)+' '+(error.stack||''))),40);
"#;
