use x11rb::connection::Connection;
use x11rb::protocol::xproto::ConnectionExt;
use x11rb::rust_connection::RustConnection;

/// Tracks global mouse cursor position via X11 QueryPointer.
pub struct MouseTracker {
    conn: RustConnection,
    root: u32,
}

impl MouseTracker {
    pub fn new() -> Result<Self, Box<dyn std::error::Error>> {
        let (conn, screen_num) = x11rb::connect(None)?;
        let root = conn.setup().roots[screen_num].root;
        Ok(Self { conn, root })
    }

    /// Returns the global (root-window) cursor position as (x, y).
    pub fn position(&self) -> Result<(i32, i32), Box<dyn std::error::Error>> {
        let reply = self.conn.query_pointer(self.root)?.reply()?;
        Ok((reply.root_x as i32, reply.root_y as i32))
    }
}
