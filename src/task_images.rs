use focus_anchor_core::attachments::{MAX_BYTES, MAX_IMAGES, TaskImage};
use gtk::{
    gdk_pixbuf::{InterpType, Pixbuf, PixbufLoader},
    prelude::*,
};
use std::{cell::RefCell, rc::Rc};

type RedrawOwner = Rc<RefCell<Option<Rc<dyn Fn()>>>>;

pub struct ImagePicker {
    pub widget: gtk::Box,
    pub images: Rc<RefCell<Vec<TaskImage>>>,
    _redraw_owner: RedrawOwner,
}
fn preview(image: &TaskImage, width: i32, height: i32) -> Option<Pixbuf> {
    let loader = PixbufLoader::new();
    loader.write(&image.bytes).ok()?;
    loader.close().ok()?;
    let source = loader.pixbuf()?;
    let scale = (width as f64 / source.width() as f64)
        .min(height as f64 / source.height() as f64)
        .min(1.0);
    source.scale_simple(
        (source.width() as f64 * scale).round().max(1.0) as i32,
        (source.height() as f64 * scale).round().max(1.0) as i32,
        InterpType::Bilinear,
    )
}
impl ImagePicker {
    pub fn new(parent: &gtk::Dialog, initial: Vec<TaskImage>) -> Self {
        let widget = gtk::Box::new(gtk::Orientation::Vertical, 6);
        let tools = gtk::Box::new(gtk::Orientation::Horizontal, 6);
        let add = gtk::Button::with_label("Add image");
        add.style_context().add_class("fa-btn");
        add.set_image(Some(&gtk::Image::from_icon_name(
            Some("insert-image-symbolic"),
            gtk::IconSize::Button,
        )));
        add.set_always_show_image(true);
        add.set_tooltip_text(Some("PNG, JPEG, or WebP · up to 6 images, 10 MB each"));
        let paste = gtk::Button::with_label("Paste image");
        paste.style_context().add_class("fa-btn-ghost");
        paste.set_tooltip_text(Some("Paste a screenshot from the clipboard · Ctrl+V"));
        tools.pack_start(&add, false, false, 0);
        tools.pack_start(&paste, false, false, 0);
        widget.pack_start(&tools, false, false, 0);
        let error = gtk::Label::new(None);
        error.set_xalign(0.0);
        error.set_line_wrap(true);
        error.set_no_show_all(true);
        error.style_context().add_class("form-error");
        widget.pack_start(&error, false, false, 0);
        let rows = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        let scroller = gtk::ScrolledWindow::new(None::<&gtk::Adjustment>, None::<&gtk::Adjustment>);
        scroller.set_policy(gtk::PolicyType::Automatic, gtk::PolicyType::Never);
        scroller.set_min_content_height(105);
        scroller.set_no_show_all(true);
        scroller.add(&rows);
        widget.pack_start(&scroller, false, false, 0);
        let images = Rc::new(RefCell::new(initial));
        let redraw_owner = Rc::new(RefCell::new(None::<Rc<dyn Fn()>>));
        let redraw: Rc<dyn Fn()> = {
            let rows = rows.downgrade();
            let scroller = scroller.downgrade();
            let parent = parent.downgrade();
            let images = images.clone();
            let weak = Rc::downgrade(&redraw_owner);
            Rc::new(move || {
                let Some(rows) = rows.upgrade() else { return };
                for child in rows.children() {
                    rows.remove(&child);
                }
                for (index, image) in images.borrow().iter().enumerate() {
                    let tile = gtk::Box::new(gtk::Orientation::Vertical, 3);
                    let open = gtk::Button::new();
                    open.style_context().add_class("fa-btn-ghost");
                    open.set_tooltip_text(Some(&format!("View {}", image.name)));
                    open.add(&gtk::Image::from_pixbuf(preview(image, 80, 60).as_ref()));
                    let images_open = images.clone();
                    let parent = parent.clone();
                    open.connect_clicked(move |_| {
                        let Some(selected) = images_open.borrow().get(index).cloned() else {
                            return;
                        };
                        let Some(parent) = parent.upgrade() else {
                            return;
                        };
                        let dialog = gtk::Dialog::with_buttons(
                            Some(&selected.name),
                            Some(&parent),
                            gtk::DialogFlags::MODAL,
                            &[("Close", gtk::ResponseType::Close)],
                        );
                        dialog.content_area().add(&gtk::Image::from_pixbuf(
                            preview(&selected, 720, 480).as_ref(),
                        ));
                        dialog.show_all();
                        dialog.run();
                        dialog.close();
                    });
                    tile.pack_start(&open, false, false, 0);
                    let remove = gtk::Button::with_label("Remove");
                    remove.style_context().add_class("fa-btn-ghost");
                    remove.set_tooltip_text(Some(&image.name));
                    let images = images.clone();
                    let weak = weak.clone();
                    remove.connect_clicked(move |_| {
                        images.borrow_mut().remove(index);
                        if let Some(owner) = weak.upgrade()
                            && let Some(redraw) = owner.borrow().as_ref()
                        {
                            redraw();
                        }
                    });
                    tile.pack_start(&remove, false, false, 0);
                    rows.pack_start(&tile, false, false, 0);
                }
                rows.show_all();
                if let Some(scroller) = scroller.upgrade() {
                    scroller.set_visible(!images.borrow().is_empty());
                }
            })
        };
        *redraw_owner.borrow_mut() = Some(redraw.clone());
        // Keep the redraw closure alive without a widget ownership cycle.
        let parent_weak = parent.downgrade();
        let images_add = images.clone();
        let redraw_add = redraw.clone();
        let error_add = error.clone();
        add.connect_clicked(move |_| {
            let Some(parent) = parent_weak.upgrade() else {
                return;
            };
            let chooser = gtk::FileChooserDialog::new(
                Some("Add images"),
                Some(&parent),
                gtk::FileChooserAction::Open,
            );
            chooser.add_buttons(&[
                ("Cancel", gtk::ResponseType::Cancel),
                ("Add images", gtk::ResponseType::Accept),
            ]);
            chooser.set_select_multiple(true);
            let filter = gtk::FileFilter::new();
            filter.set_name(Some("Images (PNG, JPEG, WebP)"));
            for mime in ["image/png", "image/jpeg", "image/webp"] {
                filter.add_mime_type(mime);
            }
            chooser.add_filter(filter);
            if chooser.run() == gtk::ResponseType::Accept {
                let result = (|| -> Result<(), String> {
                    let paths = chooser.filenames();
                    if paths.len() + images_add.borrow().len() > MAX_IMAGES {
                        return Err("A task can have up to 6 images.".into());
                    }
                    let mut pending = vec![];
                    for path in paths {
                        if std::fs::metadata(&path).map_err(|e| e.to_string())?.len()
                            > MAX_BYTES as u64
                        {
                            return Err("Each image must be 10 MB or smaller.".into());
                        }
                        pending.push(TaskImage::new(
                            &path.file_name().unwrap_or_default().to_string_lossy(),
                            std::fs::read(&path).map_err(|e| e.to_string())?,
                        )?);
                    }
                    images_add.borrow_mut().extend(pending);
                    Ok(())
                })();
                match result {
                    Ok(()) => error_add.hide(),
                    Err(message) => {
                        error_add.set_text(&message);
                        error_add.show();
                    }
                }
                redraw_add();
            }
            chooser.close();
        });
        let images_paste = images.clone();
        let redraw_paste = redraw.clone();
        let paste_error = error.clone();
        let paste_image: Rc<dyn Fn() -> bool> = Rc::new(move || {
            let clipboard = gtk::Clipboard::get(&gtk::gdk::SELECTION_CLIPBOARD);
            let Some(image) = clipboard.wait_for_image() else {
                return false;
            };
            let result = (|| -> Result<(), String> {
                if images_paste.borrow().len() >= MAX_IMAGES {
                    return Err("A task can have up to 6 images.".into());
                }
                if image.width() as u64 * image.height() as u64 > 40_000_000 {
                    return Err("Image is too large.".into());
                }
                let image = TaskImage::new(
                    "Pasted image.png",
                    image
                        .save_to_bufferv("png", &[])
                        .map_err(|e| e.to_string())?,
                )?;
                images_paste.borrow_mut().push(image);
                Ok(())
            })();
            match result {
                Ok(()) => paste_error.hide(),
                Err(message) => {
                    paste_error.set_text(&message);
                    paste_error.show();
                }
            }
            redraw_paste();
            true
        });
        let paste_click = paste_image.clone();
        paste.connect_clicked(move |_| {
            paste_click();
        });
        parent.connect_key_press_event(move |_, event| {
            if event.state().contains(gtk::gdk::ModifierType::CONTROL_MASK)
                && matches!(
                    event.keyval(),
                    gtk::gdk::keys::constants::v | gtk::gdk::keys::constants::V
                )
                && paste_image()
            {
                return gtk::glib::Propagation::Stop;
            }
            gtk::glib::Propagation::Proceed
        });
        redraw();
        Self {
            widget,
            images,
            _redraw_owner: redraw_owner,
        }
    }
}
