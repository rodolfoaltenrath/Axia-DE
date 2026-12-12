//! Custom Rust editors receive IME updates directly, without JS IME jobs.
#![cfg(target_os = "linux")]
#[path = "support/ui.rs"]
mod ui;

#[test]
#[ignore = "requires a built compositor, npm dependencies and CJK fonts"]
fn editor_and_notes_compose_without_legacy_ime_jobs() {
    let repo = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).ancestors().nth(2).unwrap();
    for app in ["editor", "notes"] {
        let kind = format!("editor_ime_{app}");
        let driver = DRIVER.replace("@APP@", app).replace("@KIND@", &kind);
        for mode in ["light", "dark"] {
            for width in [640, 1000] {
                let report = ui::run_ui_with_home_and_capture(repo, &kind, &driver, mode, width, "ime.png", 40, |home| {
                    let dir = home.join(".local/share/axia/ime");
                    std::fs::create_dir_all(&dir).unwrap();
                    for name in ["SKK-JISYO.L", "pinyin_simp.dict.yaml"] {
                        std::fs::copy(repo.join("rust/axia-shell/tests/data/ime").join(name), dir.join(name)).unwrap();
                    }
                }, |path| {
                    let image = image::open(path).unwrap().into_rgb8();
                    assert_eq!((image.width(), image.height()), (width, 700));
                });
                for flag in ["ready", "keyboard", "composing", "committed", "japanese", "chinese", "discarded", "noJobs", "noJsImeEvents", "saved"] {
                    assert_eq!(report[flag], true, "{app}/{mode}/{width}/{flag}: {report}");
                }
            }
        }
    }
}

const DRIVER: &str = r#"
import {createElement as h} from 'react';
import {render,View} from '@lordos/runtime';
import {nativeApp} from '@ROOT@/runtime/nativeapps.js';
import {configureWindows,wm,useWindows} from '@ROOT@/sdk/windows.js';
import {AppHost} from '@ROOT@/sdk/components.jsx';
import {ThemeProvider} from '@ROOT@/sdk/theme.js';
import {makeTheme} from '@ROOT@/themes/default/tokens.js';
import {settings} from '@ROOT@/sdk/settings.js';
import {locale} from '@ROOT@/sdk/i18n.js';
import {media} from '@ROOT@/sdk/media.js';
const app='@APP@',kind='@KIND@',sleep=ms=>new Promise(r=>setTimeout(r,ms));
let handle=0,window,stage='init',jobs=0,jsImeEvents=0;const report={};
locale.set({...locale.get(),lang:'en'});settings.set({language:'en',mode:'@MODE@',effects:false});
const mount=lord.nativeViews.mount;lord.nativeViews.mount=(node,id,raw,...rest)=>{const h=mount(node,id,raw,...rest);if(id===app&&!JSON.parse(raw).icon)handle=h;return h;};
const start=lord.nativeAsync.start;lord.nativeAsync.start=(owner,method,...rest)=>{if(method.startsWith('inputMethod.'))jobs++;return start(owner,method,...rest);};
const legacyIme=globalThis.__lordIme;globalThis.__lordIme=(...args)=>{jsImeEvents++;return legacyIme?.(...args);};
const home=lord.fs.home(),path=home+'/ime-editor.txt';lord.fs.write(path,'base');
const manifest=lord.nativeApps.request(JSON.stringify({cmd:'catalog'})).find(m=>m.id===app);
configureWindows({apps:[nativeApp(manifest)],workArea:{x:0,y:0,w:@WIDTH@,h:700}});
window=wm.open(app,{args:app==='editor'?{path}:{}});
function Harness(){useWindows();return h(ThemeProvider,{tokens:makeTheme({mode:'@MODE@',effects:false})},h(View,{style:{width:@WIDTH@,height:700,backgroundColor:'@MODE@'==='dark'?'#222':'#eee'}},wm.get(window)?h(AppHost,{key:window,id:window,focused:true}):null));}
render(h(Harness));
const text=()=>lord.nativeViews.text(handle)||'';
async function until(fn,label){stage=label;for(let i=0;i<300&&!fn();i++)await sleep(20);if(!fn())throw Error('timeout '+label+': '+text());return true;}
const key=code=>{lord.nativeViews.inputKey(code,1);lord.nativeViews.inputKey(code,0);__lordNativeView();};
async function run(){
 await until(()=>handle&&text().length,'mount');
 if(app==='notes'){await sleep(700);lord.nativeViews.action(handle,{action:['new']});__lordNativeView();await sleep(400);}
 else await until(()=>text().includes('Line 1, column 1'),'document');
 report.ready=true;report.keyboard=lord.keyboard.set('us','')===true;lord.ime.set('hangul');
 key(34);key(37);key(31);
 report.composing=await until(()=>text().includes('한'),'composition');
 await sleep(250);const image=lord.media.screenshot('screenshots'),saved=await media.saveImage(image,@IMAGE@);media.close(image);report.saved=!!saved?.ok;
 key(57);report.committed=await until(()=>text().includes('한')&&!text().includes('ㅎ'),'commit');
 lord.ime.set('kana');for(const code of [49,23,35,24,49,34,24])key(code);key(57);
 await until(()=>text().includes('1 日本語'),'Japanese candidates');key(28);
 report.japanese=await until(()=>text().includes('日本語')&&!text().includes('1 日本語'),'Japanese commit');
 lord.ime.set('pinyin');for(const code of [44,35,24,49,34])key(code);
 await until(()=>text().includes('1 中'),'Chinese candidates');key(2);
 report.chinese=await until(()=>text().includes('中')&&!text().includes('1 中'),'Chinese commit');
 lord.ime.set('hangul');
 key(34);await until(()=>text().includes('ㅎ'),'second composition');
 lord.nativeViews.focus(handle,false);await sleep(100);report.discarded=!text().includes('ㅎ');
 report.noJobs=jobs===0;
 report.noJsImeEvents=jsImeEvents===0;
 lord.ime.set('');console.log(kind+'-observation '+JSON.stringify(report));
}
setTimeout(()=>run().catch(error=>console.error(kind+' driver: '+stage+' '+(error.stack||error))),200);
"#;
