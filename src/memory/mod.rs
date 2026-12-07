pub mod gc;
mod heap_ptr;
mod stateless_allocator;

pub(crate) use heap_ptr::HeapPtr;
pub(crate) use stateless_allocator::StatelessAllocator;
