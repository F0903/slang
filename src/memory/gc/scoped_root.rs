use std::{fmt::Debug, ops::{Deref, DerefMut}};

use crate::{value::object::AsObjectPtr, memory::gc::GC};

// Wrapper that registers an Object as a root object in its scope.
// Used as a utility to make sure the GC doesn't accidentally clean up
// any objects that are being actively created and hasn't yet been registered.
pub struct ScopedRoot<T>
where
	T: AsObjectPtr + Copy,
{
	value: T,
}

impl<T> ScopedRoot<T>
where
	T: AsObjectPtr + Copy,
{
	#[inline]
	pub fn register(value: T) -> Self {
		GC.register_temp_root(value.as_object_ptr());
		Self { value }
	}

	/// Gets the inner object. The object is still temp rooted for the remainder of the scope.
	#[inline]
	pub fn get_object(&self) -> T {
		self.value
	}
}

impl<T> Drop for ScopedRoot<T>
where
	T: AsObjectPtr + Copy,
{
	#[inline]
	fn drop(&mut self) {
		GC.unregister_temp_root(self.value.as_object_ptr());
	}
}

impl<T> Deref for ScopedRoot<T>
where
	T: AsObjectPtr + Copy + Deref,
{
	type Target = <T as Deref>::Target;

	#[inline]
	fn deref(&self) -> &Self::Target {
		self.value.deref()
	}
}

impl<T> DerefMut for ScopedRoot<T>
where
	T: AsObjectPtr + Copy + DerefMut,
{
	#[inline]
	fn deref_mut(&mut self) -> &mut Self::Target {
		self.value.deref_mut()
	}
}

impl<T> Debug for ScopedRoot<T>
where
	T: AsObjectPtr + Copy + Debug
{
	fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
		T::fmt(&self.value, f)
	}
}
