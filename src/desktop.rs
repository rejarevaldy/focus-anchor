#[path = "desktop_accessibility.rs"]
mod accessibility;
use x11rb::{
    connection::Connection,
    protocol::xproto::{AtomEnum, ClientMessageData, ClientMessageEvent, ConnectionExt, EventMask},
};
#[derive(Clone, Default)]
pub struct WindowInfo {
    pub id: u32,
    pub title: String,
    pub class: String,
}
pub fn active() -> Option<WindowInfo> {
    let fallback = accessibility::active();
    active_x11()
        .filter(|window| !window.title.is_empty() && !window.class.is_empty())
        .or(fallback)
}
fn active_x11() -> Option<WindowInfo> {
    let (conn, screen) = x11rb::connect(None).ok()?;
    let root = conn.setup().roots[screen].root;
    let atom = conn
        .intern_atom(false, b"_NET_ACTIVE_WINDOW")
        .ok()?
        .reply()
        .ok()?
        .atom;
    let property = conn
        .get_property(false, root, atom, AtomEnum::WINDOW, 0, 1)
        .ok()?
        .reply()
        .ok()?;
    let id = property.value32()?.next()?;
    let title_atom = conn
        .intern_atom(false, b"_NET_WM_NAME")
        .ok()?
        .reply()
        .ok()?
        .atom;
    let title = conn
        .get_property(false, id, title_atom, AtomEnum::ANY, 0, 256)
        .ok()?
        .reply()
        .ok()?
        .value;
    let class = conn
        .get_property(false, id, AtomEnum::WM_CLASS, AtomEnum::STRING, 0, 128)
        .ok()?
        .reply()
        .ok()?
        .value;
    Some(WindowInfo {
        id,
        title: String::from_utf8_lossy(&title).into_owned(),
        class: String::from_utf8_lossy(&class).replace('\0', " "),
    })
}
pub fn activate(id: u32) -> Result<(), String> {
    if id >= 0x8000_0000 {
        return accessibility::activate(id);
    }
    let (conn, screen) = x11rb::connect(None).map_err(|e| e.to_string())?;
    let root = conn.setup().roots[screen].root;
    let atom = conn
        .intern_atom(false, b"_NET_ACTIVE_WINDOW")
        .map_err(|e| e.to_string())?
        .reply()
        .map_err(|e| e.to_string())?
        .atom;
    let event = ClientMessageEvent::new(32, id, atom, ClientMessageData::from([2, 0, 0, 0, 0]));
    conn.send_event(
        false,
        root,
        EventMask::SUBSTRUCTURE_REDIRECT | EventMask::SUBSTRUCTURE_NOTIFY,
        event,
    )
    .map_err(|e| e.to_string())?;
    conn.flush().map_err(|e| e.to_string())
}
