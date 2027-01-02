use smithay::{
    desktop::PopupManager,
    input::SeatState,
    reexports::{
        wayland_protocols_misc::server_decoration::server::org_kde_kwin_server_decoration_manager::Mode,
        wayland_server::{DisplayHandle, backend::GlobalId},
    },
    utils::{ClockSource, Monotonic},
    wayland::{
        background_effect::BackgroundEffectState,
        commit_timing::CommitTimingManagerState,
        compositor::CompositorState,
        cursor_shape::CursorShapeManagerState,
        dmabuf::DmabufState,
        drm_syncobj::DrmSyncobjState,
        fifo::FifoManagerState,
        foreign_toplevel_list::ForeignToplevelListState,
        fractional_scale::FractionalScaleManagerState,
        idle_inhibit::IdleInhibitManagerState,
        idle_notify::IdleNotifierState,
        input_method::InputMethodManagerState,
        keyboard_shortcuts_inhibit::KeyboardShortcutsInhibitState,
        output::OutputManagerState,
        pointer_constraints::PointerConstraintsState,
        pointer_gestures::PointerGesturesState,
        presentation::PresentationState,
        relative_pointer::RelativePointerManagerState,
        selection::{
            data_device::DataDeviceState, ext_data_control::DataControlState as ExtDataControlState, primary_selection::PrimarySelectionState,
            wlr_data_control::DataControlState as WlrDataControlState,
        },
        session_lock::SessionLockManagerState,
        shell::{
            kde::decoration::KdeDecorationState,
            wlr_layer::WlrLayerShellState,
            xdg::{XdgShellState, decoration::XdgDecorationState},
        },
        shm::ShmState,
        single_pixel_buffer::SinglePixelBufferState,
        text_input::TextInputManagerState,
        viewporter::ViewporterState,
        xdg_activation::XdgActivationState,
        xdg_foreign::XdgForeignState,
        xdg_system_bell::XdgSystemBellState,
    },
};

use crate::{
    capture::{image_copy_capture::ImageCaptureState, screencopy::ScreencopyState},
    compositor::{Hazel, HazelEventLoop},
    input::virtual_devices::{keyboard_protocol::create_virtual_keyboard_global, pointer_protocol::create_virtual_pointer_global},
    output::{gamma::OutputGammaState, management::OutputManagementState, power::OutputPowerState},
    window::foreign_toplevel::ForeignToplevelState,
};

pub struct ProtocolStates {
    pub compositor_state: CompositorState,
    pub xdg_shell_state: XdgShellState,
    pub layer_shell_state: WlrLayerShellState,
    pub shm_state: ShmState,
    _output_manager_state: OutputManagerState,
    pub seat_state: SeatState<Hazel>,
    pub data_device_state: DataDeviceState,
    pub popups: PopupManager,
    pub kde_decoration_state: KdeDecorationState,
    _xdg_decoration_state: XdgDecorationState,
    pub primary_selection_state: PrimarySelectionState,
    pub xdg_activation_state: XdgActivationState,
    pub xdg_foreign_state: XdgForeignState,
    _cursor_shape_state: CursorShapeManagerState,
    _viewporter_state: ViewporterState,
    _single_pixel_buffer_state: SinglePixelBufferState,
    pub wlr_data_control_state: WlrDataControlState,
    pub ext_data_control_state: ExtDataControlState,
    pub idle_notifier_state: IdleNotifierState<Hazel>,
    _idle_inhibit_state: IdleInhibitManagerState,
    pub keyboard_shortcuts_inhibit_state: KeyboardShortcutsInhibitState,
    _xdg_system_bell_state: XdgSystemBellState,
    _background_effect_state: BackgroundEffectState,
    _fractional_scale_state: FractionalScaleManagerState,
    _presentation_state: PresentationState,
    _fifo_manager_state: FifoManagerState,
    _commit_timing_manager_state: CommitTimingManagerState,
    pub foreign_toplevels: ForeignToplevelState,
    pub output_management: OutputManagementState,
    pub output_power: OutputPowerState,
    pub output_gamma: OutputGammaState,
    pub foreign_toplevel_list_state: ForeignToplevelListState,
    pub screencopy: ScreencopyState,
    pub image_capture: ImageCaptureState,
    pub dmabuf_state: DmabufState,
    pub drm_syncobj_state: Option<DrmSyncobjState>,
    _relative_pointer_state: RelativePointerManagerState,
    _pointer_constraints_state: PointerConstraintsState,
    pub session_lock_state: SessionLockManagerState,
    _pointer_gestures_state: PointerGesturesState,
    _text_input_state: TextInputManagerState,
    _input_method_state: InputMethodManagerState,
    _virtual_keyboard_global: GlobalId,
    _virtual_pointer_global: GlobalId,
}

impl ProtocolStates {
    pub fn new(dh: &DisplayHandle, event_loop: &HazelEventLoop) -> Self {
        let compositor_state = CompositorState::new::<Hazel>(dh);
        let xdg_shell_state = XdgShellState::new::<Hazel>(dh);
        let layer_shell_state = WlrLayerShellState::new::<Hazel>(dh);
        let shm_state = ShmState::new::<Hazel>(dh, vec![]);
        let popups = PopupManager::default();
        let kde_decoration_state = KdeDecorationState::new::<Hazel>(dh, Mode::Client);
        let output_manager_state = OutputManagerState::new_with_xdg_output::<Hazel>(dh);
        let data_device_state = DataDeviceState::new::<Hazel>(dh);
        let seat_state = SeatState::new();
        let xdg_decoration_state = XdgDecorationState::new::<Hazel>(dh);
        let primary_selection_state = PrimarySelectionState::new::<Hazel>(dh);
        let xdg_activation_state = XdgActivationState::new::<Hazel>(dh);
        let cursor_shape_state = CursorShapeManagerState::new::<Hazel>(dh);
        let viewporter_state = ViewporterState::new::<Hazel>(dh);
        let single_pixel_buffer_state = SinglePixelBufferState::new::<Hazel>(dh);
        let wlr_data_control_state = WlrDataControlState::new::<Hazel, _>(dh, Some(&primary_selection_state), |_| true);
        let ext_data_control_state = ExtDataControlState::new::<Hazel, _>(dh, Some(&primary_selection_state), |_| true);
        let idle_notifier_state = IdleNotifierState::new(dh, event_loop.handle());
        let idle_inhibit_state = IdleInhibitManagerState::new::<Hazel>(dh);
        let keyboard_shortcuts_inhibit_state = KeyboardShortcutsInhibitState::new::<Hazel>(dh);
        let xdg_system_bell_state = XdgSystemBellState::new::<Hazel>(dh);
        let background_effect_state = BackgroundEffectState::new::<Hazel>(dh);
        let fractional_scale_state = FractionalScaleManagerState::new::<Hazel>(dh);
        let foreign_toplevels = ForeignToplevelState::new(dh);
        let screencopy = ScreencopyState::new(dh);
        let presentation_state = PresentationState::new::<Hazel>(dh, Monotonic::ID as u32);

        Self {
            compositor_state,
            xdg_shell_state,
            layer_shell_state,
            shm_state,
            _output_manager_state: output_manager_state,
            seat_state,
            data_device_state,
            popups,
            kde_decoration_state,
            _xdg_decoration_state: xdg_decoration_state,
            primary_selection_state,
            xdg_activation_state,
            xdg_foreign_state: XdgForeignState::new::<Hazel>(dh),
            _cursor_shape_state: cursor_shape_state,
            _viewporter_state: viewporter_state,
            _single_pixel_buffer_state: single_pixel_buffer_state,
            wlr_data_control_state,
            ext_data_control_state,
            idle_notifier_state,
            _idle_inhibit_state: idle_inhibit_state,
            keyboard_shortcuts_inhibit_state,
            _xdg_system_bell_state: xdg_system_bell_state,
            _background_effect_state: background_effect_state,
            _fractional_scale_state: fractional_scale_state,
            _presentation_state: presentation_state,
            _fifo_manager_state: FifoManagerState::new::<Hazel>(dh),
            _commit_timing_manager_state: CommitTimingManagerState::new::<Hazel>(dh),
            foreign_toplevels,
            output_management: OutputManagementState::new(dh),
            output_power: OutputPowerState::new(dh),
            output_gamma: OutputGammaState::new(dh),
            foreign_toplevel_list_state: ForeignToplevelListState::new::<Hazel>(dh),
            screencopy,
            image_capture: ImageCaptureState::new(dh),
            dmabuf_state: DmabufState::new(),
            drm_syncobj_state: None,
            _relative_pointer_state: RelativePointerManagerState::new::<Hazel>(dh),
            _pointer_constraints_state: PointerConstraintsState::new::<Hazel>(dh),
            session_lock_state: SessionLockManagerState::new::<Hazel, _>(dh, |_| true),
            _pointer_gestures_state: PointerGesturesState::new::<Hazel>(dh),
            _text_input_state: TextInputManagerState::new::<Hazel>(dh),
            _input_method_state: InputMethodManagerState::new::<Hazel, _>(dh, |_| true),
            _virtual_keyboard_global: create_virtual_keyboard_global(dh),
            _virtual_pointer_global: create_virtual_pointer_global(dh),
        }
    }
}

smithay::delegate_dispatch2!(Hazel);
