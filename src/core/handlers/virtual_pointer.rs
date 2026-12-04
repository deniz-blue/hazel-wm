use smithay::{
    backend::input::{Axis, AxisSource, ButtonState},
    output::{Output, WeakOutput},
    reexports::{
        wayland_protocols_wlr::virtual_pointer::v1::server::{
            zwlr_virtual_pointer_manager_v1::{self, ZwlrVirtualPointerManagerV1},
            zwlr_virtual_pointer_v1::{self, ZwlrVirtualPointerV1},
        },
        wayland_server::{
            Client, DataInit, Dispatch, DisplayHandle, GlobalDispatch, New, Resource, WEnum,
            backend::{ClientId, GlobalId},
            protocol::{wl_output::WlOutput, wl_pointer, wl_seat::WlSeat},
        },
    },
};

use crate::core::{
    GlobalHazel, Hazel,
    handlers::VirtualDeviceResource,
    input::virtual_devices::{VirtualDevice, VirtualInput, pointer::VirtualPointer, pointer_events::PositionInExtent},
};

const VERSION: u32 = 2;

pub fn create_virtual_pointer_global(display: &DisplayHandle) -> GlobalId {
    display.create_global::<Hazel, ZwlrVirtualPointerManagerV1, ()>(VERSION, ())
}

impl GlobalDispatch<ZwlrVirtualPointerManagerV1, ()> for Hazel {
    fn bind(_: &mut Self, _: &DisplayHandle, _: &Client, resource: New<ZwlrVirtualPointerManagerV1>, (): &(), data_init: &mut DataInit<'_, Self>) {
        data_init.init(resource, ());
    }
}

fn named_output_of(resource: &WlOutput) -> WeakOutput {
    Output::from_resource(resource).map(|output| output.downgrade()).unwrap_or_default()
}

impl Dispatch<ZwlrVirtualPointerManagerV1, ()> for Hazel {
    fn request(
        state: &mut Self,
        client: &Client,
        _: &ZwlrVirtualPointerManagerV1,
        request: zwlr_virtual_pointer_manager_v1::Request,
        (): &(),
        display: &DisplayHandle,
        data_init: &mut DataInit<'_, Self>,
    ) {
        let (seat, output, id): (Option<WlSeat>, Option<WlOutput>, _) = match request {
            zwlr_virtual_pointer_manager_v1::Request::CreateVirtualPointer { seat, id } => (seat, None, id),
            zwlr_virtual_pointer_manager_v1::Request::CreateVirtualPointerWithOutput { seat, output, id } => (seat, output, id),
            _ => return,
        };
        let device = state.compositor.virtual_devices.reserve_id();
        data_init.init(id, VirtualDeviceResource(device));
        let pointer = VirtualInput::Pointer(VirtualPointer { named_output: output.as_ref().map(named_output_of), ..VirtualPointer::default() });
        state.add_virtual_device(device, VirtualDevice::asked_for_by(client, display, seat.as_ref(), pointer));
    }
}

fn axis_of(resource: &ZwlrVirtualPointerV1, axis: WEnum<wl_pointer::Axis>) -> Option<Axis> {
    match axis {
        WEnum::Value(wl_pointer::Axis::HorizontalScroll) => Some(Axis::Horizontal),
        WEnum::Value(wl_pointer::Axis::VerticalScroll) => Some(Axis::Vertical),
        _ => {
            resource.post_error(zwlr_virtual_pointer_v1::Error::InvalidAxis, "unknown axis");
            None
        }
    }
}

fn axis_source_of(resource: &ZwlrVirtualPointerV1, source: WEnum<wl_pointer::AxisSource>) -> Option<AxisSource> {
    match source {
        WEnum::Value(wl_pointer::AxisSource::Wheel) => Some(AxisSource::Wheel),
        WEnum::Value(wl_pointer::AxisSource::Finger) => Some(AxisSource::Finger),
        WEnum::Value(wl_pointer::AxisSource::Continuous) => Some(AxisSource::Continuous),
        WEnum::Value(wl_pointer::AxisSource::WheelTilt) => Some(AxisSource::WheelTilt),
        _ => {
            resource.post_error(zwlr_virtual_pointer_v1::Error::InvalidAxisSource, "unknown axis source");
            None
        }
    }
}

impl Hazel {
    fn collect_virtual_scroll(&mut self, device: u64, resource: &ZwlrVirtualPointerV1, request: &zwlr_virtual_pointer_v1::Request) {
        let Some(frame) = self.compositor.virtual_devices.pointer_mut(device).map(|pointer| &mut pointer.scroll_frame) else { return };
        match *request {
            zwlr_virtual_pointer_v1::Request::Axis { axis, value, .. } => {
                if let Some(axis) = axis_of(resource, axis) {
                    frame.add_pixels(axis, value);
                }
            }
            zwlr_virtual_pointer_v1::Request::AxisDiscrete { axis, value, discrete, .. } => {
                if let Some(axis) = axis_of(resource, axis) {
                    frame.add_pixels(axis, value);
                    frame.add_steps(axis, discrete);
                }
            }
            zwlr_virtual_pointer_v1::Request::AxisStop { axis, .. } => {
                if let Some(axis) = axis_of(resource, axis) {
                    frame.add_pixels(axis, 0.0);
                }
            }
            zwlr_virtual_pointer_v1::Request::AxisSource { axis_source } => {
                if let Some(source) = axis_source_of(resource, axis_source) {
                    frame.set_source(source);
                }
            }
            _ => {}
        }
    }
}

impl Dispatch<ZwlrVirtualPointerV1, VirtualDeviceResource> for Hazel {
    fn request(
        state: &mut Self,
        _: &Client,
        resource: &ZwlrVirtualPointerV1,
        request: zwlr_virtual_pointer_v1::Request,
        &VirtualDeviceResource(device): &VirtualDeviceResource,
        _: &DisplayHandle,
        _: &mut DataInit<'_, Self>,
    ) {
        match request {
            zwlr_virtual_pointer_v1::Request::Motion { dx, dy, .. } => state.on_virtual_motion(device, (dx, dy).into()),
            zwlr_virtual_pointer_v1::Request::MotionAbsolute { x, y, x_extent, y_extent, .. } => {
                state.on_virtual_absolute_motion(device, PositionInExtent { position: (x, y), extent: (x_extent, y_extent) });
            }
            zwlr_virtual_pointer_v1::Request::Button { button, state: WEnum::Value(button_state), .. } => {
                let pressed = button_state == wl_pointer::ButtonState::Pressed;
                state.on_virtual_button(device, button, if pressed { ButtonState::Pressed } else { ButtonState::Released });
            }
            zwlr_virtual_pointer_v1::Request::Frame => state.on_virtual_scroll_frame(device),
            other => state.collect_virtual_scroll(device, resource, &other),
        }
    }

    fn destroyed(state: &mut Self, _: ClientId, _: &ZwlrVirtualPointerV1, &VirtualDeviceResource(device): &VirtualDeviceResource) {
        GlobalHazel::execute(state, |hazel| hazel.remove_virtual_device(device));
    }
}
