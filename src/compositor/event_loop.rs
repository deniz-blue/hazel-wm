use std::time::Duration;

use crate::{
    compositor::{GlobalHazel, Hazel},
    stall_log::{self, Work},
    window::shell_window::ShellWindow,
};

pub const LONGEST_WAIT_FOR_EVENTS: Duration = Duration::from_millis(20);

impl Hazel {
    pub fn finish_event_loop_turn(&mut self) {
        stall_log::warn_if_slow(Work::EndOfTurn, || self.do_end_of_turn_work());
        stall_log::end_turn();
    }

    fn do_end_of_turn_work(&mut self) {
        self.release_overdue_commit_barriers();
        GlobalHazel::execute(self, |hazel| {
            hazel.emit_pending_focus_changes();
            hazel.drop_data_of_removed_seats();
            hazel.emit_app_shape_changes();
            let _ = hazel.wm().events.emit("tick", ());
            hazel.run_scheduled_work();
        });

        self.compositor.place_drawables();
        GlobalHazel::execute(self, |hazel| {
            if let Err(error) = hazel.update_hover_of_every_pointer() {
                tracing::warn!("pointer_enter and pointer_leave: {error}");
            }
        });

        self.compositor.restack();
        self.switch_pointer_constraints_with_keyboard_focus();
        self.sync_foreign_toplevels();
        self.sync_output_management();
        self.sync_output_power();
        self.sync_foreign_toplevel_list();
        self.compositor.space.refresh();
        self.compositor.protocols.popups.cleanup();
        self.update_idle_inhibition();

        self.compositor.send_animated_client_sizes();
        self.compositor.drop_settled_closing_windows();
        self.sync_window_captures();
        self.fail_unservable_captures();
        for window in self.compositor.all_windows() {
            window.send_due_configure();
        }
        let _ = self.display_handle.flush_clients();
    }
}
