use crate::{memory::gc::ScopedRoot, value::object::{Closure, Function, InternedString, NativeFunction, ObjectRef, Upvalue}};

pub trait ObjectAllocator {
	fn intern(&mut self, s: &str) -> ScopedRoot<ObjectRef<InternedString>>;
	fn concat_strings(&mut self, lhs: &str, rhs: &str) -> ScopedRoot<ObjectRef<InternedString>>;

	fn alloc_function(&mut self, func: Function) -> ScopedRoot<ObjectRef<Function>>;
	fn alloc_native_function(&mut self, func: NativeFunction) -> ScopedRoot<ObjectRef<NativeFunction>>;
	fn alloc_closure(&mut self, closure: Closure) -> ScopedRoot<ObjectRef<Closure>>;
	fn alloc_upvalue(&mut self, upvalue: Upvalue) -> ScopedRoot<ObjectRef<Upvalue>>;
}
