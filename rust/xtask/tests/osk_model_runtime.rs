//! The public SDK adapter must keep its object shape over the real Rust bridge.
#![cfg(target_os = "linux")]
#[path = "support/ui.rs"] mod ui;

#[test]
#[ignore = "requires built axia-server and npm ci"]
fn osk_sdk_adapter_preserves_the_public_contract() {
    let repo = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).ancestors().nth(2).unwrap();
    let report = ui::run_ui(repo, "osk_model", DRIVER, "light", 640, "osk-model.png");
    for flag in ["constants", "labels", "keys", "rows", "placement", "errors", "saved"] {
        assert_eq!(report[flag], true, "{flag}: {report}");
    }
}

const DRIVER: &str = r#"
import {createElement as h} from 'react';
import {render,View} from '@lordos/runtime';
import {media} from '@ROOT@/sdk/media.js';
import {KEY,TOP_GAP,fallbackLabels,keyFor,letterRows,symbolRows,punctuation,panelSize,caretOnScreen,planAvoid} from '@ROOT@/sdk/oskmodel.js';
render(h(View,{style:{width:640,height:700,backgroundColor:'#eeeeee'}}));
async function run(){
 const eq=(a,b)=>JSON.stringify(a)===JSON.stringify(b);
 const constants=TOP_GAP===30&&KEY.SPACE===57&&KEY.ESC===1;
 const us=fallbackLabels(),labels=us.altgr===false&&eq(us.keys[16],['q','Q','','']);
 const dead=fallbackLabels();dead.altgr=true;dead.keys[27]=['+','*','dead:~',''];dead.keys[41]=['|','°','',''];
 const keys=eq(keyFor(us,'@'),{code:3,level:1,label:'@'})&&keyFor(us,'€')===null
  &&eq(keyFor(dead,'~'),{code:27,level:2,label:'~',after:KEY.SPACE});
 const rows=letterRows(us,2)[0][0].label==='Q'&&eq(Object.keys(letterRows(us,2)[0][0]),['code','level','label'])
  &&eq(Object.keys(symbolRows(us,2)[2][0]),['code','level','name'])&&punctuation(us)[0].code===51;
 const frame={x:100,y:200,w:600,h:500},area={x:0,y:30,w:1280,h:770};
 const placement=eq(Object.keys(panelSize({w:1280,h:800})),['width','height','gap','pad','keyH'])
  &&eq(planAvoid({caret:{y:690,h:20},frame,area,top:480}),{dock:'bottom',frame:{...frame,y:30,h:450}})
  &&eq(caretOnScreen({y:20,h:10,fw:600,fh:500},frame,40),{y:260,h:10})
  &&caretOnScreen(null,frame)===null;
 const request=lord.launcher.request;let errors=false;
 try {lord.launcher.request=()=>({error:'test'});try {fallbackLabels();}catch(e){errors=String(e.message)==='osk: test';}} finally {lord.launcher.request=request;}
 const id=lord.media.screenshot('screenshots'),saved=await media.saveImage(id,@IMAGE@);media.close(id);
 console.log('osk_model-observation '+JSON.stringify({constants,labels,keys,rows,placement,errors,saved:!!saved?.ok}));
}
run().catch(e=>console.error('osk model: '+(e.stack||e)));
"#;
