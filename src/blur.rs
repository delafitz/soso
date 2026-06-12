//! A widget that Gaussian-blurs its single child.
//!
//! GTK CSS has no blur/backdrop-filter, so to soften the wallpaper we wrap it in
//! this tiny `gtk::Widget` subclass. It lays the child out edge-to-edge (via a
//! `BinLayout`) and, when snapshotting, wraps the child in a GSK blur node —
//! which the renderer does on the GPU.

use gtk::glib;
use gtk::prelude::*;
use gtk::subclass::prelude::*;

mod imp {
    use super::*;
    use std::cell::{Cell, RefCell};

    #[derive(Default)]
    pub struct BlurBox {
        pub child: RefCell<Option<gtk::Widget>>,
        pub radius: Cell<f64>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for BlurBox {
        const NAME: &'static str = "SosoBlurBox";
        type Type = super::BlurBox;
        type ParentType = gtk::Widget;

        fn class_init(klass: &mut Self::Class) {
            // Let GTK size/position the single child for us.
            klass.set_layout_manager_type::<gtk::BinLayout>();
        }
    }

    impl ObjectImpl for BlurBox {
        fn dispose(&self) {
            if let Some(child) = self.child.borrow_mut().take() {
                child.unparent();
            }
        }
    }

    impl WidgetImpl for BlurBox {
        fn snapshot(&self, snapshot: &gtk::Snapshot) {
            let Some(child) = self.child.borrow().clone() else {
                return;
            };
            let radius = self.radius.get();
            if radius > 0.0 {
                snapshot.push_blur(radius);
                self.obj().snapshot_child(&child, snapshot);
                snapshot.pop();
            } else {
                self.obj().snapshot_child(&child, snapshot);
            }
        }
    }
}

glib::wrapper! {
    pub struct BlurBox(ObjectSubclass<imp::BlurBox>) @extends gtk::Widget;
}

impl BlurBox {
    /// Wrap `child`, blurring it with the given radius (px).
    pub fn new(child: &impl IsA<gtk::Widget>, radius: f64) -> Self {
        let obj: Self = glib::Object::new();
        let child = child.clone().upcast::<gtk::Widget>();
        child.set_parent(&obj);
        obj.imp().radius.set(radius);
        *obj.imp().child.borrow_mut() = Some(child);
        obj
    }
}
