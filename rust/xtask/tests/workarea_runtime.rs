//! Work-area geometry crosses the session bridge only when its inputs change.
#![cfg(target_os="linux")]
#[path="support/ui.rs"] mod ui;

#[test]
#[ignore="requires built axia-server and npm ci"]
fn theme_work_areas_use_cached_rust_geometry() {
    let repo=std::path::Path::new(env!("CARGO_MANIFEST_DIR")).ancestors().nth(2).unwrap();
    let report=ui::run_ui(repo,"workarea",DRIVER,"light",640,"workarea.png");
    for flag in ["geometry","cached","invalidation","defensiveCopy","nativeDockPrefs","assignedDisplays","saved"] {
        assert_eq!(report[flag],true,"{flag}: {report}");
    }
}
const DRIVER:&str=r#"
import {createElement as h} from 'react';
import {render,View} from '@lordos/runtime';
import {media} from '@ROOT@/sdk/media.js';
import {workAreaFor} from '@ROOT@/themes/default/workarea.js';
import {dockPrefs,assignedDisplayIn} from '@ROOT@/sdk/dock.js';
render(h(View,{style:{width:640,height:700,backgroundColor:'#eeeeee'}}));
async function run(){
 const launcher=lord.launcher.request;let prefsCalls=0,bounded=true;
 lord.launcher.request=raw=>{const input=JSON.parse(raw);if(input.op==='dockPrefs'){prefsCalls++;bounded&&=raw.length<256&&!raw.includes('unrelated');}return launcher.call(lord.launcher,raw);};
 const source={dockPosition:'left',dockSize:'79.8',dockMagnifySize:12,unrelated:new Array(10000).fill('unused')};
 const first=dockPrefs(source);first.dockSize=1;
 for(let i=0;i<1000;i++)dockPrefs({...source,unrelated:i});
 const changed=dockPrefs({...source,dockPosition:'right'});
 const nativeDockPrefs=bounded&&prefsCalls===2&&changed.dockPosition==='right'&&changed.dockSize===80&&changed.dockMagnifySize===80;
 lord.launcher.request=launcher;
 let assignments=0;lord.launcher.request=raw=>{if(JSON.parse(raw).op==='assignedDisplay')assignments++;return launcher.call(lord.launcher,raw);};
 const displays=[{connector:'DP-1',name:'Panel'},{connector:'HDMI-1',name:'Panel'},{connector:'DP-2',name:'Projector'}];
 let assignedDisplays=assignedDisplayIn(displays,'DP-1')===displays[0]&&assignedDisplayIn(displays,'Panel')===null
  &&assignedDisplayIn(displays,'Projector')===displays[2]&&assignedDisplayIn(displays,'missing')===null;
 for(let i=0;i<1000;i++)assignedDisplayIn(displays,'DP-1');
 displays[0].connector='DP-3';assignedDisplays&&=assignments===4&&assignedDisplayIn(displays,'DP-1')===null&&assignments===5;
 lord.launcher.request=launcher;
 const policy=lord.wm.policy;let calls=0;lord.wm.policy=raw=>{calls++;return policy(raw);};
 const p={dockSize:54,dockPosition:'bottom',dockAutohide:false},d={id:'main',x:0,y:0,w:640,h:700,main:true};
 const a=workAreaFor(p,d,false);a.x=999;
 for(let i=0;i<1000;i++)workAreaFor(p,d,false);
 const defensiveCopy=workAreaFor(p,d,false).x===0,cached=calls===1;
 const left=workAreaFor({...p,dockPosition:'left'},d,false),hidden=workAreaFor({...p,dockAutohide:true},d,false);
 const secondary=workAreaFor(p,{...d,id:'other',x:640,main:false},true);
 const geometry=left.x===82&&left.y===28&&left.w===558&&left.h===672&&hidden.h===672
  &&secondary.x===640&&secondary.y===28&&secondary.w===640&&secondary.h===672;
 const invalidation=calls===4;
 lord.wm.policy=policy;
 const id=lord.media.screenshot('screenshots'),saved=await media.saveImage(id,@IMAGE@);media.close(id);
 console.log('workarea-observation '+JSON.stringify({geometry,cached,invalidation,defensiveCopy,nativeDockPrefs,assignedDisplays,saved:!!saved?.ok}));
}
run().catch(e=>console.error('workarea: '+e.message));
"#;
