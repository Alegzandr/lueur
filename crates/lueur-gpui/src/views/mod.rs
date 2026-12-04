//! The five pages of the sidebar, one module each.
//!
//! Each page is an entity of its own: it keeps what only it needs (a search
//! running, a field being typed in, a drag on the plan) and reads the rest
//! from the app's one [`crate::state::Lueur`], whose actions it calls. The
//! main window holds the five and shows the current one in its scrolling
//! column.

pub mod bulbs;
pub mod lighting;
pub mod room;
pub mod settings;
pub mod share;

use crate::state::{Lueur, model};
use gpui::{App, AppContext, Context, Entity, Window};

pub use bulbs::BulbsPage;
pub use lighting::LightingPage;
pub use room::RoomPage;
pub use settings::SettingsPage;
pub use share::SharePage;

/// The pages, made once with the window. A copy holds the same five.
#[derive(Clone)]
pub struct Pages {
    pub lighting: Entity<LightingPage>,
    pub room: Entity<RoomPage>,
    pub bulbs: Entity<BulbsPage>,
    pub share: Entity<SharePage>,
    pub settings: Entity<SettingsPage>,
}

impl Pages {
    pub fn new(window: &mut Window, cx: &mut App) -> Self {
        Pages {
            lighting: cx.new(|cx| LightingPage::new(window, cx)),
            room: cx.new(|cx| RoomPage::new(window, cx)),
            bulbs: cx.new(|cx| BulbsPage::new(window, cx)),
            share: cx.new(|cx| SharePage::new(window, cx)),
            settings: cx.new(|cx| SettingsPage::new(window, cx)),
        }
    }
}

/// The app's [`Lueur`], watched: the page draws again whenever it changes.
pub fn watch<T: 'static>(cx: &mut Context<T>) -> Entity<Lueur> {
    let lueur = model(cx);
    cx.observe(&lueur, |_, _, cx| cx.notify()).detach();
    lueur
}
