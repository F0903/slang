use std::alloc::{self, Allocator};

use crate::memory::gc::GcAlloc;

/// # Safety
/// All values of `Self` must be interchangeable: memory allocated through
/// one instance may be deallocated through any other.
pub unsafe trait StatelessAllocator: Allocator + Copy {
    const INSTANCE: Self;
}

unsafe impl StatelessAllocator for alloc::Global {
    const INSTANCE: Self = alloc::Global;
}
unsafe impl StatelessAllocator for GcAlloc {
    const INSTANCE: Self = GcAlloc;
}
