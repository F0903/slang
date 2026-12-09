use std::{
	alloc::{self}, fmt::{Debug, Display}, marker::Unsize, ops::{Deref, DerefMut}, ptr::NonNull,
};

use crate::{hashing::Hashable, memory::{gc::DropDealloc, stateless_allocator::StatelessAllocator}};

/// A manual version of Box. Internally boxes the value and then leaks the box to manage its raw pointer.
/// SAFETY: This is a wrapper around a NonNull pointer, cloning will only clone the pointer, and not the underlying data.
pub struct HeapPtr<T: ?Sized, A: StatelessAllocator = alloc::Global> {
	mem: NonNull<T>,
	#[cfg(debug_assertions)]
	dealloced: bool,
	alloc: std::marker::PhantomData<A>
}

impl<T, A: StatelessAllocator> HeapPtr<T, A>
{
	#[inline]
	pub fn alloc(obj: T) -> Self {
		Self::alloc_in(obj, A::INSTANCE)
	}

	#[inline]
	fn alloc_in(obj: T, alloc: A) -> Self {
		let (ptr, _) = Box::into_non_null_with_allocator(Box::new_in(obj, alloc));
		Self {
			// SAFETY: This is guaranteed to be non-null, as we are literally creating the Box right here.
			mem: ptr,
			#[cfg(debug_assertions)]
			dealloced: false,
			alloc: std::marker::PhantomData
		}
	}

	/// This will take ownership of the object and return it.
	/// This makes the underlying value be exposed to the normal drop rules.
	#[inline]
	pub fn take_in(self, alloc: A) -> T {
		// SAFETY: This is always guaranteed to be non-null.
		let val = unsafe { *Box::from_raw_in(self.mem.as_ptr(), &alloc) };
		val
	}
}

impl<T: ?Sized, A: StatelessAllocator> HeapPtr<T, A>
{
	#[inline]
	pub fn take_box(boxed: Box<T>) -> Self {
		Self {
			// SAFETY: This is guaranteed to be non-null, as we are literally creating the Box right here.
			mem: unsafe { NonNull::new_unchecked(Box::leak(boxed)) },
			#[cfg(debug_assertions)]
			dealloced: false,
			alloc: std::marker::PhantomData
		}
	}

	#[inline]
	pub const fn from_raw(ptr: NonNull<T>) -> Self {
		Self {
			mem: ptr,
			#[cfg(debug_assertions)]
			dealloced: false,
			alloc: std::marker::PhantomData
		}
	}

	#[inline]
	pub fn dealloc(&mut self) {
		self.dealloc_in(A::INSTANCE);
	}

	#[inline]
	pub fn dealloc_in(&mut self, alloc: A) {
		#[cfg(debug_assertions)]
		{
			assert!(!self.dealloced, "Double free detected!");
			self.dealloced = true;
		}
		// SAFETY: We are deallocating the memory that we own, and we are guaranteed to have a valid pointer.
		unsafe {
			drop(Box::from_non_null_in(self.mem, alloc));
		}
	}

	#[inline]
	pub fn dealloc_on_drop(self) -> DropDealloc<T, A> {
		DropDealloc::new(self)
	}

	#[inline]
	pub const fn get(&self) -> &T {
		#[cfg(debug_assertions)]
		{
			assert!(!self.dealloced, "Use after free detected!");
		}
		// SAFETY: self.mem is always guaranteed to be non-null and valid.
		unsafe { self.mem.as_ref() }
	}

	#[inline]
	pub const fn get_mut(&mut self) -> &mut T {
		#[cfg(debug_assertions)]
		{
			assert!(!self.dealloced, "Use after free detected!");
		}
		// SAFETY: self.mem is always guaranteed to be non-null and valid.
		unsafe { self.mem.as_mut() }
	}

	#[inline]
	pub const fn get_raw(&self) -> NonNull<T> {
		#[cfg(debug_assertions)]
		{
			assert!(!self.dealloced, "Use after free detected!");
		}
		self.mem
	}

	#[inline]
	pub fn get_address(&self) -> usize {
		#[cfg(debug_assertions)]
		{
			assert!(!self.dealloced, "Use after free detected!");
		}
		self.mem.addr().into()
	}

	/// Coerce this pointer to a trait object pointer (e.g., GcPtr<dyn Trait>).
	#[inline]
	pub fn as_dyn<D: ?Sized>(&self) -> HeapPtr<D, A>
	where
		T: Unsize<D>,
	{
		#[cfg(debug_assertions)]
		{
			assert!(!self.dealloced, "Use after free detected!");
		}

		// SAFETY: The pointer was originally created from a Box<T> and T: Unsize<D>,
		// so the conversion is valid (just like Box<T> -> Box<D>).
		HeapPtr {
			mem: self.mem,
			#[cfg(debug_assertions)]
			dealloced: self.dealloced,
			alloc: std::marker::PhantomData
		}
	}
}

impl<T: ?Sized, A: StatelessAllocator> Clone for HeapPtr<T, A>
{
	#[inline]
	fn clone(&self) -> Self {
		#[cfg(debug_assertions)]
		{
			assert!(!self.dealloced, "Use after free detected!");
		}

		Self {
			mem: self.mem,
			#[cfg(debug_assertions)]
			dealloced: self.dealloced,
			alloc: std::marker::PhantomData
		}
	}
}

impl<T: ?Sized, A: StatelessAllocator> Copy for HeapPtr<T, A> {}

impl<T: ?Sized + Display + Debug, A: StatelessAllocator> Display for HeapPtr<T, A>
{
	fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
		#[cfg(debug_assertions)]
		{
			assert!(!self.dealloced, "Use after free detected!");
		}

		// SAFETY: self.mem is always guaranteed to be non-null and valid.
		unsafe { f.write_fmt(format_args!("{:?} -> {}", self.mem, self.mem.as_ref())) }
	}
}

impl<T: ?Sized + Debug, A: StatelessAllocator> Debug for HeapPtr<T, A>
{
	fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
		#[cfg(debug_assertions)]
		{
			assert!(!self.dealloced, "Use after free detected!");
		}

		f.write_fmt(format_args!("{:?} -> {:?}", self.mem, self.mem))
	}
}

impl<T: ?Sized, A: StatelessAllocator> Deref for HeapPtr<T, A>
{
	type Target = T;

	#[inline]
	fn deref(&self) -> &Self::Target {
		// SAFETY: self.mem is always guaranteed to be non-null and valid.
		unsafe { self.mem.as_ref() }
	}
}

impl<T: ?Sized, A: StatelessAllocator> DerefMut for HeapPtr<T, A>
{
	#[inline]
	fn deref_mut(&mut self) -> &mut Self::Target {
		// SAFETY: self.mem is always guaranteed to be non-null and valid.
		unsafe { self.mem.as_mut() }
	}
}

impl<T: ?Sized, A: StatelessAllocator> PartialEq for HeapPtr<T, A>
{
	#[inline]
	fn eq(&self, other: &Self) -> bool {
		// SAFETY: self.mem is always guaranteed to be non-null and valid.
		std::ptr::addr_eq(self.mem.as_ptr(), other.mem.as_ptr())
	}
}

impl<T: ?Sized + Hashable, A: StatelessAllocator> Hashable for HeapPtr<T, A>
{
	#[inline]
	fn get_hash(&self) -> u32 {
		T::get_hash(self.get())
	}
}
