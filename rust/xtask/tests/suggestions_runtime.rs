//! Exercise native suggestion policy through the real session's SDK bridge.
#![cfg(target_os = "linux")]
#[path = "support/ui.rs"]
mod ui;

#[test]
#[ignore = "requires built compositor and npm dependencies"]
fn native_suggestions_use_package_facts_plans_and_preferences() {
    let repo = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .nth(2)
        .unwrap();
    let report = ui::run_ui_with_timeout(
        repo,
        "suggestions",
        DRIVER,
        "light",
        640,
        "suggestions.png",
        25,
    );
    for flag in [
        "native",
        "install",
        "blocked",
        "dismissed",
        "unseen",
        "firmware",
        "invalid",
        "saved",
    ] {
        assert_eq!(report[flag], true, "{flag}: {report}");
    }
}

const DRIVER: &str = r#"
import {createElement as h} from 'react';
import {render,View} from '@lordos/runtime';
import {refreshSuggestions,reevaluate,dismissSuggestion,unseenSuggestions} from '@ROOT@/sdk/suggestions.js';
import {media} from '@ROOT@/sdk/media.js';
render(h(View,{style:{width:640,height:700,backgroundColor:'#e8e8e8'}}));
async function run(){
 const native=typeof lord.hwinfo.suggest==='function';
 const parsed=lord.hwinfo.suggest(JSON.stringify({op:'firmware',lines:['fw rtl_bt/x.bin -','fw ../etc/shadow x']}));
 const firmware=parsed.length===1&&parsed[0].file==='rtl_bt/x.bin'&&parsed[0].driver==='';
 const invalid=lord.hwinfo.suggest('{\"op\":\"fresh\"}\u0000ignored')===null;
 lord.hwinfo.scan=()=>({fixture:true,arch:'x86_64',pci:[{vendor:'10de',class:'030000'}],usb:[],virtio:[],compatible:[],firmware:{readable:true,missing:[]}});
 lord.pkg={available:()=>true};
 const names=['linux-headers-amd64','nvidia-driver','firmware-misc-nonfree'];
 lord.pkg.info=name=>names.includes(name)?{name,installed:null}:null;
 let allow=true;lord.pkg.plan=()=>({ok:allow});
 const result=await refreshSuggestions({firmware:false});
 const install=result.length===1&&result[0].id==='nvidiaDriver'&&result[0].state==='install'&&result[0].install.length===3;
 const unseen=unseenSuggestions(result).length===1;
 allow=false;const rejected=reevaluate();
 const blocked=rejected.length===1&&rejected[0].state==='unavailable'&&rejected[0].missing.length===3;
 dismissSuggestion('nvidiaDriver');const dismissed=reevaluate().length===0;
 const image=lord.media.screenshot('screenshots'),saved=await media.saveImage(image,@IMAGE@);media.close(image);
 console.log('suggestions-observation '+JSON.stringify({native,install,blocked,dismissed,unseen,firmware,invalid,saved:!!saved?.ok}));
}
setTimeout(()=>run().catch(error=>console.error('suggestions driver: '+String(error)+' '+(error.stack||''))),100);
"#;
