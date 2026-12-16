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
fn form_field(title: &str, widget: &impl IsA<gtk::Widget>, hint: Option<&str>) -> gtk::Box {
    let field = gtk::Box::new(Vertical, 5);
    let caption = label(title, "field-label");
    caption.set_mnemonic_widget(Some(widget));
    field.pack_start(&caption, false, false, 0);
    field.pack_start(widget, false, false, 0);
    if let Some(hint) = hint {
        let hint = label(hint, "field-hint");
        hint.set_line_wrap(true);
        hint.set_ellipsize(pango::EllipsizeMode::None);
        field.pack_start(&hint, false, false, 0);
    }
    field
}
fn button(text: &str, style: &str) -> gtk::Button {
    let widget = gtk::Button::with_label(text);
    class(&widget, style);
    widget
}
fn icon_button(icon: &str, title: &str, style: &str) -> gtk::Button {
    let widget = button("", style);
    widget.set_image(Some(&gtk::Image::from_icon_name(
        Some(icon),
        gtk::IconSize::Menu,
    )));
    widget.set_always_show_image(true);
    widget.set_tooltip_text(Some(title));
    if let Some(accessible) = widget.accessible() {
        gtk::atk::prelude::AtkObjectExt::set_name(&accessible, title);
    }
    widget
}
// Render to a fresh surface: older GTK/Cairo versions can abort when reading
// the cached X11 window surface during a modal dialog's draw cycle.
fn capture_widget(widget: &impl IsA<gtk::Widget>, path: &Path) -> Result<()> {
    // Character animation can queue allocation between a test callback and draw.
    if let Some(container) = widget
        .toplevel()
        .and_then(|widget| widget.downcast::<gtk::Container>().ok())
    {
        container.check_resize();
    }
    let size = widget.allocation();
    let scale = widget.scale_factor().max(1);
    let surface = gtk::cairo::ImageSurface::create(
        gtk::cairo::Format::ARgb32,
        size.width() * scale,
        size.height() * scale,
    )?;
    let context = gtk::cairo::Context::new(&surface)?;
    context.scale(scale as f64, scale as f64);
    widget.draw(&context);
    surface.flush();
    let image =
        gdk::pixbuf_get_from_surface(&surface, 0, 0, size.width() * scale, size.height() * scale)
            .ok_or("Cannot capture widget")?;
    image.savev(path, "png", &[])?;
    Ok(())
}
fn task_context(widget: &impl IsA<gtk::Widget>, menu: &gtk::Menu) -> gtk::EventBox {
    let area = gtk::EventBox::new();
    area.set_visible_window(false);
    area.add(widget);
    area.add_events(gdk::EventMask::BUTTON_RELEASE_MASK);
    let menu = menu.clone();
    area.connect_button_release_event(move |_, event| {
        if event.button() == 3 {
            menu.popup_at_pointer(Some(event));
            glib::Propagation::Stop
        } else {
            glib::Propagation::Proceed
        }
    });
    area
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
    last_frame: Instant,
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
    guard_status: gtk::Label,
    guard_indicator: gtk::Button,
    focus_tools: gtk::Box,
    toggle: gtk::Button,
    done: gtk::Button,
    notebook: gtk::Notebook,
    calendar: gtk::Calendar,
    calendar_list: gtk::Box,
    ongoing: gtk::Label,
    mode: gtk::ComboBoxText,
    show_pet: gtk::CheckButton,
    companion: gtk::ScrolledWindow,
    panel: gtk::Box,
    head_content: gtk::Box,
    pet_slot: gtk::EventBox,
    shell: gtk::Box,
    heading: gtk::Box,
    navigation: gtk::Box,
    working_markers: RefCell<Vec<glib::WeakRef<gtk::Label>>>,
    activity_motion: Cell<bool>,
    focus_working: gtk::Label,
    actions: gtk::Box,
    controls_open: Cell<bool>,
    live_status: gtk::Box,
    compact_date: gtk::Label,
    add_task: gtk::Button,
    settings_shortcut: gtk::Button,
    progress_marker: gtk::Box,
    progress_id: Cell<Option<i64>>,
    date_label: gtk::Label,
    task_preview: gtk::Box,
    tasks_toggle: gtk::Button,
    tasks_expanded: Cell<bool>,
    task_lists: Vec<gtk::Box>,
    agents_box: gtk::Box,
    filter: gtk::ComboBoxText,
    status_filter: gtk::ComboBoxText,
    search: gtk::SearchEntry,
    image: gtk::Image,
    import: gtk::Button,
    pet_cards: gtk::Box,
    activity: gtk::Button,
    animation: RefCell<Option<Animation>>,
    pet_motion: RefCell<focus_anchor_core::pet_motion::Animator>,
    sessions: RefCell<Vec<Session>>,
    receiver: RefCell<mpsc::Receiver<Vec<Session>>>,
    stop: Arc<AtomicBool>,
    timer: RefCell<Timer>,
    drag: Cell<Option<(f64, f64, i32, i32)>>,
    dragging: Cell<bool>,
    expanded: Cell<bool>,
    detour_guard: RefCell<focus_anchor_core::DetourGuard>,
    started: Instant,
    overlay: gtk::ApplicationWindow,
    overlay_message: gtk::Label,
    snooze_button: gtk::Button,
    last_housekeeping: Cell<Instant>,
    no_pet: bool,
}
impl View {
    pub fn build(app: &gtk::Application, store: Store, no_pet: bool, smoke: bool) -> Rc<Self> {
        let mut prefs = fs::read(config_path())
            .ok()
            .and_then(|b| serde_json::from_slice::<Value>(&b).ok())
            .filter(Value::is_object)
            .unwrap_or_else(|| json!({"size":48,"animate":true}));
        prefs["showPet"] = json!(false);
        prefs["petMode"] = json!("none");
        if prefs["petMode"] != "none"
            && prefs["petManifest"].as_str().is_none()
            && let Ok(default) = pets::default_pet()
        {
            prefs["petManifest"] = json!(default.manifest);
            prefs["petMode"] = json!("default");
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
        let mode_bar = gtk::Box::new(Horizontal, 3);
        class(&mode_bar, "anchor-heading");
        let grip = label("⠿", "drag-grip");
        grip.set_tooltip_text(Some("Drag the pet or this header to move Anchor"));
        let drag_grip = gtk::EventBox::new();
        drag_grip.set_visible_window(false);
        drag_grip.set_above_child(true);
        drag_grip.add(&grip);
        drag_grip.add_events(
            gdk::EventMask::BUTTON_PRESS_MASK
                | gdk::EventMask::BUTTON_RELEASE_MASK
                | gdk::EventMask::POINTER_MOTION_MASK,
        );
        mode_bar.pack_start(&drag_grip, false, false, 0);
        let mode = gtk::ComboBoxText::new();
        mode.append(Some("focus"), "Focus timer");
        mode.append(Some("tasks"), "Task list");
        mode.set_active_id(Some(if store.setting("companion_mode") == "tasks" {
            "tasks"
        } else {
            "focus"
        }));
        let header_content = gtk::Box::new(Horizontal, 3);
        header_content.pack_start(&label("Anchor", "hud-title"), true, true, 0);
        let date_label = label(
            &chrono::Local::now().format("%d %b").to_string(),
            "hud-step",
        );
        date_label.set_halign(gtk::Align::End);
        header_content.pack_end(&date_label, false, false, 0);
        let header_drag = gtk::EventBox::new();
        header_drag.set_visible_window(false);
        header_drag.set_above_child(true);
        header_drag.set_tooltip_text(Some("Drag this header to move Anchor"));
        header_drag.add(&header_content);
        header_drag.add_events(
            gdk::EventMask::BUTTON_PRESS_MASK
                | gdk::EventMask::BUTTON_RELEASE_MASK
                | gdk::EventMask::POINTER_MOTION_MASK,
        );
        mode_bar.pack_start(&header_drag, true, true, 0);
        shell.pack_start(&mode_bar, false, false, 0);
        let navigation = gtk::Box::new(Horizontal, 0);
        class(&navigation, "companion-navigation");
        let top = gtk::Box::new(Horizontal, 6);
        let focus_working = label("[ ]", "state-marker");
        focus_working.set_width_chars(5);
        focus_working.set_max_width_chars(5);
        top.pack_start(&focus_working, false, false, 0);
        let title = label("No task selected", "hud-title");
        title.set_max_width_chars(28);
        title.set_hexpand(true);
        let time = label("25:00", "hud-timer");
        time.set_no_show_all(true);
        let title_open = gtk::Button::new();
        class(&title_open, "task-title-open");
        title_open.set_hexpand(true);
        title_open.set_tooltip_text(Some("Open task details"));
        title_open.add(&title);
        top.pack_start(&title_open, true, true, 0);
        let guard_indicator = button("Guard", "fa-btn-ghost");
        class(&guard_indicator, "state-marker");
        guard_indicator.set_tooltip_text(Some("Focus monitoring paused · click for Settings"));
        top.pack_end(&guard_indicator, false, false, 0);
        top.pack_end(&time, false, false, 0);

        shell.pack_start(&top, false, false, 0);
        let step = label("Add a task to begin", "hud-step");
        step.set_max_width_chars(30);
        shell.pack_start(&step, false, false, 0);
        let banner = label("", "hud-status-banner");
        banner.set_no_show_all(true);
        shell.pack_start(&banner, false, false, 0);
        let actions = gtk::Box::new(Horizontal, 3);
        shell.pack_start(&actions, false, false, 0);
        let task_preview = gtk::Box::new(Vertical, 0);
        task_preview.set_no_show_all(true);
        shell.pack_start(&task_preview, false, false, 0);
        let timer_controls = gtk::Box::new(Horizontal, 6);
        timer_controls.set_no_show_all(true);
        shell.pack_start(&timer_controls, false, false, 0);
        shell.reorder_child(&timer_controls, 2);
        let toggle = icon_button(
            "media-playback-start-symbolic",
            "Start task",
            "fa-btn-primary",
        );
        let done = icon_button("object-select-symbolic", "Mark done", "fa-btn-ghost");
        toggle.set_no_show_all(true);
        done.set_no_show_all(true);
        toggle.set_label("Start");
        done.set_label("Done");
        timer_controls.pack_start(&toggle, false, false, 0);
        timer_controls.pack_start(&done, false, false, 0);

        let focus_tools = gtk::Box::new(Horizontal, 3);
        focus_tools.set_no_show_all(true);
        class(&focus_tools, "focus-tools");
        let guard_status = label("Guard paused", "hud-step");
        guard_status.set_hexpand(true);
        guard_status.set_tooltip_text(Some("Checks window and tab titles: chat 2 min, distractions 20 sec by default. Configure in Settings."));
        guard_status.set_no_show_all(true);
        let return_shortcut =
            icon_button("go-jump-symbolic", "Back to work window", "fa-btn-ghost");
        let interrupt_shortcut = icon_button(
            "media-playlist-shuffle-symbolic",
            "Interrupt task · park this task for urgent work",
            "fa-btn-ghost",
        );
        let edit_shortcut = icon_button(
            "document-edit-symbolic",
            "Edit task and next step",
            "fa-btn-ghost",
        );
        for button in [&return_shortcut, &interrupt_shortcut, &edit_shortcut] {
            focus_tools.pack_start(button, false, false, 0);
        }
        timer_controls.pack_end(&focus_tools, false, false, 0);
        shell.pack_start(&guard_status, false, false, 0);
        for child in focus_tools.children() {
            child.show_all();
        }

        let queue = gtk::ApplicationWindow::new(app);
        queue.set_title("Anchor · Tasks");
        queue.set_default_size(560, 540);
        let queue_shell = gtk::Box::new(Vertical, 8);
        queue.add(&queue_shell);
        let tools = gtk::Box::new(Horizontal, 6);
        tools.set_border_width(10);
        queue_shell.pack_start(&tools, false, false, 0);
        let notebook = gtk::Notebook::new();
        queue_shell.pack_start(&notebook, true, true, 0);
        let ongoing = label("", "hud-step");
        ongoing.set_no_show_all(true);
        let mut task_lists = vec![];
        for name in ["Today", "Inbox", "Done"] {
            let list = gtk::Box::new(Vertical, 6);
            list.set_border_width(12);
            if name == "Today" {
                let page = gtk::Box::new(Vertical, 4);
                ongoing.set_margin_start(14);
                ongoing.set_margin_top(10);
                page.pack_start(&ongoing, false, false, 0);
                page.pack_start(&scroll(&list), true, true, 0);
                notebook.append_page(&page, Some(&gtk::Label::new(Some(name))));
            } else {
                notebook.append_page(&scroll(&list), Some(&gtk::Label::new(Some(name))));
            }
            task_lists.push(list);
        }
        let agents_page = gtk::Box::new(Vertical, 8);
        agents_page.set_border_width(12);
        let filter = gtk::ComboBoxText::new();
        for (id, name) in [
            ("all", "All sources"),
            ("BB", "BB"),
            ("Codex", "Codex"),
            ("Claude", "Claude"),
        ] {
            filter.append(Some(id), name);
        }
        filter.set_active_id(Some("all"));
        let status_filter = gtk::ComboBoxText::new();
        for (id, label) in [
            ("all", "All statuses"),
            ("running", "In progress"),
            ("waiting", "Needs input"),
            ("idle", "Done"),
            ("error", "Failed"),
        ] {
            status_filter.append(Some(id), label);
        }
        status_filter.set_active_id(Some("all"));
        let search = gtk::SearchEntry::new();
        search.set_placeholder_text(Some("Search threads"));
        search.set_hexpand(true);
        let activity_tools = gtk::Box::new(Horizontal, 8);
        activity_tools.pack_start(&search, true, true, 0);
        activity_tools.pack_end(&filter, false, false, 0);
        activity_tools.pack_end(&status_filter, false, false, 0);
        agents_page.pack_start(&activity_tools, false, false, 0);
        let agents_box = gtk::Box::new(Vertical, 0);
        agents_page.pack_start(&scroll(&agents_box), true, true, 0);
        notebook.append_page(&agents_page, Some(&gtk::Label::new(Some("Activity"))));
        let calendar = gtk::Calendar::new();
        let calendar_list = gtk::Box::new(Vertical, 6);
        let calendar_page = gtk::Box::new(Vertical, 8);
        calendar_page.set_border_width(12);
        calendar_page.pack_start(&calendar, false, false, 0);
        calendar_page.pack_start(&scroll(&calendar_list), true, true, 0);
        notebook.append_page(&calendar_page, Some(&gtk::Label::new(Some("Calendar"))));
        let pet = gtk::ApplicationWindow::new(app);
        pet.set_title("achor");
        let hud = pet.clone();
        pet.set_decorated(false);
        pet.set_keep_above(true);
        pet.set_skip_taskbar_hint(true);
        pet.set_skip_pager_hint(true);
        pet.set_type_hint(gdk::WindowTypeHint::Utility);
        pet.set_accept_focus(true);
        pet.set_focus_on_map(false);
        pet.set_resizable(false);
        pet.stick();
        class(&pet, "pet-transparent");
        if let Some(screen) = gtk::prelude::WidgetExt::screen(&pet)
            && let Some(visual) = screen.rgba_visual()
        {
            pet.set_visual(Some(&visual));
        }
        let root = gtk::Box::new(Vertical, 3);
        let companion = gtk::ScrolledWindow::new(gtk::Adjustment::NONE, gtk::Adjustment::NONE);
        // Task titles may request extra width; only height should follow the content.
        companion.set_policy(gtk::PolicyType::External, gtk::PolicyType::Never);
        companion.set_size_request(
            prefs["width"].as_i64().unwrap_or(320).clamp(280, 440) as i32,
            -1,
        );
        companion.add(&root);
        pet.add(&companion);
        let event = gtk::EventBox::new();
        event.set_visible_window(false);
        event.set_above_child(true);
        event.set_tooltip_text(Some(
            "Drag the pet or header to move · click for quick actions",
        ));
        event.connect_realize(|event| {
            if let Some(window) = event.window() {
                window.set_cursor(gdk::Cursor::from_name(&window.display(), "grab").as_ref());
            }
        });
        event.add_events(
            gdk::EventMask::BUTTON_PRESS_MASK
                | gdk::EventMask::BUTTON_RELEASE_MASK
                | gdk::EventMask::POINTER_MOTION_MASK,
        );
        let image = gtk::Image::new();
        image.set_no_show_all(true);
        image.set_halign(gtk::Align::End);
        event.add(&image);
        event.set_halign(gtk::Align::Start);
        event.set_valign(gtk::Align::Center);
        event.set_no_show_all(true);

        let panel = gtk::Box::new(Vertical, 0);
        class(&panel, "companion-panel");
        root.pack_start(&panel, false, false, 0);
        let head = gtk::Box::new(Horizontal, 6);
        class(&head, "companion-head");
        let head_content = gtk::Box::new(Vertical, 0);
        head_content.set_valign(gtk::Align::Center);
        head.pack_start(&event, false, false, 0);
        head.pack_start(&head_content, true, true, 0);
        panel.pack_start(&head, false, false, 0);
        let progress_marker = gtk::Box::new(Horizontal, 6);
        progress_marker.set_no_show_all(true);
        class(&progress_marker, "progress-marker");
        head_content.pack_start(&progress_marker, false, false, 0);
        let live_status = gtk::Box::new(Horizontal, 0);
        live_status.set_no_show_all(true);
        head_content.pack_start(&live_status, false, false, 0);
        head_content.pack_start(&shell, false, false, 0);
        head_content.reorder_child(&shell, 1);
        let import = button("Pet", "fa-btn-ghost");
        import.set_halign(gtk::Align::End);
        // Pet selection lives in More; keep the navigation to three primary actions.
        let add_task = icon_button("list-add-symbolic", "Add task · Ctrl+N", "fa-btn");
        add_task.set_label("Add task");
        let compact_date = label(
            &chrono::Local::now().format("%d %b").to_string(),
            "hud-step",
        );
        compact_date.set_no_show_all(true);
        let settings_shortcut = icon_button(
            "preferences-system-symbolic",
            "Settings · Ctrl+,",
            "fa-btn-ghost",
        );
        settings_shortcut.set_no_show_all(true);
        let tasks = gtk::ToggleButton::new().upcast::<gtk::Button>();
        class(&tasks, "fa-btn");
        tasks.set_tooltip_text(Some("Show or hide Tasks · Ctrl+1"));
        tasks.set_label("Tasks");
        let activity = gtk::ToggleButton::new().upcast::<gtk::Button>();
        class(&activity, "fa-btn-ghost");
        activity.set_image(Some(&gtk::Image::from_icon_name(
            Some("preferences-system-notifications-symbolic"),
            gtk::IconSize::Menu,
        )));
        activity.set_always_show_image(true);
        activity.set_tooltip_text(Some("Activity"));
        actions.pack_start(&activity, false, false, 0);
        let pet_cards = gtk::Box::new(Vertical, 0);
        pet_cards.set_no_show_all(true);
        class(&pet_cards, "thread-list");
        panel.pack_start(&pet_cards, false, false, 0);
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
        let overlay = gtk::ApplicationWindow::new(app);
        overlay.set_title("Return to focus");
        overlay.set_decorated(false);
        overlay.set_keep_above(true);
        overlay.set_skip_taskbar_hint(true);
        overlay.set_transient_for(Some(&pet));
        overlay.set_default_size(420, 170);
        let overlay_box = gtk::Box::new(Vertical, 14);
        overlay_box.set_border_width(20);
        class(&overlay_box, "focus-overlay");
        overlay.add(&overlay_box);
        overlay_box.pack_start(
            &label("Back to your task", "panel-heading"),
            false,
            false,
            0,
        );
        let overlay_message = label("", "hud-step");
        overlay_message.set_line_wrap(true);
        overlay_message.set_max_width_chars(48);
        overlay_box.pack_start(&overlay_message, true, true, 0);
        let overlay_actions = gtk::Box::new(Horizontal, 8);
        let back = button("Back to work", "fa-btn-primary");
        let snooze_button = button("Snooze 2 min", "fa-btn-ghost");
        overlay_actions.pack_start(&back, false, false, 0);
        overlay_actions.pack_start(&snooze_button, false, false, 0);
        overlay_box.pack_end(&overlay_actions, false, false, 0);
        let minutes = store.number("timebox_minutes", 25);
        let activity_motion = store.setting("activity_animation") != "0";
        let show_pet = gtk::CheckButton::with_label("Show pet");
        show_pet.set_active(false);
        let tasks_expanded = prefs["tasksExpanded"] == true;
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
            guard_status,
            guard_indicator: guard_indicator.clone(),
            focus_tools,
            toggle,
            done,
            notebook,
            calendar,
            calendar_list,
            ongoing,
            mode: mode.clone(),
            show_pet: show_pet.clone(),
            companion: companion.clone(),
            panel: panel.clone(),
            head_content,
            pet_slot: event.clone(),
            shell: shell.clone(),
            heading: mode_bar.clone(),
            navigation,
            working_markers: RefCell::new(Vec::new()),
            activity_motion: Cell::new(activity_motion),
            focus_working,
            actions: actions.clone(),
            controls_open: Cell::new(false),
            live_status,
            compact_date: compact_date.clone(),
            add_task: add_task.clone(),
            settings_shortcut: settings_shortcut.clone(),
            progress_marker,
            progress_id: Cell::new(None),
            date_label,
            task_preview,
            tasks_toggle: tasks.clone(),
            tasks_expanded: Cell::new(tasks_expanded),
            task_lists,
            agents_box,
            filter,
            status_filter,
            search,
            image,
            import,
            pet_cards,
            activity,
            animation: RefCell::new(None),
            pet_motion: RefCell::new(focus_anchor_core::pet_motion::Animator::default()),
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
            detour_guard: RefCell::new(focus_anchor_core::DetourGuard::default()),
            started: Instant::now(),
            overlay,
            overlay_message,
            snooze_button,
            last_housekeeping: Cell::new(Instant::now()),
            no_pet,
        });
        let weak = Rc::downgrade(&view);
        title_open.connect_clicked(move |_| {
            if let Some(v) = weak.upgrade() {
                let id = v.timer.borrow().active;
                if let Some(id) = id {
                    v.task_details(id);
                }
            }
        });
        let weak = Rc::downgrade(&view);
        guard_indicator.connect_clicked(move |_| {
            if let Some(v) = weak.upgrade() {
                v.show_queue();
                v.notebook.set_current_page(Some(5));
            }
        });
        let weak = Rc::downgrade(&view);
        return_shortcut.connect_clicked(move |_| {
            if let Some(v) = weak.upgrade() {
                v.return_work();
            }
        });
        let weak = Rc::downgrade(&view);
        interrupt_shortcut.connect_clicked(move |_| {
            if let Some(v) = weak.upgrade() {
                v.interrupt();
            }
        });
        let weak = Rc::downgrade(&view);
        edit_shortcut.connect_clicked(move |_| {
            if let Some(v) = weak.upgrade() {
                let id = v.timer.borrow().active;
                v.edit_task(id, false);
            }
        });
        let weak = Rc::downgrade(&view);
        show_pet.connect_toggled(move |show| {
            if let Some(v) = weak.upgrade() {
                v.prefs.borrow_mut()["showPet"] = json!(show.is_active());
                if show.is_active() {
                    let missing = v.prefs.borrow()["petManifest"].as_str().is_none();
                    let was_none = v.prefs.borrow()["petMode"] == "none";
                    if missing && let Ok(pet) = pets::default_pet() {
                        v.prefs.borrow_mut()["petManifest"] = json!(pet.manifest);
                    }
                    if was_none {
                        v.prefs.borrow_mut()["petMode"] = json!("custom");
                    }
                }
                if let Err(error) = v
                    .store
                    .borrow()
                    .set("pet_enabled", if show.is_active() { "1" } else { "0" })
                {
                    v.fail(error);
                }
                v.load_saved_pet();
                v.persist();
            }
        });
        let weak = Rc::downgrade(&view);
        mode.connect_changed(move |mode| {
            if let Some(v) = weak.upgrade() {
                let selected = mode.active_id().unwrap_or_else(|| "focus".into());
                if selected == "tasks" {
                    v.timer.borrow_mut().running = false;
                    v.overlay.hide();
                    v.banner.set_text("");
                    v.expanded.set(false);
                }
                if let Err(error) = v.store.borrow().set("companion_mode", &selected) {
                    v.fail(error);
                }
                v.refresh();
            }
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
        let weak = Rc::downgrade(&view);
        add_task.connect_clicked(move |_| {
            if let Some(v) = weak.upgrade() {
                v.capture();
            }
        });
        actions.pack_start(&compact_date, false, false, 0);
        actions.pack_start(&add_task, false, false, 0);
        let weak = Rc::downgrade(&view);
        settings_shortcut.connect_clicked(move |_| {
            if let Some(v) = weak.upgrade() {
                v.show_queue();
                v.notebook.set_current_page(Some(5));
            }
        });
        actions.pack_end(&settings_shortcut, false, false, 0);
        let weak = Rc::downgrade(&view);
        tasks
            .clone()
            .downcast::<gtk::ToggleButton>()
            .unwrap()
            .connect_toggled(move |button| {
                if let Some(v) = weak.upgrade() {
                    if v.is_focus_mode() {
                        if button.is_active() {
                            v.show_queue();
                            button.set_active(false);
                        }
                    } else if button.is_active() != v.tasks_expanded.get() {
                        v.toggle_tasks();
                    }
                }
            });
        actions.pack_start(&tasks, false, false, 0);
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
            ("All tasks", 10),
            ("Activity", 7),
            ("Calendar", 8),
            ("Settings", 9),
        ] {
            let item = gtk::MenuItem::with_label(text);
            if op <= 4 {
                class(&item, "focus-only");
            }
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
                        10 => v.show_queue(),
                        8 => v.show_calendar(),
                        9 => {
                            v.show_queue();
                            v.notebook.set_current_page(Some(5));
                        }
                        _ => {
                            v.show_queue();
                            v.notebook.set_current_page(Some(3));
                        }
                    }
                }
            });
            menu.append(&item);
        }
        let weak = Rc::downgrade(&view);
        menu.connect_show(move |menu| {
            if let Some(v) = weak.upgrade() {
                for child in menu.children() {
                    if child.style_context().has_class("focus-only") {
                        child.set_visible(v.is_focus_mode());
                    }
                }
            }
        });
        menu.show_all();
        more.set_popup(Some(&menu));
        mode_bar.pack_end(&more, false, false, 0);
        let heading = label("Tasks", "panel-heading");
        tools.pack_start(&heading, true, true, 0);
        let add = action!("Add task", "Add task", capture);
        add.set_image(Some(&gtk::Image::from_icon_name(
            Some("list-add-symbolic"),
            gtk::IconSize::Menu,
        )));
        add.set_always_show_image(true);
        tools.pack_end(&add, false, false, 0);
        let queue_more = gtk::MenuButton::new();
        queue_more.set_label("⋯");
        class(&queue_more, "fa-btn-ghost");
        let queue_menu = gtk::Menu::new();
        for (name, export) in [("Sort quick wins", false), ("Export Markdown", true)] {
            let item = gtk::MenuItem::with_label(name);
            if !export {
                class(&item, "focus-only");
            }
            let weak = Rc::downgrade(&view);
            item.connect_activate(move |_| {
                if let Some(v) = weak.upgrade() {
                    if export { v.export() } else { v.quick_wins() }
                }
            });
            queue_menu.append(&item);
        }
        let weak = Rc::downgrade(&view);
        queue_menu.connect_show(move |menu| {
            if let Some(v) = weak.upgrade() {
                for child in menu.children() {
                    if child.style_context().has_class("focus-only") {
                        child.set_visible(v.is_focus_mode());
                    }
                }
            }
        });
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
                    v.complete_task(id);
                }
            }
        });
        let weak = Rc::downgrade(&view);
        view.activity
            .clone()
            .downcast::<gtk::ToggleButton>()
            .unwrap()
            .connect_toggled(move |button| {
                if let Some(v) = weak.upgrade()
                    && button.is_active() != v.expanded.get()
                {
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
        view.status_filter.connect_changed(move |_| {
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
        for (event, is_pet) in [(&event, true), (&drag_grip, false), (&header_drag, false)] {
            let weak = Rc::downgrade(&view);
            event.connect_button_press_event(move |_, e| {
                if let Some(v) = weak.upgrade() {
                    if e.button() == 1 {
                        let (x, y) = e.root();
                        let (wx, wy) = v.pet.position();
                        v.drag.set(Some((x, y, wx, wy)));
                        v.dragging.set(false);
                    }
                    return glib::Propagation::Stop;
                }
                glib::Propagation::Proceed
            });
            let weak = Rc::downgrade(&view);
            event.connect_motion_notify_event(move |_, e| {
                if !e.state().contains(gdk::ModifierType::BUTTON1_MASK) {
                    if let Some(v) = weak.upgrade() {
                        v.drag.set(None);
                        v.dragging.set(false);
                    }
                    return glib::Propagation::Proceed;
                }
                if let Some(v) = weak.upgrade()
                    && let Some((x, y, wx, _)) = v.drag.get()
                {
                    let (nx, ny) = e.root();
                    if !v.dragging.get() && ((nx - x).abs() > 5. || (ny - y).abs() > 5.) {
                        v.dragging.set(true);
                        v.pet
                            .begin_move_drag(1, nx.round() as i32, ny.round() as i32, e.time());
                    }
                    if v.dragging.get() {
                        v.pet_motion.borrow_mut().moving(
                            wx as f64 + (nx - x) - v.pet.position().0 as f64,
                            v.started.elapsed().as_secs_f64(),
                        );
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
                        if is_pet && v.compact_pet() {
                            v.toggle_pet_controls();
                        } else if is_pet {
                            v.quick_menu(e);
                        }
                    }
                    v.persist();
                }
                glib::Propagation::Stop
            });
        }
        let weak = Rc::downgrade(&view);
        view.pet.connect_configure_event(move |_, event| {
            if let Some(view) = weak.upgrade()
                && let Some((_, _, previous_x, _)) = view.drag.get()
                && view.dragging.get()
            {
                let (x, y) = event.position();
                view.pet_motion.borrow_mut().moving(
                    (x - previous_x) as f64,
                    view.started.elapsed().as_secs_f64(),
                );
                view.drag.set(Some((x as f64, y as f64, x, y)));
                view.persist();
            }
            false
        });
        let weak = Rc::downgrade(&view);
        view.pet.connect_size_allocate(move |window, allocation| {
            if weak.upgrade().is_none() {
                return;
            }
            if let Some(display) = gdk::Display::default()
                && let Some(monitor) = window
                    .window()
                    .and_then(|window| display.monitor_at_window(&window))
                    .or_else(|| display.primary_monitor())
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
        let weak = Rc::downgrade(&view);
        view.calendar.connect_day_selected(move |_| {
            if let Some(v) = weak.upgrade() {
                v.refresh_calendar();
            }
        });
        let weak = Rc::downgrade(&view);
        view.calendar.connect_month_changed(move |_| {
            if let Some(v) = weak.upgrade() {
                v.refresh_calendar();
            }
        });
        let weak = Rc::downgrade(&view);
        back.connect_clicked(move |_| {
            if let Some(v) = weak.upgrade() {
                v.return_work();
            }
        });
        let weak = Rc::downgrade(&view);
        view.snooze_button.connect_clicked(move |_| {
            if let Some(v) = weak.upgrade() {
                v.snooze_guard();
            }
        });
        let weak = Rc::downgrade(&view);
        view.overlay.connect_delete_event(move |_, _| {
            if let Some(v) = weak.upgrade() {
                v.snooze_guard();
            }
            glib::Propagation::Stop
        });
        for (window, is_queue) in [(&view.pet, false), (&view.queue, true)] {
            let weak = Rc::downgrade(&view);
            window.connect_key_press_event(move |_, event| {
                if let Some(v) = weak.upgrade()
                    && v.navigation_key(event.keyval(), event.state(), is_queue)
                {
                    return glib::Propagation::Stop;
                }
                glib::Propagation::Proceed
            });
        }
        let weak = Rc::downgrade(&view);
        view.pet.add_events(gdk::EventMask::BUTTON_RELEASE_MASK);
        view.pet.connect_button_release_event(move |_, event| {
            if event.button() == 3 {
                if let Some(v) = weak.upgrade() {
                    v.quick_menu(event);
                }
                return glib::Propagation::Stop;
            }
            glib::Propagation::Proceed
        });
        view.panel.show_all();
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
        view.schedule_tick();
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
        self.sync_companion_layout();
        self.refresh_progress();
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
                        .map(|t| t.title.clone())
                        .unwrap_or_else(|| "Ready to focus".into()),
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
                        .unwrap_or_default(),
                );
                self.title.show();
                let focus = self.mode.active_id().as_deref() != Some("tasks");
                if let Some(top) = self.title.parent().and_then(|parent| parent.parent()) {
                    top.set_no_show_all(true);
                    top.set_visible(focus);
                }
                self.step.set_no_show_all(true);
                self.step
                    .set_visible(focus && id.is_some() && !self.step.text().is_empty());
                self.focus_tools.set_visible(focus && id.is_some());
                if !focus {
                    self.guard_status.hide();
                }
                if let Some(controls) = self.toggle.parent() {
                    controls.set_visible(focus && id.is_some());
                }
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
                        if self.is_focus_mode() && *bucket == "today" && i == max {
                            self.task_lists[index].pack_start(
                                &label("Waiting today", "waiting-divider"),
                                false,
                                false,
                                6,
                            );
                        }
                        self.task_lists[index].pack_start(
                            &self.task_row(task, Some(i), max),
                            false,
                            false,
                            0,
                        );
                    }
                    if tasks.is_empty() {
                        let empty = gtk::Box::new(Vertical, 10);
                        empty.set_border_width(20);
                        empty.pack_start(
                            &label(
                                if index == 2 {
                                    "No completed tasks"
                                } else {
                                    "Your task list is empty"
                                },
                                "section-title",
                            ),
                            false,
                            false,
                            0,
                        );
                        empty.pack_start(
                            &label(
                                if index == 2 {
                                    "Tasks you finish will appear here."
                                } else {
                                    "Add something to work on. Agent threads are in Activity."
                                },
                                "field-hint",
                            ),
                            false,
                            false,
                            0,
                        );
                        if index != 2 {
                            let add =
                                icon_button("list-add-symbolic", "Add a task", "fa-btn-primary");
                            add.set_label("Add task");
                            add.set_halign(gtk::Align::Start);
                            let weak = Rc::downgrade(self);
                            add.connect_clicked(move |_| {
                                if let Some(v) = weak.upgrade() {
                                    v.capture();
                                }
                            });
                            empty.pack_start(&add, false, false, 0);
                        }
                        self.task_lists[index].pack_start(&empty, false, false, 0);
                    }
                }
                Err(e) => self.fail(e),
            }
            self.task_lists[index].show_all();
        }
        self.refresh_task_preview();
        self.refresh_agents();
        self.refresh_calendar();
        self.refresh_pet_cards();
        self.update_timer_label();
    }
    fn compact_pet(&self) -> bool {
        false
    }
    fn sync_companion_layout(&self) {
        self.pet_slot.hide();
        self.image.hide();
        self.head_content.show();
        self.shell.set_no_show_all(true);
        self.shell.show();
        self.heading.set_no_show_all(true);
        self.heading.show();
        self.actions.set_no_show_all(true);
        self.actions.hide();
        self.compact_date.hide();
        self.settings_shortcut.hide();
        self.add_task.set_label("");
        if self.add_task.parent().as_ref() != Some(self.heading.upcast_ref()) {
            if let Some(parent) = self
                .add_task
                .parent()
                .and_then(|widget| widget.downcast::<gtk::Box>().ok())
            {
                parent.remove(&self.add_task);
            }
            self.heading.pack_start(&self.add_task, false, false, 0);
        }
        if self.navigation.parent().as_ref() != Some(self.heading.upcast_ref()) {
            self.heading.pack_start(&self.navigation, false, false, 0);
        }
        for button in [&self.tasks_toggle, &self.activity] {
            if button.parent().as_ref() != Some(self.navigation.upcast_ref()) {
                if let Some(parent) = button
                    .parent()
                    .and_then(|widget| widget.downcast::<gtk::Box>().ok())
                {
                    parent.remove(button);
                }
                button.set_image(None::<&gtk::Image>);
                class(button, "navigation-choice");
                self.navigation.pack_start(button, false, false, 0);
            }
        }
        self.navigation.show_all();
        for child in self.heading.children() {
            child.show_all();
        }
        if self.task_preview.parent().as_ref() != Some(self.panel.upcast_ref()) {
            if let Some(parent) = self
                .task_preview
                .parent()
                .and_then(|widget| widget.downcast::<gtk::Box>().ok())
            {
                parent.remove(&self.task_preview);
            }
            self.panel.pack_start(&self.task_preview, false, false, 0);
            self.panel.reorder_child(&self.task_preview, 1);
        }
        self.pet.resize(1, 1);
    }
    fn toggle_pet_controls(self: &Rc<Self>) {
        self.controls_open.set(!self.controls_open.get());
        if !self.controls_open.get() {
            self.tasks_expanded.set(false);
            self.prefs.borrow_mut()["tasksExpanded"] = json!(false);
            self.expanded.set(false);
        }
        self.sync_companion_layout();
        self.refresh_task_preview();
        self.refresh_pet_cards();
        self.pet.resize(1, 1);
    }
    fn progress_task(&self) -> Option<Task> {
        let store = self.store.borrow();
        let value = store.setting("task_in_progress");
        let task = value
            .parse::<i64>()
            .ok()
            .and_then(|id| store.get(id).ok().flatten())
            .filter(|task| task.bucket == "today");
        if task.is_none() && !value.is_empty() {
            let _ = store.set("task_in_progress", "");
        }
        task
    }
    fn mark_progress(self: &Rc<Self>, id: Option<i64>) {
        if self.is_focus_mode() {
            return;
        }
        self.change(|store| {
            if let Some(id) = id {
                let task = store.get(id)?.ok_or("Task not found")?;
                if task.bucket == "done" {
                    return Err("Reopen the task before marking it in progress".into());
                }
                if task.bucket != "today" {
                    store.move_bucket(id, "today")?;
                }
                store.set("task_in_progress", &id.to_string())
            } else {
                store.set("task_in_progress", "")
            }
        });
    }
    fn refresh_progress(self: &Rc<Self>) {
        clear(&self.progress_marker);
        let task = self.progress_task();
        self.progress_id.set(task.as_ref().map(|task| task.id));
        if self.is_focus_mode() || task.is_none() {
            self.progress_marker.hide();
            return;
        }
        let task = task.unwrap();
        self.progress_marker
            .pack_start(&label("● In progress", "progress-label"), false, false, 0);
        let title = label(&task.title, "hud-title");
        title.set_hexpand(true);
        title.set_max_width_chars(32);
        title.set_tooltip_text(Some(&task.title));
        self.progress_marker.pack_start(&title, true, true, 0);
        let done = icon_button(
            "object-select-symbolic",
            "Complete in-progress task",
            "fa-btn-ghost",
        );
        let weak = Rc::downgrade(self);
        let id = task.id;
        done.connect_clicked(move |_| {
            if let Some(v) = weak.upgrade() {
                v.complete_task(id);
            }
        });
        self.progress_marker.pack_end(&done, false, false, 0);
        for child in self.progress_marker.children() {
            child.show_all();
        }
        self.progress_marker.show();
    }
    fn navigation_key(
        self: &Rc<Self>,
        key: gdk::keys::Key,
        modifiers: gdk::ModifierType,
        in_queue: bool,
    ) -> bool {
        use gdk::keys::constants;
        if modifiers.contains(gdk::ModifierType::CONTROL_MASK) {
            if key == constants::n || key == constants::N {
                self.capture();
            } else if key == constants::_1 {
                if in_queue || self.is_focus_mode() {
                    self.show_queue();
                } else {
                    self.toggle_tasks();
                }
            } else if key == constants::_2 {
                if in_queue {
                    self.show_queue();
                    self.notebook.set_current_page(Some(3));
                } else {
                    self.toggle_activity();
                }
            } else if key == constants::_3 {
                self.show_calendar();
            } else if key == constants::comma {
                self.show_queue();
                self.notebook.set_current_page(Some(5));
            } else {
                return false;
            }
            return true;
        }
        if key == constants::Escape {
            if in_queue {
                self.queue.hide();
            } else {
                self.controls_open.set(false);
                self.sync_companion_layout();
                self.expanded.set(false);
                self.tasks_expanded.set(false);
                self.prefs.borrow_mut()["tasksExpanded"] = json!(false);
                self.refresh_pet_cards();
                self.refresh_task_preview();
                self.persist();
            }
            return true;
        }
        false
    }
    fn is_focus_mode(&self) -> bool {
        self.mode.active_id().as_deref() != Some("tasks")
    }
    fn toggle_tasks(self: &Rc<Self>) {
        let show = !self.tasks_expanded.get();
        if show {
            self.controls_open.set(true);
            self.sync_companion_layout();
        }
        self.tasks_expanded.set(show);
        self.prefs.borrow_mut()["tasksExpanded"] = json!(show);
        if show {
            self.expanded.set(false);
            self.refresh_pet_cards();
        }
        self.refresh_task_preview();
        self.pet.resize(1, 1);
        self.persist();
    }
    fn refresh_task_preview(self: &Rc<Self>) {
        clear(&self.task_preview);
        let tasks = self.store.borrow().list("today").unwrap_or_default();
        self.tasks_toggle.set_label(&if self.compact_pet() {
            "Tasks".into()
        } else {
            format!("Tasks {}", tasks.len())
        });
        let visible = !self.is_focus_mode() && self.tasks_expanded.get();
        self.tasks_toggle
            .set_tooltip_text(Some(if self.is_focus_mode() {
                "Open task manager"
            } else if visible {
                "Hide task list · Ctrl+1"
            } else {
                "Show task list · Ctrl+1"
            }));
        self.task_preview.set_visible(visible);
        Self::disclosure_state(&self.tasks_toggle, visible);
        if !visible {
            return;
        }
        let heading = label(
            &if tasks.len() == 1 {
                "1 task for today".into()
            } else {
                format!("{} tasks for today", tasks.len())
            },
            "field-label",
        );
        heading.set_margin_start(10);
        heading.set_margin_end(10);
        self.task_preview.pack_start(&heading, false, false, 5);
        if tasks.is_empty() {
            self.task_preview.pack_start(
                &label("No tasks yet. Use Add task to get started.", "field-hint"),
                false,
                false,
                5,
            );
        }
        for task in tasks.iter().take(3) {
            let row = gtk::Box::new(Horizontal, 8);
            class(&row, "compact-task");
            let title = label(&task.title, "hud-title");
            title.set_max_width_chars(28);
            title.set_tooltip_text(Some(&task.title));
            title.set_hexpand(true);
            let open = gtk::Button::new();
            class(&open, "task-title-open");
            open.add(&title);
            open.set_hexpand(true);
            open.set_tooltip_text(Some("Open task details"));
            let id = task.id;
            let weak = Rc::downgrade(self);
            open.connect_clicked(move |_| {
                if let Some(v) = weak.upgrade() {
                    v.task_details(id);
                }
            });
            row.pack_start(&open, true, true, 0);
            let actions = gtk::Box::new(Horizontal, 3);
            let id = task.id;
            let done = icon_button("object-select-symbolic", "Mark task done", "fa-btn");
            done.set_label("Done");
            let weak = Rc::downgrade(self);
            done.connect_clicked(move |_| {
                if let Some(v) = weak.upgrade() {
                    v.complete_task(id);
                }
            });
            actions.pack_start(&done, false, false, 0);
            let edit = icon_button("document-edit-symbolic", "Edit task", "fa-btn-ghost");
            // The pencil sits beside Done; its tooltip and accessible name remain explicit.
            let weak = Rc::downgrade(self);
            edit.connect_clicked(move |_| {
                if let Some(v) = weak.upgrade() {
                    v.edit_task(Some(id), false);
                }
            });
            actions.pack_start(&edit, false, false, 0);
            let more = gtk::MenuButton::new();
            more.set_label("⋯");
            more.set_tooltip_text(Some("More task actions"));
            class(&more, "fa-btn-ghost");
            let menu = gtk::Menu::new();
            let progress_label = if self.progress_id.get() == Some(id) {
                "Clear in progress"
            } else {
                "Mark in progress"
            };
            for (title, operation) in [
                (progress_label, 6),
                ("Done", 4),
                ("Edit", 5),
                ("Subtasks", 1),
                ("Move to Inbox", 2),
                ("Delete task…", 3),
            ] {
                let item = gtk::MenuItem::with_label(title);
                let weak = Rc::downgrade(self);
                item.connect_activate(move |_| {
                    if let Some(v) = weak.upgrade() {
                        match operation {
                            6 => v.mark_progress(if v.progress_id.get() == Some(id) {
                                None
                            } else {
                                Some(id)
                            }),
                            4 => v.complete_task(id),
                            5 => v.edit_task(Some(id), false),
                            1 => v.subtasks(id),
                            2 => v.change(|s| s.move_bucket(id, "inbox")),
                            _ => {
                                if v.confirm("Delete this task? This cannot be undone.") {
                                    v.change(|s| s.delete(id));
                                }
                            }
                        }
                    }
                });
                menu.append(&item);
            }
            menu.show_all();
            more.set_popup(Some(&menu));
            actions.pack_end(&more, false, false, 0);
            row.pack_end(&actions, false, false, 0);
            self.task_preview
                .pack_start(&task_context(&row, &menu), false, false, 0);
        }
        let footer = gtk::Box::new(Horizontal, 4);
        let all = button("All tasks", "fa-btn-ghost");
        let weak = Rc::downgrade(self);
        all.connect_clicked(move |_| {
            if let Some(v) = weak.upgrade() {
                v.show_queue();
            }
        });
        footer.pack_start(&all, true, true, 0);
        let collapse = icon_button("pan-up-symbolic", "Hide task list", "fa-btn-ghost");
        let weak = Rc::downgrade(self);
        collapse.connect_clicked(move |_| {
            if let Some(v) = weak.upgrade() {
                v.toggle_tasks();
            }
        });
        footer.pack_end(&collapse, false, false, 0);
        self.task_preview.pack_start(&footer, false, false, 0);
        for child in self.task_preview.children() {
            child.show_all();
        }
    }
    fn task_row(self: &Rc<Self>, task: &Task, rank: Option<usize>, max: usize) -> gtk::EventBox {
        let row = gtk::Box::new(Vertical, 5);
        class(&row, "card-row");
        if (self.is_focus_mode() && self.timer.borrow().active == Some(task.id))
            || (!self.is_focus_mode() && self.progress_id.get() == Some(task.id))
        {
            class(&row, "active-row");
        } else if self.is_focus_mode()
            && task.bucket == "today"
            && rank.is_some_and(|rank| rank >= max)
        {
            class(&row, "waiting-row");
        }
        row.set_border_width(0);
        let top = gtk::Box::new(Horizontal, 5);
        let name =
            if let Some(rank) = rank.filter(|_| self.is_focus_mode() && task.bucket == "today") {
                format!("#{} {}", rank + 1, task.title)
            } else {
                task.title.clone()
            };
        let title = label(&name, "section-title");
        title.set_hexpand(true);
        title.set_max_width_chars(48);
        let open = gtk::Button::new();
        class(&open, "task-title-open");
        open.set_hexpand(true);
        open.add(&title);
        open.set_tooltip_text(Some("Open task details"));
        let id = task.id;
        let weak = Rc::downgrade(self);
        open.connect_clicked(move |_| {
            if let Some(v) = weak.upgrade() {
                v.task_details(id);
            }
        });
        top.pack_start(&open, true, true, 0);
        if self.is_focus_mode() {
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
        }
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
        if rank.is_some() && !task.scheduled_date.is_empty() {
            row.pack_start(
                &label(&format!("Scheduled · {}", task.scheduled_date), "hud-step"),
                false,
                false,
                0,
            );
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
                    "Start"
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
            (
                if self.progress_id.get() == Some(id) {
                    "Clear in progress"
                } else {
                    "Mark in progress"
                },
                9,
            ),
        ] {
            if action == 9 && self.is_focus_mode() {
                continue;
            }
            if action == 0 && task.bucket != "done" && !self.is_focus_mode() {
                continue;
            }
            let is_done = task.bucket == "done";
            let weak = Rc::downgrade(self);
            let activate = move || {
                if let Some(v) = weak.upgrade() {
                    match action {
                        0 => {
                            if is_done {
                                v.change(|s| s.move_bucket(id, "today"));
                                return;
                            }
                            let is_active = v.timer.borrow().active == Some(id);
                            if is_active {
                                v.toggle_timer();
                                v.refresh();
                            } else {
                                v.change(|s| s.focus(id));
                                v.timer.borrow_mut().running = true;
                                v.timer.borrow_mut().last = Instant::now();
                                v.refresh();
                            }
                        }
                        9 => v.mark_progress(if v.progress_id.get() == Some(id) {
                            None
                        } else {
                            Some(id)
                        }),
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
                                v.complete_task(id);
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
                if action == 0 && self.timer.borrow().active == Some(task.id) {
                    b.set_label(if self.timer.borrow().running {
                        "Pause"
                    } else {
                        "Start"
                    });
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
                    9 => text,
                    _ => "Delete task",
                });
                item.connect_activate(move |_| activate());
                menu.append(&item);
            }
        }
        menu.show_all();
        overflow.set_popup(Some(&menu));
        task_context(&row, &menu)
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
        self.notebook.set_current_page(Some(0));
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
    fn task_details(self: &Rc<Self>, id: i64) {
        let Ok(Some(task)) = self.store.borrow().get(id) else {
            return;
        };
        let images = match self.store.borrow().task_images(id) {
            Ok(images) => images,
            Err(error) => {
                self.fail(error);
                return;
            }
        };
        let dialog = gtk::Dialog::with_buttons(
            Some("Task details"),
            Some(&self.pet),
            gtk::DialogFlags::MODAL,
            &[
                ("Close", gtk::ResponseType::Close),
                ("Edit task", gtk::ResponseType::Accept),
            ],
        );
        dialog.set_default_size(460, 480);
        dialog.content_area().set_border_width(12);
        let content = gtk::Box::new(Vertical, 10);
        let add = |name: &str, value: &str| {
            let text = label(value, "hud-title");
            text.set_line_wrap(true);
            text.set_line_wrap_mode(pango::WrapMode::WordChar);
            text.set_max_width_chars(48);
            text.set_ellipsize(pango::EllipsizeMode::None);
            text.set_selectable(true);
            content.pack_start(&form_field(name, &text, None), false, false, 0);
        };
        add("Task", &task.title);
        add(
            "Status",
            match task.bucket.as_str() {
                "today" => "Today",
                "inbox" => "Inbox",
                "done" => "Completed",
                _ => &task.bucket,
            },
        );
        add(
            "Type",
            if task.kind == "major" {
                "Larger task"
            } else {
                "Quick task"
            },
        );
        add(
            "Scheduled date",
            if task.scheduled_date.is_empty() {
                "Not scheduled"
            } else {
                &task.scheduled_date
            },
        );
        if !task.due_time.is_empty() {
            add("Due time", &task.due_time);
        }
        if !task.next_step.is_empty() {
            add("Next step", &task.next_step);
        }
        let notes = gtk::TextView::new();
        notes.set_editable(false);
        notes.set_cursor_visible(false);
        notes.set_wrap_mode(gtk::WrapMode::WordChar);
        notes
            .buffer()
            .unwrap()
            .set_text(if task.description.is_empty() {
                "No notes"
            } else {
                &task.description
            });
        let media = crate::task_images::ImagePicker::readonly(&dialog, &notes, images);
        let notes_area = gtk::Box::new(Vertical, 6);
        notes_area.pack_start(&notes, false, false, 0);
        notes_area.pack_start(&media.widget, false, false, 0);
        content.pack_start(&form_field("Notes", &notes_area, None), false, false, 0);
        if let Ok(items) = self.store.borrow().subtasks(id)
            && !items.is_empty()
        {
            add(
                "Subtasks",
                &items
                    .iter()
                    .map(|item| format!("{} {}", if item.done { "[x]" } else { "[ ]" }, item.title))
                    .collect::<Vec<_>>()
                    .join("\n"),
            );
        }
        if let Ok(links) = self.store.borrow().links(id)
            && !links.is_empty()
        {
            let list = gtk::Box::new(Vertical, 3);
            for link in links {
                let open = button(&link.title, "fa-btn-ghost");
                open.set_tooltip_text(Some("Open linked BB thread"));
                open.connect_clicked(move |_| open_thread(&link.id));
                list.pack_start(&open, false, false, 0);
            }
            content.pack_start(&form_field("Linked threads", &list, None), false, false, 0);
        }
        if let Some(completed) = &task.completed_at {
            add("Completed", completed);
        }
        for (name, value) in [
            ("Problem", &task.done_problem),
            ("Solution", &task.done_solution),
            ("Action", &task.done_action),
        ] {
            if !value.is_empty() {
                add(name, value);
            }
        }
        dialog
            .content_area()
            .pack_start(&scroll(&content), true, true, 0);
        dialog.show_all();
        let edit = dialog.run() == gtk::ResponseType::Accept;
        dispose(dialog);
        if edit {
            self.edit_task(Some(id), false);
        }
    }
    fn edit_task(self: &Rc<Self>, id: Option<i64>, interrupt: bool) {
        self.edit_task_for(id, interrupt, None);
    }
    fn edit_task_for(self: &Rc<Self>, id: Option<i64>, interrupt: bool, day: Option<String>) {
        let interrupt = interrupt && self.is_focus_mode();
        let existing = id.and_then(|id| self.store.borrow().get(id).ok().flatten());
        let initial_images = match id.map(|id| self.store.borrow().task_images(id)).transpose() {
            Ok(images) => images.unwrap_or_default(),
            Err(error) => {
                self.fail(error);
                return;
            }
        };
        let dialog = self.dialog(if interrupt {
            "Interrupt task"
        } else if id.is_some() {
            "Edit task"
        } else {
            "New task"
        });
        class(&dialog, "task-editor");
        dialog.set_default_size(460, -1);
        dialog.set_resizable(false);
        let area = dialog.content_area();
        area.set_spacing(10);
        let heading = gtk::Box::new(Horizontal, 10);
        let intro = gtk::Box::new(Vertical, 3);
        intro.pack_start(
            &label(
                if interrupt {
                    "Interrupt task"
                } else if id.is_some() {
                    "Edit task"
                } else {
                    "New task"
                },
                "panel-heading",
            ),
            false,
            false,
            0,
        );
        heading.pack_start(&intro, true, true, 0);
        area.pack_start(&heading, false, false, 0);
        let title = gtk::Entry::new();
        title.set_widget_name("task-title-input");
        title.set_placeholder_text(Some("e.g. Review the release checklist"));
        title.set_activates_default(true);
        let step = gtk::Entry::new();
        step.set_placeholder_text(Some("Next action"));
        step.set_activates_default(true);
        let due = gtk::Entry::new();
        due.set_placeholder_text(Some("HH:MM"));
        due.set_activates_default(true);
        due.set_input_purpose(gtk::InputPurpose::Digits);
        let date = gtk::Entry::new();
        date.set_placeholder_text(Some("No date"));
        date.set_width_chars(12);
        date.set_activates_default(true);
        date.set_text(&day.unwrap_or_else(focus_anchor_core::calendar::today));
        let kind = gtk::ComboBoxText::new();
        kind.append(Some("support"), "Quick task");
        kind.append(Some("major"), "Larger task");
        kind.set_active_id(Some("support"));
        kind.set_hexpand(true);
        let bucket = gtk::ComboBoxText::new();
        bucket.append(Some("today"), "Today");
        bucket.append(Some("inbox"), "Inbox · later");
        bucket.set_active_id(Some("today"));
        bucket.set_hexpand(true);
        let buffer = gtk::TextBuffer::new(None::<&gtk::TextTagTable>);
        let description = gtk::TextView::with_buffer(&buffer);
        description.set_wrap_mode(gtk::WrapMode::WordChar);
        description.set_top_margin(8);
        description.set_bottom_margin(8);
        description.set_left_margin(8);
        description.set_right_margin(8);
        description.set_size_request(-1, 64);
        if let Some(task) = &existing {
            title.set_text(&task.title);
            step.set_text(&task.next_step);
            due.set_text(&task.due_time);
            date.set_text(&task.scheduled_date);
            kind.set_active_id(Some(&task.kind));
            bucket.set_active_id(Some(if task.bucket == "inbox" {
                "inbox"
            } else {
                "today"
            }));
            buffer.set_text(&task.description);
        }
        if id.is_none() && !interrupt {
            if date.text().as_str() > focus_anchor_core::calendar::today().as_str() {
                bucket.set_active_id(Some("inbox"));
            }
            let queue = bucket.clone();
            date.connect_changed(move |date| {
                if date.text().as_str() > focus_anchor_core::calendar::today().as_str() {
                    queue.set_active_id(Some("inbox"));
                }
            });
        }
        area.pack_start(&form_field("Task title", &title, None), false, false, 0);
        let choices = gtk::Box::new(Horizontal, 12);
        choices.set_homogeneous(true);
        if self.is_focus_mode() {
            choices.pack_start(&form_field("Task size", &kind, None), true, true, 0);
        }
        choices.pack_start(&form_field("Add to", &bucket, None), true, true, 0);
        bucket.set_sensitive(id.is_none() && !interrupt);
        if interrupt {
            bucket.set_active_id(Some("today"));
        }
        area.pack_start(&choices, false, false, 0);
        let dates = gtk::Box::new(Horizontal, 6);
        dates.pack_start(&date, true, true, 0);
        let picker = gtk::MenuButton::new();
        class(&picker, "fa-btn");
        picker.set_image(Some(&gtk::Image::from_icon_name(
            Some("x-office-calendar-symbolic"),
            gtk::IconSize::Menu,
        )));
        picker.set_tooltip_text(Some("Choose scheduled date"));
        let popover = gtk::Popover::new(Some(&picker));
        let calendar = gtk::Calendar::new();
        let initial = chrono::NaiveDate::parse_from_str(&date.text(), "%Y-%m-%d")
            .unwrap_or_else(|_| chrono::Local::now().date_naive());
        {
            use chrono::Datelike;
            calendar.select_month(initial.month0(), initial.year() as u32);
            calendar.select_day(initial.day());
        }
        popover.add(&calendar);
        calendar.show();
        picker.set_popover(Some(&popover));
        let selected_date = date.clone();
        let close = popover.clone();
        calendar.connect_day_selected(move |calendar| {
            let (y, m, d) = calendar.date();
            selected_date.set_text(&format!("{y:04}-{:02}-{d:02}", m + 1));
            close.popdown();
        });
        dates.pack_start(&picker, false, false, 0);
        area.pack_start(&form_field("Scheduled date", &dates, None), false, false, 0);
        let details = gtk::Expander::new(Some("More details · optional"));
        let fields = gtk::Box::new(Vertical, 8);
        fields.set_margin_top(6);
        fields.pack_start(&form_field("Next step", &step, None), false, false, 0);
        fields.pack_start(&form_field("Due time", &due, None), false, false, 0);
        details.add(&fields);
        details.set_expanded(
            existing
                .as_ref()
                .is_some_and(|t| !t.next_step.is_empty() || !t.due_time.is_empty()),
        );
        let image_picker =
            crate::task_images::ImagePicker::new(&dialog, &description, initial_images);
        let notes = gtk::Box::new(Vertical, 4);
        class(&notes, "notes-editor");
        notes.pack_start(&scroll(&description), false, false, 0);
        notes.pack_start(&image_picker.widget, false, false, 0);
        area.pack_start(
            &form_field(
                "Notes",
                &notes,
                Some("Write a note or paste an image · Ctrl+V"),
            ),
            false,
            false,
            0,
        );
        area.pack_start(&details, false, false, 0);
        let error = label("", "form-error");
        error.set_line_wrap(true);
        error.set_ellipsize(pango::EllipsizeMode::None);
        error.set_no_show_all(true);
        area.pack_start(&error, false, false, 0);
        if let Some(button) = dialog
            .widget_for_response(gtk::ResponseType::Accept)
            .and_then(|w| w.downcast::<gtk::Button>().ok())
        {
            button.set_label(if interrupt {
                "Start task"
            } else if id.is_some() {
                "Save changes"
            } else {
                "Add task"
            });
        }
        let form = gtk::Box::new(Vertical, 10);
        for child in area.children() {
            area.remove(&child);
            form.pack_start(&child, false, false, 0);
        }
        let body = gtk::ScrolledWindow::new(None::<&gtk::Adjustment>, None::<&gtk::Adjustment>);
        body.set_policy(gtk::PolicyType::Never, gtk::PolicyType::Automatic);
        body.set_propagate_natural_height(true);
        let available = gdk::Display::default()
            .and_then(|display| display.primary_monitor().or_else(|| display.monitor(0)))
            .map_or(600, |monitor| {
                (monitor.workarea().height() - 140).clamp(280, 760)
            });
        body.set_max_content_height(available);
        body.add(&form);
        area.pack_start(&body, true, true, 0);
        dialog.connect_key_press_event(|dialog, event| {
            if event.state().contains(gdk::ModifierType::CONTROL_MASK)
                && matches!(
                    event.keyval(),
                    gdk::keys::constants::Return | gdk::keys::constants::KP_Enter
                )
            {
                dialog.response(gtk::ResponseType::Accept);
                return glib::Propagation::Stop;
            }
            glib::Propagation::Proceed
        });
        dialog.show_all();
        title.grab_focus();
        while dialog.run() == gtk::ResponseType::Accept {
            error.hide();
            title.style_context().remove_class("invalid");
            date.style_context().remove_class("invalid");
            due.style_context().remove_class("invalid");
            if title.text().trim().is_empty() {
                error.set_text("Enter a task title to continue.");
                error.show();
                class(&title, "invalid");
                title.grab_focus();
                continue;
            }
            if focus_anchor_core::calendar::validate_date(date.text().trim()).is_err() {
                error.set_text("Choose a valid date or use YYYY-MM-DD.");
                error.show();
                class(&date, "invalid");
                date.grab_focus();
                continue;
            }
            if !due.text().trim().is_empty()
                && chrono::NaiveTime::parse_from_str(due.text().trim(), "%H:%M").is_err()
            {
                details.set_expanded(true);
                error.set_text("Enter the due time as HH:MM, for example 14:00.");
                error.show();
                class(&due, "invalid");
                due.grab_focus();
                continue;
            }
            let result = {
                let mut s = self.store.borrow_mut();
                let kind = kind.active_id().unwrap_or_else(|| "support".into());
                let bucket = bucket.active_id().unwrap_or_else(|| "today".into());
                s.with_images(&image_picker.images.borrow(), |s| {
                    if let Some(id) = id {
                        s.edit(
                            id,
                            &title.text(),
                            &kind,
                            &step.text(),
                            &text(&buffer),
                            &due.text(),
                        )?;
                        s.schedule_task(id, date.text().trim())?;
                        Ok((id, ()))
                    } else {
                        let id = s.add_on(
                            &title.text(),
                            &kind,
                            &bucket,
                            &step.text(),
                            &text(&buffer),
                            &due.text(),
                            interrupt,
                            date.text().trim(),
                        )?;
                        Ok((id, ()))
                    }
                })
            };
            match result {
                Ok(()) => {
                    self.refresh();
                    if interrupt {
                        self.timer.borrow_mut().running = true;
                        self.timer.borrow_mut().last = Instant::now();
                        self.update_timer_label();
                    }
                    break;
                }
                Err(e) => {
                    error.set_text(&e.to_string());
                    error.show();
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
        page.pack_start(&form_field("Mode", &self.mode, Some("Focus timer for timed work; Task list for tasks without a timer. Applies immediately.")), false, false, 0);
        let width = gtk::SpinButton::with_range(280.0, 440.0, 20.0);
        width.set_value(
            self.prefs.borrow()["width"]
                .as_i64()
                .unwrap_or(320)
                .clamp(280, 440) as f64,
        );
        let weak = Rc::downgrade(self);
        width.connect_value_changed(move |width| {
            if let Some(v) = weak.upgrade() {
                let size = width.value_as_int().clamp(280, 440);
                v.prefs.borrow_mut()["width"] = json!(size);
                v.companion.set_size_request(size, -1);
                v.pet.resize(1, 1);
                v.persist();
            }
        });
        page.pack_start(
            &form_field(
                "Panel width",
                &width,
                Some("280–440 pixels. Changes apply immediately."),
            ),
            false,
            false,
            0,
        );
        let startup = gtk::CheckButton::with_label("Open Anchor at login");
        startup.set_active(desktop::autostart_enabled());
        startup.set_tooltip_text(Some(
            "Start Anchor automatically when you sign in to your desktop. Applies immediately.",
        ));
        let weak = Rc::downgrade(self);
        startup.connect_toggled(move |button| {
            let enabled = button.is_active();
            let actual = desktop::autostart_enabled();
            if enabled == actual {
                return;
            }
            if let Err(error) = desktop::set_autostart(enabled) {
                button.set_active(actual);
                if let Some(v) = weak.upgrade() {
                    v.fail(error);
                }
                return;
            }
            if let Some(v) = weak.upgrade()
                && let Err(error) = v
                    .store
                    .borrow()
                    .set("autostart", if enabled { "1" } else { "0" })
            {
                v.fail(error);
            }
        });
        page.pack_start(&startup, false, false, 0);
        let motion = gtk::CheckButton::with_label("Animate working indicator");
        motion.set_active(self.activity_motion.get());
        motion.set_tooltip_text(Some(
            "Small character animation while working. Respects the desktop animation preference.",
        ));
        let weak = Rc::downgrade(self);
        motion.connect_toggled(move |motion| {
            if let Some(v) = weak.upgrade() {
                if let Err(error) = v.store.borrow().set(
                    "activity_animation",
                    if motion.is_active() { "1" } else { "0" },
                ) {
                    v.fail(error);
                    return;
                }
                v.activity_motion.set(motion.is_active());
                v.update_working_markers(0);
            }
        });
        page.pack_start(&motion, false, false, 0);
        let focus_fields = gtk::Box::new(Vertical, 10);
        page.pack_start(&focus_fields, false, false, 0);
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
            focus_fields.pack_start(&label(name, "hud-step"), false, false, 0);
            let entry = gtk::Entry::new();
            entry.set_text(&self.store.borrow().setting(key));
            focus_fields.pack_start(&entry, false, false, 0);
            fields.push((key, entry));
        }
        let guard = gtk::CheckButton::with_label("Detour Guard");
        guard.set_active(self.store.borrow().setting("guard_enabled") == "1");
        focus_fields.pack_start(&guard, false, false, 0);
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
        focus_fields.pack_start(&save, false, false, 0);
        focus_fields.show_all();
        focus_fields.set_no_show_all(true);
        focus_fields.set_visible(self.is_focus_mode());
        self.mode.connect_changed(move |mode| {
            focus_fields.set_visible(mode.active_id().as_deref() != Some("tasks"))
        });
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
        page.pack_start(
            &label("Keyboard shortcuts", "section-title"),
            false,
            false,
            12,
        );
        page.pack_start(
            &label("While Anchor is focused", "field-hint"),
            false,
            false,
            0,
        );
        for (key, action) in [
            ("Ctrl+N", "Add task"),
            ("Ctrl+1", "Tasks"),
            ("Ctrl+2", "Activity"),
            ("Ctrl+3", "Calendar"),
            ("Ctrl+,", "Settings"),
            ("Esc", "Close window / collapse panels"),
        ] {
            let row = gtk::Box::new(Horizontal, 12);
            row.pack_start(&label(action, "hud-step"), true, true, 0);
            row.pack_end(&label(key, "hud-step"), false, false, 0);
            page.pack_start(&row, false, false, 0);
        }
        self.notebook
            .append_page(&scroll(&page), Some(&gtk::Label::new(Some("Settings"))));
    }
    fn load_saved_pet(&self) {
        *self.animation.borrow_mut() = None;
        self.image.hide();
        self.pet_slot.hide();
        self.import.hide();
        self.sync_companion_layout();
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
        let title = pet.map(|p| p.name.as_str()).unwrap_or("None");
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
                    if self.show_pet.is_active() {
                        self.load_saved_pet();
                    } else {
                        self.show_pet.set_active(true);
                    }
                }
                None => {
                    self.prefs.borrow_mut()["petMode"] = json!("none");
                    self.show_pet.set_active(false);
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
        self.quick_menu(event);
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
        let status = self.working_marker(kind);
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
    fn show_calendar(self: &Rc<Self>) {
        self.show_queue();
        self.notebook.set_current_page(Some(4));
        self.refresh_calendar();
    }
    fn refresh_calendar(self: &Rc<Self>) {
        let (year, month, day) = self.calendar.date();
        let date = format!("{year:04}-{:02}-{day:02}", month + 1);
        let prefix = &date[..7];
        self.calendar.clear_marks();
        if let Ok(counts) = self.store.borrow().calendar_counts(prefix) {
            for date in counts.keys() {
                if let Ok(day) = date[8..].parse() {
                    self.calendar.mark_day(day);
                }
            }
        }
        clear(&self.calendar_list);
        let toolbar = gtk::Box::new(Horizontal, 6);
        toolbar.pack_start(&label(&date, "section-title"), true, true, 0);
        let add = icon_button("list-add-symbolic", "Add task on this date", "fa-btn-ghost");
        let weak = Rc::downgrade(self);
        let selected = date.clone();
        add.connect_clicked(move |_| {
            if let Some(v) = weak.upgrade() {
                v.edit_task_for(None, false, Some(selected.clone()));
            }
        });
        toolbar.pack_end(&add, false, false, 0);
        self.calendar_list.pack_start(&toolbar, false, false, 0);
        let tasks = self.store.borrow().calendar_tasks(&date);
        match tasks {
            Ok(tasks) => {
                if tasks.is_empty() {
                    self.calendar_list.pack_start(
                        &label("No tasks on this date", "hud-step"),
                        false,
                        false,
                        12,
                    );
                }
                for task in tasks {
                    self.calendar_list.pack_start(
                        &self.task_row(&task, None, usize::MAX),
                        false,
                        false,
                        0,
                    );
                }
            }
            Err(error) => self.fail(error),
        }
        self.calendar_list.show_all();
    }
    fn quick_menu(self: &Rc<Self>, event: &gdk::EventButton) {
        let menu = gtk::Menu::new();
        for (title, action) in [
            ("Add task", 0),
            ("Tasks", 1),
            ("Calendar", 2),
            ("Activity", 3),
            ("Settings", 5),
            ("Quit Anchor", 6),
        ] {
            let item = gtk::MenuItem::with_label(title);
            let weak = Rc::downgrade(self);
            item.connect_activate(move |_| {
                if let Some(v) = weak.upgrade() {
                    match action {
                        0 => v.capture(),
                        1 => v.show_queue(),
                        2 => v.show_calendar(),
                        3 => {
                            v.show_queue();
                            v.notebook.set_current_page(Some(3));
                        }
                        4 => v.choose_pet(),
                        5 => {
                            v.show_queue();
                            v.notebook.set_current_page(Some(5));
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

    fn toggle_activity(self: &Rc<Self>) {
        self.expanded.set(!self.expanded.get());
        if self.expanded.get() {
            self.controls_open.set(true);
            self.sync_companion_layout();
            self.tasks_expanded.set(false);
            self.prefs.borrow_mut()["tasksExpanded"] = json!(false);
            self.refresh_task_preview();
            self.persist();
        }
        self.refresh_pet_cards();
    }
    fn refresh_pet_cards(self: &Rc<Self>) {
        clear(&self.pet_cards);
        clear(&self.live_status);
        let list = self.sessions.borrow();
        let live = list
            .iter()
            .filter(|session| matches!(session.status.as_str(), "running" | "waiting"))
            .collect::<Vec<_>>();
        self.live_status
            .set_visible(!live.is_empty() && !self.expanded.get());
        if let Some(session) = live.first() {
            let summary = gtk::Button::new();
            class(&summary, "live-agent");
            let row = gtk::Box::new(Horizontal, 6);
            row.pack_start(&crate::icons::source(&session.source), false, false, 0);
            let marker = self.working_marker(&session.status);
            row.pack_start(&marker, false, false, 0);
            row.reorder_child(&marker, 0);
            let title = label(&session.title, "hud-step");
            title.set_hexpand(true);
            title.set_max_width_chars(30);
            row.pack_start(&title, true, true, 0);
            if live.len() > 1 {
                row.pack_end(
                    &label(&format!("+{}", live.len() - 1), "hud-step"),
                    false,
                    false,
                    0,
                );
            }
            summary.add(&row);
            summary.set_tooltip_text(Some(&format!(
                "{} · {} · click for Activity",
                session.source, session.title
            )));
            let weak = Rc::downgrade(self);
            summary.connect_clicked(move |_| {
                if let Some(view) = weak.upgrade() {
                    view.toggle_activity();
                }
            });
            self.live_status.pack_start(&summary, true, true, 0);
            for child in self.live_status.children() {
                child.show_all();
            }
        }
        let active = list
            .iter()
            .filter(|s| s.status == "running" || s.status == "waiting")
            .count();
        self.activity
            .set_label(&if active == 0 || self.compact_pet() {
                "Activity".to_owned()
            } else {
                format!("Activity {active}")
            });
        self.activity.set_tooltip_text(Some(&format!(
            "Activity · {active} active sessions · Ctrl+2"
        )));
        self.pet_cards.set_visible(self.expanded.get());
        Self::disclosure_state(&self.activity, self.expanded.get());
        self.panel.set_no_show_all(true);
        self.panel.set_visible(
            self.pet_slot.get_visible()
                || self.shell.get_visible()
                || self.live_status.get_visible()
                || self.progress_marker.get_visible()
                || self.task_preview.get_visible()
                || self.expanded.get(),
        );
        self.pet.set_visible(!self.no_pet);
        if !self.expanded.get() {
            return;
        }
        let visible = list
            .iter()
            .filter(|session| matches!(session.status.as_str(), "running" | "waiting"))
            .take(3);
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
        drop(list);
        let all = button("All activity", "fa-btn-ghost");
        let weak = Rc::downgrade(self);
        all.connect_clicked(move |_| {
            if let Some(v) = weak.upgrade() {
                v.expanded.set(false);
                v.refresh_pet_cards();
                v.show_queue();
                v.notebook.set_current_page(Some(3));
            }
        });
        let footer = gtk::Box::new(Horizontal, 6);
        class(&footer, "activity-footer");
        if active == 0 {
            footer.pack_start(&label("No active agents", "hud-step"), true, true, 0);
            footer.pack_end(&all, false, false, 0);
        } else {
            footer.pack_start(&all, false, false, 0);
        }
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
        if active > 0 {
            footer.pack_end(&collapse, false, false, 0);
        }
        self.pet_cards.pack_start(&footer, false, false, 0);
        for child in self.pet_cards.children() {
            child.show_all();
        }
        self.pet_cards.set_visible(self.expanded.get());
        if self.no_pet {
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
        let status = self
            .status_filter
            .active_id()
            .unwrap_or_else(|| "all".into());
        for session in items
            .iter()
            .filter(|s| {
                (filter == "all"
                    || (filter == "running" && s.status == "running")
                    || filter == s.source)
                    && (status == "all" || status == s.status)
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
        let date = chrono::Local::now().format("%d %b").to_string();
        let compact_date = chrono::Local::now().format("%d %b").to_string();
        if self.compact_date.text().as_str() != compact_date {
            self.compact_date.set_text(&compact_date);
        }
        if self.date_label.text().as_str() != date {
            self.date_label.set_text(&date);
        }
        self.banner.set_visible(!self.banner.text().is_empty());
        let timer = self.timer.borrow();
        let text = format!("{:02}:{:02}", timer.remaining / 60, timer.remaining % 60);
        if self.time.text().as_str() != text {
            self.time.set_text(&text);
        }
        let tip = if timer.running {
            "Pause task"
        } else {
            "Start task"
        };
        self.toggle
            .set_label(if timer.running { "Pause" } else { "Start" });
        if self.toggle.tooltip_text().as_deref() != Some(tip) {
            self.toggle.set_tooltip_text(Some(tip));
            self.toggle.set_image(Some(&gtk::Image::from_icon_name(
                Some(if timer.running {
                    "media-playback-pause-symbolic"
                } else {
                    "media-playback-start-symbolic"
                }),
                gtk::IconSize::Menu,
            )));
        }
        self.ongoing.set_visible(
            timer.active.is_some() && self.mode.active_id().as_deref() != Some("tasks"),
        );
        let status = format!(
            "{} · {text}",
            if timer.running {
                "In progress"
            } else {
                "Ready"
            }
        );
        if self.ongoing.text().as_str() != status {
            self.ongoing.set_text(&status);
        }
    }
    fn toggle_timer(&self) {
        if !self.is_focus_mode() {
            return;
        }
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
        self.detour_guard.borrow_mut().reset_detour();
        self.overlay.hide();
    }
    fn guard(self: &Rc<Self>) {
        if !self.is_focus_mode() {
            self.detour_guard.borrow_mut().reset_detour();
            self.overlay.hide();
            return;
        }
        self.guard_window(desktop::active(), self.started.elapsed().as_secs_f64());
    }
    fn guard_window(&self, window: Option<desktop::WindowInfo>, now: f64) {
        use focus_anchor_core::{GuardConfig, GuardState, WindowInfo};
        let config = {
            let store = self.store.borrow();
            GuardConfig {
                enabled: store.setting("guard_enabled") == "1",
                chat_detour_seconds: store.number("chat_detour_seconds", 120) as i64,
                entertainment_detour_seconds: store.number("entertainment_detour_seconds", 20)
                    as i64,
                chat_keywords: store
                    .setting("chat_keywords")
                    .split(',')
                    .map(|word| word.trim().to_lowercase())
                    .filter(|word| !word.is_empty())
                    .collect(),
                entertainment_keywords: store
                    .setting("entertainment_keywords")
                    .split(',')
                    .map(|word| word.trim().to_lowercase())
                    .filter(|word| !word.is_empty())
                    .collect(),
            }
        };
        let active =
            window.map(|window| WindowInfo::new(window.id as i64, &window.class, &window.title));
        let readable = active.is_some();
        let own = active.as_ref().is_some_and(|window| {
            let class = window.wm_class.to_lowercase();
            class.contains("focus-anchor") || class.contains("achor")
        });
        let enabled = config.enabled;
        let running = self.timer.borrow().running;
        let result = {
            let mut guard = self.detour_guard.borrow_mut();
            guard.update_config(config);
            guard.tick(now, active, own, self.timer.borrow().running)
        };
        if result.work_window_changed
            && let Some(window) = &result.window
            && let Some(id) = self.timer.borrow().active
            && let Err(error) =
                self.store
                    .borrow()
                    .work_window(id, window.window_id as u32, &window.title)
        {
            self.fail(error);
        }
        match result.state {
            GuardState::TriggerOverlay => {
                self.guard_status.set_text("Return to your task");
                self.show_detour(if result.category == "chat" {
                    "Chat grace period ended."
                } else {
                    "Distraction grace period ended."
                });
            }
            GuardState::Detour => {
                let seconds = result.remaining_seconds.max(0);
                self.guard_status.set_text(&format!(
                    "{} · {:02}:{:02} left",
                    if result.category == "chat" {
                        "Chat"
                    } else {
                        "Distraction"
                    },
                    seconds / 60,
                    seconds % 60
                ));
            }
            GuardState::Work => {
                self.overlay.hide();
                self.guard_status.set_text(if !enabled {
                    "Guard off"
                } else if running {
                    "Guard active"
                } else {
                    "Guard paused"
                });
            }
            GuardState::Snoozed => {
                self.overlay.hide();
                self.guard_status.set_text(&format!(
                    "Snoozed · {:02}:{:02}",
                    result.remaining_seconds / 60,
                    result.remaining_seconds % 60
                ));
            }
            GuardState::Idle => {
                if !enabled || !running || !readable {
                    self.overlay.hide();
                    self.guard_status.set_text(if !enabled {
                        "Guard off"
                    } else if !running {
                        "Guard paused"
                    } else {
                        "Cannot read active window"
                    });
                }
            }
        }
        let warning = matches!(
            result.state,
            GuardState::Detour | GuardState::TriggerOverlay
        ) || (!readable && enabled && running);
        self.guard_status
            .set_visible(self.is_focus_mode() && (warning || result.state == GuardState::Snoozed));
        self.guard_indicator.set_tooltip_text(Some(&format!(
            "{} · click for Settings",
            self.guard_status.text()
        )));
        if let Some(accessible) = self.guard_indicator.accessible() {
            gtk::atk::prelude::AtkObjectExt::set_name(
                &accessible,
                &format!(
                    "Focus monitoring: {}. Open Settings",
                    self.guard_status.text()
                ),
            );
        }
        if warning {
            class(&self.guard_status, "guard-warning");
        } else {
            self.guard_status
                .style_context()
                .remove_class("guard-warning");
        }
        self.guard_status.set_tooltip_text(Some(if !readable {
            "Window title unavailable. On Wayland, the focused app must expose desktop accessibility. Anchor cannot inspect every app or browser URL."
        } else { "Monitors window/tab titles. Chat: 2 min; distractions: 20 sec by default. Keywords and grace periods are in Settings." }));
    }
    fn show_detour(&self, reason: &str) {
        self.overlay_message
            .set_text(&format!("{}\n{reason}", self.title.text()));
        self.overlay.show_all();
        self.overlay.present();
    }
    fn snooze_guard(&self) {
        self.detour_guard
            .borrow_mut()
            .snooze(self.started.elapsed().as_secs_f64(), 120);
        self.overlay.hide();
        self.guard_status.set_text("Snoozed · 02:00");
    }
    fn complete_task(self: &Rc<Self>, id: i64) {
        let restore = {
            let store = self.store.borrow();
            store
                .active()
                .ok()
                .flatten()
                .is_some_and(|task| task.id == id)
                && store
                    .conn
                    .query_row("SELECT COUNT(*) FROM interrupt_stack", [], |row| {
                        row.get::<_, i64>(0)
                    })
                    .unwrap_or(0)
                    > 0
        };
        let result = self.store.borrow_mut().complete(id);
        match result {
            Ok(()) => {
                self.pet_motion
                    .borrow_mut()
                    .completed(self.started.elapsed().as_secs_f64());
                self.refresh();
                if restore && self.mode.active_id().as_deref() != Some("tasks") {
                    self.return_work();
                }
            }
            Err(error) => self.fail(error),
        }
    }

    fn timebox_finished(self: &Rc<Self>) {
        let Some(task) = self.store.borrow().active().ok().flatten() else {
            return;
        };
        let dialog = gtk::Dialog::with_buttons(
            Some("Timebox finished"),
            Some(&self.pet),
            gtk::DialogFlags::MODAL,
            &[
                ("Pause", gtk::ResponseType::Cancel),
                ("Next task", gtk::ResponseType::Other(1)),
                ("Continue 15 min", gtk::ResponseType::Accept),
            ],
        );
        dialog.set_default_size(420, 180);
        dialog.content_area().set_border_width(16);
        dialog.content_area().set_spacing(10);
        dialog
            .content_area()
            .pack_start(&label(&task.title, "section-title"), false, false, 0);
        let step = gtk::Entry::new();
        step.set_placeholder_text(Some("Leave a next step"));
        step.set_text(&task.next_step);
        dialog.content_area().pack_start(&step, false, false, 0);
        if let Some(button) = dialog.widget_for_response(gtk::ResponseType::Accept) {
            class(&button, "fa-btn-primary");
        }
        let weak = Rc::downgrade(self);
        dialog.connect_response(move |dialog, response| {
            if let Some(view) = weak.upgrade() {
                let current = view.timer.borrow().active;
                if current != Some(task.id) {
                    dispose(dialog.clone());
                    return;
                }
                if response == gtk::ResponseType::Accept || response == gtk::ResponseType::Other(1)
                {
                    let result = view.store.borrow().edit(
                        task.id,
                        &task.title,
                        &task.kind,
                        &step.text(),
                        &task.description,
                        &task.due_time,
                    );
                    if let Err(error) = result {
                        view.fail(error);
                    }
                    if response == gtk::ResponseType::Accept {
                        let mut timer = view.timer.borrow_mut();
                        timer.remaining = 15 * 60;
                        timer.running = true;
                        timer.last = Instant::now();
                        drop(timer);
                        view.banner.set_text("");
                        view.refresh();
                    } else {
                        view.rotate();
                    }
                }
            }
            dispose(dialog.clone());
        });
        dialog.show_all();
        dialog.present();
    }

    fn disclosure_state(button: &gtk::Button, expanded: bool) {
        if expanded {
            class(button, "selected");
        } else {
            button.style_context().remove_class("selected");
        }
        if let Some(toggle) = button.downcast_ref::<gtk::ToggleButton>() {
            toggle.set_active(expanded);
        }
    }
    fn working_marker(&self, status: &str) -> gtk::Label {
        let (text, name) = match status {
            "running" => ("[>]", "Working"),
            "waiting" => ("[?]", "Needs input"),
            "error" => ("[!]", "Failed"),
            _ => ("[-]", "Inactive"),
        };
        let marker = label(text, "state-marker");
        marker.set_width_chars(5);
        marker.set_max_width_chars(5);
        marker.set_tooltip_text(Some(name));
        class(&marker, &format!("status-{status}"));
        if let Some(accessible) = marker.accessible() {
            gtk::atk::prelude::AtkObjectExt::set_name(&accessible, name);
        }
        if status == "running" {
            self.working_markers.borrow_mut().push(marker.downgrade());
        }
        marker
    }
    fn working_motion_enabled(&self) -> bool {
        self.activity_motion.get()
            && gtk::Settings::default().is_none_or(|settings| settings.is_gtk_enable_animations())
    }
    fn update_working_markers(&self, frame: usize) {
        let frames = ["[>  ]", "[ > ]", "[  >]", "[ < ]"];
        let enabled = self.working_motion_enabled();
        let focus_running = self.timer.borrow().running;
        let mut primary = focus_running && self.focus_working.is_drawable();
        let focus_text = if primary && enabled {
            frames[frame % frames.len()]
        } else if focus_running {
            "[>]"
        } else {
            "[ ]"
        };
        if self.focus_working.text().as_str() != focus_text {
            self.focus_working.set_text(focus_text);
        }
        if let Some(accessible) = self.focus_working.accessible() {
            gtk::atk::prelude::AtkObjectExt::set_name(
                &accessible,
                if focus_running { "Working" } else { "Paused" },
            );
        }
        self.working_markers.borrow_mut().retain(|weak| {
            let Some(marker) = weak.upgrade() else {
                return false;
            };
            let text = if enabled && !primary && marker.is_drawable() {
                primary = true;
                frames[frame % frames.len()]
            } else {
                "[>]"
            };
            if marker.text().as_str() != text {
                marker.set_text(text);
            }
            true
        });
    }
    fn tick_interval(&self) -> Duration {
        let visible_work = (self.timer.borrow().running && self.focus_working.is_drawable())
            || self
                .working_markers
                .borrow()
                .iter()
                .filter_map(glib::WeakRef::upgrade)
                .any(|marker| marker.is_drawable());
        Duration::from_millis(if visible_work && self.working_motion_enabled() {
            320
        } else {
            1000
        })
    }
    fn schedule_tick(self: &Rc<Self>) {
        let weak = Rc::downgrade(self);
        glib::timeout_add_local_once(self.tick_interval(), move || {
            if let Some(view) = weak.upgrade() {
                view.tick();
                view.schedule_tick();
            }
        });
    }
    fn tick(self: &Rc<Self>) {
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
        self.update_working_markers((self.started.elapsed().as_millis() / 320) as usize);
        let finished = self.timer.borrow_mut().advance(Instant::now());
        if finished {
            self.banner
                .set_text("Timebox finished. Take a break or continue.");
            self.timebox_finished();
        }
        self.update_timer_label();
        let state = self.pet_motion.borrow_mut().update(
            &self.sessions.borrow(),
            self.timer.borrow().running
                || (!self.is_focus_mode() && self.progress_id.get().is_some()),
            self.started.elapsed().as_secs_f64(),
        );
        let row = state.row();
        if let Some(animation) = self.animation.borrow_mut().as_mut() {
            let changed = row != animation.last_row;
            if changed {
                animation.index = 0;
                animation.last_row = row;
                animation.last_frame = Instant::now();
            } else if self.prefs.borrow()["animate"] != false
                && animation.last_frame.elapsed().as_millis()
                    >= state.frame_ms(animation.index, animation.sprite.frame_count(row)) as u128
            {
                animation.last_frame += Duration::from_millis(
                    state.frame_ms(animation.index, animation.sprite.frame_count(row)),
                );
                animation.index = (animation.index + 1) % animation.sprite.frame_count(row);
                if animation.last_frame.elapsed() > Duration::from_millis(500) {
                    animation.last_frame = Instant::now();
                }
            }
            let frame = animation.sprite.frame(row, animation.index);
            if self.image.pixbuf().as_ref() != Some(frame) {
                self.image.set_from_pixbuf(Some(frame));
            }
            if changed {
                self.image.set_tooltip_text(Some(&format!(
                    "{} · drag to move · click for actions",
                    state.label()
                )));
            }
        }
        if self.last_housekeeping.get().elapsed() >= Duration::from_secs(1) {
            self.last_housekeeping.set(Instant::now());
            self.guard();
            self.persist();
        }
    }
    fn restore_positions(&self) {
        if let Some(display) = gdk::Display::default() {
            let prefs = self.prefs.borrow();
            let saved = prefs["x"]
                .as_i64()
                .zip(prefs["y"].as_i64())
                .map(|(x, y)| (x as i32, y as i32));
            let monitor = saved
                .and_then(|(x, y)| display.monitor_at_point(x, y))
                .or_else(|| display.primary_monitor())
                .or_else(|| display.monitor(0));
            if let Some(monitor) = monitor {
                let area = monitor.workarea();
                let width = self.pet.size().0.max(252);
                let height = self.pet.size().1.max(100);
                let (x, y) = saved.unwrap_or((
                    area.x() + area.width() - width - 20,
                    area.y() + area.height() - height - 20,
                ));
                self.pet.move_(
                    x.clamp(area.x(), (area.x() + area.width() - width).max(area.x())),
                    y.clamp(area.y(), (area.y() + area.height() - height).max(area.y())),
                );
            }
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
        self.overlay.hide();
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
            "CALENDAR" => self.show_calendar(),
            "CAPTURE" => self.capture(),
            "SELA" => self.interrupt(),
            "PETS" => {
                self.show_queue();
                self.notebook.set_current_page(Some(5));
            }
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
        fn settle_activity_capture(view: &View, dir: &Path) {
            let loop_ = glib::MainLoop::new(None, false);
            let stop = loop_.clone();
            glib::timeout_add_local_once(Duration::from_millis(200), move || stop.quit());
            loop_.run();
            let _ = view.screenshot(&dir.join("activity-unified.png"));
        }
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
        self.mode.set_active_id(Some("focus"));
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
                    ("Queue pages", v.notebook.n_pages() == 6),
                    (
                        "Mode selector is in Settings, outside the companion",
                        v.mode.toplevel().as_ref() == Some(v.queue.upcast_ref()),
                    ),
                    ("BB, Codex, and Claude icons", crate::icons::available()),
                    (
                        "One compact floating window",
                        v.hud == v.pet && v.pet.size().0 <= 460,
                    ),
                    (
                        "No pet is rendered",
                        v.animation.borrow().is_none() && !v.pet_slot.is_visible(),
                    ),
                ];
                checks.push((
                    "Working thread stays visible above collapsed Activity",
                    v.live_status.is_visible() && !v.live_status.children().is_empty(),
                ));
                checks.push(("Thread tray starts collapsed", !v.pet_cards.is_visible()));
                v.activity.emit_clicked();
                checks.push(("Running cards", v.pet_cards.children().len() >= 2));
                checks.push((
                    "Tasks and Activity navigation are both visible",
                    v.tasks_toggle.is_drawable()
                        && v.activity.is_drawable()
                        && v.activity.parent().as_ref() == Some(v.navigation.upcast_ref()),
                ));
                checks.push((
                    "Activity selection reflects its open panel",
                    v.activity.style_context().has_class("selected")
                        && !v.tasks_toggle.style_context().has_class("selected"),
                ));
                let system = gtk::Settings::default().unwrap();
                let system_motion = system.is_gtk_enable_animations();
                system.set_gtk_enable_animations(true);
                let motion = v.activity_motion.replace(true);
                v.update_working_markers(0);
                let first = v
                    .working_markers
                    .borrow()
                    .iter()
                    .filter_map(glib::WeakRef::upgrade)
                    .find(|marker| marker.is_drawable() && marker.text() == "[>  ]");
                let initial_width = v.pet.size().0;
                v.update_working_markers(1);
                checks.push((
                    "Visible working indicator animates without changing width",
                    first
                        .as_ref()
                        .is_some_and(|marker| marker.text() == "[ > ]")
                        && v.pet.size().0 == initial_width,
                ));
                v.activity_motion.set(false);
                v.update_working_markers(2);
                checks.push((
                    "Turning off animation preserves a static working state",
                    first.as_ref().is_some_and(|marker| marker.text() == "[>]")
                        && v.tick_interval() == Duration::from_millis(1000),
                ));
                v.activity_motion.set(true);
                system.set_gtk_enable_animations(false);
                v.update_working_markers(2);
                checks.push((
                    "Desktop reduced motion suppresses working animation",
                    first.as_ref().is_some_and(|marker| marker.text() == "[>]")
                        && v.tick_interval() == Duration::from_millis(1000),
                ));
                system.set_gtk_enable_animations(system_motion);
                v.activity_motion.set(motion);

                let previous_sessions = v.sessions.borrow().clone();
                v.sessions.borrow_mut().clear();
                v.refresh_pet_cards();
                settle_layout();
                checks.push((
                    "Empty Activity uses one compact row without a duplicate heading",
                    v.pet_cards.children().len() == 1 && v.pet_cards.allocated_height() <= 40,
                ));
                let _ = v.screenshot(&dir.join("activity-empty.png"));
                *v.sessions.borrow_mut() = previous_sessions;
                v.refresh_pet_cards();
                checks.push((
                    "BB card has its content",
                    v.pet_cards
                        .children()
                        .iter()
                        .filter_map(|widget| widget.downcast_ref::<gtk::Button>())
                        .any(|button| button.child().is_some_and(|widget| widget.is::<gtk::Box>())),
                ));
                checks.push((
                    "Expanded Activity shares the controls surface without a duplicate summary",
                    !v.live_status.is_visible()
                        && v.pet_cards.parent().as_ref() == Some(v.panel.upcast_ref())
                        && v.shell.parent().as_ref() == Some(v.head_content.upcast_ref()),
                ));
                checks.push((
                    "Bell opens thread tray",
                    v.pet_cards.is_visible()
                        && v.pet_cards
                            .children()
                            .iter()
                            .all(gtk::prelude::WidgetExt::is_visible),
                ));
                settle_activity_capture(&v, &dir);
                v.activity.emit_clicked();
                checks.push(("Bell collapses thread tray", !v.pet_cards.is_visible()));
                v.activity.emit_clicked();
                v.toggle.emit_clicked();
                checks.push(("Timer starts", v.timer.borrow().running));
                v.toggle.emit_clicked();
                checks.push(("Timer pauses", !v.timer.borrow().running));
                v.timebox_finished();
                for window in gtk::Window::list_toplevels() {
                    if let Ok(dialog) = window.downcast::<gtk::Dialog>()
                        && dialog.title().as_deref() == Some("Timebox finished")
                    {
                        dialog.response(gtk::ResponseType::Accept);
                    }
                }
                checks.push((
                    "Timebox continues for 15 minutes",
                    v.timer.borrow().running && v.timer.borrow().remaining == 15 * 60,
                ));
                v.toggle.emit_clicked();
                v.toggle.emit_clicked();
                v.tasks_expanded.set(true);
                v.mode.set_active_id(Some("tasks"));
                checks.push((
                    "Task mode uses one header without an action row",
                    v.heading.is_visible() && !v.actions.is_visible(),
                ));
                if v.tasks_expanded.get() {
                    v.tasks_expanded.set(false);
                    v.refresh_task_preview();
                }
                v.tasks_toggle.emit_clicked();
                checks.push((
                    "Task list mode pauses focus and shows tasks",
                    !v.timer.borrow().running
                        && v.task_preview.is_visible()
                        && v.task_preview
                            .children()
                            .iter()
                            .all(|child| child.is_visible())
                        && !v.time.parent().unwrap().is_visible(),
                ));
                fn settle_layout() {
                    let loop_ = glib::MainLoop::new(None, false);
                    let stop = loop_.clone();
                    glib::timeout_add_local_once(Duration::from_millis(200), move || stop.quit());
                    loop_.run();
                }
                settle_layout();
                let open_height = v.pet.size().1;
                checks.push((
                    "Tasks and Activity share one compact header",
                    v.heading.is_visible()
                        && v.navigation.is_visible()
                        && v.navigation.parent().as_ref() == Some(v.heading.upcast_ref())
                        && v.shell.allocated_height() < 45,
                ));
                checks.push((
                    "Task list opens below the header",
                    v.task_preview.parent().as_ref() == Some(v.panel.upcast_ref()),
                ));
                v.tasks_toggle.emit_clicked();
                settle_layout();
                checks.push((
                    "Collapsed Activity does not build hidden rows",
                    v.pet_cards.children().is_empty(),
                ));
                v.navigation_key(
                    gdk::keys::constants::_3,
                    gdk::ModifierType::CONTROL_MASK,
                    false,
                );
                checks.push((
                    "Ctrl+3 opens Calendar",
                    v.notebook.current_page() == Some(4),
                ));
                let closed_height = v.pet.size().1;
                let _ = v.screenshot(&dir.join("pet-toolbar.png"));
                checks.push((
                    "Tasks button collapses the list",
                    !v.task_preview.is_visible(),
                ));
                checks.push((
                    "Collapsing tasks shrinks the actual window",
                    closed_height < open_height,
                ));
                v.tasks_toggle.emit_clicked();
                settle_layout();
                checks.push(("Tasks button expands the list", v.task_preview.is_visible()));
                checks.push((
                    "Expanding tasks grows the actual window",
                    v.pet.size().1 > closed_height,
                ));
                v.toggle.emit_clicked();
                checks.push((
                    "Task list rejects timer start without changing mode",
                    !v.timer.borrow().running && !v.is_focus_mode(),
                ));
                v.navigation_key(
                    gdk::keys::constants::_1,
                    gdk::ModifierType::CONTROL_MASK,
                    false,
                );
                checks.push((
                    "Ctrl+1 collapses the task list",
                    !v.task_preview.is_visible(),
                ));
                v.navigation_key(
                    gdk::keys::constants::_1,
                    gdk::ModifierType::CONTROL_MASK,
                    false,
                );
                fn find_width(widget: &gtk::Widget) -> Option<gtk::SpinButton> {
                    if let Some(spin) = widget.downcast_ref::<gtk::SpinButton>() {
                        return Some(spin.clone());
                    }
                    widget
                        .downcast_ref::<gtk::Container>()
                        .and_then(|c| c.children().iter().find_map(find_width))
                }
                if let Some(width) = find_width(v.queue.upcast_ref()) {
                    let before = width.value();
                    width.set_value(380.0);
                    settle_layout();
                    checks.push((
                        "Panel width setting applies and persists",
                        v.companion.width_request() == 380 && v.prefs.borrow()["width"] == 380,
                    ));
                    let mut stable = true;
                    for size in [280, 320, 440] {
                        width.set_value(f64::from(size));
                        for _ in 0..4 {
                            v.tasks_toggle.emit_clicked();
                            settle_layout();
                            stable &= v.pet.size().0 == size;
                        }
                        v.activity.emit_clicked();
                        settle_layout();
                        stable &= v.pet.size().0 == size;
                        v.activity.emit_clicked();
                        settle_layout();
                        stable &= v.pet.size().0 == size;
                    }
                    checks.push((
                        "Task and activity toggles preserve the configured window width",
                        stable,
                    ));
                    width.set_value(before);
                } else {
                    checks.push(("Panel width setting applies and persists", false));
                }
                checks.push((
                    "Task list mode persists",
                    v.store.borrow().setting("companion_mode") == "tasks",
                ));
                v.mode.set_active_id(Some("focus"));
                checks.push((
                    "Focus mode restores the task title and controls",
                    v.time.parent().unwrap().is_visible() && v.title.is_visible(),
                ));

                // Exercise modal construction and saving without touching the normal profile.
                fn answer(accept: bool, title: Option<&str>) {
                    let title = title.map(str::to_owned);
                    glib::timeout_add_local_once(Duration::from_millis(100), move || {
                        for window in gtk::Window::list_toplevels() {
                            if let Ok(dialog) = window.downcast::<gtk::Dialog>() {
                                if let Some(title) = &title {
                                    fn find_title(widget: &gtk::Widget, title: &str) {
                                        if let Some(entry) = widget.downcast_ref::<gtk::Entry>() {
                                            if entry.widget_name() == "task-title-input" {
                                                entry.set_text(title);
                                            }
                                        } else if let Some(container) =
                                            widget.downcast_ref::<gtk::Container>()
                                        {
                                            for child in container.children() {
                                                find_title(&child, title);
                                            }
                                        }
                                    }
                                    find_title(dialog.content_area().upcast_ref(), title);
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
                let invalid_seen = Rc::new(Cell::new(false));
                let seen = invalid_seen.clone();
                let capture_path = dir.join("capture.png");
                glib::timeout_add_local_once(Duration::from_millis(150), move || {
                    for window in gtk::Window::list_toplevels() {
                        if let Ok(dialog) = window.downcast::<gtk::Dialog>()
                            && dialog.title().as_deref() == Some("New task")
                        {
                            let _ = capture_widget(&dialog, &capture_path);
                            dialog.response(gtk::ResponseType::Accept);
                        }
                    }
                });
                glib::timeout_add_local_once(Duration::from_millis(350), move || {
                    fn error_visible(widget: &gtk::Widget) -> bool {
                        if let Some(label) = widget.downcast_ref::<gtk::Label>() {
                            return label.text() == "Enter a task title to continue."
                                && label.is_visible();
                        }
                        widget
                            .downcast_ref::<gtk::Container>()
                            .is_some_and(|c| c.children().iter().any(error_visible))
                    }
                    for window in gtk::Window::list_toplevels() {
                        if let Ok(dialog) = window.downcast::<gtk::Dialog>()
                            && dialog.title().as_deref() == Some("New task")
                        {
                            seen.set(error_visible(dialog.upcast_ref()));
                            dialog.response(gtk::ResponseType::Cancel);
                        }
                    }
                });
                v.capture();
                checks.push((
                    "Empty task title shows inline feedback and keeps the form open",
                    invalid_seen.get(),
                ));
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
                let before = v.timer.borrow().active;
                let future = chrono::Local::now().date_naive() + chrono::Duration::days(10);
                let date = future.format("%Y-%m-%d").to_string();
                answer(true, Some("Calendar captured task"));
                v.edit_task_for(None, false, Some(date.clone()));
                let planned = v.store.borrow().calendar_tasks(&date).unwrap();
                checks.push((
                    "Calendar capture schedules future work",
                    planned.len() == 1 && planned[0].bucket == "inbox",
                ));
                v.calendar.select_month(
                    chrono::Datelike::month0(&future),
                    chrono::Datelike::year(&future) as u32,
                );
                v.calendar.select_day(chrono::Datelike::day(&future));
                v.refresh_calendar();
                checks.push((
                    "Calendar filters the selected date",
                    v.calendar_list.children().len() == 2,
                ));
                checks.push((
                    "Calendar does not switch the active task",
                    v.timer.borrow().active == before,
                ));
                v.mode.set_active_id(Some("tasks"));
                if !v.tasks_expanded.get() {
                    v.tasks_toggle.emit_clicked();
                }
                fn quick_button(widget: &gtk::Widget, name: &str) -> Option<gtk::Button> {
                    if let Some(button) = widget.downcast_ref::<gtk::Button>()
                        && (button.label().as_deref() == Some(name)
                            || button.tooltip_text().as_deref() == Some(name))
                    {
                        return Some(button.clone());
                    }
                    widget.downcast_ref::<gtk::Container>().and_then(|c| {
                        c.children()
                            .iter()
                            .find_map(|child| quick_button(child, name))
                    })
                }
                if let Some(edit) = quick_button(v.task_preview.upcast_ref(), "Edit task") {
                    let before = v.store.borrow().list("today").unwrap()[0].clone();
                    answer(false, None);
                    edit.emit_clicked();
                    checks.push((
                        "Quick Edit opens and cancels without changing the task",
                        v.store
                            .borrow()
                            .get(before.id)
                            .unwrap()
                            .is_some_and(|task| {
                                task.title == before.title
                                    && task.bucket == before.bucket
                                    && task.scheduled_date == before.scheduled_date
                            }),
                    ));
                } else {
                    checks.push((
                        "Quick Edit opens and cancels without changing the task",
                        false,
                    ));
                }
                fn notes_view(widget: &gtk::Widget) -> Option<gtk::TextView> {
                    widget.downcast_ref::<gtk::TextView>().cloned().or_else(|| {
                        widget
                            .downcast_ref::<gtk::Container>()
                            .and_then(|container| container.children().iter().find_map(notes_view))
                    })
                }
                let image_task = v.store.borrow().list("today").unwrap()[0].id;
                let image_capture = dir.join("task-images.png");
                glib::timeout_add_local_once(Duration::from_millis(150), move || {
                    for window in gtk::Window::list_toplevels() {
                        if let Ok(dialog) = window.downcast::<gtk::Dialog>()
                            && dialog.title().as_deref() == Some("Edit task")
                        {
                            let image = gtk::gdk_pixbuf::Pixbuf::new(
                                gtk::gdk_pixbuf::Colorspace::Rgb,
                                true,
                                8,
                                16,
                                16,
                            )
                            .unwrap();
                            image.fill(0x2fa7e8ff);
                            gtk::Clipboard::get(&gdk::SELECTION_CLIPBOARD).set_image(&image);
                            if let Some(notes) = notes_view(dialog.upcast_ref()) {
                                notes.emit_by_name::<()>("paste-clipboard", &[]);
                            }
                            let path = image_capture.clone();
                            glib::timeout_add_local_once(Duration::from_millis(100), move || {
                                let _ = capture_widget(&dialog, &path);
                                dialog.response(gtk::ResponseType::Accept);
                            });
                        }
                    }
                });
                v.edit_task(Some(image_task), false);
                checks.push((
                    "Paste screenshot saves an image with the task",
                    v.store
                        .borrow()
                        .task_images(image_task)
                        .is_ok_and(|images| images.len() == 1 && images[0].mime == "image/png"),
                ));
                glib::timeout_add_local_once(Duration::from_millis(150), move || {
                    for window in gtk::Window::list_toplevels() {
                        if let Ok(dialog) = window.downcast::<gtk::Dialog>()
                            && dialog.title().as_deref() == Some("Edit task")
                        {
                            gtk::Clipboard::get(&gdk::SELECTION_CLIPBOARD).set_text("Pasted note");
                            if let Some(notes) = notes_view(dialog.upcast_ref()) {
                                notes.emit_by_name::<()>("paste-clipboard", &[]);
                            }
                            glib::timeout_add_local_once(Duration::from_millis(100), move || {
                                dialog.response(gtk::ResponseType::Accept)
                            });
                        }
                    }
                });
                v.edit_task(Some(image_task), false);
                checks.push((
                    "Text paste in Notes preserves its image",
                    v.store
                        .borrow()
                        .get(image_task)
                        .unwrap()
                        .unwrap()
                        .description
                        .contains("Pasted note")
                        && v.store.borrow().task_images(image_task).unwrap().len() == 1,
                ));
                let details_seen = Rc::new(Cell::new(false));
                let seen = details_seen.clone();
                let details_capture = dir.join("task-details.png");
                glib::timeout_add_local_once(Duration::from_millis(150), move || {
                    for window in gtk::Window::list_toplevels() {
                        if let Ok(dialog) = window.downcast::<gtk::Dialog>()
                            && dialog.title().as_deref() == Some("Task details")
                        {
                            seen.set(
                                notes_view(dialog.upcast_ref())
                                    .is_some_and(|notes| !notes.is_editable()),
                            );
                            let path = details_capture.clone();
                            glib::timeout_add_local_once(Duration::from_millis(100), move || {
                                let _ = capture_widget(&dialog, &path);
                                dialog.response(gtk::ResponseType::Close);
                            });
                        }
                    }
                });
                fn details_button(widget: &gtk::Widget) -> Option<gtk::Button> {
                    if widget.style_context().has_class("task-title-open") {
                        return widget.clone().downcast().ok();
                    }
                    widget
                        .downcast_ref::<gtk::Container>()
                        .and_then(|container| container.children().iter().find_map(details_button))
                }
                let task = v.store.borrow().get(image_task).unwrap().unwrap();
                let row = v.task_row(&task, None, usize::MAX);
                if let Some(open) = details_button(row.upcast_ref()) {
                    open.emit_clicked();
                }
                checks.push((
                    "Clicking a task title opens read-only task details",
                    details_seen.get(),
                ));
                checks.push((
                    "Closing details preserves notes and attachments",
                    v.store
                        .borrow()
                        .get(image_task)
                        .unwrap()
                        .unwrap()
                        .description
                        == task.description
                        && v.store.borrow().task_images(image_task).unwrap().len() == 1,
                ));
                for save in [false, true] {
                    glib::timeout_add_local_once(Duration::from_millis(150), move || {
                        for window in gtk::Window::list_toplevels() {
                            if let Ok(dialog) = window.downcast::<gtk::Dialog>()
                                && dialog.title().as_deref() == Some("Edit task")
                            {
                                if let Some(remove) = quick_button(dialog.upcast_ref(), "Remove") {
                                    remove.emit_clicked();
                                }
                                dialog.response(if save {
                                    gtk::ResponseType::Accept
                                } else {
                                    gtk::ResponseType::Cancel
                                });
                            }
                        }
                    });
                    v.edit_task(Some(image_task), false);
                    checks.push((
                        if save {
                            "Saving image removal clears the attachment"
                        } else {
                            "Cancelling image removal preserves the attachment"
                        },
                        v.store
                            .borrow()
                            .task_images(image_task)
                            .is_ok_and(|images| images.len() == if save { 0 } else { 1 }),
                    ));
                }
                let completing = v.store.borrow().list("today").unwrap()[0].id;
                fn progress_menu(widget: &gtk::Widget) -> Option<gtk::MenuItem> {
                    if let Some(button) = widget.downcast_ref::<gtk::MenuButton>()
                        && let Some(menu) = button.popup()
                        && let Some(item) = menu
                            .children()
                            .into_iter()
                            .filter_map(|item| item.downcast::<gtk::MenuItem>().ok())
                            .find(|item| item.label().as_deref() == Some("Mark in progress"))
                    {
                        return Some(item);
                    }
                    widget
                        .downcast_ref::<gtk::Container>()
                        .and_then(|container| container.children().iter().find_map(progress_menu))
                }
                if let Some(progress) = progress_menu(v.task_preview.upcast_ref()) {
                    progress.activate();
                }
                checks.push((
                    "Task menu pins progress without starting focus",
                    v.progress_id.get() == Some(completing) && !v.timer.borrow().running,
                ));
                if v.tasks_expanded.get() {
                    v.toggle_tasks();
                }
                checks.push((
                    "In-progress marker stays above a collapsed task list",
                    v.progress_marker.is_visible()
                        && !v.task_preview.is_visible()
                        && !v.timer.borrow().running,
                ));
                v.toggle_tasks();
                if let Some(done) = quick_button(v.task_preview.upcast_ref(), "Done") {
                    done.emit_clicked();
                }
                checks.push((
                    "Quick Done completes the task from the companion",
                    v.store
                        .borrow()
                        .get(completing)
                        .unwrap()
                        .is_some_and(|task| task.bucket == "done"),
                ));
                checks.push((
                    "Completing a task clears its progress marker",
                    !v.progress_marker.is_visible()
                        && v.store.borrow().setting("task_in_progress").is_empty(),
                ));
                v.mode.set_active_id(Some("focus"));
                v.search.set_text("BB running");
                v.search.emit_by_name::<()>("search-changed", &[]);
                checks.push((
                    "Thread search",
                    v.agents_box.children().len() == 1
                        && v.agents_box.children()[0].is::<gtk::Button>(),
                ));
                v.search.set_text("");
                v.search.emit_by_name::<()>("search-changed", &[]);
                let running = v.timer.borrow().running;
                v.timer.borrow_mut().running = true;
                v.detour_guard.borrow_mut().reset_detour();
                let distraction = desktop::WindowInfo {
                    id: 400,
                    title: "YouTube test".into(),
                    class: "browser".into(),
                };
                v.guard_window(Some(distraction.clone()), 100.0);
                checks.push((
                    "Focus guard displays the distraction countdown",
                    v.guard_status.text().contains("00:20") && !v.overlay.is_visible(),
                ));
                v.guard_window(Some(distraction.clone()), 121.0);
                checks.push((
                    "Distraction threshold opens the real focus reminder",
                    v.overlay.is_visible(),
                ));
                v.detour_guard.borrow_mut().snooze(122.0, 120);
                v.guard_window(Some(distraction.clone()), 123.0);
                checks.push((
                    "Snoozing hides the reminder and shows remaining time",
                    !v.overlay.is_visible() && v.guard_status.text().contains("01:59"),
                ));
                v.guard_window(None, 124.0);
                checks.push((
                    "Unavailable monitoring is visible instead of silently appearing active",
                    v.guard_status.text() == "Cannot read active window",
                ));
                v.timer.borrow_mut().running = false;
                v.guard_window(Some(distraction), 125.0);
                checks.push((
                    "Paused focus does not trigger a distraction alert",
                    !v.overlay.is_visible() && v.guard_status.text() == "Guard paused",
                ));
                checks.push((
                    "Focus quick actions are visible",
                    v.focus_tools.is_drawable()
                        && v.focus_tools
                            .children()
                            .iter()
                            .all(|child| child.is_visible()),
                ));
                v.mode.set_active_id(Some("tasks"));
                checks.push(("Task list hides focus actions", !v.focus_tools.is_visible()));
                v.mode.set_active_id(Some("focus"));
                v.timer.borrow_mut().running = running;
                v.detour_guard.borrow_mut().reset_detour();
                settle_layout();
                let _ = v.screenshot(&dir.join("focus-controls.png"));
                v.show_detour("Test focus reminder");
                checks.push(("Focus reminder opens", v.overlay.is_visible()));
                v.snooze_button.emit_clicked();
                checks.push(("Focus reminder can snooze", !v.overlay.is_visible()));
                let weak = Rc::downgrade(&v);
                glib::timeout_add_local_once(Duration::from_secs(2), move || {
                    if let Some(v) = weak.upgrade() {
                        checks.push((
                            "Task panel has no avatar",
                            !v.image.is_visible() && v.animation.borrow().is_none(),
                        ));
                        let _ = capture_widget(&v.queue, &dir.join("queue.png"));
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
        capture_widget(&self.pet, path)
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
