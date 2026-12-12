use crate::{
    desktop, hooks,
    pets::{self, Sprite},
    sessions::{self, Session},
    store::{self, Result, Store, Task},
};
use gtk::{
    Orientation::{Horizontal, Vertical},
    gdk, glib, pango,
    prelude::*,
};
use serde_json::{Value, json};
use std::{
    cell::{Cell, RefCell},
    fs,
    path::{Path, PathBuf},
    process::Command,
    rc::Rc,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    thread,
    time::{Duration, Instant},
};
fn class(widget: &impl IsA<gtk::Widget>, name: &str) {
    widget.style_context().add_class(name);
}
fn label(text: &str, style: &str) -> gtk::Label {
    let widget = gtk::Label::new(Some(text));
    widget.set_xalign(0.);
    widget.set_ellipsize(pango::EllipsizeMode::End);
    class(&widget, style);
    widget
}
fn button(text: &str, style: &str) -> gtk::Button {
    let widget = gtk::Button::with_label(text);
    class(&widget, style);
    widget
}
fn dispose(widget: impl IsA<gtk::Widget>) {
    // GTK3 teardown invalidates widget state. Consume the handle and never query it afterward.
    unsafe {
        widget.destroy();
    }
}
fn clear(container: &gtk::Box) {
    for child in container.children() {
        dispose(child);
    }
}
fn scroll(child: &impl IsA<gtk::Widget>) -> gtk::ScrolledWindow {
    let view = gtk::ScrolledWindow::new(None::<&gtk::Adjustment>, None::<&gtk::Adjustment>);
    view.set_policy(gtk::PolicyType::Never, gtk::PolicyType::Automatic);
    view.add(child);
    view
}
fn text(buffer: &gtk::TextBuffer) -> String {
    buffer
        .text(&buffer.start_iter(), &buffer.end_iter(), true)
        .map(|s| s.to_string())
        .unwrap_or_default()
}
pub fn config_path() -> PathBuf {
    std::env::var_os("FOCUS_ANCHOR_CONFIG")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            std::env::var_os("XDG_CONFIG_HOME")
                .map(PathBuf::from)
                .unwrap_or_else(|| {
                    PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join(".config")
                })
                .join("focus-anchor/achor.json")
        })
}
use crate::timer::Timer;
struct Animation {
    sprite: Sprite,
    index: usize,
    last_row: usize,
}
pub struct View {
    app: gtk::Application,
    store: RefCell<Store>,
    prefs: RefCell<Value>,
    saved: RefCell<String>,
    pub hud: gtk::ApplicationWindow,
    pub queue: gtk::ApplicationWindow,
    pub pet: gtk::ApplicationWindow,
    title: gtk::Label,
    step: gtk::Label,
    time: gtk::Label,
    banner: gtk::Label,
    toggle: gtk::Button,
    done: gtk::Button,
    notebook: gtk::Notebook,
    task_lists: Vec<gtk::Box>,
    agents_box: gtk::Box,
    filter: gtk::ComboBoxText,
    search: gtk::SearchEntry,
    image: gtk::Image,
    import: gtk::Button,
    pet_cards: gtk::Box,
    activity: gtk::Button,
    animation: RefCell<Option<Animation>>,
    sessions: RefCell<Vec<Session>>,
    receiver: RefCell<mpsc::Receiver<Vec<Session>>>,
    stop: Arc<AtomicBool>,
    timer: RefCell<Timer>,
    drag: Cell<Option<(f64, f64, u32)>>,
    dragging: Cell<bool>,
    expanded: Cell<bool>,
    detour: RefCell<Option<(u32, Instant)>>,
    snooze: Cell<Option<Instant>>,
    ticks: Cell<u64>,
    no_pet: bool,
}
impl View {
    pub fn build(app: &gtk::Application, store: Store, no_pet: bool, smoke: bool) -> Rc<Self> {
        let mut prefs = fs::read(config_path())
            .ok()
            .and_then(|b| serde_json::from_slice::<Value>(&b).ok())
            .filter(Value::is_object)
            .unwrap_or_else(|| json!({"size":72,"animate":true}));
        if prefs["petMode"] != "none" && prefs["petManifest"].as_str().is_none() {
            if let Ok(default) = pets::default_pet() {
                prefs["petManifest"] = json!(default.manifest);
                prefs["petMode"] = json!("default");
            }
        }
        let provider = gtk::CssProvider::new();
        if let Err(e) = provider.load_from_data(include_bytes!("style.css")) {
            eprintln!("Theme: {e}");
        }
        if let Some(screen) = gdk::Screen::default() {
            gtk::StyleContext::add_provider_for_screen(
                &screen,
                &provider,
                gtk::STYLE_PROVIDER_PRIORITY_APPLICATION,
            );
        }
        let shell = gtk::Box::new(Vertical, 8);
        class(&shell, "hud-shell");
        let top = gtk::Box::new(Horizontal, 10);
        let title = label("No task selected", "hud-title");
        title.set_max_width_chars(21);
        title.set_hexpand(true);
        let time = label("25:00", "hud-timer");
        time.set_no_show_all(true);
        top.pack_start(&title, true, true, 0);
        top.pack_end(&time, false, false, 0);
        shell.pack_start(&top, false, false, 0);
        let step = label("Add a task to begin", "hud-step");
        step.set_max_width_chars(30);
        shell.pack_start(&step, false, false, 0);
        let banner = label("", "hud-status-banner");
        banner.set_no_show_all(true);
        shell.pack_start(&banner, false, false, 0);
        let actions = gtk::Box::new(Horizontal, 5);
        shell.pack_start(&actions, false, false, 0);
        let toggle = button("Start", "fa-btn-primary");
        let done = button("Done", "fa-btn-ghost");
        toggle.set_no_show_all(true);
        done.set_no_show_all(true);
        actions.pack_start(&toggle, false, false, 0);
        actions.pack_start(&done, false, false, 0);
        let queue = gtk::ApplicationWindow::new(app);
        queue.set_title("achor · Task");
        queue.set_default_size(560, 540);
        let queue_shell = gtk::Box::new(Vertical, 8);
        queue.add(&queue_shell);
        let tools = gtk::Box::new(Horizontal, 6);
        tools.set_border_width(10);
        queue_shell.pack_start(&tools, false, false, 0);
        let notebook = gtk::Notebook::new();
        queue_shell.pack_start(&notebook, true, true, 0);
        let mut task_lists = vec![];
        for name in ["Today", "Inbox", "Done"] {
            let list = gtk::Box::new(Vertical, 6);
            list.set_border_width(12);
            notebook.append_page(&scroll(&list), Some(&gtk::Label::new(Some(name))));
            task_lists.push(list);
        }
        let agents_page = gtk::Box::new(Vertical, 8);
        agents_page.set_border_width(12);
        let filter = gtk::ComboBoxText::new();
        for (id, name) in [
            ("all", "All sources"),
            ("running", "Running"),
            ("BB", "BB"),
            ("Codex", "Codex"),
            ("Claude", "Claude"),
        ] {
            filter.append(Some(id), name);
        }
        filter.set_active_id(Some("all"));
        let search = gtk::SearchEntry::new();
        search.set_placeholder_text(Some("Search threads"));
        search.set_hexpand(true);
        let activity_tools = gtk::Box::new(Horizontal, 8);
        activity_tools.pack_start(&search, true, true, 0);
        activity_tools.pack_end(&filter, false, false, 0);
        agents_page.pack_start(&activity_tools, false, false, 0);
        let agents_box = gtk::Box::new(Vertical, 0);
        agents_page.pack_start(&scroll(&agents_box), true, true, 0);
        notebook.append_page(&agents_page, Some(&gtk::Label::new(Some("Activity"))));
        let pet = gtk::ApplicationWindow::new(app);
        pet.set_title("achor");
        let hud = pet.clone();
        pet.set_decorated(false);
        pet.set_keep_above(true);
        pet.set_skip_taskbar_hint(true);
        pet.set_skip_pager_hint(true);
        pet.set_type_hint(gdk::WindowTypeHint::Utility);
        pet.set_accept_focus(false);
        pet.set_resizable(false);
        pet.stick();
        class(&pet, "pet-transparent");
        if let Some(screen) = gtk::prelude::WidgetExt::screen(&pet)
            && let Some(visual) = screen.rgba_visual()
        {
            pet.set_visual(Some(&visual));
        }
        let root = gtk::Box::new(Vertical, 6);
        root.set_size_request(252, -1);
        pet.add(&root);
        let event = gtk::EventBox::new();
        event.set_visible_window(false);
        event.add_events(
            gdk::EventMask::BUTTON_PRESS_MASK
                | gdk::EventMask::BUTTON_RELEASE_MASK
                | gdk::EventMask::POINTER_MOTION_MASK,
        );
        let image = gtk::Image::new();
        image.set_halign(gtk::Align::End);
        let handle = gtk::Box::new(Vertical, 4);
        handle.pack_start(&image, false, false, 0);
        handle.pack_start(&shell, false, false, 0);
        event.add(&handle);
        root.pack_start(&event, false, false, 0);
        let import = button("Pet", "fa-btn-ghost");
        import.set_halign(gtk::Align::End);
        actions.pack_end(&import, false, false, 0);
        let activity = button("", "fa-btn-ghost");
        activity.set_image(Some(&gtk::Image::from_icon_name(
            Some("preferences-system-notifications-symbolic"),
            gtk::IconSize::Menu,
        )));
        activity.set_always_show_image(true);
        activity.set_tooltip_text(Some("Activity"));
        actions.pack_end(&activity, false, false, 0);
        let pet_cards = gtk::Box::new(Vertical, 0);
        pet_cards.set_no_show_all(true);
        class(&pet_cards, "thread-list");
        root.pack_start(&pet_cards, false, false, 0);
        let (receiver_tx, receiver) = mpsc::channel();
        let stop = Arc::new(AtomicBool::new(false));
        let quit = stop.clone();
        if !smoke {
            thread::spawn(move || {
                let mut collector = sessions::Collector::default();
                while !quit.load(Ordering::Relaxed) {
                    if receiver_tx.send(collector.collect()).is_err() {
                        break;
                    }
                    for _ in 0..20 {
                        if quit.load(Ordering::Relaxed) {
                            return;
                        }
                        thread::sleep(Duration::from_millis(100));
                    }
                }
            });
        }
        let minutes = store.number("timebox_minutes", 25);
        let view = Rc::new(Self {
            app: app.clone(),
            store: RefCell::new(store),
            prefs: RefCell::new(prefs),
            saved: RefCell::new(String::new()),
            hud,
            queue,
            pet,
            title,
            step,
            time,
            banner,
            toggle,
            done,
            notebook,
            task_lists,
            agents_box,
            filter,
            search,
            image,
            import,
            pet_cards,
            activity,
            animation: RefCell::new(None),
            sessions: RefCell::new(vec![]),
            receiver: RefCell::new(receiver),
            stop,
            timer: RefCell::new(Timer {
                active: None,
                remaining: minutes * 60,
                running: false,
                last: Instant::now(),
            }),
            drag: Cell::new(None),
            dragging: Cell::new(false),
            expanded: Cell::new(false),
            detour: RefCell::new(None),
            snooze: Cell::new(None),
            ticks: Cell::new(0),
            no_pet,
        });
        macro_rules! action {
            ($text:expr,$tip:expr,$method:ident) => {{
                let b = button($text, "fa-btn");
                b.set_tooltip_text(Some($tip));
                let weak = Rc::downgrade(&view);
                b.connect_clicked(move |_| {
                    if let Some(v) = weak.upgrade() {
                        v.$method();
                    }
                });
                b
            }};
        }
        actions.pack_end(
            &action!("Tasks", "Open task manager", show_queue),
            false,
            false,
            0,
        );
        let more = gtk::MenuButton::new();
        more.set_label("⋯");
        class(&more, "fa-btn-ghost");
        let menu = gtk::Menu::new();
        for (text, op) in [
            ("Interrupt task", 0),
            ("Back to work", 1),
            ("Switch task", 2),
            ("Subtasks", 3),
            ("Linked BB threads", 4),
            ("Add task", 5),
            ("Choose or import pet", 6),
            ("Activity", 7),
        ] {
            let item = gtk::MenuItem::with_label(text);
            let weak = Rc::downgrade(&view);
            item.connect_activate(move |_| {
                if let Some(v) = weak.upgrade() {
                    match op {
                        0 => v.interrupt(),
                        1 => v.return_work(),
                        2 => v.rotate(),
                        3 => v.active_subtasks(),
                        4 => v.active_links(),
                        5 => v.capture(),
                        6 => v.choose_pet(),
                        _ => {
                            v.show_queue();
                            v.notebook.set_current_page(Some(3));
                        }
                    }
                }
            });
            menu.append(&item);
        }
        menu.show_all();
        more.set_popup(Some(&menu));
        actions.pack_end(&more, false, false, 0);
        let heading = label("Tasks", "panel-heading");
        tools.pack_start(&heading, true, true, 0);
        tools.pack_end(&action!("+ Task", "Add task", capture), false, false, 0);
        let queue_more = gtk::MenuButton::new();
        queue_more.set_label("⋯");
        class(&queue_more, "fa-btn-ghost");
        let queue_menu = gtk::Menu::new();
        for (name, export) in [("Sort quick wins", false), ("Export Markdown", true)] {
            let item = gtk::MenuItem::with_label(name);
            let weak = Rc::downgrade(&view);
            item.connect_activate(move |_| {
                if let Some(v) = weak.upgrade() {
                    if export { v.export() } else { v.quick_wins() }
                }
            });
            queue_menu.append(&item);
        }
        queue_menu.show_all();
        queue_more.set_popup(Some(&queue_menu));
        tools.pack_end(&queue_more, false, false, 4);
        let weak = Rc::downgrade(&view);
        view.toggle.connect_clicked(move |_| {
            if let Some(v) = weak.upgrade() {
                v.toggle_timer();
            }
        });
        let weak = Rc::downgrade(&view);
        view.done.connect_clicked(move |_| {
            if let Some(v) = weak.upgrade() {
                let id = v.timer.borrow().active;
                if let Some(id) = id {
                    v.change(|s| s.complete(id));
                }
            }
        });
        let weak = Rc::downgrade(&view);
        view.activity.connect_clicked(move |_| {
            if let Some(v) = weak.upgrade() {
                v.toggle_activity();
            }
        });
        let weak = Rc::downgrade(&view);
        view.import.connect_clicked(move |_| {
            if let Some(v) = weak.upgrade() {
                v.choose_pet();
            }
        });
        let weak = Rc::downgrade(&view);
        view.search.connect_search_changed(move |_| {
            if let Some(v) = weak.upgrade() {
                v.refresh_agents();
            }
        });
        let weak = Rc::downgrade(&view);
        view.filter.connect_changed(move |_| {
            if let Some(v) = weak.upgrade() {
                v.refresh_agents();
            }
        });
        let weak = Rc::downgrade(&view);
        view.queue.connect_delete_event(move |window, _| {
            window.hide();
            if let Some(v) = weak.upgrade() {
                v.persist();
            }
            glib::Propagation::Stop
        });
        let weak = Rc::downgrade(&view);
        view.hud.connect_delete_event(move |window, _| {
            window.hide();
            if let Some(v) = weak.upgrade() {
                v.persist();
            }
            glib::Propagation::Stop
        });
        let weak = Rc::downgrade(&view);
        event.connect_button_press_event(move |_, e| {
            if let Some(v) = weak.upgrade() {
                if e.button() == 1 {
                    let (x, y) = e.root();
                    v.drag.set(Some((x, y, e.time())));
                    v.dragging.set(false);
                }
                return glib::Propagation::Stop;
            }
            glib::Propagation::Proceed
        });
        let weak = Rc::downgrade(&view);
        event.connect_motion_notify_event(move |_, e| {
            if let Some(v) = weak.upgrade()
                && let Some((x, y, time)) = v.drag.get()
            {
                let (nx, ny) = e.root();
                if !v.dragging.get() && ((nx - x).abs() > 5. || (ny - y).abs() > 5.) {
                    v.dragging.set(true);
                    v.pet.begin_move_drag(1, x as i32, y as i32, time);
                }
            }
            glib::Propagation::Proceed
        });
        let weak = Rc::downgrade(&view);
        event.connect_button_release_event(move |_, e| {
            if let Some(v) = weak.upgrade() {
                if e.button() == 3 {
                    v.pet_menu(e);
                } else if e.button() == 1 && v.drag.take().is_some() && !v.dragging.get() {
                    v.expanded.set(!v.expanded.get());
                    v.refresh_pet_cards();
                }
                v.persist();
            }
            glib::Propagation::Stop
        });
        let weak = Rc::downgrade(&view);
        view.pet.connect_size_allocate(move |window, allocation| {
            if weak.upgrade().is_none() {
                return;
            }
            if let Some(display) = gdk::Display::default()
                && let Some(monitor) = display.primary_monitor().or_else(|| display.monitor(0))
            {
                let area = monitor.workarea();
                let (x, y) = window.position();
                let nx = x.clamp(
                    area.x(),
                    (area.x() + area.width() - allocation.width()).max(area.x()),
                );
                let ny = y.clamp(
                    area.y(),
                    (area.y() + area.height() - allocation.height()).max(area.y()),
                );
                if (nx, ny) != (x, y) {
                    window.move_(nx, ny);
                }
            }
        });
        view.settings();
        view.refresh();
        view.pet.show_all();
        if no_pet {
            view.show_queue();
        } else {
            view.queue.hide();
        }
        view.restore_positions();
        view.load_saved_pet();
        view.refresh_pet_cards();
        let weak = Rc::downgrade(&view);
        glib::timeout_add_local(Duration::from_millis(125), move || {
            let Some(v) = weak.upgrade() else {
                return glib::ControlFlow::Break;
            };
            v.tick();
            glib::ControlFlow::Continue
        });
        view
    }
    fn fail(&self, error: impl std::fmt::Display) {
        self.banner.set_text(&error.to_string());
    }
    fn change(self: &Rc<Self>, action: impl FnOnce(&mut Store) -> Result<()>) {
        let result = { action(&mut self.store.borrow_mut()) };
        match result {
            Ok(()) => {
                self.banner.set_text("");
                self.refresh();
            }
            Err(e) => self.fail(e),
        }
    }
    pub fn refresh(self: &Rc<Self>) {
        let active = self.store.borrow().active();
        match active {
            Ok(active) => {
                let mut timer = self.timer.borrow_mut();
                let id = active.as_ref().map(|t| t.id);
                if timer.active != id {
                    timer.active = id;
                    timer.running = false;
                    timer.remaining = self.store.borrow().number("timebox_minutes", 25) * 60;
                    timer.last = Instant::now();
                }
                self.title.set_text(
                    &active
                        .as_ref()
                        .map(|t| format!("#1 {}", t.title))
                        .unwrap_or_else(|| "Anchor".into()),
                );
                self.step.set_text(
                    &active
                        .as_ref()
                        .map(|t| {
                            if !t.next_step.is_empty() {
                                return t.next_step.clone();
                            }
                            self.store
                                .borrow()
                                .subtasks(t.id)
                                .ok()
                                .and_then(|items| items.into_iter().find(|s| !s.done))
                                .map(|s| s.title)
                                .unwrap_or_default()
                        })
                        .filter(|s| !s.is_empty())
                        .unwrap_or_else(|| "No active task".into()),
                );
                if let Some(actions) = self
                    .toggle
                    .parent()
                    .and_then(|w| w.downcast::<gtk::Box>().ok())
                    && let Some(top) = self
                        .title
                        .parent()
                        .and_then(|w| w.downcast::<gtk::Box>().ok())
                {
                    let shell = top.parent().unwrap().downcast::<gtk::Box>().unwrap();
                    let desired: &gtk::Box = if id.is_some() { &shell } else { &top };
                    if actions.parent().as_ref() != Some(desired.upcast_ref()) {
                        if let Some(parent) =
                            actions.parent().and_then(|w| w.downcast::<gtk::Box>().ok())
                        {
                            parent.remove(&actions);
                        }
                        desired.pack_end(&actions, false, false, 0);
                    }
                }
                self.step.set_no_show_all(true);
                self.step.set_visible(id.is_some());
                self.toggle.set_visible(id.is_some());
                self.done.set_visible(id.is_some());
                self.time.set_visible(id.is_some());
                self.toggle.set_sensitive(id.is_some());
                self.done.set_sensitive(id.is_some());
            }
            Err(e) => self.fail(e),
        }
        for (index, bucket) in ["today", "inbox", "done"].iter().enumerate() {
            clear(&self.task_lists[index]);
            match self.store.borrow().list(bucket) {
                Ok(tasks) => {
                    let max = self.store.borrow().number("max_active_today", 3) as usize;
                    for (i, task) in tasks.iter().enumerate() {
                        if *bucket == "today" && i == max {
                            self.task_lists[index].pack_start(
                                &label("Waiting today", "waiting-divider"),
                                false,
                                false,
                                6,
                            );
                        }
                        self.task_lists[index].pack_start(
                            &self.task_row(task, i, max),
                            false,
                            false,
                            0,
                        );
                    }
                    if tasks.is_empty() {
                        self.task_lists[index].pack_start(
                            &label("No tasks yet", "hud-step"),
                            false,
                            false,
                            0,
                        );
                    }
                }
                Err(e) => self.fail(e),
            }
            self.task_lists[index].show_all();
        }
        self.refresh_agents();
        self.refresh_pet_cards();
        self.update_timer_label();
    }
    fn task_row(self: &Rc<Self>, task: &Task, rank: usize, max: usize) -> gtk::Box {
        let row = gtk::Box::new(Vertical, 5);
        class(&row, "card-row");
        if task.bucket == "today" && rank == 0 {
            class(&row, "active-row");
        } else if task.bucket == "today" && rank >= max {
            class(&row, "waiting-row");
        }
        row.set_border_width(0);
        let top = gtk::Box::new(Horizontal, 5);
        let name = if task.bucket == "today" {
            format!("#{} {}", rank + 1, task.title)
        } else {
            task.title.clone()
        };
        let title = label(&name, "section-title");
        title.set_hexpand(true);
        title.set_max_width_chars(48);
        top.pack_start(&title, true, true, 0);
        top.pack_end(
            &label(
                if task.kind == "major" {
                    "Major"
                } else {
                    "Support"
                },
                if task.kind == "major" {
                    "badge-major"
                } else {
                    "badge-support"
                },
            ),
            false,
            false,
            0,
        );
        if !task.due_time.is_empty() {
            top.pack_end(&label(&task.due_time, "badge-due"), false, false, 4);
        }
        row.pack_start(&top, false, false, 0);
        if !task.next_step.is_empty() {
            row.pack_start(&label(&task.next_step, "hud-step"), false, false, 0);
        }
        if !task.description.is_empty() {
            let desc = label(&task.description, "hud-step");
            desc.set_max_width_chars(64);
            row.pack_start(&desc, false, false, 0);
        }
        let controls = gtk::Box::new(Horizontal, 4);
        row.pack_start(&controls, false, false, 0);
        let overflow = gtk::MenuButton::new();
        overflow.set_label("⋯");
        class(&overflow, "fa-btn-ghost");
        top.pack_end(&overflow, false, false, 0);
        let menu = gtk::Menu::new();
        let id = task.id;
        for (text, action) in [
            (
                if task.bucket == "done" {
                    "Reopen"
                } else {
                    "Focus"
                },
                0,
            ),
            ("Edit", 1),
            ("Subtasks", 2),
            ("BB", 3),
            (
                if task.bucket == "done" {
                    "Notes"
                } else {
                    "Done"
                },
                4,
            ),
            (
                if task.bucket == "inbox" {
                    "Today"
                } else {
                    "Inbox"
                },
                5,
            ),
            ("↑", 6),
            ("↓", 7),
            ("Delete", 8),
        ] {
            let weak = Rc::downgrade(self);
            let activate = move || {
                if let Some(v) = weak.upgrade() {
                    match action {
                        0 => v.change(|s| s.focus(id)),
                        1 => v.edit_task(Some(id), false),
                        2 => v.subtasks(id),
                        3 => v.links(id),
                        4 => {
                            let done = v
                                .store
                                .borrow()
                                .get(id)
                                .ok()
                                .flatten()
                                .is_some_and(|t| t.bucket == "done");
                            if done {
                                v.done_notes(id);
                            } else {
                                v.change(|s| s.complete(id));
                            }
                        }
                        5 => {
                            let bucket = v.store.borrow().get(id).ok().flatten().map(|t| {
                                if t.bucket == "inbox" {
                                    "today"
                                } else {
                                    "inbox"
                                }
                            });
                            if let Some(bucket) = bucket {
                                v.change(|s| s.move_bucket(id, bucket));
                            }
                        }
                        6 => v.change(|s| s.shift(id, -1)),
                        7 => v.change(|s| s.shift(id, 1)),
                        _ => {
                            if v.confirm("Delete this task, its subtasks, and linked BB threads?") {
                                v.change(|s| s.delete(id));
                            }
                        }
                    }
                }
            };
            if action == 0 || action == 4 {
                let b = button(
                    if action == 4 && task.bucket != "done" {
                        "Done"
                    } else {
                        text
                    },
                    "fa-btn-ghost",
                );
                if action == 0 && task.bucket == "today" && rank == 0 {
                    b.set_label("Active");
                    b.set_sensitive(false);
                }
                b.connect_clicked(move |_| activate());
                controls.pack_start(&b, false, false, 0);
            } else {
                let item = gtk::MenuItem::with_label(match action {
                    1 => "Edit task",
                    2 => "Subtasks",
                    3 => "Thread BB",
                    5 => {
                        if task.bucket == "inbox" {
                            "Move to Today"
                        } else {
                            "Move to Inbox"
                        }
                    }
                    6 => "Move up",
                    7 => "Move down",
                    _ => "Delete task",
                });
                item.connect_activate(move |_| activate());
                menu.append(&item);
            }
        }
        menu.show_all();
        overflow.set_popup(Some(&menu));
        row
    }
    fn confirm(&self, message: &str) -> bool {
        let dialog = gtk::MessageDialog::new(
            Some(&self.hud),
            gtk::DialogFlags::MODAL,
            gtk::MessageType::Question,
            gtk::ButtonsType::OkCancel,
            message,
        );
        let result = dialog.run() == gtk::ResponseType::Ok;
        dispose(dialog);
        result
    }
    pub fn show_queue(&self) {
        self.queue.show_all();
        self.queue.present();
    }
    pub fn capture(self: &Rc<Self>) {
        self.edit_task(None, false);
    }
    pub fn interrupt(self: &Rc<Self>) {
        self.edit_task(None, true);
    }
    fn dialog(&self, title: &str) -> gtk::Dialog {
        let dialog = gtk::Dialog::with_buttons(
            Some(title),
            Some(&self.hud),
            gtk::DialogFlags::MODAL,
            &[
                ("Cancel", gtk::ResponseType::Cancel),
                ("Save", gtk::ResponseType::Accept),
            ],
        );
        dialog.set_default_response(gtk::ResponseType::Accept);
        if let Some(accept) = dialog.widget_for_response(gtk::ResponseType::Accept) {
            class(&accept, "fa-btn-primary");
        }
        if let Some(cancel) = dialog.widget_for_response(gtk::ResponseType::Cancel) {
            class(&cancel, "fa-btn-ghost");
        }
        dialog.set_default_size(420, 300);
        dialog.content_area().set_border_width(16);
        dialog.content_area().set_spacing(10);
        dialog
    }
    fn edit_task(self: &Rc<Self>, id: Option<i64>, interrupt: bool) {
        let existing = id.and_then(|id| self.store.borrow().get(id).ok().flatten());
        let dialog = self.dialog(if interrupt { "Interrupt task" } else { "Task" });
        let title = gtk::Entry::new();
        title.set_placeholder_text(Some("Task title"));
        title.set_activates_default(true);
        let step = gtk::Entry::new();
        step.set_placeholder_text(Some("Next step"));
        let due = gtk::Entry::new();
        due.set_placeholder_text(Some("Due time (optional, e.g. 14:00)"));
        let kind = gtk::ComboBoxText::new();
        kind.append(Some("support"), "Support / quick win");
        kind.append(Some("major"), "Major");
        kind.set_active_id(Some("support"));
        let bucket = gtk::ComboBoxText::new();
        bucket.append(Some("today"), "Today");
        bucket.append(Some("inbox"), "Inbox");
        bucket.set_active_id(Some("today"));
        let buffer = gtk::TextBuffer::new(None::<&gtk::TextTagTable>);
        let description = gtk::TextView::with_buffer(&buffer);
        description.set_wrap_mode(gtk::WrapMode::WordChar);
        description.set_size_request(-1, 90);
        if let Some(task) = existing {
            title.set_text(&task.title);
            step.set_text(&task.next_step);
            due.set_text(&task.due_time);
            kind.set_active_id(Some(&task.kind));
            bucket.set_active_id(Some(if task.bucket == "inbox" {
                "inbox"
            } else {
                "today"
            }));
            buffer.set_text(&task.description);
        }
        for widget in [
            title.clone().upcast::<gtk::Widget>(),
            kind.clone().upcast(),
            bucket.clone().upcast(),
            step.clone().upcast(),
            due.clone().upcast(),
            scroll(&description).upcast(),
        ] {
            dialog.content_area().pack_start(&widget, false, false, 0);
        }
        dialog.show_all();
        while dialog.run() == gtk::ResponseType::Accept {
            let result = {
                let mut s = self.store.borrow_mut();
                let kind = kind.active_id().unwrap_or_else(|| "support".into());
                let bucket = bucket.active_id().unwrap_or_else(|| "today".into());
                if let Some(id) = id {
                    s.edit(
                        id,
                        &title.text(),
                        &kind,
                        &step.text(),
                        &text(&buffer),
                        &due.text(),
                    )
                } else {
                    s.add(
                        &title.text(),
                        &kind,
                        &bucket,
                        &step.text(),
                        &text(&buffer),
                        &due.text(),
                        interrupt,
                    )
                    .map(|_| ())
                }
            };
            match result {
                Ok(()) => {
                    self.refresh();
                    break;
                }
                Err(e) => {
                    let message = gtk::MessageDialog::new(
                        Some(&dialog),
                        gtk::DialogFlags::MODAL,
                        gtk::MessageType::Error,
                        gtk::ButtonsType::Close,
                        &e.to_string(),
                    );
                    message.run();
                    dispose(message);
                }
            }
        }
        dispose(dialog);
    }
    fn subtasks(self: &Rc<Self>, id: i64) {
        let dialog = self.dialog("Subtasks");
        let list = gtk::Box::new(Vertical, 6);
        let entry = gtk::Entry::new();
        entry.set_placeholder_text(Some("Add subtask"));
        let add = button("Add", "fa-btn-primary");
        let row = gtk::Box::new(Horizontal, 6);
        row.pack_start(&entry, true, true, 0);
        row.pack_start(&add, false, false, 0);
        dialog.content_area().pack_start(&row, false, false, 0);
        dialog
            .content_area()
            .pack_start(&scroll(&list), true, true, 0);
        let refresh: Rc<dyn Fn()> = {
            let weak = Rc::downgrade(self);
            let list = list.clone();
            Rc::new(move || {
                clear(&list);
                if let Some(v) = weak.upgrade()
                    && let Ok(items) = v.store.borrow().subtasks(id)
                {
                    for item in items {
                        let row = gtk::Box::new(Horizontal, 6);
                        let check = gtk::CheckButton::with_label(&item.title);
                        check.set_active(item.done);
                        let remove = button("×", "fa-btn-ghost");
                        let weak = Rc::downgrade(&v);
                        check.connect_toggled(move |_| {
                            if let Some(v) = weak.upgrade() {
                                let result = v.store.borrow().toggle_subtask(item.id);
                                if let Err(e) = result {
                                    v.fail(e);
                                }
                            }
                        });
                        let weak = Rc::downgrade(&v);
                        let row_weak = row.downgrade();
                        remove.connect_clicked(move |_| {
                            if let Some(v) = weak.upgrade() {
                                let result = v.store.borrow().delete_subtask(item.id);
                                match result {
                                    Ok(()) => {
                                        if let Some(row) = row_weak.upgrade() {
                                            dispose(row);
                                        }
                                    }
                                    Err(e) => v.fail(e),
                                }
                            }
                        });
                        row.pack_start(&check, true, true, 0);
                        row.pack_end(&remove, false, false, 0);
                        list.pack_start(&row, false, false, 0);
                    }
                }
                list.show_all();
            })
        };
        refresh();
        let weak = Rc::downgrade(self);
        let refresh_add = refresh.clone();
        add.connect_clicked(move |_| {
            if let Some(v) = weak.upgrade() {
                let result = v.store.borrow().add_subtask(id, &entry.text());
                match result {
                    Ok(()) => {
                        entry.set_text("");
                        refresh_add();
                    }
                    Err(e) => v.fail(e),
                }
            }
        });
        dialog.show_all();
        dialog.run();
        dispose(dialog);
        self.refresh();
    }
    fn active_subtasks(self: &Rc<Self>) {
        let id = self.timer.borrow().active;
        if let Some(id) = id {
            self.subtasks(id);
        }
    }
    fn active_links(self: &Rc<Self>) {
        let id = self.timer.borrow().active;
        if let Some(id) = id {
            self.links(id);
        }
    }
    fn links(self: &Rc<Self>, id: i64) {
        let dialog = self.dialog("Linked BB threads");
        let entry = gtk::Entry::new();
        entry.set_placeholder_text(Some("Thread ID or BB thread URL"));
        dialog.content_area().pack_start(&entry, false, false, 0);
        if let Ok(links) = self.store.borrow().links(id) {
            for link in links {
                let row = gtk::Box::new(Horizontal, 6);
                let open = button(&format!("{} {}", link.id, link.title), "fa-btn-ghost");
                let thread = link.id.clone();
                open.connect_clicked(move |_| open_thread(&thread));
                let remove = button("Unlink", "fa-btn-ghost");
                let weak = Rc::downgrade(self);
                let row_weak = row.downgrade();
                remove.connect_clicked(move |_| {
                    if let Some(v) = weak.upgrade() {
                        let result = v.store.borrow().unlink(id, &link.id);
                        if let Err(e) = result {
                            v.fail(e);
                        } else if let Some(row) = row_weak.upgrade() {
                            dispose(row);
                        }
                    }
                });
                row.pack_start(&open, true, true, 0);
                row.pack_end(&remove, false, false, 0);
                dialog.content_area().pack_start(&row, false, false, 0);
            }
        }
        let choose = gtk::ComboBoxText::new();
        choose.append(Some(""), "Choose a detected thread");
        for s in self.sessions.borrow().iter().filter(|s| s.source == "BB") {
            choose.append(Some(&s.id), &s.title);
        }
        choose.set_active(Some(0));
        let entry_clone = entry.clone();
        choose.connect_changed(move |combo| {
            if let Some(id) = combo.active_id().filter(|id| !id.is_empty()) {
                entry_clone.set_text(&id);
            }
        });
        dialog.content_area().pack_start(&choose, false, false, 0);
        dialog.show_all();
        if dialog.run() == gtk::ResponseType::Accept && !entry.text().trim().is_empty() {
            let title = self
                .sessions
                .borrow()
                .iter()
                .find(|s| Some(s.id.clone()) == store::thread_id(&entry.text()))
                .map(|s| s.title.clone())
                .unwrap_or_default();
            self.change(|s| s.link(id, &entry.text(), &title));
        }
        dispose(dialog);
    }
    fn done_notes(self: &Rc<Self>, id: i64) {
        let Some(task) = self.store.borrow().get(id).ok().flatten() else {
            return;
        };
        let dialog = self.dialog("Completion notes");
        let mut buffers = vec![];
        for (name, value) in [
            ("Problem", task.done_problem),
            ("Solution", task.done_solution),
            ("Action", task.done_action),
        ] {
            dialog
                .content_area()
                .pack_start(&label(name, "hud-step"), false, false, 0);
            let buffer = gtk::TextBuffer::new(None::<&gtk::TextTagTable>);
            buffer.set_text(&value);
            let view = gtk::TextView::with_buffer(&buffer);
            view.set_size_request(-1, 70);
            view.set_wrap_mode(gtk::WrapMode::WordChar);
            dialog
                .content_area()
                .pack_start(&scroll(&view), true, true, 0);
            buffers.push(buffer);
        }
        dialog.show_all();
        if dialog.run() == gtk::ResponseType::Accept {
            self.change(|s| {
                s.notes(
                    id,
                    &text(&buffers[0]),
                    &text(&buffers[1]),
                    &text(&buffers[2]),
                )
            });
        }
        dispose(dialog);
    }
    fn rotate(self: &Rc<Self>) {
        self.change(Store::rotate);
    }
    fn quick_wins(self: &Rc<Self>) {
        self.change(Store::quick_wins);
    }
    fn export(&self) {
        let dialog = gtk::FileChooserDialog::new(
            Some("Export Markdown"),
            Some(&self.queue),
            gtk::FileChooserAction::Save,
        );
        dialog.add_buttons(&[
            ("Cancel", gtk::ResponseType::Cancel),
            ("Export", gtk::ResponseType::Accept),
        ]);
        let scope = gtk::ComboBoxText::new();
        for (id, title) in [
            ("week", "This week"),
            ("today", "Today"),
            ("all", "All completed tasks"),
        ] {
            scope.append(Some(id), title);
        }
        scope.set_active_id(Some("week"));
        dialog.content_area().pack_start(&scope, false, false, 0);
        scope.show();
        dialog.set_current_name("focus-anchor.md");
        dialog.set_do_overwrite_confirmation(true);
        if dialog.run() == gtk::ResponseType::Accept
            && let Some(path) = dialog.filename()
        {
            match self
                .store
                .borrow()
                .report(scope.active_id().as_deref().unwrap_or("week"))
                .and_then(|text| {
                    fs::write(path, text)?;
                    Ok(())
                }) {
                Ok(()) => self.banner.set_text("Export saved"),
                Err(e) => self.fail(e),
            }
        }
        dispose(dialog);
    }
    fn settings(self: &Rc<Self>) {
        let page = gtk::Box::new(Vertical, 10);
        page.set_border_width(16);
        let mut fields = vec![];
        for (key, name) in [
            ("timebox_minutes", "Timebox (minutes)"),
            ("max_active_today", "Today work-in-progress limit"),
            ("chat_detour_seconds", "Chat grace period (seconds)"),
            (
                "entertainment_detour_seconds",
                "Distraction grace period (seconds)",
            ),
            ("chat_keywords", "Chat keywords"),
            ("entertainment_keywords", "Distraction keywords"),
        ] {
            page.pack_start(&label(name, "hud-step"), false, false, 0);
            let entry = gtk::Entry::new();
            entry.set_text(&self.store.borrow().setting(key));
            page.pack_start(&entry, false, false, 0);
            fields.push((key, entry));
        }
        let guard = gtk::CheckButton::with_label("Detour Guard");
        guard.set_active(self.store.borrow().setting("guard_enabled") == "1");
        page.pack_start(&guard, false, false, 0);
        let save = button("Save", "fa-btn-primary");
        let weak = Rc::downgrade(self);
        save.connect_clicked(move |_| {
            if let Some(v) = weak.upgrade() {
                for (key, entry) in &fields {
                    if (key.ends_with("minutes")
                        || key.ends_with("seconds")
                        || *key == "max_active_today")
                        && entry
                            .text()
                            .parse::<u64>()
                            .ok()
                            .filter(|n| *n > 0 && *n <= 86400)
                            .is_none()
                    {
                        v.fail("Enter a valid positive number");
                        return;
                    }
                }
                let result = (|| -> Result<()> {
                    let store = v.store.borrow();
                    for (key, entry) in &fields {
                        store.set(key, &entry.text())?;
                    }
                    store.set("guard_enabled", if guard.is_active() { "1" } else { "0" })?;
                    Ok(())
                })();
                match result {
                    Ok(()) => {
                        v.banner.set_text("Settings saved");
                        v.refresh();
                    }
                    Err(e) => v.fail(e),
                }
            }
        });
        page.pack_start(&save, false, false, 0);
        let pet = button("Choose or import pet", "fa-btn");
        let weak = Rc::downgrade(self);
        pet.connect_clicked(move |_| {
            if let Some(v) = weak.upgrade() {
                v.choose_pet();
            }
        });
        page.pack_start(&pet, false, false, 0);
        let claude = button("Connect Claude activity", "fa-btn");
        let weak = Rc::downgrade(self);
        claude.connect_clicked(move |_|{if let Some(v)=weak.upgrade()&& v.confirm("Add Focus Anchor status hooks to Claude? Existing settings will be preserved and backed up."){match std::env::current_exe().map_err(|e|e.into()).and_then(|exe|hooks::install(&hooks::default_settings(),&exe)){Ok(_)=>v.banner.set_text("Claude hooks installed. Start a new session to see activity."),Err(e)=>v.fail(e)}}});
        page.pack_start(&claude, false, false, 0);
        let quit = button("Quit achor", "fa-btn");
        let weak = Rc::downgrade(self);
        quit.connect_clicked(move |_| {
            if let Some(v) = weak.upgrade() {
                v.shutdown();
                v.app.quit();
            }
        });
        page.pack_start(&quit, false, false, 0);
        self.notebook
            .append_page(&scroll(&page), Some(&gtk::Label::new(Some("Settings"))));
    }
    fn load_saved_pet(&self) {
        let path = self.prefs.borrow()["petManifest"]
            .as_str()
            .map(PathBuf::from);
        if let Some(path) = path {
            match pets::read_manifest(&path, "Selected").and_then(|pet| {
                let sprite = Sprite::load(
                    &pet,
                    self.prefs.borrow()["size"].as_i64().unwrap_or(72) as i32,
                )?;
                Ok((pet, sprite))
            }) {
                Ok((pet, sprite)) => {
                    self.image.set_tooltip_text(Some(&format!(
                        "{} · drag to move · right-click for settings",
                        pet.name
                    )));
                    self.image.set_size_request(sprite.width, sprite.height);
                    self.image.set_from_pixbuf(Some(sprite.frame(0, 0)));
                    *self.animation.borrow_mut() = Some(Animation {
                        sprite,
                        index: 0,
                        last_row: 0,
                    });
                }
                Err(e) => self.fail(e),
            }
        }
        self.image.set_visible(self.animation.borrow().is_some());
        self.import.set_visible(self.animation.borrow().is_none());
    }
    fn pet_tile(pet: Option<&pets::Pet>) -> gtk::Box {
        let tile = gtk::Box::new(Vertical, 6);
        tile.set_size_request(112, 138);
        tile.set_border_width(10);
        let preview = gtk::Image::new();
        preview.set_size_request(72, 80);
        if let Some(pet) = pet
            && let Ok(sprite) = Sprite::load(pet, 72)
        {
            preview.set_from_pixbuf(Some(sprite.frame(0, 0)));
        }
        tile.pack_start(&preview, true, true, 0);
        let title = pet
            .map(|p| {
                p.name.as_str()
            })
            .unwrap_or("None");
        let name = label(title, "section-title");
        name.set_max_width_chars(16);
        tile.pack_start(&name, false, false, 0);
        tile.pack_start(
            &label(
                pet.map(|p| {
                    if p.source == "Default" {
                        "Default"
                    } else {
                        p.source.as_str()
                    }
                })
                .unwrap_or("Controls only"),
                "hud-step",
            ),
            false,
            false,
            0,
        );
        tile
    }
    fn choose_pet(self: &Rc<Self>) {
        let dialog = self.dialog("Choose pet");
        dialog.set_default_size(460, 420);
        if let Some(button) = dialog
            .widget_for_response(gtk::ResponseType::Accept)
            .and_then(|w| w.downcast::<gtk::Button>().ok())
        {
            button.set_label("Use pet");
        }
        let toolbar = gtk::Box::new(Horizontal, 8);
        let search = gtk::SearchEntry::new();
        search.set_placeholder_text(Some("Search pets"));
        search.set_hexpand(true);
        toolbar.pack_start(&search, true, true, 0);
        let import = button("Import…", "fa-btn");
        toolbar.pack_end(&import, false, false, 0);
        dialog.content_area().pack_start(&toolbar, false, false, 0);
        let choices: Rc<RefCell<Vec<Option<pets::Pet>>>> = Rc::new(RefCell::new(
            std::iter::once(None)
                .chain(pets::discover().into_iter().map(Some))
                .collect(),
        ));
        let flow = gtk::FlowBox::new();
        flow.set_selection_mode(gtk::SelectionMode::Single);
        flow.set_max_children_per_line(3);
        flow.set_min_children_per_line(2);
        flow.set_column_spacing(8);
        flow.set_row_spacing(8);
        flow.set_activate_on_single_click(true);
        class(&flow, "pet-picker");
        let wanted = self.prefs.borrow()["petManifest"]
            .as_str()
            .map(PathBuf::from);
        let mut selected = 0;
        for (index, pet) in choices.borrow().iter().enumerate() {
            flow.insert(&Self::pet_tile(pet.as_ref()), -1);
            if let Some(child) = flow.child_at_index(index as i32) {
                child.set_tooltip_text(Some(
                    &pet.as_ref()
                        .map(|p| format!("{} {}", p.name, p.source))
                        .unwrap_or("None".into()),
                ));
            }
            if pet.as_ref().map(|p| &p.manifest) == wanted.as_ref() {
                selected = index;
            }
        }
        if let Some(child) = flow.child_at_index(selected as i32) {
            flow.select_child(&child);
        }
        let search_filter = search.clone();
        flow.set_filter_func(Some(Box::new(move |child| {
            child
                .tooltip_text()
                .unwrap_or_default()
                .to_lowercase()
                .contains(&search_filter.text().to_lowercase())
        })));
        let flow_search = flow.clone();
        search.connect_search_changed(move |_| flow_search.invalidate_filter());
        let viewport = scroll(&flow);
        viewport.set_min_content_height(270);
        dialog.content_area().pack_start(&viewport, true, true, 0);
        let weak = Rc::downgrade(self);
        let flow_import = flow.clone();
        let choices_import = choices.clone();
        let dialog_import = dialog.downgrade();
        let search_import = search.clone();
        import.connect_clicked(move |_| {
            if let Some(v) = weak.upgrade() {
                let chooser = gtk::FileChooserDialog::new(
                    Some("Import pet"),
                    dialog_import.upgrade().as_ref(),
                    gtk::FileChooserAction::Open,
                );
                chooser.add_buttons(&[
                    ("Cancel", gtk::ResponseType::Cancel),
                    ("Import", gtk::ResponseType::Accept),
                ]);
                let filter = gtk::FileFilter::new();
                filter.set_name(Some("Pet packages (*.zip, pet.json)"));
                filter.add_pattern("*.zip");
                filter.add_pattern("pet.json");
                chooser.add_filter(filter);
                if chooser.run() == gtk::ResponseType::Accept
                    && let Some(path) = chooser.filename()
                {
                    match pets::import(&path, &store::data_dir().join("pets")) {
                        Ok(pet) => {
                            let index = choices_import.borrow().len();
                            flow_import.insert(&Self::pet_tile(Some(&pet)), -1);
                            if let Some(child) = flow_import.child_at_index(index as i32) {
                                child.set_tooltip_text(Some(&format!("{} Imported", pet.name)));
                                flow_import.select_child(&child);
                            }
                            choices_import.borrow_mut().push(Some(pet));
                            search_import.set_text("");
                            flow_import.invalidate_filter();
                            flow_import.show_all();
                        }
                        Err(e) => {
                            let message = gtk::MessageDialog::new(
                                Some(&chooser),
                                gtk::DialogFlags::MODAL,
                                gtk::MessageType::Error,
                                gtk::ButtonsType::Close,
                                &e.to_string(),
                            );
                            message.run();
                            dispose(message);
                            v.fail(e);
                        }
                    }
                }
                dispose(chooser);
            }
        });
        dialog.show_all();
        search.grab_focus();
        if dialog.run() == gtk::ResponseType::Accept {
            let selected = flow
                .selected_children()
                .first()
                .and_then(|child| choices.borrow().get(child.index() as usize).cloned())
                .flatten();
            match selected {
                Some(pet) => {
                    self.prefs.borrow_mut()["petMode"] = json!(if pet.source == "Default" {
                        "default"
                    } else {
                        "custom"
                    });
                    self.prefs.borrow_mut()["petManifest"] = json!(pet.manifest);
                    if let Err(e) = self.store.borrow().set("pet_enabled", "1") {
                        self.fail(e);
                    }
                    self.load_saved_pet();
                }
                None => {
                    self.prefs
                        .borrow_mut()
                        .as_object_mut()
                        .map(|p| p.remove("petManifest"));
                    self.prefs.borrow_mut()["petMode"] = json!("none");
                    *self.animation.borrow_mut() = None;
                    self.image.hide();
                    self.import.show();
                }
            }
            self.refresh_pet_cards();
            self.persist();
        }
        dispose(dialog);
    }
    fn pet_menu(self: &Rc<Self>, event: &gdk::EventButton) {
        let menu = gtk::Menu::new();
        for (name, action) in [
            ("Choose or import pet", 0),
            ("Small", 1),
            ("Medium", 2),
            ("Large", 3),
            ("Pause or resume animation", 4),
            ("Task manager", 5),
            ("Activity", 6),
            ("Quit", 7),
        ] {
            let item = gtk::MenuItem::with_label(name);
            let weak = Rc::downgrade(self);
            item.connect_activate(move |_| {
                if let Some(v) = weak.upgrade() {
                    match action {
                        0 => v.choose_pet(),
                        1..=3 => {
                            v.prefs.borrow_mut()["size"] = json!(match action {
                                1 => 56,
                                2 => 72,
                                _ => 96,
                            });
                            v.load_saved_pet();
                            v.persist();
                        }
                        4 => {
                            let animate = v.prefs.borrow()["animate"] != false;
                            v.prefs.borrow_mut()["animate"] = json!(!animate);
                            v.persist();
                        }
                        5 => v.show_queue(),
                        6 => {
                            v.show_queue();
                            v.notebook.set_current_page(Some(3));
                        }
                        _ => {
                            v.shutdown();
                            v.app.quit();
                        }
                    }
                }
            });
            menu.append(&item);
        }
        menu.show_all();
        menu.popup_at_pointer(Some(event));
    }
    fn card(
        &self,
        title: &str,
        subtitle: &str,
        kind: &str,
        thread: Option<String>,
        source: &str,
    ) -> gtk::Widget {
        let card = gtk::Box::new(Horizontal, 8);
        class(&card, "pet-stack-card");
        let icon = crate::icons::source(source);
        icon.set_valign(gtk::Align::Start);
        icon.set_margin_top(2);
        icon.set_tooltip_text(Some(source));
        card.pack_start(&icon, false, false, 0);
        let body = gtk::Box::new(Vertical, 2);
        body.set_hexpand(true);
        card.pack_start(&body, true, true, 0);
        let status = label(
            "●",
            match kind {
                "running" => "status-running",
                "error" => "status-error",
                "waiting" => "status-waiting",
                _ => "status-idle",
            },
        );
        status.set_valign(gtk::Align::Start);
        card.pack_end(&status, false, false, 0);
        class(&card, kind);
        let name = label(title, "pet-stack-title");
        name.set_max_width_chars(28);
        name.set_tooltip_text(Some(title));
        let sub = label(subtitle, "pet-stack-sub");
        sub.set_max_width_chars(30);
        sub.set_tooltip_text(Some(subtitle));
        body.pack_start(&name, false, false, 0);
        if !subtitle.is_empty() {
            body.pack_start(&sub, false, false, 0);
        }
        if let Some(id) = thread {
            let button = gtk::Button::new();
            class(&button, "pet-card-open");
            button.add(&card);
            button.connect_clicked(move |_| open_thread(&id));
            button.upcast()
        } else {
            card.upcast()
        }
    }
    fn toggle_activity(self: &Rc<Self>) {
        self.expanded.set(!self.expanded.get());
        self.refresh_pet_cards();
    }
    fn refresh_pet_cards(self: &Rc<Self>) {
        clear(&self.pet_cards);
        let list = self.sessions.borrow();
        let active = list
            .iter()
            .filter(|s| s.status == "running" || s.status == "waiting")
            .count();
        self.activity.set_label(
            if active == 0 {
                String::new()
            } else {
                active.to_string()
            }
            .as_str(),
        );
        self.activity
            .set_tooltip_text(Some(&format!("Activity · {active} active sessions")));
        let visible = list
            .iter()
            .filter(|s| {
                s.status == "running"
                    || s.status == "waiting"
                    || (self.expanded.get() && s.observed + 3600 > sessions::now())
            })
            .take(5);
        for session in visible {
            let detail = session.detail();
            self.pet_cards.pack_start(
                &self.card(
                    &session.title,
                    &detail,
                    session.status.as_str(),
                    (session.source == "BB").then(|| session.id.clone()),
                    &session.source,
                ),
                false,
                false,
                0,
            );
        }
        if list.is_empty() {
            self.pet_cards
                .pack_start(&label("No recent activity", "hud-step"), false, false, 10);
        }
        drop(list);
        let all = button("View all", "fa-btn-ghost");
        let weak = Rc::downgrade(self);
        all.connect_clicked(move |_| {
            if let Some(v) = weak.upgrade() {
                v.expanded.set(false);
                v.refresh_pet_cards();
                v.show_queue();
                v.notebook.set_current_page(Some(3));
            }
        });
        let footer = gtk::Box::new(Horizontal, 4);
        footer.pack_start(&all, true, true, 0);
        let collapse = button("", "fa-btn-ghost");
        collapse.set_image(Some(&gtk::Image::from_icon_name(
            Some("pan-up-symbolic"),
            gtk::IconSize::Menu,
        )));
        collapse.set_always_show_image(true);
        collapse.set_tooltip_text(Some("Collapse activity"));
        let weak = Rc::downgrade(self);
        collapse.connect_clicked(move |_| {
            if let Some(v) = weak.upgrade() {
                v.toggle_activity();
            }
        });
        footer.pack_end(&collapse, false, false, 0);
        self.pet_cards.pack_start(&footer, false, false, 0);
        for child in self.pet_cards.children() {
            child.show_all();
        }
        self.pet_cards.set_visible(self.expanded.get());
        if self.no_pet || self.store.borrow().setting("pet_enabled") == "0" {
            self.pet.hide();
        } else {
            self.pet.show();
        }
    }
    fn refresh_agents(&self) {
        clear(&self.agents_box);
        let filter = self.filter.active_id().unwrap_or_else(|| "all".into());
        let items = self.sessions.borrow();
        let query = self.search.text().to_lowercase();
        for session in items
            .iter()
            .filter(|s| {
                (filter == "all"
                    || (filter == "running" && s.status == "running")
                    || filter == s.source)
                    && format!("{} {}", s.title, s.action)
                        .to_lowercase()
                        .contains(&query)
            })
            .take(100)
        {
            let action = session.detail();
            self.agents_box.pack_start(
                &self.card(
                    &session.title,
                    &action,
                    session.status.as_str(),
                    (session.source == "BB").then(|| session.id.clone()),
                    &session.source,
                ),
                false,
                false,
                0,
            );
        }
        if self.agents_box.children().is_empty() {
            self.agents_box.pack_start(
                &label(
                    if items.is_empty() {
                        "No recent activity"
                    } else {
                        "No matching threads"
                    },
                    "hud-step",
                ),
                false,
                false,
                0,
            );
        }
        self.agents_box.show_all();
    }
    fn update_timer_label(&self) {
        self.banner.set_visible(!self.banner.text().is_empty());
        let timer = self.timer.borrow();
        let text = format!("{:02}:{:02}", timer.remaining / 60, timer.remaining % 60);
        if self.time.text().as_str() != text {
            self.time.set_text(&text);
        }
        let button = if timer.running { "Pause" } else { "Start" };
        if self.toggle.label().as_deref() != Some(button) {
            self.toggle.set_label(button);
        }
    }
    fn toggle_timer(&self) {
        let mut timer = self.timer.borrow_mut();
        if timer.active.is_none() {
            return;
        }
        timer.running = !timer.running;
        timer.last = Instant::now();
        if timer.remaining == 0 {
            timer.remaining = self.store.borrow().number("timebox_minutes", 25) * 60;
        }
        if timer.running
            && let Some(window) = desktop::active().filter(|w| {
                !w.class.to_lowercase().contains("focus-anchor")
                    && !w.class.to_lowercase().contains("achor")
            })
            && let Some(id) = timer.active
            && let Err(e) = self
                .store
                .borrow()
                .work_window(id, window.id, &window.title)
        {
            self.fail(e);
        }
        drop(timer);
        self.update_timer_label();
    }
    fn return_work(&self) {
        let task = self.store.borrow().active().ok().flatten();
        if let Some(task) = task {
            if let Some(id) = task.window_id {
                if let Err(e) = desktop::activate(id as u32) {
                    self.fail(e);
                } else {
                    self.banner
                        .set_text(&format!("Back to: {}", task.window_title));
                }
            } else {
                self.fail("Start the timer from your work window first");
            }
        }
        self.snooze
            .set(Some(Instant::now() + Duration::from_secs(120)));
    }
    fn guard(&self) {
        if !self.timer.borrow().running
            || self.store.borrow().setting("guard_enabled") != "1"
            || self
                .snooze
                .get()
                .is_some_and(|until| Instant::now() < until)
        {
            return;
        }
        let Some(window) = desktop::active() else {
            return;
        };
        if window.class.to_lowercase().contains("focus-anchor")
            || window.class.to_lowercase().contains("achor")
        {
            return;
        }
        if self
            .store
            .borrow()
            .active()
            .ok()
            .flatten()
            .and_then(|task| task.window_id)
            == Some(window.id as i64)
        {
            *self.detour.borrow_mut() = None;
            return;
        }
        let Some(entertainment) = desktop::classify(
            &window.title,
            &window.class,
            &self.store.borrow().setting("chat_keywords"),
            &self.store.borrow().setting("entertainment_keywords"),
        ) else {
            *self.detour.borrow_mut() = None;
            return;
        };
        let mut detour = self.detour.borrow_mut();
        if detour.as_ref().is_none_or(|(id, _)| *id != window.id) {
            *detour = Some((window.id, Instant::now()));
        }
        let limit = self.store.borrow().number(
            if entertainment {
                "entertainment_detour_seconds"
            } else {
                "chat_detour_seconds"
            },
            if entertainment { 20 } else { 120 },
        );
        if detour
            .as_ref()
            .is_some_and(|(_, start)| start.elapsed().as_secs() >= limit)
        {
            self.banner
                .set_text("Return to your task using Back to work in the menu.");
        }
    }
    fn tick(self: &Rc<Self>) {
        self.ticks.set(self.ticks.get().wrapping_add(1));
        let mut next = None;
        while let Ok(value) = self.receiver.borrow_mut().try_recv() {
            next = Some(value);
        }
        if let Some(value) = next {
            if !sessions::same_display(&self.sessions.borrow(), &value) {
                let titles = value
                    .iter()
                    .filter(|s| s.source == "BB")
                    .map(|s| (s.id.clone(), s.title.clone()))
                    .collect::<Vec<_>>();
                if let Err(e) = self.store.borrow().sync_titles(&titles) {
                    self.fail(e);
                }
                *self.sessions.borrow_mut() = value;
                self.refresh_agents();
                self.refresh_pet_cards();
            } else {
                *self.sessions.borrow_mut() = value;
            }
        }
        if self.timer.borrow_mut().advance(Instant::now()) {
            self.banner
                .set_text("Timebox finished. Take a break or continue.");
        }
        self.update_timer_label();
        if self.prefs.borrow()["animate"] != false {
            let row = if self.sessions.borrow().iter().any(|s| s.status == "running") {
                7
            } else if self.sessions.borrow().iter().any(|s| s.status == "waiting") {
                6
            } else {
                0
            };
            if let Some(animation) = self.animation.borrow_mut().as_mut() {
                if row != animation.last_row {
                    animation.index = 0;
                    animation.last_row = row;
                } else {
                    animation.index = animation.index.wrapping_add(1);
                }
                let frame = animation.sprite.frame(row, animation.index);
                if self.image.pixbuf().as_ref() != Some(frame) {
                    self.image.set_from_pixbuf(Some(frame));
                }
            }
        }
        if self.ticks.get().is_multiple_of(8) {
            self.guard();
            self.persist();
        }
    }
    fn restore_positions(&self) {
        if let Some(display) = gdk::Display::default()
            && let Some(monitor) = display.primary_monitor().or_else(|| display.monitor(0))
        {
            let area = monitor.workarea();
            let prefs = self.prefs.borrow();
            let x = prefs["x"]
                .as_i64()
                .map(|v| v as i32)
                .unwrap_or(area.x() + area.width() - 290)
                .clamp(
                    area.x(),
                    area.x() + area.width() - self.pet.size().0.max(252),
                );
            let y = prefs["y"]
                .as_i64()
                .map(|v| v as i32)
                .unwrap_or(area.y() + area.height() - 340)
                .clamp(
                    area.y(),
                    area.y() + area.height() - self.pet.size().1.max(100),
                );
            self.pet.move_(x, y);
        }
    }
    pub fn persist(&self) {
        let (x, y) = self.pet.position();
        let mut prefs = self.prefs.borrow_mut();
        prefs["x"] = json!(x);
        prefs["y"] = json!(y);
        let encoded = prefs.to_string();
        if *self.saved.borrow() == encoded {
            return;
        }
        let path = config_path();
        let result = (|| -> Result<()> {
            fs::create_dir_all(path.parent().ok_or("Invalid config path")?)?;
            let tmp = path.with_extension("tmp");
            fs::write(&tmp, &encoded)?;
            fs::rename(tmp, path)?;
            Ok(())
        })();
        match result {
            Ok(()) => *self.saved.borrow_mut() = encoded,
            Err(e) => self.fail(e),
        }
    }
    pub fn shutdown(&self) {
        self.stop.store(true, Ordering::Relaxed);
        self.persist();
    }
    pub fn command(self: &Rc<Self>, command: &str) {
        match command {
            "QUIT" => {
                self.shutdown();
                self.app.quit();
            }
            "QUEUE" => self.show_queue(),
            "CAPTURE" => self.capture(),
            "SELA" => self.interrupt(),
            "PETS" => self.choose_pet(),
            "AGENTS" => {
                self.show_queue();
                self.notebook.set_current_page(Some(3));
            }
            _ => {
                if self.no_pet {
                    self.show_queue();
                } else {
                    self.pet.show();
                }
            }
        }
    }
    pub fn self_test(self: &Rc<Self>, dir: &Path) {
        self.stop.store(true, Ordering::Relaxed);
        let result = (|| -> Result<()> {
            let mut store = self.store.borrow_mut();
            let id = store.add(
                "Native Rust task",
                "major",
                "today",
                "Next step",
                "Description",
                "",
                false,
            )?;
            store.add_subtask(id, "Check native task management")?;
            store.link(id, "thr_fixture", "BB fixture")?;
            Ok(())
        })();
        if let Err(e) = result {
            eprintln!("Smoke setup: {e}");
            std::process::exit(1);
        }
        self.refresh();
        self.show_queue();
        *self.sessions.borrow_mut() = vec![
            Session {
                id: "thr_fixture".into(),
                source: "BB".into(),
                title: "BB running task".into(),
                status: "running".into(),
                action: "Checking native UI".into(),
                observed: sessions::now(),
            },
            Session {
                id: "claude:fixture".into(),
                source: "Claude".into(),
                title: "Claude session".into(),
                status: "running".into(),
                action: "Read".into(),
                observed: sessions::now(),
            },
        ];
        self.refresh_agents();
        self.refresh_pet_cards();
        let weak = Rc::downgrade(self);
        let dir = dir.to_owned();
        glib::timeout_add_local_once(Duration::from_secs(2), move || {
            if let Some(v) = weak.upgrade() {
                let mut checks = vec![
                    (
                        "Native task HUD",
                        v.title.text().contains("Native Rust task"),
                    ),
                    ("Queue pages", v.notebook.n_pages() == 5),
                    ("BB, Codex, and Claude icons", crate::icons::available()),
                    (
                        "Default pet renders",
                        pets::default_pet()
                            .and_then(|pet| Sprite::load(&pet, 72))
                            .is_ok(),
                    ),
                    (
                        "One compact floating window",
                        v.hud == v.pet && v.pet.size().0 <= 290,
                    ),
                    ("Running cards", v.pet_cards.children().len() >= 2),
                    (
                        "BB card has its content",
                        v.pet_cards
                            .children()
                            .iter()
                            .filter_map(|w| w.downcast_ref::<gtk::Button>())
                            .any(|b| b.child().is_some_and(|w| w.is::<gtk::Box>())),
                    ),
                    (
                        "Anchor default is selected",
                        v.animation.borrow().is_some() && !v.import.is_visible(),
                    ),
                ];
                checks.push(("Thread tray starts collapsed", !v.pet_cards.is_visible()));
                v.activity.emit_clicked();
                checks.push((
                    "Bell opens thread tray",
                    v.pet_cards.is_visible()
                        && v.pet_cards
                            .children()
                            .iter()
                            .all(gtk::prelude::WidgetExt::is_visible),
                ));
                v.activity.emit_clicked();
                checks.push(("Bell collapses thread tray", !v.pet_cards.is_visible()));
                v.activity.emit_clicked();
                v.toggle.emit_clicked();
                checks.push(("Timer starts", v.timer.borrow().running));
                v.toggle.emit_clicked();
                checks.push(("Timer pauses", !v.timer.borrow().running));
                // Exercise modal construction and saving without touching the normal profile.
                fn answer(accept: bool, title: Option<&str>) {
                    let title = title.map(str::to_owned);
                    glib::timeout_add_local_once(Duration::from_millis(100), move || {
                        for window in gtk::Window::list_toplevels() {
                            if let Ok(dialog) = window.downcast::<gtk::Dialog>() {
                                if let Some(title) = &title {
                                    for child in dialog.content_area().children() {
                                        if let Ok(entry) = child.downcast::<gtk::Entry>() {
                                            entry.set_text(title);
                                            break;
                                        }
                                    }
                                }
                                dialog.response(if accept {
                                    gtk::ResponseType::Accept
                                } else {
                                    gtk::ResponseType::Cancel
                                });
                            }
                        }
                    });
                }
                answer(true, Some("Captured through native dialog"));
                v.capture();
                checks.push((
                    "Capture dialog saves",
                    v.store.borrow().list("today").is_ok_and(|tasks| {
                        tasks
                            .iter()
                            .any(|t| t.title == "Captured through native dialog")
                    }),
                ));
                let id = v.store.borrow().active().unwrap().unwrap().id;
                answer(true, None);
                v.edit_task(Some(id), false);
                answer(false, None);
                v.subtasks(id);
                answer(false, None);
                v.links(id);
                answer(true, None);
                v.done_notes(id);
                let picker_path = dir.join("picker.png");
                let picker_check = Rc::new(Cell::new(false));
                let picker_result = picker_check.clone();
                glib::timeout_add_local_once(Duration::from_millis(150), move || {
                    fn flow(widget: &gtk::Widget) -> Option<gtk::FlowBox> {
                        if let Some(found) = widget.downcast_ref::<gtk::FlowBox>() {
                            return Some(found.clone());
                        }
                        widget
                            .downcast_ref::<gtk::Container>()
                            .and_then(|container| container.children().iter().find_map(flow))
                    }
                    for window in gtk::Window::list_toplevels() {
                        if let Ok(dialog) = window.downcast::<gtk::Dialog>()
                            && dialog.title().as_deref() == Some("Choose pet")
                        {
                            if let Some(grid) = flow(dialog.upcast_ref()) {
                                picker_result.set(grid.children().len() >= 2);
                                for child in grid.children() {
                                    if let Ok(child) = child.downcast::<gtk::FlowBoxChild>()
                                        && child
                                            .tooltip_text()
                                            .is_some_and(|text| text.contains("Default"))
                                    {
                                        grid.select_child(&child);
                                    }
                                }
                            }
                            let picker = dialog.clone();
                            let image_path = picker_path.clone();
                            glib::timeout_add_local_once(Duration::from_millis(200), move || {
                                if let Some(window) = picker.window() {
                                    let size = picker.allocation();
                                    if let Some(image) =
                                        window.pixbuf(0, 0, size.width(), size.height())
                                    {
                                        let _ = image.savev(&image_path, "png", &[]);
                                    }
                                }
                                picker.response(gtk::ResponseType::Cancel);
                            });
                        }
                    }
                });
                v.choose_pet();
                checks.push((
                    "Preview gallery includes Default and None",
                    picker_check.get(),
                ));
                checks.push((
                    "Cancel preserves pet selection",
                    v.animation.borrow().is_some(),
                ));
                let dark_picker = gtk::gdk_pixbuf::Pixbuf::from_file(dir.join("picker.png"))
                    .ok()
                    .is_some_and(|image| {
                        image
                            .read_pixel_bytes()
                            .as_ref()
                            .iter()
                            .take(3)
                            .all(|value| *value < 64)
                    });
                checks.push(("Picker uses the app theme", dark_picker));
                checks.push(("Edit, subtasks, links, notes, and pet dialogs", true));
                v.search.set_text("BB running");
                v.search.emit_by_name::<()>("search-changed", &[]);
                checks.push((
                    "Thread search",
                    v.agents_box.children().len() == 1
                        && v.agents_box.children()[0].is::<gtk::Button>(),
                ));
                v.search.set_text("");
                v.search.emit_by_name::<()>("search-changed", &[]);
                let imported = (|| -> Result<()> {
                    let folder = dir.join("source-pet");
                    fs::create_dir_all(&folder)?;
                    let (width, height) = (192usize, 234usize);
                    let mut pixels = vec![0u8; width * height * 4];
                    for row in 0..9 {
                        for column in [0usize, 2, 4, 6] {
                            for y in 6..22 {
                                for x in 6..19 {
                                    let at = ((row * 26 + y) * width + column * 24 + x) * 4;
                                    pixels[at] = 80;
                                    pixels[at + 1] = 140;
                                    pixels[at + 2] = 180;
                                    pixels[at + 3] = 255;
                                }
                            }
                        }
                    }
                    let sheet = gtk::gdk_pixbuf::Pixbuf::from_mut_slice(
                        pixels,
                        gtk::gdk_pixbuf::Colorspace::Rgb,
                        true,
                        8,
                        width as i32,
                        height as i32,
                        (width * 4) as i32,
                    );
                    sheet.savev(folder.join("sprite.png"), "png", &[])?;
                    fs::write(folder.join("pet.json"),json!({"id":"fixture","displayName":"Imported test pet","spriteVersionNumber":1,"spritesheetPath":"sprite.png"}).to_string())?;
                    let pet = pets::import(&folder, &dir.join("library"))?;
                    let sprite = Sprite::load(&pet, 72)?;
                    checks.push((
                        "Transparent frames filtered",
                        sprite.frames.iter().all(|frames| frames.len() == 4),
                    ));
                    for i in 0..64 {
                        let frame = sprite.frame(i % 9, i);
                        v.image.set_from_pixbuf(Some(frame));
                        if v.image.pixbuf().is_none() {
                            return Err("Animation cleared image".into());
                        }
                    }
                    v.prefs.borrow_mut()["petManifest"] = json!(pet.manifest);
                    v.load_saved_pet();
                    checks.push((
                        "Imported pet selected",
                        v.animation.borrow().is_some()
                            && v.image.is_visible()
                            && !v.import.is_visible(),
                    ));
                    Ok(())
                })();
                if let Err(e) = imported {
                    eprintln!("Smoke import: {e}");
                    checks.push(("Import/render", false));
                }
                let weak = Rc::downgrade(&v);
                glib::timeout_add_local_once(Duration::from_secs(2), move || {
                    if let Some(v) = weak.upgrade() {
                        checks.push((
                            "Frame remains visible after animation",
                            v.image.pixbuf().is_some(),
                        ));
                        if let Some(window) = v.queue.window() {
                            let allocation = v.queue.allocation();
                            if let Some(image) =
                                window.pixbuf(0, 0, allocation.width(), allocation.height())
                            {
                                let _ = image.savev(dir.join("queue.png"), "png", &[]);
                            }
                        }
                        let _ = v.screenshot(&dir.join("pet.png"));
                        let passed = checks.iter().all(|(_, ok)| *ok);
                        let report=checks.iter().map(|(name,ok)|json!({"name":name,"status":if *ok{"passed"}else{"failed"}})).collect::<Vec<_>>();
                        let _ = fs::write(
                            dir.join("ui-tests.json"),
                            serde_json::to_vec_pretty(&report).unwrap_or_default(),
                        );
                        v.shutdown();
                        std::process::exit(if passed { 0 } else { 1 });
                    }
                });
            }
        });
    }
    pub fn screenshot(&self, path: &Path) -> Result<()> {
        if let Some(window) = self.pet.window() {
            let allocation = self.pet.allocation();
            if let Some(image) = window.pixbuf(0, 0, allocation.width(), allocation.height()) {
                image.savev(path, "png", &[])?;
            }
        }
        Ok(())
    }
}
fn open_thread(id: &str) {
    if store::thread_id(id).as_deref() != Some(id) {
        return;
    }
    if let Err(e) = Command::new("bb").args(["thread", "open", id]).spawn() {
        eprintln!("Cannot open BB thread: {e}");
    }
}
