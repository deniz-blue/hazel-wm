use crate::core::Hazel;

pub mod compositor;
pub mod dmabuf;
pub mod fractional_scale;
pub mod seat;
pub mod shm;
pub mod virtual_keyboard;
pub mod virtual_pointer;

pub struct VirtualDeviceResource(pub u64);

smithay::delegate_dispatch2!(Hazel);
