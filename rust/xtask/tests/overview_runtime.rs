//! The Overview with real windows: they are drawn smaller in a grid under a strip of desktops, a
//! click on one goes to it and closes the Overview, the arrows and Enter do the same, Escape closes it,
//! and dragging one onto the strip's add button moves it to a new desktop. The windows are found and
//! pressed through the real scene, so this holds however the Overview and the window nodes are built.
#![cfg(target_os = "linux")]
#[path = "support/ui.rs"]
mod ui;
use std::path::Path;

#[test]
#[ignore = "requires built axia-server/axia-media and npm ci"]
fn the_overview_places_the_windows_and_answers_clicks_keys_and_drags() {
    let repo = Path::new(env!("CARGO_MANIFEST_DIR")).ancestors().nth(2).unwrap();
    for mode in ["light", "dark"] {
        let mut full = None;
        let report = ui::run_ui_with_capture(repo, "overview", &DRIVER.replace("@SHOT@", "full"), mode, 1000, "overview.png", |path| {
            // AXIA_CAPTURE_DIR keeps the capture, to look at or to compare two builds
            if let Some(dir) = std::env::var_os("AXIA_CAPTURE_DIR") {
                std::fs::copy(path, Path::new(&dir).join(format!("overview-{mode}.png"))).unwrap();
            }
            full = Some(image::open(path).unwrap().into_rgb8());
        });
        for flag in [
            "drawn", "opened", "placed", "smaller", "inside", "strip", "nativeRows", "nativeMiniatures", "nativeMiniIcons", "nativeMiniCatalog", "nativeResident", "nativeGuardedClose", "nativeBackdrop", "backdropEmpty", "nativeLiveUpdate", "nativeLiveFallback", "nativeLabels", "nativeLocaleChange", "nativeThemeFallback", "customThemeFallback", "nativeFallbackInput", "nativeOldHostFallback", "nativeSnapResident", "nativeSdkCommands", "nativeSdkFallback", "normalNativePlaces", "normalNativeActions", "normalFallback", "clickFocuses", "clickCloses", "keysFocus", "escapeCloses",
            "dragMoves", "newDesktop", "snapChoice", "snapNativeRows", "snapApplied", "snapNative", "snapLiveUpdates", "snapNativePlaces", "snapNativeOpen", "snapNativePick", "snapNativeModel", "nativeChromeOnly", "snapNextZone", "snapStaleIgnored", "snapEventuallyCloses", "snapSdkKey", "snapNativeCleanup", "snapExplicitCleanup", "snapAutoCleanup", "saved",
        ] {
            assert_eq!(report[flag], true, "{mode}/{flag}: {report}");
        }
        // the Overview drew the windows smaller; closing it gives them back exactly as they were
        let mut shots = Vec::new();
        for variant in ["never", "closed"] {
            let mut shot = None;
            let report = ui::run_ui_with_capture(repo, "overview", &DRIVER.replace("@SHOT@", variant), mode, 1000, "overview.png", |path| {
                shot = Some(image::open(path).unwrap().into_rgb8());
            });
            assert_eq!(report["saved"], true, "{mode}/{variant}: {report}");
            shots.push(shot.unwrap());
        }
        assert!(shots[0] == shots[1], "{mode}: the windows look different after the Overview closed");
        // and while it is open the windows have left where they were: the third one stood at (640, 200),
        // 340 x 230, and below its title row (y 215) that place is now backdrop, not window
        let (full, never) = (full.unwrap(), &shots[0]);
        let (mut differ, mut total) = (0u32, 0u32);
        for y in 215..430 {
            for x in 640..980 {
                total += 1;
                differ += u32::from(full.get_pixel(x, y) != never.get_pixel(x, y));
            }
        }
        assert!(differ * 2 > total, "{mode}: the windows must be drawn smaller, not where they were ({differ} of {total} pixels differ)");
        let mut legacy = None;
        let report = ui::run_ui_with_capture(repo, "overview", &DRIVER.replace("@SHOT@", "legacy"), mode, 1000, "overview.png", |path| {
            legacy = Some(image::open(path).unwrap().into_rgb8());
        });
        assert_eq!(report["legacyBackdropMounted"],true,"{mode}: {report}");
        assert_eq!(report["saved"],true,"{mode}: {report}");
        assert_eq!(full,legacy.unwrap(),"{mode}: the old host fallback must draw the same backdrop");
    }
}

const DRIVER: &str = r#"
import {createElement as h} from 'react';
import {render,View,Text,mainDisplay} from '@lordos/runtime';
import {Window} from '@ROOT@/themes/default/components/Window.jsx';
import {configureWindows,wm,useWindows,getApp,desktopList,activeDesktop,onActiveDesktop,windowModelFacts} from '@ROOT@/sdk/windows.js';
import {openOverview,closeOverview,toggleOverview,toggleAppWindows,overview,OverviewBackdrop,OverviewChrome} from '@ROOT@/sdk/overview.jsx';
import {overviewBridge} from '@ROOT@/sdk/nativeoverview.js';
import {nativeCatalogFacts} from '@ROOT@/sdk/nativecatalog.js';
import {settings,useSettings} from '@ROOT@/sdk/settings.js';
import {ThemeProvider} from '@ROOT@/sdk/theme.js';
import {makeTheme} from '@ROOT@/themes/default/tokens.js';
import {media} from '@ROOT@/sdk/media.js';
const sleep=ms=>new Promise(resolve=>setTimeout(resolve,ms));
async function until(fn){for(let i=0;i<150&&!fn();i++)await sleep(20);return!!fn();}
const Body=()=>h(View,{style:{flex:1,padding:20}},h(Text,{style:{fontSize:14}},'Window body'));
configureWindows({apps:[{id:'probe',name:'Probe',Component:Body,minSize:[180,120]}],workArea:{x:10,y:28,w:980,h:650},chrome:{w:2,h:43},snap:true,nativeSnap:true});
settings.set({language:'en',nativeAppearance:'axia',effects:false,titleBarNativeView:false,reduceMotion:true,mode:'@MODE@'});
const theme=makeTheme({mode:'@MODE@',accent:'azul',effects:false});
const ids=[];
for(const[title,x,y]of[['One',60,120],['Two',360,160],['Three',640,200]]){const id=wm.open('probe',{new:true,frame:{x,y,w:340,h:230}});wm.setTitle(id,title);ids.push(id);}
function App(){useSettings();const{mounted,focused}=useWindows();return h(ThemeProvider,{tokens:theme},h(View,{style:{width:1000,height:700,backgroundColor:theme.windowBg}},
 h(OverviewBackdrop),mounted.map(win=>h(Window,{key:win.id,win,app:getApp(win.id),t:theme,focused:win.id===focused})),h(OverviewChrome)));}
let legacyBackdropMounted=false;
if('@SHOT@'==='legacy'){
 const request=lord.nativeApps.request.bind(lord.nativeApps),mount=lord.nativeViews.mount.bind(lord.nativeViews);
 lord.nativeApps.request=text=>['shellBackdrop','shellOverview','shellOverviewCommand'].includes(JSON.parse(text).cmd)?{bound:false,registered:false,handled:false}:request(text);
 lord.nativeViews.mount=(node,id,...rest)=>{const handle=mount(node,id,...rest);if(id==='shell:overview-backdrop'&&handle)legacyBackdropMounted=true;return handle;};
}
render(h(App));
const pointer=(type,node,x,y)=>{const target=lord.nativeViews.pointer(type,node,x,y,0);__lordEvent(type,target,x,y,0);globalThis.__lordNativeView();};
const click=async(x,y)=>{const node=lord.nativeViews.hitTest(x,y);pointer('down',node,x,y);pointer('up',node,x,y);await sleep(150);};
const key=async(k)=>{__lordKey(1,1,k,'',k,0);__lordKey(1,0,k,'',k,0);await sleep(60);};
const centre=(p,id)=>{const f=wm.frame(wm.get(id));return[p.x+f.w*p.scale/2,p.y+f.h*p.scale/2];};
async function run(){
 const drawn=await until(()=>ids.every(id=>wm.get(id)));await sleep(400);
 wm.focus(ids[0]);await sleep(100);
 if("@SHOT@"!=="full"){
  // the windows with no Overview, or after one was opened and closed: they must look the same
  if("@SHOT@"==="closed"){openOverview();await until(()=>!!overview.get());await sleep(400);closeOverview();await sleep(500);}
  if("@SHOT@"==="legacy"){openOverview();await until(()=>!!overview.get());await sleep(500);}
  const image=lord.media.screenshot("screenshots"),saved=await media.saveImage(image,@IMAGE@);media.close(image);
  console.log("overview-observation "+JSON.stringify({drawn,legacyBackdropMounted,saved:!!saved?.ok}));
  return;
 }
 const priorMount=lord.nativeViews.mount.bind(lord.nativeViews),priorUnmount=lord.nativeViews.unmount.bind(lord.nativeViews),priorFacts=lord.nativeViews.facts.bind(lord.nativeViews),chromeHandles=new Set(),backdropHandles=new Set(),chromePackets=[];
 lord.nativeViews.mount=(node,id,text,...rest)=>{const handle=priorMount(node,id,text,...rest);if(id==='shell:overview'){chromeHandles.add(handle);chromePackets.push(JSON.parse(text).args);}if(id==='shell:overview-backdrop'&&handle)backdropHandles.add(handle);return handle;};
 lord.nativeViews.unmount=handle=>{backdropHandles.delete(handle);chromeHandles.delete(handle);return priorUnmount(handle);};
 lord.nativeViews.facts=(handle,text)=>{if(chromeHandles.has(handle))chromePackets.push(JSON.parse(text).args);return priorFacts(handle,text);};
 const initialWindowCall=lord.windowList.call.bind(lord.windowList);let normalCalls=0,overviewCalls=0;
 lord.windowList.call=(op,...args)=>{if(op==='setPlaces')normalCalls++;if(op==='overviewOpen'||op==='overviewClose')overviewCalls++;return initialWindowCall(op,...args);};
 const priorFocus=wm.focus,priorMove=wm.moveToDesktop;let normalFocusCalls=0,normalMoveCalls=0;
 wm.focus=(...args)=>{normalFocusCalls++;return priorFocus(...args);};
 wm.moveToDesktop=(...args)=>{normalMoveCalls++;return priorMove(...args);};
 openOverview();const opened=await until(()=>!!overview.get());await sleep(500);
 const o=overview.get();
 const nativeFlag=o.nativePlaces===true;
 const placed=o.list.length===3&&ids.every(id=>o.places.has(id));
 const smaller=ids.every(id=>{const p=o.places.get(id);return p.scale>0&&p.scale<1;});
 const inside=ids.every(id=>{const p=o.places.get(id),f=wm.frame(wm.get(id));return p.x>=o.area.x-1&&p.y>=o.area.y&&p.x+f.w*p.scale<=o.area.x+o.area.w+1&&p.y+f.h*p.scale<=o.area.y+o.area.h+1;});
 const strip=!!o.strip&&o.strip.cards.length===1&&!!o.strip.add;
 const backdropStatus=()=>lord.nativeApps.request(JSON.stringify({cmd:'shellBackdropStatus'}));
 const chromeStatus=()=>lord.nativeApps.request(JSON.stringify({cmd:'shellOverviewStatus'}));
 const nativeBackdrop=o.nativeBackdrop===true&&backdropStatus().bound&&backdropStatus().handle>0&&backdropHandles.size===0;
 const nativeResident=chromeStatus().registered&&chromeStatus().handle>0&&chromeHandles.size===0;
 const chromeText=text=>{const handle=chromeStatus().handle;return handle&&!!lord.nativeViews.findText(handle,text);};
 const nativeLabels=!!chromeText('Desktop 1');
 const nativeRows=Array.isArray(o.nativeChrome)&&ids.every(id=>o.nativeChrome.some(w=>w.id===id&&w.title===wm.get(id)?.title&&w.icon?.kind==='letter'));
 const nativeMiniatures=Array.isArray(o.strip?.cards[0]?.windows)&&ids.every(id=>o.strip.cards[0].windows.some(w=>w.id===id));
 const nativeMiniIcons=nativeMiniatures&&o.strip.cards[0].windows.every(w=>w.icon?.kind==='letter'&&w.icon.name===w.id);
 const image=lord.media.screenshot('screenshots'),saved=await media.saveImage(image,@IMAGE@);media.close(image);
 const oldClose=wm.close,closeRequests=[];wm.close=id=>{closeRequests.push(id);return false;};
 lord.nativeViews.action(chromeStatus().handle,{action:['close',ids[0]]});__lordNativeView();
 const nativeGuardedClose=await until(()=>closeRequests.includes(ids[0]))&&!!wm.get(ids[0]);wm.close=oldClose;
 const livePacketCount=chromePackets.length;
 wm.setTitle(ids[0],'Live title');
 const nativeLiveUpdate=await until(()=>chromeText('Live title'))&&chromePackets.length===livePacketCount;
 wm.setTitle(ids[0],'One');await until(()=>chromeText('One'));
 settings.set({language:'pt'});
 const nativeLocaleChange=await until(()=>chromeText('Área de trabalho 1'));
 settings.set({language:'en'});await until(()=>chromeText('Desktop 1'));
 const metadata=nativeCatalogFacts(true).get();
 const changed={...metadata,registry:metadata.registry.map(a=>a.id==='probe'?{...a,icon:true,nativeIcon:true,iconData:{kind:'letter',name:'Native'}}:a)};
 lord.nativeApps.request(JSON.stringify({cmd:'metadata',...changed}));
 const nativeMiniCatalog=await until(()=>overview.get()?.strip?.cards[0]?.windows?.every(w=>w.icon?.name==='Native')&&overview.get()?.nativeChrome?.every(w=>w.icon?.name==='Native'));
 lord.nativeApps.request(JSON.stringify({cmd:'metadata',...metadata}));
 await until(()=>overview.get()?.strip?.cards[0]?.windows?.every(w=>w.icon?.name===w.id));
 const currentOverview=overview.get(),packetCount=chromePackets.length;
 overview.set({...currentOverview,nativeViewModel:false});await sleep(100);
 const nativeOldHostFallback=chromePackets.slice(packetCount).some(p=>!p.nativeModel&&Array.isArray(p.windows));
 overview.set(currentOverview);await sleep(100);
 const liveFallbackCount=chromePackets.length;
 overview.set({...currentOverview,nativeViewLive:false});await sleep(100);
 const nativeLiveFallback=chromePackets.slice(liveFallbackCount).some(p=>p.nativeModel&&typeof p.revision==='number'&&'active' in p);
 overview.set(currentOverview);await sleep(100);
 const themePacketCount=chromePackets.length;
 overview.set({...currentOverview,nativeViewTheme:false});await sleep(100);
 const nativeThemeFallback=chromePackets.slice(themePacketCount).some(p=>p.nativeModel&&p.names?.length>0&&'wallpaper' in p);
 overview.set(currentOverview);await sleep(100);
 const originalWallpapers=theme.wallpapers,customPacketCount=chromePackets.length;
 theme.wallpapers=[{id:'custom',src:'asset:custom.png'}];settings.set({wallpaper:'custom'});
 overview.set({...currentOverview});await sleep(100);
 const customThemeFallback=chromePackets.slice(customPacketCount).some(p=>p.nativeModel&&!p.nativeWallpaper&&p.wallpaper==='asset:custom.png');
 theme.wallpapers=originalWallpapers;settings.set({wallpaper:'infinite-galaxy'});overview.set(currentOverview);await sleep(100);
 // a click on the second window goes to it and closes the Overview
 let[x,y]=centre(o.places.get(ids[1]),ids[1]);await click(x,y);
 const clickFocuses=wm.focused()===ids[1];const clickCloses=!overview.get();
 // the arrows and Enter pick the next window
 openOverview();await until(()=>!!overview.get());await sleep(300);
 await key('ArrowRight');await key('Enter');
 const keysFocus=wm.focused()!==ids[1]&&!overview.get();
 openOverview();await until(()=>!!overview.get());await sleep(300);await key('Escape');const escapeCloses=!overview.get();
 toggleAppWindows();const appOnly=await until(()=>overview.get()?.app==='probe');toggleAppWindows();
 const appOnlyClosed=!overview.get();toggleOverview();const toggledOpen=await until(()=>!!overview.get());toggleOverview();
 const nativeSdkCommands=appOnly&&appOnlyClosed&&toggledOpen&&!overview.get()&&overviewCalls===0;
 const oldRequest=lord.nativeApps.request.bind(lord.nativeApps),callsBeforeFallback=overviewCalls;
 lord.nativeApps.request=text=>JSON.parse(text).cmd==='shellOverviewCommand'?{handled:false}:oldRequest(text);
 openOverview();const fallbackOpened=await until(()=>!!overview.get());closeOverview();
 const nativeSdkFallback=fallbackOpened&&!overview.get()&&overviewCalls>=callsBeforeFallback+2;
 lord.nativeApps.request=oldRequest;
 // dragging the first window onto the add button gives it a desktop of its own
 openOverview();await until(()=>!!overview.get());await sleep(400);
 const p=overview.get().places.get(ids[0]),add=overview.get().strip.add;
 [x,y]=centre(p,ids[0]);const before=desktopList.get().length;
 const node=lord.nativeViews.hitTest(x,y);pointer('down',node,x,y);pointer('move',0,x+10,y+10);pointer('move',0,add.x+add.w/2,add.y+add.h/2);pointer('up',0,add.x+add.w/2,add.y+add.h/2);
 await sleep(300);
 const newDesktop=desktopList.get().length===before+1;const dragMoves=!onActiveDesktop(wm.get(ids[0]));
 closeOverview();
 const normalNativeActions=normalFocusCalls===0&&normalMoveCalls===0;wm.focus=priorFocus;wm.moveToDesktop=priorMove;
 const normalNativePlaces=nativeFlag&&normalCalls===0;
 const apps=[{id:'probe',name:'Probe',Component:Body,minSize:[180,120]}];
 configureWindows({apps,nativeSnap:false});openOverview();await until(()=>!!overview.get());await sleep(200);
 const normalFallback=overview.get()?.nativePlaces===false&&normalCalls>0&&!('windows' in overview.get().strip.cards[0])&&chromeStatus().handle===0&&chromeHandles.size>0;closeOverview();
 configureWindows({apps,nativeSnap:true});lord.windowList.call=initialWindowCall;
 const requests=[],picks=[],nativeRequest=lord.nativeApps.request.bind(lord.nativeApps);
 lord.nativeApps.request=text=>{const request=JSON.parse(text);if(request.cmd==='snapAssistOpen'||request.cmd==='snapAssistCompute')requests.push(request);if(request.cmd==='snapAssistPick')picks.push(request);return nativeRequest(text);};
 const oldWindowCall=lord.windowList.call.bind(lord.windowList);let trackPlaces=true,jsPlaces=0,jsSnapCloses=0,jsSnapOpens=0;
 lord.windowList.call=(op,...args)=>{if(trackPlaces&&op==='setPlaces')jsPlaces++;if(trackPlaces&&op==='overviewClose')jsSnapCloses++;if(trackPlaces&&op==='setOverview')jsSnapOpens++;return oldWindowCall(op,...args);};
 wm.snap(ids[1],'left',{assist:true});await until(()=>!!overview.get()?.assist);await sleep(300);
 let assist=overview.get();const snapChoice=assist?.assist?.target==='right'&&assist.list.some(w=>w.id===ids[2]);
 const nativeSnapResident=chromeStatus().handle>0&&chromeHandles.size===0;
 const snapNativeRows=assist?.nativeChrome?.some(w=>w.id===ids[2]&&w.title===wm.get(ids[2])?.title&&!!w.icon)===true;
 const snapNative=!!assist&&requests.length===0;
 const snapNativeOpen=!!assist&&jsSnapOpens===0;
 const oldScale=assist?.places.get(ids[2])?.scale;
 wm.setFrame(ids[2],{x:640,y:200,w:3000,h:1500});
 const snapLiveUpdates=await until(()=>overview.get()?.places.get(ids[2])?.scale!==oldScale)&&requests.length===0;
 assist=overview.get();
 const oldSnap=wm.snap,oldFocus=wm.focus;let sdkSnap=0,sdkFocus=0;
 wm.snap=(...args)=>{sdkSnap++;return oldSnap(...args);};wm.focus=(...args)=>{sdkFocus++;return oldFocus(...args);};
 if(snapChoice){[x,y]=centre(assist.places.get(ids[2]),ids[2]);await click(x,y);}
 const snapNativePick=picks.length===0&&sdkSnap===0&&sdkFocus===0&&jsSnapCloses===0;
 wm.snap=oldSnap;wm.focus=oldFocus;
 const snapApplied=wm.get(ids[2])?.snapped==='right'&&!overview.get();
 const snapNativePlaces=jsPlaces===0;trackPlaces=false;
 wm.snap(ids[2],'restore');
 const raw=JSON.parse(lord.windowList.call('open',JSON.stringify([windowModelFacts(),{app:'probe',instance:'native-only',frame:{x:50,y:60,w:300,h:200}}])));
 const nativeOnly=raw.result;
 const direct=lord.nativeApps.request(JSON.stringify({cmd:'snapAssistCompute',id:ids[1],zone:'left',display:mainDisplay().id,layout:[],facts:windowModelFacts()}));
 const snapNativeModel=!!nativeOnly&&!wm.get(nativeOnly)&&direct.result?.list.includes(nativeOnly);
 openOverview();const nativeChromeOnly=await until(()=>overview.get()?.nativeChrome?.some(w=>w.id===nativeOnly&&!!w.icon));closeOverview();
 lord.windowList.call('close',JSON.stringify([windowModelFacts(),nativeOnly]));
 const extra=wm.open('probe',{new:true,frame:{x:100,y:120,w:320,h:220}});
 wm.snap(ids[1],'top-left',{assist:true});await until(()=>overview.get()?.assist?.target==='top-right');await sleep(200);
 let quarter=overview.get();
 const priorToken=quarter?.assist?.token;
 if(quarter?.places.has(ids[2])){[x,y]=centre(quarter.places.get(ids[2]),ids[2]);await click(x,y);}
 const snapNextZone=await until(()=>overview.get()?.assist?.target==='bottom-left')&&wm.get(ids[2])?.snapped==='top-right';
 overviewBridge.assist({token:priorToken,state:null});
 const snapStaleIgnored=!!overview.get()?.assist&&overview.get().assist.token!==priorToken;
 quarter=overview.get();
 if(quarter?.places.has(extra)){[x,y]=centre(quarter.places.get(extra),extra);await click(x,y);}
 const snapEventuallyCloses=await until(()=>!overview.get())&&wm.get(extra)?.snapped==='bottom-left';
 wm.snap(ids[1],'restore');wm.snap(ids[2],'restore');wm.snap(extra,'restore');
 const opensBefore=requests.filter(r=>r.cmd==='snapAssistOpen').length;
 wm.snapKey(ids[1],'left');const snapSdkKey=await until(()=>!!overview.get()?.assist)&&requests.filter(r=>r.cmd==='snapAssistOpen').length===opensBefore;closeOverview();
 jsPlaces=0;jsSnapCloses=0;trackPlaces=true;
 wm.snap(ids[1],'left',{assist:true});const escapeAssistOpened=await until(()=>!!overview.get()?.assist);await sleep(200);await key('Escape');
 const snapNativeCleanup=escapeAssistOpened&&!overview.get()&&jsPlaces===0&&jsSnapCloses===0;
 wm.snap(ids[1],'left',{assist:true});const explicitAssistOpened=await until(()=>!!overview.get()?.assist);closeOverview();
 const snapExplicitCleanup=explicitAssistOpened&&!overview.get()&&jsPlaces===0&&jsSnapCloses===0;
 wm.snap(ids[1],'left',{assist:true});const autoAssistOpened=await until(()=>!!overview.get()?.assist);wm.close(ids[1]);
 const snapAutoCleanup=autoAssistOpened&&await until(()=>!overview.get())&&jsPlaces===0&&jsSnapCloses===0;
 trackPlaces=false;
 lord.nativeApps.request=nativeRequest;
 lord.windowList.call=oldWindowCall;
 openOverview({app:'no-such-app'});await until(()=>!!overview.get());
 const backdropEmpty=await until(()=>{const handle=backdropStatus().handle;return handle&&!!lord.nativeViews.findText(handle,'No windows on this desktop');});
 closeOverview();
 const nativeFallbackInput=chromePackets.some(p=>!p.nativeModel&&Array.isArray(p.windows));
 lord.nativeViews.mount=priorMount;lord.nativeViews.unmount=priorUnmount;lord.nativeViews.facts=priorFacts;
 console.log('overview-observation '+JSON.stringify({drawn,opened,placed,smaller,inside,strip,nativeRows,nativeMiniatures,nativeMiniIcons,nativeMiniCatalog,nativeResident,nativeGuardedClose,nativeBackdrop,backdropEmpty,nativeLiveUpdate,nativeLiveFallback,nativeLabels,nativeLocaleChange,nativeThemeFallback,customThemeFallback,nativeFallbackInput,nativeOldHostFallback,nativeSnapResident,nativeSdkCommands,nativeSdkFallback,normalNativePlaces,normalNativeActions,normalFocusCalls,normalMoveCalls,normalFallback,clickFocuses,clickCloses,keysFocus,escapeCloses,dragMoves,newDesktop,snapChoice,snapNativeRows,snapApplied,snapNative,snapLiveUpdates,snapNativePlaces,snapNativeOpen,snapNativePick,snapNativeModel,nativeChromeOnly,snapNextZone,snapStaleIgnored,snapEventuallyCloses,snapSdkKey,snapNativeCleanup,snapExplicitCleanup,snapAutoCleanup,saved:!!saved?.ok}));
}
setTimeout(()=>run().catch(error=>console.error('overview driver: '+(error.stack||error))),200);
"#;
