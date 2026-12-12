//! The details panel on the right of the browser: a preview and the facts of the
//! selection. It reads only the listing and the thumbnail caches; rendering it
//! never touches the file system.
use super::{
    model::{archive, kind, Mode, Session},
    operations::Entry,
    thumbnails,
    ui::{bytes, button, color, dim, entry_icon, label, node, tr, txt, view},
};
use serde_json::{json, Value};

/// Space the window frame takes around the content panel.
pub(super) const FRAME_X: f64 = 8.;
pub(super) const FRAME_Y: f64 = 14.;
const WIDEST: f64 = 300.;
const NARROWEST: f64 = 220.;
/// The listing keeps at least this much before the panel is given any room.
const LISTING: f64 = 380.;

/// The kind of a file as the list and the panel name it.
pub(super) fn type_label(e: &Entry) -> Value {
    let key = if e.dir {
        "folder"
    } else if archive(&e.name) {
        "archive"
    } else {
        kind(&e.name)
    };
    tr(&format!("files.kind.{key}"))
}

impl Session {
    /// The content panel, between the sidebar and the window's edge.
    pub(super) fn panel_width(&self) -> f64 {
        (self.width - self.side_width - 5. - FRAME_X).max(1.)
    }
    /// Whether the window is wide enough to show the panel at all.
    pub(super) fn details_fit(&self) -> bool {
        self.mode == Mode::Browser && self.panel_width() - LISTING >= NARROWEST
    }
    /// Zero when the panel is turned off, in file dialogs and in narrow windows.
    pub(super) fn details_width(&self) -> f64 {
        if self.details && self.details_fit() {
            (self.panel_width() - LISTING).min(WIDEST)
        } else {
            0.
        }
    }

    pub(super) fn details_view(&self) -> Option<Value> {
        let width = self.details_width();
        if width <= 0. {
            return None;
        }
        let inner = width - 28.;
        let selected: Vec<&Entry> = self.selected_entries().take(2).collect();
        let children = match selected.as_slice() {
            [] => self.folder_summary(inner),
            [entry] => self.entry_details(entry, inner),
            _ => self.selection_summary(inner),
        };
        // A scroll's own gap does not space its content, so the rows share a column.
        let column = view(json!({"width":inner,"gap":10,"flexShrink":0}), children);
        Some(node(
            "scroll",
            json!({"width":width,"flex":0,"flexShrink":0,"padding":14,"borderLeft":format!("1px solid {}",color(self,"separator","#38383e"))}),
            vec![column],
        ))
    }

    fn preview_box(&self, entry: &Entry, width: f64) -> Value {
        let height = (width * 0.75).min((self.height * 0.4).max(90.));
        let picture = |src: String| {
            json!({"type":"image","src":src,"style":{"width":width,"height":height,"objectFit":"contain","borderRadius":8}})
        };
        let content = if !entry.dir && kind(&entry.name) == "image" {
            // The larger preview takes over from the grid's small one when ready.
            match thumbnails::preview(entry).or_else(|| thumbnails::get(entry)) {
                Some(src) => picture(src),
                None => entry_icon(self, entry, 72., false),
            }
        } else {
            // A document's first page is kept small: showing it larger would blur it.
            let size = if !entry.dir && kind(&entry.name) == "pdf" {
                height.min(176.)
            } else if !entry.dir && kind(&entry.name) == "video" {
                height
            } else {
                72.
            };
            entry_icon(self, entry, size, true)
        };
        view(
            json!({"width":width,"height":height,"flexShrink":0,"alignItems":"center","justifyContent":"center","overflow":"hidden","borderRadius":10,"backgroundColor":color(self,"inputBg","#131416")}),
            vec![content],
        )
    }

    fn heading(&self, text: Value, width: f64) -> Value {
        label(
            text,
            json!({"width":width,"fontSize":15,"fontWeight":600,"lineHeight":1.3,"color":txt(self),"numberOfLines":2,"textOverflow":"ellipsis","overflow":"hidden","flexShrink":0}),
        )
    }

    fn fact(&self, name: &str, value: Value, width: f64) -> Value {
        view(
            json!({"flexDirection":"row","gap":8,"flexShrink":0}),
            vec![
                label(
                    tr(name),
                    json!({"width":86,"flexShrink":0,"fontSize":12,"color":dim(self)}),
                ),
                label(
                    value,
                    json!({"width":(width-94.).max(1.),"fontSize":12,"lineHeight":1.3,"color":txt(self),"numberOfLines":3,"textOverflow":"ellipsis","overflow":"hidden"}),
                ),
            ],
        )
    }

    fn entry_details(&self, entry: &Entry, width: f64) -> Vec<Value> {
        let mut kind_value = type_label(entry);
        if let Some(extension) = std::path::Path::new(&entry.name)
            .extension()
            .filter(|_| !entry.dir)
        {
            kind_value["prefix"] =
                json!(format!("{} · ", extension.to_string_lossy().to_uppercase()));
        }
        let mut rows = vec![
            self.preview_box(entry, width),
            self.heading(json!(entry.name), width),
            self.fact("files.col.kind", kind_value, width),
        ];
        if !entry.dir {
            rows.push(self.fact("files.col.size", json!(bytes(entry.size)), width));
        }
        if let Some((w, h)) = thumbnails::dimensions(entry) {
            rows.push(self.fact("files.details.dimensions", json!(format!("{w} × {h}")), width));
        }
        rows.push(self.fact(
            "files.info.modified",
            json!({"format":"date","value":entry.mtime}),
            width,
        ));
        if let Some(parent) = entry.raw.parent().filter(|_| entry.raw.is_absolute()) {
            let shown = match parent.strip_prefix(&self.policy.home) {
                Ok(rest) if rest.as_os_str().is_empty() => "~".into(),
                Ok(rest) => format!("~/{}", rest.to_string_lossy()),
                Err(_) => parent.to_string_lossy().into_owned(),
            };
            rows.push(self.fact("files.info.where", json!(shown), width));
        }
        let mut actions = vec![button(tr("files.menu.open"), json!(["open"]), false)];
        if !entry.dir {
            actions.push(button(tr("files.menu.quickLook"), json!(["preview"]), false));
        }
        rows.push(view(
            json!({"flexDirection":"row","flexWrap":"wrap","gap":6,"marginTop":6,"flexShrink":0}),
            actions,
        ));
        rows
    }

    fn emblem(&self, art: Value, width: f64) -> Value {
        view(
            json!({"width":width,"height":120,"flexShrink":0,"alignItems":"center","justifyContent":"center","borderRadius":10,"backgroundColor":color(self,"inputBg","#131416")}),
            vec![art],
        )
    }

    fn selection_summary(&self, width: f64) -> Vec<Value> {
        let count = self.tab().selected.len();
        let size: u64 = self
            .selected_entries()
            .filter(|e| !e.dir)
            .map(|e| e.size)
            .sum();
        vec![
            self.emblem(super::ui::icon("file", 64.), width),
            self.heading(
                json!({"key":"files.rust.selected","params":{"count":count}}),
                width,
            ),
            self.fact("files.details.fileSize", json!(bytes(size)), width),
        ]
    }

    fn folder_summary(&self, width: f64) -> Vec<Value> {
        let shown = self.filtered();
        let size: u64 = shown
            .iter()
            .filter_map(|i| self.tab().entries.get(*i))
            .filter(|e| !e.dir)
            .map(|e| e.size)
            .sum();
        vec![
            self.emblem(super::ui::icon("folder", 72.), width),
            self.heading(self.title_value(), width),
            label(
                json!({"key":"files.info.items","params":{"count":shown.len()}}),
                json!({"fontSize":12,"color":dim(self),"flexShrink":0}),
            ),
            self.fact("files.details.fileSize", json!(bytes(size)), width),
            label(
                tr("files.details.hint"),
                json!({"width":width,"fontSize":12,"lineHeight":1.4,"marginTop":6,"color":dim(self),"flexShrink":0}),
            ),
        ]
    }
}
