//! Real session and isolated-app coverage of the native network-list model.
#![cfg(target_os = "linux")]
#[path = "support/ui.rs"]
mod ui;
use std::{fs, os::unix::fs::PermissionsExt, path::Path};

fn prepare(home: &Path) {
    let id = "network-model-probe";
    let package = home.join(".local/share/axia/apps").join(id);
    fs::create_dir_all(&package).unwrap();
    fs::create_dir_all(home.join(".local/share/axia/appdata").join(id)).unwrap();
    fs::write(package.join("manifest.json"),serde_json::json!({"id":id,"name":"Network model probe","version":"1","permissions":[],"size":[320,180]}).to_string()).unwrap();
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
fn network_model_preserves_sdk_contract_in_session_and_isolated_app() {
    let repo = Path::new(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .nth(2)
        .unwrap();
    let driver = DRIVER.replace("@PROBE@", PROBE);
    let report = ui::run_ui_with_home(
        repo,
        "network_model",
        &driver,
        "light",
        640,
        "network-model.png",
        prepare,
    );
    for host in ["session", "isolated"] {
        for flag in [
            "native",
            "search",
            "cidr",
            "filtered",
            "references",
            "grouped",
            "sorted",
            "misc",
            "callback",
        ] {
            assert_eq!(report[host][flag], true, "{host}/{flag}: {report}");
        }
    }
    assert_eq!(report["saved"], true, "{report}");
}
const PROBE: &str = r#"
function probe(m){
 const query=m.parseSearch('app:mail ip:192.0.2.0/24 port:443');
 const native=typeof lord.networkModel==='function'&&lord.networkModel('{\"op\":\"view\"}\u0000x')===null;
 const search=query.chips.length===3&&query.chips[1].type==='ip'&&m.parseSearch('app:mail\uFEFFport:443').chips.length===2&&!m.matchesSearch({port:'bad'},{chips:[{type:'port',value:'bad'}]});
 const cidr=m.cidrContains(m.parseCidr('192.0.2.0/24'),'::ffff:192.0.2.9')&&!m.cidrContains(m.parseCidr('192.0.2.0/24'),'192.0.3.9');
 const a={app:'mail',appName:'Mail',addr:'192.0.2.9',port:443,proto:'tcp',dir:'out',rx:2,tx:1,cc:'AR',conns:1,last:30};
 const b={app:'other',appName:'Other',addr:'192.0.2.8',port:443,proto:'tcp',dir:'out',rx:8,tx:1,cc:'AR',conns:2,last:10};
 a.extra=a;let rules=0,countries=0;
 const filtered=m.filterFlows([a,b],{status:'rules'},m.parseSearch('country:argen'),{hasRule:f=>{rules++;return f===a;},countryName:()=>{countries++;return 'Argentina';}});
 const references=filtered.length===1&&filtered[0]===a;
 const groupedRows=m.groupFlows([a,b],'app');
 const grouped=groupedRows.length===2&&groupedRows[0].flows[0]===a&&groupedRows[0].children[0].flows[0]===a&&Object.keys(groupedRows[0]).join(',')==='key,kind,label,app,rx,tx,rateRx,rateTx,conns,denied,blocked,last,listed,system,flows,children';
 const sorted=m.sortTree(groupedRows,'most')[0].label==='Other'&&m.sortTree(groupedRows,'least')[0].label==='Mail'&&m.sortTree(groupedRows,'name')[0].label==='Mail'&&m.sortTree(groupedRows,'recent')[0].label==='Mail'&&m.sortTree(groupedRows,'conns')[0].label==='Other';
 const oldChip={type:'app',value:'mail'},more=m.addChips([oldChip],[oldChip,{type:'port',value:'443'}]);
 const view=m.normView({group:'port',sort:'least',dir:'invalid'});
 const misc=more.length===2&&more[0]===oldChip&&m.fold([a,b],1).more===1&&m.fold([a,b],1).list[0]===a&&view.group==='port'&&view.dir==='all'&&view.sort==='least';
 const callback=rules===2&&countries===1;
 return {native,search,cidr,filtered:filtered.length===1,references,grouped,sorted,misc,callback};
}
"#;
const CHILD: &str = r#"
@PROBE@
globalThis.__lordosApp={default:function Probe(){
 const React=__lordos.require('react'),sdk=__lordos.require('@lordos/sdk');
 React.useEffect(()=>{try{lord.fs.write('network.json',JSON.stringify(probe(sdk.netModel)));}catch(e){lord.fs.write('network.json',JSON.stringify({error:String(e)}));}},[]);
 return React.createElement(sdk.Text,null,'Network model probe');
}};
"#;
const DRIVER: &str = r#"
import {createElement as h} from 'react';
import {render,View} from '@lordos/runtime';
import * as netModel from '@ROOT@/sdk/netmodel.js';
import {media} from '@ROOT@/sdk/media.js';
@PROBE@
const sleep=ms=>new Promise(resolve=>setTimeout(resolve,ms));
async function run(){
 render(h(View,{style:{width:640,height:700,backgroundColor:'#e8e8e8'}}));
 const session=probe(netModel),id='network-model-probe';let isolated=null;
 try{
  if(!lord.apps.launchPackage(id))throw Error('isolated app did not start');
  for(let i=0;i<200&&!isolated;i++){try{isolated=JSON.parse(lord.fs.read('.local/share/axia/appdata/'+id+'/network.json'));}catch{}if(!isolated)await sleep(25);}
  const image=lord.media.screenshot('screenshots'),saved=await media.saveImage(image,@IMAGE@);media.close(image);
  console.log('network_model-observation '+JSON.stringify({session,isolated,saved:!!saved?.ok}));
 }finally{lord.broker.quit(id);}
}
setTimeout(()=>run().catch(error=>console.error('network_model driver: '+String(error)+' '+(error.stack||''))),40);
"#;
