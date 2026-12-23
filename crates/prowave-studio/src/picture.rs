//! A picture the interface uploaded to draw a window, kept with the state it pictures so that
//! the two live and die together. Only the interface that made it knows what is in it.
use std::any::Any;

pub struct Picture(Box<dyn Any>);

impl Picture {
    pub fn new(uploaded: impl Any) -> Self {
        Self(Box::new(uploaded))
    }

    /// What was uploaded, when it is a `T`.
    pub fn get<T: Any>(&self) -> Option<&T> {
        self.0.downcast_ref()
    }
}
