use gtk::{gdk, glib, graphene, prelude::*, subclass::prelude::*};
use gtk4 as gtk;
use std::cell::RefCell;

mod imp {
    use super::*;
    #[derive(Default)]
    pub struct Wallpaper {
        pub texture: RefCell<Option<gdk::Texture>>,
    }
    #[glib::object_subclass]
    impl ObjectSubclass for Wallpaper {
        const NAME: &'static str = "AxiaGreeterWallpaper";
        type Type = super::Wallpaper;
        type ParentType = gtk::Widget;
    }
    impl ObjectImpl for Wallpaper {}
    impl WidgetImpl for Wallpaper {
        fn snapshot(&self, snapshot: &gtk::Snapshot) {
            let widget = self.obj();
            let (width, height) = (widget.width() as f32, widget.height() as f32);
            if width <= 0.0 || height <= 0.0 {
                return;
            }
            if let Some(texture) = self.texture.borrow().as_ref() {
                let scale = ((width + 100.0) / texture.width() as f32)
                    .max((height + 100.0) / texture.height() as f32);
                let (w, h) = (
                    texture.width() as f32 * scale,
                    texture.height() as f32 * scale,
                );
                snapshot.push_blur(24.0);
                snapshot.append_texture(
                    texture,
                    &graphene::Rect::new((width - w) / 2.0, (height - h) / 2.0, w, h),
                );
                snapshot.pop();
            }
        }
    }
}
glib::wrapper! { pub struct Wallpaper(ObjectSubclass<imp::Wallpaper>) @extends gtk::Widget, @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget; }
impl Wallpaper {
    pub fn new(path: &str) -> Result<Self, glib::Error> {
        let texture = gdk::Texture::from_file(&gtk::gio::File::for_path(path))?;
        let widget: Self = glib::Object::new();
        widget.imp().texture.replace(Some(texture));
        widget.set_hexpand(true);
        widget.set_vexpand(true);
        Ok(widget)
    }
}
