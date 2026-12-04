use crate::core::Hazel;

pub mod background_effect;
pub mod compositor;
pub mod data_control;
pub mod data_device;
pub mod dmabuf;
pub mod dnd_grab;
pub mod foreign_toplevel;
pub mod foreign_toplevel_list;
pub mod fractional_scale;
pub mod idle;
pub mod image_copy_capture;
pub mod input_method;
pub mod kde;
pub mod layer_shell;
pub mod output;
pub mod output_management;
pub mod output_power;
pub mod pointer_constraints;
pub mod pointer_gestures;
pub mod screencopy;
pub mod seat;
pub mod selection;
pub mod session_lock;
pub mod shm;
pub mod shortcuts_inhibit;
pub mod system_bell;
pub mod virtual_keyboard;
pub mod virtual_pointer;
pub mod xdg_activation;
pub mod xdg_decoration;
pub mod xdg_foreign;
pub mod xdg_shell;

pub struct VirtualDeviceResource(pub u64);

smithay::delegate_dispatch2!(Hazel);
