mod editor;
pub mod helpers;
mod protocol;
mod wire;

pub use editor::{Editor, checked_value, selected_value, text_value};
pub use protocol::*;
#[doc(hidden)]
pub use wire::{allocate, dispatch};

pub trait Plugin: Default + 'static {
    fn on_event(&mut self, event: Event, editor: &Editor) -> Result<(), Error>;
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Error(pub String);

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for Error {}

impl From<&str> for Error {
    fn from(message: &str) -> Self {
        Self(message.to_owned())
    }
}

impl From<String> for Error {
    fn from(message: String) -> Self {
        Self(message)
    }
}

#[macro_export]
macro_rules! register {
    ($plugin:ty) => {
        #[cfg(not(target_arch = "wasm32"))]
        pub fn native_plugin() -> impl $crate::Plugin {
            <$plugin>::default()
        }

        #[cfg(target_arch = "wasm32")]
        mod bytepad_exports {
            use super::*;

            thread_local! {
                static PLUGIN: std::cell::RefCell<$plugin> = std::cell::RefCell::default();
            }

            #[unsafe(no_mangle)]
            extern "C" fn bytepad_alloc(len: u32) -> *mut u8 {
                $crate::allocate(len as usize)
            }

            #[unsafe(no_mangle)]
            extern "C" fn bytepad_event(pointer: *mut u8, len: u32) -> u64 {
                PLUGIN.with_borrow_mut(|plugin| $crate::dispatch(plugin, pointer, len as usize))
            }
        }
    };
}
