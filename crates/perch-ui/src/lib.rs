//! # perch-ui
//!
//! Everything Perch draws, independent of where it is drawn. `perchd` puts the frames on the
//! Car Thing's panel; `perch-sim` writes them to PNG on any desktop.
//!
//! * [`theme`]  colour tokens
//! * [`text`]   embedded fonts, lazy glyph cache
//! * [`draw`]   shape helpers on top of tiny-skia
//! * [`images`] decoded image cache (album art) with dominant colours
//! * [`state`]  the UI model: screens, navigation, requests, toasts, animation clocks
//! * [`render`] layout + widgets + overlays -> one 800x480 frame

pub mod draw;
pub mod fx;
pub mod icons;
mod icons_data;
pub mod images;
pub mod np;
pub mod si;
pub mod local;
pub mod radial;
pub mod agent;
pub mod buttons;
pub mod formats;
pub mod gfx;
pub mod looks;
pub mod pick;
pub mod mini;
pub mod ask;
pub mod bot;
pub use perch_proto::themes;
pub mod standby;
pub mod game;
pub mod render;
pub mod overhaul;
pub mod retro;
pub mod skin;
pub mod state;
pub mod text;
pub mod theme;

pub use render::Renderer;
pub use state::{Anim, Key, Out, Ui};

/// Logical canvas (landscape). The panel itself is 480x800 portrait; perchd rotates.
pub const W: u32 = 800;
pub const H: u32 = 480;

pub(crate) fn ease_out(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    1.0 - (1.0 - t).powi(3)
}
