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
            let width = self.obj().width() as f32;
            let height = self.obj().height() as f32;
            if radius > 0.0 && width > 0.0 && height > 0.0 {
                // A plain blur samples beyond the child's edges, where there's
                // only transparency — that bleeds in and leaves a faded halo
                // around the wallpaper. So overscan: render the child a little
                // larger than us (by ~the blur reach on every side) so the
                // kernel reads real pixels at the edges, then clip back to our
                // bounds to hide the overdraw. The slight zoom is imperceptible.
                let margin = (radius * 2.0) as f32;
                let bounds = gtk::graphene::Rect::new(0.0, 0.0, width, height);
                snapshot.push_clip(&bounds);
                snapshot.push_blur(radius);
                snapshot.translate(&gtk::graphene::Point::new(-margin, -margin));
                snapshot.scale((width + 2.0 * margin) / width, (height + 2.0 * margin) / height);
                self.obj().snapshot_child(&child, snapshot);
                snapshot.pop(); // blur
                snapshot.pop(); // clip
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
