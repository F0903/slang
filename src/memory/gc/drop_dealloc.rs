use std::{alloc::{self}, ops::{Deref, DerefMut}};

use crate::{dbg_println, memory::{HeapPtr, stateless_allocator::StatelessAllocator}};

/// A wrapper around a HeapPtr that automatically deallocates the memory when dropped.
pub struct DropDealloc<T: ?Sized, A: StatelessAllocator = alloc::Global> {
	inner: HeapPtr<T, A>,
}

impl<T: ?Sized, A: StatelessAllocator> DropDealloc<T, A> {
	pub const fn new(value: HeapPtr<T, A>) -> Self {
		Self { inner: value }
	}
}

impl<T: ?Sized, A: StatelessAllocator> Deref for DropDealloc<T, A> {
	type Target = HeapPtr<T, A>;

	fn deref(&self) -> &Self::Target {
		&self.inner
	}
}

impl<T: ?Sized, A: StatelessAllocator> DerefMut for DropDealloc<T, A> {
	fn deref_mut(&mut self) -> &mut Self::Target {
		&mut self.inner
	}
}

impl<T: ?Sized, A: StatelessAllocator> Drop for DropDealloc<T, A> {
	fn drop(&mut self) {
		dbg_println!("DROPDEALLOC DROP");
		self.inner.dealloc();
	}
}
