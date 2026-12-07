use std::alloc::Allocator;
use super::GC;

#[derive(Clone, Copy, Default, Debug)]
pub struct GcAlloc;

unsafe impl Allocator for GcAlloc {
	fn allocate(&self, layout: std::alloc::Layout) -> Result<std::ptr::NonNull<[u8]>, std::alloc::AllocError> {
    	GC.allocate(layout)
	}

	unsafe fn deallocate(&self, ptr: std::ptr::NonNull<u8>, layout: std::alloc::Layout) {
    	unsafe { GC.deallocate(ptr, layout) };
	}
}
