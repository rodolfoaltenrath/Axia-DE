//! Physical keyboard input through XKB and the input method into a native field.
#![cfg(target_os = "linux")]
#[path = "support/ui.rs"]
mod ui;

#[test]
#[ignore = "requires the built compositor and npm dependencies"]
fn native_field_shows_and_commits_composition_from_physical_keys() {
    let repo = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).ancestors().nth(2).unwrap();
    for mode in ["light", "dark"] {
        for width in [640, 1000] {
            let report = ui::run_ui_with_home_and_capture(repo, "ime", DRIVER, mode, width, "ime.png", 35, |home| {
                let dir = home.join(".local/share/axia/ime");
                std::fs::create_dir_all(&dir).unwrap();
                std::fs::copy(repo.join("rust/axia-shell/tests/data/ime/SKK-JISYO.L"), dir.join("SKK-JISYO.L")).unwrap();
                std::fs::copy(repo.join("rust/axia-shell/tests/data/ime/pinyin_simp.dict.yaml"), dir.join("pinyin_simp.dict.yaml")).unwrap();
            }, |path| {
                let capture = image::open(path).unwrap().into_rgb8();
                assert_eq!((capture.width(), capture.height()), (width, 700));
                let before = image::open(path.with_extension("before.png")).unwrap().into_rgb8();
                let changed = capture.pixels().zip(before.pixels()).filter(|(a,b)| a != b).count();
                assert!(changed > 20, "{mode}/{width}: composition did not change the captured pixels");
                for language in ["kana", "pinyin"] {
                    let other = image::open(path.with_extension(format!("{language}.png"))).unwrap().into_rgb8();
                    assert_eq!((other.width(), other.height()), (width, 700));
                }
                if let Some(output) = std::env::var_os("AXIA_IME_OUTPUT") {
                    let out = std::path::PathBuf::from(output).join(format!("{mode}-{width}"));
                    std::fs::create_dir_all(&out).unwrap();
                    std::fs::copy(path, out.join("ime.png")).unwrap();
                    for language in ["kana", "pinyin"] {
                        std::fs::copy(path.with_extension(format!("{language}.png")), out.join(format!("{language}.png"))).unwrap();
                    }
                }
            });
            for flag in ["keyboard", "composing", "uncommitted", "painted", "committed", "discarded", "candidates", "japanese", "chineseCandidates", "chinese"] {
                assert_eq!(report[flag], true, "{mode}/{width}/{flag}: {report}");
            }
        }
    }
}

const DRIVER: &str = r#"
import {createElement as h} from 'react';
import {render,View} from '@lordos/runtime';
import {nativeApp} from '@ROOT@/sdk/nativeapps.js';
import {configureWindows,wm} from '@ROOT@/sdk/windows.js';
import {AppWindowContext} from '@ROOT@/sdk/components.jsx';
import {ThemeProvider} from '@ROOT@/sdk/theme.js';
import {makeTheme} from '@ROOT@/themes/default/tokens.js';
import {settings} from '@ROOT@/sdk/settings.js';
import {media} from '@ROOT@/sdk/media.js';
const sleep=ms=>new Promise(resolve=>setTimeout(resolve,ms));
async function until(fn){for(let i=0;i<200&&!fn();i++)await sleep(20);return!!fn();}
let handle=0;
const mount=lord.nativeViews.mount;
lord.nativeViews.mount=(node,id,raw,...source)=>{const view=mount(node,id,raw,...source);if(id==='characters'&&!JSON.parse(raw).icon)handle=view;return view;};
const app=nativeApp(lord.nativeApps.request(JSON.stringify({cmd:'catalog'})).find(a=>a.id==='characters'));
configureWindows({apps:[app],workArea:{x:0,y:0,w:@WIDTH@,h:700}});
settings.set({language:'en',mode:'@MODE@',effects:false});
const theme=makeTheme({mode:'@MODE@',effects:false});
const id=wm.open('characters');
render(h(ThemeProvider,{tokens:theme},h(View,{style:{width:@WIDTH@,height:700,backgroundColor:theme.windowBg}},
 h(AppWindowContext.Provider,{value:{id,args:{},focused:true}},h(View,{style:{width:@WIDTH@,height:600}},h(app.Component))))));
const field=value=>handle?lord.nativeViews.findText(handle,value):0;
function click(value){const node=field(value);if(!node)throw Error('field missing: '+value);const [x,y,w,h]=lord.getLayout(node),px=x+w/2,py=y+h/2;
 for(const kind of ['down','up']){const target=lord.nativeViews.pointer(kind,lord.nativeViews.hitTest(px,py),px,py,0);__lordEvent(kind,target,px,py,0);}__lordNativeView();}
function key(code){lord.nativeViews.inputKey(code,1);lord.nativeViews.inputKey(code,0);__lordNativeView();}
async function run(){
 await until(()=>!!field('Search emoji'));await sleep(150);click('Search emoji');
 const keyboard=lord.keyboard.set('us','')===true;lord.ime.set('hangul');
 await sleep(100);const before=lord.media.screenshot('screenshots');await media.saveImage(before,@IMAGE@.replace(/\.png$/,'.before.png'));media.close(before);
 key(34);key(37);key(31); // g k s = 한
 const composing=await until(()=>(lord.nativeViews.text(handle)||'').includes('한'));
 const uncommitted=!!field('Search emoji');
 await sleep(250); // allow the composed scene to reach the captured frame
 const image=lord.media.screenshot('screenshots'),saved=await media.saveImage(image,@IMAGE@);media.close(image);
 key(28);const committed=await until(()=>!!field('한'));
 key(34);await until(()=>(lord.nativeViews.text(handle)||'').includes('ㅎ'));
 lord.nativeViews.focus(handle,false);lord.nativeViews.focus(handle,true);
 const discarded=await until(()=>!(lord.nativeViews.text(handle)||'').includes('ㅎ'));
 click('한');lord.ime.set('kana');
 // Ctrl+A clears the previous search; "nihongo" + space asks the dictionary.
 lord.nativeViews.inputKey(29,1);key(30);lord.nativeViews.inputKey(29,0);key(14);
 for(const code of [49,23,35,24,49,34,24])key(code);key(57);
 const candidates=await until(()=>(lord.nativeViews.text(handle)||'').includes('[1 日本語]'));
 await sleep(250);const kana=lord.media.screenshot('screenshots');await media.saveImage(kana,@IMAGE@.replace(/\.png$/,'.kana.png'));media.close(kana);
 key(28);const japanese=await until(()=>!!field('日本語'));
 lord.ime.set('pinyin');lord.nativeViews.inputKey(29,1);key(30);lord.nativeViews.inputKey(29,0);key(14);
 for(const code of [44,35,24,49,34])key(code); // zhong
 const chineseCandidates=await until(()=>(lord.nativeViews.text(handle)||'').includes('[1 中]'));
 await sleep(250);const pinyin=lord.media.screenshot('screenshots');await media.saveImage(pinyin,@IMAGE@.replace(/\.png$/,'.pinyin.png'));media.close(pinyin);
 key(2);const chinese=await until(()=>!!field('中'));
 lord.ime.set('');
 console.log('ime-observation '+JSON.stringify({keyboard,composing,uncommitted,painted:!!saved?.ok,committed,discarded,candidates,japanese,chineseCandidates,chinese}));
}
setTimeout(()=>run().catch(error=>console.error('ime driver: '+(error.stack||error))),200);
"#;
