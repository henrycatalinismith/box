//! Registers embedded fonts with CoreText for this process.
//!
//! gpui's `add_fonts` keeps fonts in its own in-memory source, which is
//! enough to use them by name as a primary font, but CoreText's fallback
//! cascade (used for characters the primary font lacks) only looks at
//! fonts CoreText itself knows about. Registering the font with
//! CTFontManagerRegisterGraphicsFont makes it available to the cascade.

use std::ffi::c_void;
use std::ptr;

type CFTypeRef = *const c_void;

#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
    fn CFDataCreate(allocator: CFTypeRef, bytes: *const u8, length: isize) -> CFTypeRef;
    fn CFRelease(cf: CFTypeRef);
}

#[link(name = "CoreGraphics", kind = "framework")]
unsafe extern "C" {
    fn CGDataProviderCreateWithCFData(data: CFTypeRef) -> CFTypeRef;
    fn CGFontCreateWithDataProvider(provider: CFTypeRef) -> CFTypeRef;
}

#[link(name = "CoreText", kind = "framework")]
unsafe extern "C" {
    fn CTFontManagerRegisterGraphicsFont(font: CFTypeRef, error: *mut CFTypeRef) -> bool;
}

/// Make the font in `bytes` available to CoreText (including font
/// fallback) for the lifetime of the process.
pub fn register(bytes: &'static [u8]) -> Result<(), &'static str> {
    // SAFETY: plain CoreFoundation calls; every created object is released,
    // and CoreText retains the font it registers.
    unsafe {
        let data = CFDataCreate(ptr::null(), bytes.as_ptr(), bytes.len() as isize);
        if data.is_null() {
            return Err("couldn't copy font data");
        }
        let provider = CGDataProviderCreateWithCFData(data);
        CFRelease(data);
        if provider.is_null() {
            return Err("couldn't create a data provider");
        }
        let font = CGFontCreateWithDataProvider(provider);
        CFRelease(provider);
        if font.is_null() {
            return Err("not a valid font");
        }
        let registered = CTFontManagerRegisterGraphicsFont(font, ptr::null_mut());
        CFRelease(font);
        if registered { Ok(()) } else { Err("CoreText refused to register the font") }
    }
}
