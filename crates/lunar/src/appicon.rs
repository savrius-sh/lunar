//! The window icon, set from C++: cxx-qt-lib has no QIcon.

#[cxx::bridge]
mod ffi {
    unsafe extern "C++" {
        include!("lunar/include/appicon.h");

        #[cxx_name = "lunarSetWindowIcon"]
        fn set_window_icon();
    }
}

pub use ffi::set_window_icon;
