//! Native scene for the Dock's preview cards. Hover policy and capture remain
//! in `dock_preview`; the adapter supplies the current layout and effects.
use super::NativeApp;
use serde_json::{json, Value};

#[derive(Default)]
pub(super) struct DockPreview { tree: Value }

impl DockPreview {
    fn render(args: &Value) -> Value {
        let state=&args["state"];
        let theme=&args["theme"];
        let handle=args["handle"].as_u64().unwrap_or(0);
        let mut panel=json!({"position":"absolute","left":state["left"],"top":state["top"],
            "width":state["width"],"height":state["height"],"padding":8,"borderRadius":16,
            "boxShadow":"0 8px 24px rgba(0,0,0,0.3)","direction":"ltr"});
        if let (Some(style),Some(glass))=(panel.as_object_mut(),args["glass"].as_object()) {
            for (key,value) in glass { style.insert(key.clone(),value.clone()); }
        }
        let cards:Vec<Value>=state["cards"].as_array().into_iter().flatten().map(|card| {
            let id=card["id"].as_str().unwrap_or("");
            let width=card["width"].as_f64().unwrap_or(0.);
            let image_width=card["imageWidth"].as_f64().unwrap_or(0.);
            let mut images=vec![super::icons::from_descriptor(&card["icon"],40.,id)];
            if card["node"].as_i64().unwrap_or(0)>0 || card["surface"].as_i64().unwrap_or(0)>0 {
                images.push(json!({"kind":"image","key":format!("image:{id}"),"previewImage":{"handle":handle,"window":id},
                    "style":{"position":"absolute","left":(width-image_width)/2.,"top":0,"width":image_width,
                        "height":card["imageHeight"],"objectFit":"contain","pointerEvents":"none"}}));
            }
            json!({"kind":"view","key":format!("card:{id}"),"events":{"onClick":["focus",id]},
                "style":{"width":width,"borderRadius":10,"overflow":"hidden","cursor":"pointer"},"children":[
                    {"kind":"view","key":"header","style":{"height":30,"flexDirection":"row","alignItems":"center","paddingLeft":6,"gap":4},"children":[
                        {"kind":"text","key":"title","label":card["title"],"style":{"flex":1,"minWidth":0,"fontSize":12,
                            "color":theme["text"],"whiteSpace":"nowrap","textOverflow":"ellipsis"}},
                        {"kind":"view","key":"close","tooltip":args["closeLabel"],"events":{"onClick":["close",id]},
                            "style":{"height":26,"minWidth":26,"width":26,"borderRadius":6,"flexShrink":0,"flexDirection":"row",
                                "alignItems":"center","justifyContent":"center","backgroundColor":"transparent"},
                            "hoverStyle":{"backgroundColor":theme["hover"]},"children":[
                                {"kind":"text","label":"×","style":{"fontSize":13,"color":theme["text"],"textAlign":"center"}}]}
                    ]},
                    {"kind":"view","key":"preview","style":{"width":width,"height":card["imageHeight"],
                        "alignItems":"center","justifyContent":"center"},"children":images}
                ]})
        }).collect();
        let mut children=vec![json!({"kind":"view","key":"cards","style":{"flexDirection":"row","gap":8},"children":cards})];
        let pages=state["pages"].as_u64().unwrap_or(1);
        if pages>1 {
            let page=state["page"].as_u64().unwrap_or(0);
            children.push(json!({"kind":"view","key":"pages","style":{"height":28,"flexDirection":"row","alignItems":"center","justifyContent":"center","gap":14},"children":[
                {"kind":"view","key":"back","events":{"onClick":["page","back"]},"style":{"width":28,"height":26,"alignItems":"center","justifyContent":"center","cursor":"pointer"},"children":[{"kind":"text","label":"‹","style":{"color":theme["text"]}}]},
                {"kind":"text","key":"page","label":format!("{} / {}",page+1,pages),"style":{"color":theme["textDim"],"fontSize":11}},
                {"kind":"view","key":"next","events":{"onClick":["page","next"]},"style":{"width":28,"height":26,"alignItems":"center","justifyContent":"center","cursor":"pointer"},"children":[{"kind":"text","label":"›","style":{"color":theme["text"]}}]}
            ]}));
        }
        json!({"kind":"view","key":"dock-preview","style":panel,"events":{"onMouseEnter":["inside",true],"onMouseLeave":["inside",false]},"children":children})
    }
}

impl NativeApp for DockPreview {
    fn request(&mut self,input:&Value)->Value {
        match input["cmd"].as_str().unwrap_or("") {
            "sync" => {
                let tree=Self::render(&input["args"]);
                if tree==self.tree { return json!({"same":true}); }
                self.tree=tree.clone();
                json!({"tree":tree})
            }
            "inside" | "focus" | "close" | "page" => json!({"effects":[{"kind":"dockPreview","action":input["cmd"],"key":input["key"]}]}),
            _ => json!({}),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn cards_bind_images_and_keep_controls_and_pages() {
        let args=json!({"handle":17,"theme":{"text":"#fff","textDim":"#aaa","hover":"#333"},"closeLabel":"Close",
            "glass":{"backgroundColor":"#222","border":"1px solid #444"},"state":{"left":20,"top":30,"width":200,"height":180,"page":1,"pages":3,
                "cards":[{"id":"a","title":"Example","width":100,"imageWidth":80,"imageHeight":50,"node":9,"icon":{"kind":"letter","name":"Example"}},
                    {"id":"private","title":"Private","width":70,"imageWidth":60,"imageHeight":40,"node":0,"surface":0,"icon":{"kind":"letter","name":"Private"}}]}});
        let tree=DockPreview::render(&args);
        assert_eq!(tree["style"]["backgroundColor"],"#222");
        let cards=&tree["children"][0]["children"];
        assert_eq!(cards[0]["events"]["onClick"],json!(["focus","a"]));
        assert_eq!(cards[0]["children"][0]["children"][1]["events"]["onClick"],json!(["close","a"]));
        assert_eq!(cards[0]["children"][1]["children"][1]["previewImage"],json!({"handle":17,"window":"a"}));
        assert_eq!(cards[1]["children"][1]["children"].as_array().unwrap().len(),1);
        assert_eq!(tree["children"][1]["children"][1]["label"],"2 / 3");
        let mut view=DockPreview::default();
        assert_eq!(view.request(&json!({"cmd":"sync","args":args}))["tree"],tree);
        assert_eq!(view.request(&json!({"cmd":"sync","args":args}))["same"],true);
        assert_eq!(view.request(&json!({"cmd":"close","key":"a"}))["effects"][0],json!({"kind":"dockPreview","action":"close","key":"a"}));
    }
}
