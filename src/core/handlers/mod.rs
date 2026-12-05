use crate::core::Hazel;

pub mod compositor;
pub mod dmabuf;
pub mod fractional_scale;
pub mod shm;

pub struct VirtualDeviceResource(pub u64);

smithay::delegate_dispatch2!(Hazel);
