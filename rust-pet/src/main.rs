//! Linux desktop companion. GTK owns widgets; all widget callbacks run on its main thread.
use fs2::FileExt;
use serde_json::{Value, json};
use std::{
    collections::HashSet,
    ffi::{CStr, CString, c_char, c_int, c_void},
    fs::{self, File, OpenOptions},
    io::Read,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    ptr,
};
type Obj = *mut c_void;
type Callback = Option<unsafe extern "C" fn()>;
#[link(name = "gtk-3")]
unsafe extern "C" {
    fn gtk_init_check(argc: *mut c_int, argv: *mut *mut *mut c_char) -> c_int;
    fn gtk_window_new(kind: c_int) -> Obj;
    fn gtk_window_set_title(w: Obj, s: *const c_char);
    fn gtk_window_set_decorated(w: Obj, v: c_int);
    fn gtk_window_set_keep_above(w: Obj, v: c_int);
    fn gtk_window_set_skip_taskbar_hint(w: Obj, v: c_int);
    fn gtk_window_set_skip_pager_hint(w: Obj, v: c_int);
    fn gtk_window_set_resizable(w: Obj, v: c_int);
    fn gtk_window_set_accept_focus(w: Obj, v: c_int);
    fn gtk_window_set_focus_on_map(w: Obj, v: c_int);
    fn gtk_window_stick(w: Obj);
    fn gtk_window_move(w: Obj, x: c_int, y: c_int);
    fn gtk_window_resize(w: Obj, x: c_int, y: c_int);
    fn gtk_window_set_default_size(w: Obj, x: c_int, y: c_int);
    fn gtk_widget_set_size_request(w: Obj, x: c_int, y: c_int);
    fn gtk_window_get_position(w: Obj, x: *mut c_int, y: *mut c_int);
    fn gtk_window_begin_move_drag(w: Obj, button: c_int, x: c_int, y: c_int, time: u32);
    fn gtk_widget_set_app_paintable(w: Obj, v: c_int);
    fn gtk_widget_set_visual(w: Obj, v: Obj);
    fn gtk_widget_get_screen(w: Obj) -> Obj;
    fn gtk_widget_get_window(w: Obj) -> Obj;
    fn gtk_widget_add_events(w: Obj, events: c_int);
    fn gtk_widget_queue_draw(w: Obj);
    fn gtk_widget_set_tooltip_text(w: Obj, s: *const c_char);
    fn gtk_widget_set_sensitive(w: Obj, v: c_int);
    fn gtk_widget_show_all(w: Obj);
    fn gtk_widget_destroy(w: Obj);
    fn gtk_main();
    fn gtk_main_quit();
    fn gtk_box_new(orientation: c_int, spacing: c_int) -> Obj;
    fn gtk_container_add(parent: Obj, child: Obj);
    fn gtk_container_set_border_width(widget: Obj, width: u32);
    fn gtk_label_new(text: *const c_char) -> Obj;
    fn gtk_label_set_xalign(label: Obj, x: f32);
    fn gtk_label_set_line_wrap(label: Obj, wrap: c_int);
    fn gtk_label_set_max_width_chars(label: Obj, n: c_int);
    fn gtk_label_set_width_chars(label: Obj, n: c_int);
    fn gtk_menu_item_new() -> Obj;
    fn gtk_menu_new() -> Obj;
    fn gtk_menu_item_new_with_label(s: *const c_char) -> Obj;
    fn gtk_menu_shell_append(menu: Obj, item: Obj);
    fn gtk_menu_item_set_submenu(item: Obj, menu: Obj);
    fn gtk_menu_popup_at_pointer(menu: Obj, event: Obj);
    fn gtk_separator_menu_item_new() -> Obj;
    fn gtk_dialog_run(w: Obj) -> c_int;
    fn gtk_file_chooser_dialog_new(
        title: *const c_char,
        parent: Obj,
        action: c_int,
        first: *const c_char,
        ...
    ) -> Obj;
    fn gtk_file_chooser_get_filename(w: Obj) -> *mut c_char;

}
#[link(name = "gdk-3")]
unsafe extern "C" {
    fn gdk_screen_get_rgba_visual(screen: Obj) -> Obj;
    fn gdk_screen_get_width(screen: Obj) -> c_int;
    fn gdk_screen_get_height(screen: Obj) -> c_int;
    fn gdk_event_get_button(event: Obj, button: *mut u32) -> c_int;
    fn gdk_event_get_root_coords(event: Obj, x: *mut f64, y: *mut f64) -> c_int;
    fn gdk_event_get_time(event: Obj) -> u32;
    fn gdk_cairo_set_source_pixbuf(cr: Obj, pixbuf: Obj, x: f64, y: f64);
    fn gdk_pixbuf_get_from_window(window: Obj, x: c_int, y: c_int, w: c_int, h: c_int) -> Obj;
}
#[link(name = "gdk_pixbuf-2.0")]
unsafe extern "C" {
    fn gdk_pixbuf_get_file_info(path: *const c_char, width: *mut c_int, height: *mut c_int) -> Obj;
    fn gdk_pixbuf_new_from_file(path: *const c_char, error: *mut Obj) -> Obj;
    fn gdk_pixbuf_get_width(p: Obj) -> c_int;
    fn gdk_pixbuf_get_height(p: Obj) -> c_int;
    fn gdk_pixbuf_scale_simple(p: Obj, w: c_int, h: c_int, interpolation: c_int) -> Obj;
    fn gdk_pixbuf_savev(
        p: Obj,
        path: *const c_char,
        kind: *const c_char,
        keys: *mut *mut c_char,
        values: *mut *mut c_char,
        error: *mut Obj,
    ) -> c_int;
}
#[link(name = "gobject-2.0")]
unsafe extern "C" {
    fn g_object_unref(o: Obj);
    fn g_signal_connect_data(
        o: Obj,
        name: *const c_char,
        callback: Callback,
        data: Obj,
        destroy: Option<unsafe extern "C" fn(Obj, Obj)>,
        flags: u32,
    ) -> u64;
}
#[link(name = "glib-2.0")]
unsafe extern "C" {
    fn g_free(data: Obj);
    fn g_timeout_add(
        interval: u32,
        callback: Option<unsafe extern "C" fn(Obj) -> c_int>,
        data: Obj,
    ) -> u32;
}
#[link(name = "cairo")]
unsafe extern "C" {
    fn cairo_set_operator(cr: Obj, op: c_int);
    fn cairo_set_source_rgba(cr: Obj, r: f64, g: f64, b: f64, a: f64);
    fn cairo_paint(cr: Obj);
    fn cairo_save(cr: Obj);
    fn cairo_restore(cr: Obj);
    fn cairo_scale(cr: Obj, x: f64, y: f64);
    fn cairo_rectangle(cr: Obj, x: f64, y: f64, w: f64, h: f64);
    fn cairo_clip(cr: Obj);
    fn cairo_arc(cr: Obj, x: f64, y: f64, r: f64, a: f64, b: f64);
    fn cairo_fill(cr: Obj);
    fn cairo_move_to(cr: Obj, x: f64, y: f64);
    fn cairo_line_to(cr: Obj, x: f64, y: f64);
    fn cairo_close_path(cr: Obj);
}
fn c(s: &str) -> CString {
    CString::new(s.replace('\0', "")).expect("NUL removed")
}
unsafe fn signal(
    widget: Obj,
    name: &str,
    callback: *const (),
    data: Obj,
    destroy: Option<unsafe extern "C" fn(Obj, Obj)>,
) {
    unsafe {
        g_signal_connect_data(
            widget,
            c(name).as_ptr(),
            Some(std::mem::transmute::<*const (), unsafe extern "C" fn()>(
                callback,
            )),
            data,
            destroy,
            0,
        );
    }
}
fn home() -> PathBuf {
    std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join(".config")
        })
        .join("focus-anchor")
}
#[derive(Clone)]
struct Pet {
    id: String,
    name: String,
    path: PathBuf,
}
fn pets() -> Vec<Pet> {
    let root = std::env::var_os("CODEX_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join(".codex")
        })
        .join("pets");
    let mut result = vec![Pet {
        id: "_cat".into(),
        name: "Cat".into(),
        path: PathBuf::new(),
    }];
    if let Ok(entries) = fs::read_dir(&root) {
        for entry in entries.flatten().take(64) {
            let folder = entry.path();
            let manifest = folder.join("pet.json");
            if !fs::metadata(&manifest).is_ok_and(|m| m.len() < 16384) {
                continue;
            }
            let Ok(v) = fs::read(&manifest)
                .ok()
                .and_then(|b| serde_json::from_slice::<Value>(&b).ok())
                .ok_or(())
            else {
                continue;
            };
            let Ok(base) = folder.canonicalize() else {
                continue;
            };
            let Ok(path) = folder
                .join(v["spritesheetPath"].as_str().unwrap_or("spritesheet.webp"))
                .canonicalize()
            else {
                continue;
            };
            if !path.starts_with(&base)
                || !fs::metadata(&path).is_ok_and(|m| m.len() < 16 * 1024 * 1024)
            {
                continue;
            }
            result.push(Pet {
                id: entry.file_name().to_string_lossy().into_owned(),
                name: v["displayName"]
                    .as_str()
                    .unwrap_or("Pet")
                    .chars()
                    .take(80)
                    .collect(),
                path,
            });
        }
    }
    result.sort_by(|a, b| a.id.cmp(&b.id));
    result
}
fn atlas_rows(width: i32, height: i32) -> Option<i32> {
    if !(8..=8192).contains(&width) || height > 8192 || width % 8 != 0 {
        return None;
    }
    // Codex v1: 8×9, v2: 8×11, with 192×208 source frames.
    [9, 11]
        .into_iter()
        .find(|rows| height > 0 && height % rows == 0 && (height / rows) * 12 == (width / 8) * 13)
}
fn bridge_snapshot(path: &Path) -> Value {
    let bytes = match File::open(path).and_then(|file| {
        let mut bytes = vec![];
        file.take(262145).read_to_end(&mut bytes)?;
        Ok(bytes)
    }) {
        Ok(bytes) if bytes.len() <= 262144 => bytes,
        _ => return json!({"error":"BB bridge unavailable"}),
    };
    let Ok(data) = serde_json::from_slice::<Value>(&bytes) else {
        return json!({"error":"Invalid BB bridge file"});
    };
    let mut ids = HashSet::new();
    let mut agents = vec![];
    for (key, fallback) in [("active", "active"), ("recentThreads", "idle")] {
        if let Some(entries) = data[key].as_array() {
            for entry in entries.iter().take(100) {
                let Some(id) = entry["id"]
                    .as_str()
                    .filter(|id| !id.is_empty() && id.len() < 200)
                else {
                    continue;
                };
                if !ids.insert(id.to_owned()) {
                    continue;
                }
                let status = match entry["status"].as_str().unwrap_or(fallback) {
                    "active" => "running",
                    "idle" => "idle",
                    "error" => "error",
                    _ => "unknown",
                };
                agents.push(json!({"id":id,"title":entry["title"].as_str().unwrap_or(id),"status":status,"source":"bb","lastAction":entry["lastAction"].as_str().unwrap_or("").chars().take(240).collect::<String>()}));
            }
        }
    }
    json!({"agents":agents,"connections":{"bb":"bridge"},"updatedAt":data["updatedAt"]})
}
fn bridge_path() -> PathBuf {
    std::env::var_os("FOCUS_ANCHOR_BB_STATE")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            std::env::var_os("XDG_CACHE_HOME")
                .map(PathBuf::from)
                .unwrap_or_else(|| {
                    PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join(".cache")
                })
                .join("focus-anchor-bb.json")
        })
}
fn open_focus_anchor(flag: &str) {
    let program = std::env::var_os("FOCUS_ANCHOR_ROOT")
        .map(PathBuf::from)
        .map(|root| root.join("focus-anchor"))
        .unwrap_or_else(|| PathBuf::from("focus-anchor"));
    if let Err(error) = Command::new(program)
        .args([flag, "--no-pet"])
        .stdout(Stdio::null())
        .spawn()
    {
        eprintln!("achor: cannot open Focus Anchor: {error}");
    }
}
struct App {
    window: Obj,
    pixbuf: Obj,
    rows: i32,
    tick: u64,
    config: Value,
    pets: Vec<Pet>,
    snapshot: Value,
    saved: String,
    screenshot: Option<PathBuf>,
    press: Option<(f64, f64, u32)>,
    dragged: bool,
}
impl App {
    fn size(&self) -> i32 {
        self.config["size"].as_i64().unwrap_or(72).clamp(56, 128) as i32
    }
    unsafe fn load_pet(&mut self, id: &str) -> Result<(), String> {
        let pet = self
            .pets
            .iter()
            .find(|p| p.id == id)
            .ok_or("Pet not found")?;
        unsafe {
            if id == "_cat" {
                if !self.pixbuf.is_null() {
                    g_object_unref(self.pixbuf);
                }
                self.pixbuf = ptr::null_mut();
                self.config["petId"] = json!(id);
                return Ok(());
            }
            let (mut width, mut height) = (0, 0);
            let format = gdk_pixbuf_get_file_info(
                c(&pet.path.to_string_lossy()).as_ptr(),
                &mut width,
                &mut height,
            );
            if format.is_null() || !(1..=4096).contains(&width) || !(1..=4096).contains(&height) {
                return Err("Choose an image up to 4096×4096 pixels".into());
            }

            let full =
                gdk_pixbuf_new_from_file(c(&pet.path.to_string_lossy()).as_ptr(), ptr::null_mut());
            if full.is_null() {
                return Err("Cannot load this pet image".into());
            }
            let (width, height) = (gdk_pixbuf_get_width(full), gdk_pixbuf_get_height(full));
            if !(1..=4096).contains(&width) || !(1..=4096).contains(&height) {
                g_object_unref(full);
                return Err("Image is too large".into());
            }
            let rows = atlas_rows(width, height).unwrap_or(1);
            let (w, h) = if rows == 1 {
                let scale = (96.0 / width as f64).min(104.0 / height as f64);
                (
                    (width as f64 * scale).round().max(1.0) as i32,
                    (height as f64 * scale).round().max(1.0) as i32,
                )
            } else {
                (8 * 96, rows * 104)
            };
            let small = gdk_pixbuf_scale_simple(full, w, h, 2);
            g_object_unref(full);
            if small.is_null() {
                return Err("Cannot resize pet image".into());
            }
            if !self.pixbuf.is_null() {
                g_object_unref(self.pixbuf);
            }
            self.pixbuf = small;
            self.rows = rows;
            self.config["petId"] = json!(id);
            self.tick = 0;
        }
        Ok(())
    }
    fn save(&mut self) {
        let text = self.config.to_string();
        if text == self.saved {
            return;
        }
        let temp = home().join("achor.tmp");
        match fs::write(&temp, &text).and_then(|_| fs::rename(&temp, home().join("achor.json"))) {
            Ok(()) => self.saved = text,
            Err(e) => eprintln!("achor: cannot save preferences: {e}"),
        }
    }
}
unsafe extern "C" fn draw(_: Obj, cr: Obj, data: Obj) -> c_int {
    let app = unsafe { &mut *(data as *mut App) };
    unsafe {
        cairo_set_operator(cr, 1);
        cairo_set_source_rgba(cr, 0., 0., 0., 0.);
        cairo_paint(cr);
        cairo_set_operator(cr, 2);
        let size = app.size() as f64;
        if !app.pixbuf.is_null() {
            let snap = &app.snapshot;
            let state = snap["agents"].as_array();
            let has =
                |status: &str| state.is_some_and(|list| list.iter().any(|a| a["status"] == status));
            let row = if has("running") {
                7
            } else if has("waiting") {
                6
            } else if has("error") {
                5
            } else {
                0
            };
            let frame = if app.config["animate"].as_bool().unwrap_or(true) {
                (app.tick % 8) as f64
            } else {
                0.
            };
            cairo_save(cr);
            cairo_scale(cr, size / 96., size / 96.);
            cairo_rectangle(cr, 0., 0., 96., 104.);
            cairo_clip(cr);
            gdk_cairo_set_source_pixbuf(
                cr,
                app.pixbuf,
                if app.rows == 1 {
                    (96 - gdk_pixbuf_get_width(app.pixbuf)) as f64 / 2.
                } else {
                    -frame * 96.
                },
                if app.rows == 1 {
                    (104 - gdk_pixbuf_get_height(app.pixbuf)) as f64 / 2.
                } else {
                    -(row.min(app.rows - 1) as f64) * 104.
                },
            );
            cairo_paint(cr);
            cairo_restore(cr);
        } else {
            cairo_save(cr);
            cairo_scale(cr, size / 72., size / 72.);
            cairo_set_source_rgba(cr, 0.22, 0.25, 0.23, 1.);
            cairo_arc(cr, 36., 53., 16., 0., std::f64::consts::TAU);
            cairo_fill(cr);
            cairo_arc(cr, 36., 31., 21., 0., std::f64::consts::TAU);
            cairo_fill(cr);
            for (x, direction) in [(16., 1.), (56., -1.)] {
                cairo_move_to(cr, x, 27.);
                cairo_line_to(cr, x, 5.);
                cairo_line_to(cr, x + 16. * direction, 17.);
                cairo_close_path(cr);
                cairo_fill(cr);
            }
            cairo_set_source_rgba(cr, 0.92, 0.94, 0.86, 1.);
            let blink = app.config["animate"] != false && app.tick % 40 >= 37;
            for x in [28., 44.] {
                if blink {
                    cairo_rectangle(cr, x - 3., 29., 6., 2.);
                } else {
                    cairo_arc(cr, x, 30., 3., 0., std::f64::consts::TAU);
                }
                cairo_fill(cr);
            }
            cairo_set_source_rgba(cr, 0.72, 0.57, 0.56, 1.);
            cairo_arc(cr, 36., 37., 2., 0., std::f64::consts::TAU);
            cairo_fill(cr);
            cairo_restore(cr);
        }
    }
    1
}
unsafe extern "C" fn tick(data: Obj) -> c_int {
    let app = unsafe { &mut *(data as *mut App) };
    app.tick = app.tick.wrapping_add(1);
    unsafe {
        if app.tick.is_multiple_of(8) {
            app.snapshot = bridge_snapshot(&bridge_path());
            let mut x = 0;
            let mut y = 0;
            gtk_window_get_position(app.window, &mut x, &mut y);
            app.config["x"] = json!(x);
            app.config["y"] = json!(y);
            app.save();
            let snapshot = &app.snapshot;
            let status = if let Some(error) = snapshot["error"].as_str() {
                format!("achor · {error}")
            } else {
                let running = snapshot["agents"]
                    .as_array()
                    .map_or(0, |a| a.iter().filter(|v| v["status"] == "running").count());
                format!(
                    "achor · {running} working · BB {}",
                    snapshot["connections"]["bb"].as_str().unwrap_or("offline")
                )
            };
            gtk_widget_set_tooltip_text(
                app.window,
                c(&format!(
                    "{status}\nClick for BB threads · Drag to move · Right-click to manage"
                ))
                .as_ptr(),
            );
        }
        gtk_widget_queue_draw(app.window);
        if app.tick == 12
            && let Some(path) = app.screenshot.take()
        {
            let pb = gdk_pixbuf_get_from_window(
                gtk_widget_get_window(app.window),
                0,
                0,
                app.size(),
                app.size() * 104 / 96,
            );
            if !pb.is_null() {
                gdk_pixbuf_savev(
                    pb,
                    c(&path.to_string_lossy()).as_ptr(),
                    c("png").as_ptr(),
                    ptr::null_mut(),
                    ptr::null_mut(),
                    ptr::null_mut(),
                );
                g_object_unref(pb);
            }
        }
    }
    1
}
#[derive(Clone)]
enum Action {
    Pet(String),
    Size(i32),
    Animate,
    Image,
    OpenFocus(&'static str),
    Thread(String),
    Quit,
}
struct Handler {
    app: *mut App,
    action: Action,
}
unsafe extern "C" fn free_handler(data: Obj, _: Obj) {
    drop(unsafe { Box::from_raw(data as *mut Handler) });
}
unsafe fn item(menu: Obj, label: &str, app: *mut App, action: Option<Action>) {
    unsafe {
        let label = if label.chars().count() > 52 {
            format!("{}…", label.chars().take(49).collect::<String>())
        } else {
            label.to_owned()
        };
        let widget = gtk_menu_item_new_with_label(c(&label).as_ptr());
        gtk_menu_shell_append(menu, widget);
        if let Some(action) = action {
            let data = Box::into_raw(Box::new(Handler { app, action }));
            signal(
                widget,
                "activate",
                activate as *const (),
                data.cast(),
                Some(free_handler),
            );
        } else {
            gtk_widget_set_sensitive(widget, 0);
        }
    }
}
unsafe fn submenu(menu: Obj, label: &str) -> Obj {
    unsafe {
        let child = gtk_menu_new();
        let item = gtk_menu_item_new_with_label(c(label).as_ptr());
        gtk_menu_item_set_submenu(item, child);
        gtk_menu_shell_append(menu, item);
        child
    }
}
unsafe extern "C" fn close_menu(menu: Obj, _: Obj) {
    unsafe {
        gtk_widget_destroy(menu);
    }
}
unsafe extern "C" fn activate(_: Obj, data: Obj) {
    let handler = unsafe { &*(data as *mut Handler) };
    let action = handler.action.clone();
    if matches!(action, Action::Image) {
        if let Some(path) = unsafe { choose_image() } {
            let app = unsafe { &mut *handler.app };
            app.pets.retain(|pet| pet.id != "custom");
            app.pets.push(Pet {
                id: "custom".into(),
                name: "Custom image".into(),
                path: path.clone(),
            });
            match unsafe { app.load_pet("custom") } {
                Ok(()) => app.config["image"] = json!(path),
                Err(error) => eprintln!("achor: {error}"),
            };
            app.save();
        }
        return;
    }
    let app = unsafe { &mut *handler.app };
    unsafe {
        match action {
            Action::Pet(id) => {
                if let Err(e) = app.load_pet(&id) {
                    eprintln!("achor: {e}");
                }
            }
            Action::Size(size) => {
                app.config["size"] = json!(size);
                gtk_widget_set_size_request(app.window, size, size * 104 / 96);
                gtk_window_set_default_size(app.window, size, size * 104 / 96);
                gtk_window_resize(app.window, size, size * 104 / 96);
            }
            Action::Animate => {
                app.config["animate"] = json!(!app.config["animate"].as_bool().unwrap_or(true))
            }
            Action::OpenFocus(flag) => open_focus_anchor(flag),
            Action::Thread(id) => {
                let _ = Command::new("bb")
                    .args(["thread", "open", &id])
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .spawn();
            }
            Action::Quit => {
                gtk_main_quit();
            }
            Action::Image => unreachable!(),
        }
    }
    app.save();
}
unsafe fn choose_image() -> Option<PathBuf> {
    unsafe {
        let dialog = gtk_file_chooser_dialog_new(
            c("achor · Choose image").as_ptr(),
            ptr::null_mut(),
            0,
            c("Cancel").as_ptr(),
            -6,
            c("Open").as_ptr(),
            -3,
            ptr::null::<c_char>(),
        );
        gtk_window_set_keep_above(dialog, 1);
        let result = if gtk_dialog_run(dialog) == -3 {
            let path = gtk_file_chooser_get_filename(dialog);
            if path.is_null() {
                None
            } else {
                let result = PathBuf::from(CStr::from_ptr(path).to_string_lossy().into_owned());
                g_free(path.cast());
                Some(result)
            }
        } else {
            None
        };
        gtk_widget_destroy(dialog);
        result
    }
}
unsafe fn thread_cards(pointer: *mut App, event: Obj) {
    let snapshot = unsafe { (*pointer).snapshot.clone() };
    unsafe {
        let menu = gtk_menu_new();
        item(menu, "BB threads", pointer, None);
        if let Some(error) = snapshot["error"].as_str() {
            item(menu, error, pointer, None);
        }
        let agents = snapshot["agents"].as_array();
        if agents.is_none_or(|list| list.is_empty()) {
            item(menu, "No threads", pointer, None);
        }
        for agent in agents.into_iter().flatten().take(5) {
            let id = agent["id"].as_str().unwrap_or("");
            let state = match agent["status"].as_str().unwrap_or("") {
                "running" => "Working",
                "error" => "Error",
                "idle" if agent["lastAction"].as_str().is_some_and(|s| !s.is_empty()) => "Done",
                "idle" => "Idle",
                _ => "Unknown",
            };
            let row = gtk_menu_item_new();
            let content = gtk_box_new(1, 4);
            gtk_container_set_border_width(content, 6);
            for text in [
                format!("{state} · {}", agent["title"].as_str().unwrap_or("Thread")),
                agent["lastAction"].as_str().unwrap_or("").to_owned(),
            ]
            .iter()
            .filter(|s| !s.is_empty())
            {
                let label = gtk_label_new(c(text).as_ptr());
                gtk_label_set_xalign(label, 0.);
                gtk_label_set_line_wrap(label, 1);
                gtk_label_set_width_chars(label, 32);
                gtk_label_set_max_width_chars(label, 32);
                gtk_container_add(content, label);
            }
            gtk_container_add(row, content);
            gtk_menu_shell_append(menu, row);
            if id.starts_with("thr_")
                && id
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
            {
                let data = Box::into_raw(Box::new(Handler {
                    app: pointer,
                    action: Action::Thread(id.to_owned()),
                }));
                signal(
                    row,
                    "activate",
                    activate as *const (),
                    data.cast(),
                    Some(free_handler),
                );
            } else {
                gtk_widget_set_sensitive(row, 0);
            }
        }
        gtk_menu_shell_append(menu, gtk_separator_menu_item_new());
        item(menu, "Queue…", pointer, Some(Action::OpenFocus("--queue")));
        signal(
            menu,
            "selection-done",
            close_menu as *const (),
            ptr::null_mut(),
            None,
        );
        gtk_widget_show_all(menu);
        gtk_menu_popup_at_pointer(menu, event);
    }
}
unsafe extern "C" fn moved(window: Obj, event: Obj, data: Obj) -> c_int {
    let app = unsafe { &mut *(data as *mut App) };
    if let Some((x, y, time)) = app.press {
        let (mut nx, mut ny) = (0., 0.);
        unsafe {
            gdk_event_get_root_coords(event, &mut nx, &mut ny);
        }
        if !app.dragged && ((nx - x).abs() > 5. || (ny - y).abs() > 5.) {
            app.dragged = true;
            unsafe {
                gtk_window_begin_move_drag(window, 1, x as i32, y as i32, time);
            }
        }
    }
    0
}
unsafe extern "C" fn released(_: Obj, event: Obj, data: Obj) -> c_int {
    let app = unsafe { &mut *(data as *mut App) };
    let mut button = 0;
    unsafe {
        gdk_event_get_button(event, &mut button);
    }
    if button == 1 && app.press.take().is_some() && !app.dragged {
        unsafe {
            thread_cards(app, event);
            return 1;
        }
    }
    if button == 3 {
        unsafe {
            management_menu(app, event);
            return 1;
        }
    }
    0
}
unsafe fn management_menu(pointer: *mut App, event: Obj) {
    let app = unsafe { &mut *pointer };
    unsafe {
        let menu = gtk_menu_new();
        item(menu, "achor", pointer, None);
        let snapshot = app.snapshot.clone();
        if let Some(error) = snapshot["error"].as_str() {
            item(menu, error, pointer, None);
        } else {
            item(menu, "BB threads", pointer, None);
        }
        let pets_menu = submenu(menu, "Pet");
        for pet in &app.pets {
            item(
                pets_menu,
                &format!(
                    "{}{}",
                    if app.config["petId"] == pet.id {
                        "✓ "
                    } else {
                        ""
                    },
                    pet.name
                ),
                pointer,
                Some(Action::Pet(pet.id.clone())),
            );
        }
        item(pets_menu, "Choose image…", pointer, Some(Action::Image));
        let sizes = submenu(menu, "Size");
        for (label, size) in [("Small", 56), ("Normal", 72), ("Large", 96)] {
            item(sizes, label, pointer, Some(Action::Size(size)));
        }
        item(
            menu,
            if app.config["animate"] == false {
                "Resume animation"
            } else {
                "Pause animation"
            },
            pointer,
            Some(Action::Animate),
        );
        gtk_menu_shell_append(menu, gtk_separator_menu_item_new());
        item(menu, "Queue…", pointer, Some(Action::OpenFocus("--queue")));
        item(
            menu,
            "Capture…",
            pointer,
            Some(Action::OpenFocus("--capture")),
        );
        item(menu, "Sela…", pointer, Some(Action::OpenFocus("--sela")));
        let agents = submenu(menu, "Agents");
        if let Some(list) = snapshot["agents"].as_array() {
            for agent in list.iter().take(16) {
                let id = agent["id"].as_str().unwrap_or("");
                item(
                    agents,
                    &format!(
                        "[{}] {}",
                        agent["status"].as_str().unwrap_or("unknown"),
                        agent["title"].as_str().unwrap_or("Session")
                    ),
                    pointer,
                    if agent["source"] == "bb" && id.starts_with("thr_") {
                        Some(Action::Thread(id.to_owned()))
                    } else {
                        None
                    },
                );
            }
        }
        gtk_menu_shell_append(menu, gtk_separator_menu_item_new());
        item(menu, "Quit", pointer, Some(Action::Quit));
        signal(
            menu,
            "selection-done",
            close_menu as *const (),
            ptr::null_mut(),
            None,
        );
        gtk_widget_show_all(menu);
        gtk_menu_popup_at_pointer(menu, event);
    }
}
unsafe extern "C" fn pressed(_: Obj, event: Obj, data: Obj) -> c_int {
    let app = unsafe { &mut *(data as *mut App) };
    let mut button = 0;
    unsafe {
        gdk_event_get_button(event, &mut button);
    }
    if button == 1 {
        let (mut x, mut y) = (0., 0.);
        unsafe {
            gdk_event_get_root_coords(event, &mut x, &mut y);
        }
        app.press = Some((x, y, unsafe { gdk_event_get_time(event) }));
        app.dragged = false;
        return 1;
    }
    i32::from(button == 3)
}
unsafe extern "C" fn quit(_: Obj, _: Obj) {
    unsafe {
        gtk_main_quit();
    }
}
fn main() {
    if let Err(e) = run() {
        eprintln!("achor: {e}");
        std::process::exit(1);
    }
}
fn run() -> Result<(), String> {
    let args: Vec<_> = std::env::args().skip(1).collect();
    if args.first().is_some_and(|a| a == "--help") {
        println!(
            "achor                 Show desktop pet\nachor --list-pets     List available pets\n\nDrag to move. Right-click to manage. Requires Linux with X11/XWayland."
        );
        return Ok(());
    }
    let available = pets();
    if args.first().is_some_and(|a| a == "--list-pets") {
        for pet in available {
            println!("{}\t{}", pet.id, pet.name);
        }
        return Ok(());
    }
    fs::create_dir_all(home()).map_err(|e| e.to_string())?;
    let lock = OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(home().join("achor.lock"))
        .map_err(|e| e.to_string())?;
    lock.try_lock_exclusive()
        .map_err(|_| "achor is already open".to_owned())?;
    if std::env::var_os("GDK_BACKEND").is_none() {
        // Set before GTK starts any threads.
        unsafe {
            std::env::set_var("GDK_BACKEND", "x11");
        }
    }
    unsafe {
        if gtk_init_check(ptr::null_mut(), ptr::null_mut()) == 0 {
            return Err(
                "No desktop display. Launch achor from the application menu or a desktop terminal."
                    .into(),
            );
        }
    }
    let config = fs::read(home().join("achor.json"))
        .ok()
        .and_then(|bytes| serde_json::from_slice::<Value>(&bytes).ok())
        .filter(Value::is_object)
        .unwrap_or_else(|| json!({"size":72,"animate":true}));
    let mut available = available;
    if let Some(path) = config["image"].as_str() {
        available.push(Pet {
            id: "custom".into(),
            name: "Custom image".into(),
            path: PathBuf::from(path),
        });
    }
    let mut app = Box::new(App {
        window: ptr::null_mut(),
        pixbuf: ptr::null_mut(),
        rows: 9,
        tick: 0,
        config,
        pets: available,
        snapshot: bridge_snapshot(&bridge_path()),
        saved: String::new(),
        press: None,
        dragged: false,
        screenshot: if args.first().is_some_and(|a| a == "--screenshot") {
            args.get(1).map(PathBuf::from)
        } else {
            None
        },
    });
    unsafe {
        let window = gtk_window_new(0);
        app.window = window;
        gtk_window_set_title(window, c("achor").as_ptr());
        gtk_window_set_decorated(window, 0);
        gtk_window_set_keep_above(window, 1);
        gtk_window_set_skip_taskbar_hint(window, 1);
        gtk_window_set_skip_pager_hint(window, 1);
        gtk_window_set_accept_focus(window, 0);
        gtk_window_set_focus_on_map(window, 0);
        gtk_window_set_resizable(window, 0);
        gtk_window_stick(window);
        gtk_widget_set_app_paintable(window, 1);
        let screen = gtk_widget_get_screen(window);
        let visual = gdk_screen_get_rgba_visual(screen);
        if !visual.is_null() {
            gtk_widget_set_visual(window, visual);
        }
        let selected = app.config["petId"]
            .as_str()
            .map(str::to_owned)
            .or_else(|| app.pets.first().map(|p| p.id.clone()));
        if let Some(id) = selected
            && let Err(e) = app.load_pet(&id)
        {
            eprintln!("achor: {e}");
        }
        let size = app.size();
        gtk_widget_set_size_request(window, size, size * 104 / 96);
        gtk_window_set_default_size(window, size, size * 104 / 96);
        gtk_window_resize(window, size, size * 104 / 96);
        let sw = gdk_screen_get_width(screen);
        let sh = gdk_screen_get_height(screen);
        let x = (app.config["x"].as_i64().unwrap_or((sw - 140) as i64) as i32)
            .clamp(0, (sw - size).max(0));
        let y = (app.config["y"].as_i64().unwrap_or((sh - 160) as i64) as i32)
            .clamp(0, (sh - size * 104 / 96).max(0));
        gtk_window_move(window, x, y);
        let data = (&mut *app as *mut App).cast();
        gtk_widget_add_events(window, (1 << 8) | (1 << 9) | (1 << 2));
        signal(
            window,
            "motion-notify-event",
            moved as *const (),
            data,
            None,
        );
        signal(
            window,
            "button-release-event",
            released as *const (),
            data,
            None,
        );
        signal(window, "draw", draw as *const (), data, None);
        signal(
            window,
            "button-press-event",
            pressed as *const (),
            data,
            None,
        );
        signal(window, "destroy", quit as *const (), ptr::null_mut(), None);
        gtk_widget_show_all(window);
        g_timeout_add(125, Some(tick), data);
        gtk_main();
        app.save();
        if !app.pixbuf.is_null() {
            g_object_unref(app.pixbuf);
        }
    }
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn codex_atlas_layouts() {
        assert_eq!(atlas_rows(1536, 1872), Some(9));
        assert_eq!(atlas_rows(1536, 2288), Some(11));
        assert_eq!(atlas_rows(768, 936), Some(9));
        assert_eq!(atlas_rows(128, 128), None);
        assert_eq!(atlas_rows(0, 0), None);
        assert_eq!(atlas_rows(16000, 16000), None);
    }
    #[test]
    fn bridge_preserves_active_threads_and_handles_bad_data() {
        let path = std::env::temp_dir().join(format!("achor-bridge-{}.json", std::process::id()));
        fs::write(&path,json!({"active":[{"id":"thr_1","title":"Build"}],"recentThreads":[{"id":"thr_1","status":"idle"},{"id":"thr_2","status":"error","lastAction":"Fixed a failed check"}]}).to_string()).unwrap();
        let snapshot = bridge_snapshot(&path);
        assert_eq!(snapshot["agents"].as_array().unwrap().len(), 2);
        assert_eq!(snapshot["agents"][0]["status"], "running");
        assert_eq!(snapshot["agents"][1]["status"], "error");
        assert_eq!(snapshot["agents"][1]["lastAction"], "Fixed a failed check");
        fs::write(&path, "broken").unwrap();
        assert!(bridge_snapshot(&path)["error"].is_string());
        fs::remove_file(&path).unwrap();
        assert!(bridge_snapshot(&path)["error"].is_string());
    }
}
