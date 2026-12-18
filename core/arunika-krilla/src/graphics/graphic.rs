use crate::graphics::xobject::XObject;
use crate::stream::Stream;

#[derive(PartialEq, Eq, Debug, Hash, Clone)]
pub struct Graphic {

    pub(crate) x_object: XObject,
}

impl Graphic {

    pub fn new(stream: Stream, isolated: bool) -> Self {
        Self {
            x_object: XObject::new(stream, isolated, false, None),
        }
    }
}
