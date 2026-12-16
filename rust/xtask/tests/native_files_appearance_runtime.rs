//! Files browser, dialogs and surviving transfers consume the resident native palette.
#![cfg(target_os = "linux")]
#[path = "support/ui.rs"]
mod ui;

#[test]
#[ignore = "requires built desktop and bundles; Files appearance and captures"]
fn files_surfaces_follow_native_appearance_without_js_theme_requests() {
    let repo=std::path::Path::new(env!("CARGO_MANIFEST_DIR")).ancestors().nth(2).unwrap();
    for surface in ["browser","open","save","folder","transfer"] {
        let driver=DRIVER.replace("@SURFACE@",surface);
        let kind=format!("files_appearance_{surface}");
        for mode in ["light","dark"] { for width in [640,1000] {
            let report=ui::run_ui_with_capture(repo,&kind,&driver,mode,width,"appearance.png",|path|{
                let pixels=image::open(path).unwrap().into_rgb8();
                // Files uses the shared app palette, rather than the native frame's text colors.
                let color=if mode=="light" {[29,29,31]} else {[242,242,245]};
                let dim=if mode=="light" {[110,110,118]} else {[157,157,166]};
                assert!(pixels.pixels().filter(|p|p.0==color||p.0==dim).count()>20,
                    "native text palette missing: {surface}/{mode}/{width}");
            });
            for flag in ["capability","mounted","noThemeFacts","noThemeRequests","withoutFacts","staleMirror","afterPoison","orphaned","released","saved"] {
                assert_eq!(report[flag],true,"{surface}/{mode}/{width}/{flag}: {report}");
            }
        } }
    }
}

#[test]
#[ignore = "requires built desktop; captures the Files glass sidebar"]
fn files_sidebar_glass_meets_the_content_without_a_cutout() {
    let repo=std::path::Path::new(env!("CARGO_MANIFEST_DIR")).ancestors().nth(2).unwrap();
    let driver=DRIVER.replace("@SURFACE@", "browser")
        .replace("kind='files_appearance_'+surface", "kind='files_glass'")
        .replace("effects:false", "effects:true")
        .replace("nativeAppearance:'adwaita'", "nativeAppearance:'axia'")
        .replace("backgroundColor:theme.windowBg", "backgroundColor:'#9a32b5'");
    let report=ui::run_ui_with_home_and_capture(repo,"files_glass",&driver,"dark",1000,"glass.png",18,|home| {
        for name in ["Downloads", "Documents", "Desktop", "Pictures", "Music", "Videos"] {
            std::fs::create_dir(home.join(name)).unwrap();
        }
    },|path| {
        let image=image::open(path).unwrap().into_rgb8();
        // A bright backdrop remains visible through the glass while the content is opaque.
        let glass=image.get_pixel(4, 350).0;
        let content=image.get_pixel(980, 600).0;
        assert!(glass[0] > content[0] + 10, "sidebar should show the brighter backdrop: {glass:?}/{content:?}");
    });
    assert_eq!(report["mounted"],true,"{report}");
    assert_eq!(report["saved"],true,"{report}");
}

const DRIVER:&str=r#"
import {createElement as h,useState} from 'react';
import {render,View} from '@lordos/runtime';
import {nativeApp} from '@ROOT@/sdk/nativeapps.js';
import {configureWindows,wm} from '@ROOT@/sdk/windows.js';
import {AppWindowContext} from '@ROOT@/sdk/components.jsx';
import {settings} from '@ROOT@/sdk/settings.js';
import {settingsBridge} from '@ROOT@/sdk/nativesettings.js';
import {ThemeProvider} from '@ROOT@/sdk/theme.js';
import {makeTheme} from '@ROOT@/themes/default/tokens.js';
import {enableShellLayers} from '@ROOT@/sdk/layers.js';
import {FilePicker} from '@ROOT@/sdk/filepicker.jsx';
import {media} from '@ROOT@/sdk/media.js';
const surface='@SURFACE@',kind='files_appearance_'+surface;
const sleep=ms=>new Promise(resolve=>setTimeout(resolve,ms));
async function until(fn){for(let i=0;i<150&&!fn();i++)await sleep(20);return!!fn();}
let handle=0,serviceId=0,lastFacts,noThemeFacts=true,noThemeRequests=true,factsCount=0;
const mount=lord.nativeViews.mount,send=lord.nativeViews.facts,request=lord.files.request;
const inspect=raw=>{lastFacts=JSON.parse(raw);noThemeFacts&&=!('theme'in(lastFacts.context||{}))&&!('scale'in(lastFacts.context||{}));};
lord.nativeViews.mount=(node,id,raw,...sources)=>{if(id==='files'&&!JSON.parse(raw).icon){inspect(raw);handle=mount(node,id,raw,...sources);return handle;}return mount(node,id,raw,...sources);};
lord.nativeViews.facts=(id,raw)=>{if(id===handle){factsCount++;inspect(raw);}return send(id,raw);};
lord.files.request=raw=>{const input=JSON.parse(raw);noThemeRequests&&=!('theme'in input);return request(raw);};
const manifest=lord.nativeApps.request(JSON.stringify({cmd:'catalog'})).find(a=>a.id==='files');
const app=nativeApp(manifest),capability=manifest.appearanceSource==='native';
configureWindows({apps:[app],workArea:{x:0,y:0,w:@WIDTH@,h:700}});
const opposite='@MODE@'==='light'?'dark':'light';
settings.set({language:'en',mode:opposite,accent:'azul',nativeAppearance:'axia',effects:false});
lord.fs.mkdir('appearance-files');lord.fs.mkdir('appearance-files/kept-folder');lord.fs.write('appearance-files/keep.txt','unchanged bytes');
// a folder dialog lists folders only; the transfer window shows a finished copy
const listed=surface==='folder'?'kept-folder':surface==='transfer'?'100%':'keep.txt';
const base=lord.fs.home()+'/appearance-files';
const service=value=>lord.files.request(JSON.stringify(value));
// a browser session of its own that copies a file, for the transfer window to show
async function copy(){serviceId=service({op:'create',mode:'browser',args:{path:base}}).id;
 let seen='';for(let i=0;i<150&&!seen.includes('keep.txt');i++){await sleep(20);const reply=service({op:'poll',id:serviceId});if(reply?.tree)seen=JSON.stringify(reply.tree);}
 service({op:'event',id:serviceId,action:['key'],key:'a',char:'a',ctrl:true});service({op:'event',id:serviceId,action:['duplicate']});
 // Reopen completed history explicitly: automatic transfer windows close on success.
 let closed=false;for(let i=0;i<150&&!closed;i++){await sleep(20);closed=!!service({op:'transferPoll',id:serviceId})?.closed;}
 if(!closed)throw new Error('transfer did not close');
 service({op:'event',id:serviceId,action:['showTransfers']});}
const theme={...makeTheme({mode:opposite,accent:'rosa',effects:false}),text:'#ff0000'};
enableShellLayers();
// render() makes a new root and keeps the old one: the view is unmounted through its own state
let hide;
function show(){const args=surface==='transfer'?{transferOwner:serviceId,dialog:true}:{path:base};const id=wm.open('files',{args});
 const child=surface==='browser'||surface==='transfer'?h(app.Component):h(FilePicker,{mode:surface,start:base,name:'save.txt',onPick:()=>{},onClose:()=>{}});
 function App(){const[on,setOn]=useState(true);hide=()=>setOn(false);
  return h(ThemeProvider,{tokens:theme},h(View,{style:{width:@WIDTH@,height:700,backgroundColor:theme.windowBg}},
   on?h(AppWindowContext.Provider,{value:{id,args,focused:true}},h(View,{style:{width:@WIDTH@,height:700}},child)):null));}
 render(h(App));}
const shown=()=>!!handle&&(lord.nativeViews.text(handle)||'').includes(listed);
async function run(){
 if(surface==='transfer')await copy();
 show();
 const mounted=await until(shown);
 await sleep(250);
 let orphaned=true;if(surface==='transfer'){service({op:'close',id:serviceId});await sleep(450);orphaned=shown();}
 const perform=settingsBridge.perform;settingsBridge.perform=()=>{};const count=factsCount;
 lord.settings.state({cmd:'patch',patch:{mode:'@MODE@',accent:'verde',nativeAppearance:'adwaita'}});
 await sleep(250);
 const withoutFacts=count===factsCount,staleMirror=settings.get().mode===opposite&&settings.get().accent==='azul';
 const poison={mode:opposite,text:'#ff0000',accent:'#ff0000',nativeAppearance:'axia'};
 send(handle,JSON.stringify({...lastFacts,context:{...lastFacts.context,theme:poison,scale:{body:200}}}));
 await sleep(200);
 const afterPoison=shown();
 const source=lord.media.screenshot('screenshots'),saved=await media.saveImage(source,@IMAGE@);media.close(source);
 settingsBridge.perform=perform;hide();
 // the closed transfer window was the session's last: it is gone
 let released=true;if(surface==='transfer'){await sleep(200);released=!!service({op:'poll',id:serviceId})?.error;}
 console.log(kind+'-observation '+JSON.stringify({capability,mounted,noThemeFacts,noThemeRequests,withoutFacts,staleMirror,afterPoison,orphaned,released,saved:!!saved?.ok}));
}
setTimeout(()=>run().catch(error=>console.error(kind+' driver: '+(error.stack||error))),20);
"#;
