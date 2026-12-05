use crate::core::Hazel;

pub mod compositor;
pub mod dmabuf;
pub mod dnd_grab;
pub mod fractional_scale;
pub mod idle;
pub mod input_method;
pub mod layer_shell;
pub mod pointer_constraints;
pub mod pointer_gestures;
pub mod seat;
pub mod session_lock;
pub mod shm;
pub mod shortcuts_inhibit;
pub mod virtual_keyboard;
pub mod virtual_pointer;

pub struct VirtualDeviceResource(pub u64);

smithay::delegate_dispatch2!(Hazel);
