//! A stand-in for `libloading` where there is no dynamic loading (a browser): the plug-in hosts
//! compile, and every load fails with a message. Nothing can ever be loaded, so no symbol
//! exists.
use std::convert::Infallible;
use std::ffi::OsStr;
use std::fmt;
use std::marker::PhantomData;

/// Why a library cannot be loaded here.
#[derive(Debug)]
pub struct Error;

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("plug-ins cannot be loaded in a browser")
    }
}

impl std::error::Error for Error {}

/// A loaded library: there is none.
pub struct Library(Infallible);

impl Library {
    /// Always fails.
    ///
    /// # Safety
    /// Nothing is loaded; the signature mirrors `libloading`.
    pub unsafe fn new<P: AsRef<OsStr>>(_path: P) -> Result<Self, Error> {
        Err(Error)
    }

    /// Unreachable: no value of this type exists.
    ///
    /// # Safety
    /// As above.
    pub unsafe fn get<T>(&self, _symbol: &[u8]) -> Result<Symbol<T>, Error> {
        match self.0 {}
    }
}

/// A symbol of a library: there is none.
pub struct Symbol<T>(Infallible, PhantomData<T>);

impl<T> std::ops::Deref for Symbol<T> {
    type Target = T;

    fn deref(&self) -> &T {
        match self.0 {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nothing_can_be_loaded() {
        // SAFETY: the stand-in loads nothing.
        let library = unsafe { Library::new("libc.so.6") };
        assert!(library.is_err());
        assert!(Error.to_string().contains("browser"));
    }
}
