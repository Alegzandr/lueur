//! What the Settings page asks of the app: opening at login and the logs
//! folder.

use crate::state::Lueur;
use gpui::Context;
use lueur_shell::{logging, service};

impl Lueur {
    /// Open Lueur at login or stop doing so. The login item is the system's,
    /// so the switch only moves once the system has taken the change.
    pub fn set_run_on_startup(&mut self, on: bool, cx: &mut Context<Self>) {
        self.run(
            cx,
            move |s| service::set_run_on_startup(s, on),
            move |this, (), cx| this.edit(cx, |c| c.behavior.run_on_startup = on),
        );
    }

    /// Show the logs folder in the file manager, to attach to a bug report.
    pub fn open_logs_folder(&mut self, cx: &mut Context<Self>) {
        self.run(
            cx,
            |_| logging::logs_folder().map(|p| p.to_path_buf()),
            |_, path, cx| cx.open_with_system(&path),
        );
    }
}
