//! The network and tray panels draw the trees Rust describes (sdk/panelwidgets.js): every node type
//! they use, with real pointer and keyboard input in the compositor.
#![cfg(target_os = "linux")]
#[path = "support/ui.rs"]
mod ui;

#[test]
#[ignore = "requires built desktop and npm ci; network and tray panels with captures"]
fn network_and_tray_panels_draw_their_trees_and_send_their_actions() {
    let repo = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).ancestors().nth(2).unwrap();
    for mode in ["light", "dark"] {
        let report = ui::run_ui(repo, "panels", DRIVER, mode, 640, "panels.png");
        for flag in ["network", "button", "typed", "submitted", "toggled", "activated", "tooltip", "menu", "chosen", "saved"] {
            assert_eq!(report[flag], true, "{mode}/{flag}: {report}");
        }
    }
}

// Only the two services are simulated; their trees have the shapes of network.rs and tray.rs.
const DRIVER: &str = r#"
import {createElement as h} from 'react';
import {render,View} from '@lordos/runtime';
import {RustNetworkPanel} from '@ROOT@/sdk/network.jsx';
import {BackgroundApps} from '@ROOT@/sdk/tray.jsx';
import {ThemeProvider} from '@ROOT@/sdk/theme.js';
import {makeTheme} from '@ROOT@/themes/default/tokens.js';
import {enableShellLayers} from '@ROOT@/sdk/layers.js';
import {media} from '@ROOT@/sdk/media.js';
const sleep=ms=>new Promise(resolve=>setTimeout(resolve,ms));
async function until(fn){for(let i=0;i<150&&!fn();i++)await sleep(20);return!!fn();}
// where each text is: its raw node has no box of its own, the element around it does
const texts=new Map(),parents=new Map(),setText=lord.setText,append=lord.appendChild;
lord.setText=(id,text)=>{texts.set(String(text),id);return setText(id,text);};
lord.appendChild=(parent,child)=>{parents.set(child,parent);return append(parent,child);};
const network=[],tray=[];let menu=false;
const net={type:'view',style:{gap:8,padding:12},children:[{type:'text',text:'Network list'},
 {type:'scroll',style:{height:60,flex:0},children:[{type:'view',style:{height:30},events:{onClick:['select','ap']},children:[{type:'text',text:'Access point'}]}]},
 {type:'input',value:'',secure:true,autoFocus:true,placeholder:'Password here',action:['password'],submit:['connect'],cancel:['cancel'],style:{height:32}},
 {type:'button',label:'Connect now',action:['connectButton'],disabled:false}]};
const tile={type:'fileTile',key:'a',tooltip:'A background application with quite a long name',style:{width:48,height:48},
 events:{onClick:['activate','a'],onContextMenu:['menu','a']},children:[{type:'text',text:'Tile A'}]};
const trayTree=()=>({open:true,context:menu,button:{type:'view',style:{width:40,height:26},events:{onClick:['toggle']},children:[{type:'text',text:'Tray'}]},
 panel:{type:'view',style:{position:'absolute',right:0,top:28,width:260,padding:8,backgroundColor:'#808080'},children:[
  {type:'scroll',style:{height:56,flex:0},children:[tile]},
  ...(menu?[{type:'contextMenu',absolute:true,x:360,y:220,items:[{label:'Quit that app',action:['menuEvent','a',1]},'-',{label:'Disabled row',disabled:true}]}]:[])]}});
lord.net.host=raw=>{const input=JSON.parse(raw);if(input.op==='create')return{id:7};if(input.op==='action')network.push(input);return net;};
lord.net.tray=raw=>{const input=JSON.parse(raw);if(input.op==='create')return{id:9};if(input.op==='action'){tray.push(input.action);if(input.action[0]==='menu')menu=true;if(input.action[0]==='menuEvent')menu=false;}return trayTree();};
const theme=makeTheme({mode:'@MODE@',accent:'azul',effects:false});
const sent=name=>network.find(input=>input.action[0]===name),trayed=name=>tray.some(action=>action[0]===name);
// the context menu is a native view (sdk/menu.jsx); everything else is React
const native=label=>{for(let view=1;view<256;view++){const node=lord.nativeViews.findText(view,label);if(node)return node;}return 0;};
const box=label=>{const id=native(label)||parents.get(texts.get(label));return id?lord.getLayout(id):[0,0,0,0];};
const visible=label=>box(label)[2]>0;
const at=(label)=>{const[x,y,w,height]=box(label);return[x+w/2,y+height/2];};
const pointer=(type,[x,y],button=0)=>{const target=lord.nativeViews.pointer(type,lord.nativeViews.hitTest(x,y),x,y,button);__lordEvent(type,target,x,y,button);globalThis.__lordNativeView?.();};
const click=(label,button=0)=>{const point=at(label);pointer('move',point);pointer('down',point,button);pointer('up',point,button);};
const key=(name,chr='')=>{__lordKey(0,1,name,chr,name,0);__lordKey(0,0,name,'',name,0);};
enableShellLayers();
render(h(ThemeProvider,{tokens:theme},h(View,{style:{width:640,height:700,backgroundColor:theme.windowBg}},
 h(View,{style:{position:'absolute',left:12,top:60,width:300}},h(RustNetworkPanel,{compact:true})),
 h(View,{style:{position:'absolute',left:560,top:4,width:40,height:26}},h(BackgroundApps,{color:theme.text})))));
async function run(){
 const shown=await until(()=>visible('Network list')&&visible('Access point')&&visible('Connect now')&&visible('Tile A'));
 await sleep(200);
 key('x','x');const typed=await until(()=>sent('password')?.value==='x');
 key('Enter');const submitted=await until(()=>!!sent('connect'));
 click('Connect now');const button=await until(()=>!!sent('connectButton'));
 click('Tray');const toggled=await until(()=>trayed('toggle'));
 await sleep(100);click('Tile A');const activated=await until(()=>trayed('activate'));
 pointer('move',[20,600]);await sleep(60);pointer('move',at('Tile A'));
 const tooltip=await until(()=>visible(tile.tooltip));
 await sleep(100);click('Tile A',2);const menuShown=await until(()=>visible('Quit that app'));
 await sleep(150);
 const image=lord.media.screenshot('screenshots'),saved=await media.saveImage(image,@IMAGE@);media.close(image);
 // a click in the menu is not a click away from the panel
 const dismissed=()=>tray.filter(action=>action[0]==='dismiss').length,before=dismissed();
 click('Quit that app');const chosen=await until(()=>trayed('menuEvent'))&&dismissed()===before;
 console.log('panels-observation '+JSON.stringify({network:shown,button,typed,submitted,toggled,activated,tooltip,menu:menuShown,chosen,saved:!!saved?.ok,sent:tray}));
}
setTimeout(()=>run().catch(error=>console.error('panels driver: '+(error.stack||error))),200);
"#;
