use crate::{memory::gc::GcPtr, value::Object};

pub trait AsObjectPtr {
	fn as_object_ptr(&self) -> GcPtr<Object>;
}
