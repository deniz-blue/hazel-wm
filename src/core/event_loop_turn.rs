use crate::core::{GlobalHazel, Hazel, window::shell_window::ShellWindow};

impl Hazel {
    pub fn finish_event_loop_turn(&mut self) {
        self.release_overdue_commit_barriers();
        GlobalHazel::execute(self, |hazel| {
            hazel.emit_pending_focus_changes();
            hazel.emit_pending_cursor_shape_changes();
            let _ = hazel.wm().events.emit("tick", ());
            hazel.run_scheduled_work();
        });

        self.compositor.restack();
        self.sync_foreign_toplevels();
        self.sync_output_management();
        self.sync_output_power();
        self.sync_foreign_toplevel_list();
        self.compositor.space.refresh();
        self.compositor.protocols.popups.cleanup();

        self.compositor.send_animated_client_sizes();
        self.compositor.drop_settled_closing_windows();
        self.fail_unservable_captures();
        for window in self.compositor.all_windows() {
            window.send_due_configure();
        }
        let _ = self.display_handle.flush_clients();
    }
}
