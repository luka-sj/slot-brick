mod bind;
#[cfg(feature = "brick")]
mod brick;
mod device;
pub mod evdev;
#[cfg(feature = "host")]
mod host;
#[cfg(feature = "host")]
mod keys;
mod mask;
#[cfg(feature = "host")]
mod pad;
mod table;
pub mod touch;
pub mod trace;

pub use bind::{btn_device, device_btn};
#[cfg(feature = "brick")]
pub use brick::{
    fn_change, input_cfg, pin_changes, BrickInput, Buttons, PinMap, Pins, BRICK_PINS, FN_PIN,
};
pub use device::DeviceInput;
#[cfg(feature = "host")]
pub use host::HostInput;
pub use mask::Pad;
pub use table::Table;
