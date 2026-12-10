use crate::{
	collections::{DynArray, HashTable}, hashing::{GlobalHashMethod, HashMethod}, memory::gc::{GC, ScopedRoot}, value::object::{InternedString, ObjectRef},
};

#[derive(Debug)]
pub struct StringInterner {
	// Since the objects lifetimes are managed by the GC, we can't deallocate them here.
	strings: HashTable<ObjectRef<InternedString>, ()>,
}

impl StringInterner {
	pub const fn new() -> Self {
		Self {
			strings: HashTable::new(),
		}
	}

	pub fn get_interned_strings_count(&self) -> usize {
		self.strings.count()
	}

	pub(crate) fn get_interned_strings(&self) -> impl Iterator<Item = ObjectRef<InternedString>> {
		self.strings.entries().map(|x| x.key)
	}

	pub fn remove(
		&mut self,
		string: ObjectRef<InternedString>,
	) -> Result<ObjectRef<InternedString>, &'static str> {
		let string = self
			.strings
			.delete(string)
			.map(|x| x.key)
			.ok_or("Could not find string to remove!")?;
		Ok(string)
	}

	fn create_string(&mut self, str: &str) -> ScopedRoot<ObjectRef<InternedString>> {
		let new_string = GC.create_string(InternedString::new(str));
		self.strings.set(new_string.get_object(), ());
		new_string
	}

	pub fn make_string(&mut self, str: &str) -> ScopedRoot<ObjectRef<InternedString>> {
		self.strings
			.find_string(GlobalHashMethod::hash(str.as_bytes()), |k| k == str)
			.map(|x| x.key)
			.map(|string| ScopedRoot::register(string))
			.unwrap_or_else(|| self.create_string(str))
	}

	pub fn concat_strings(&mut self, lhs: &str, rhs: &str) -> ScopedRoot<ObjectRef<InternedString>> {
		let hash = GlobalHashMethod::update(GlobalHashMethod::update(GlobalHashMethod::INITIAL, lhs.as_bytes()), rhs.as_bytes());
		let len = lhs.len() + rhs.len();

		if let Some(existing) = self.strings.find_string(hash, |k| k.len() == len && k.starts_with(lhs) && k.ends_with(rhs)) {
			return ScopedRoot::register(existing.key)
		}

		let mut buf = DynArray::new_with_cap(len);
		buf.push_slice(lhs.as_bytes());
		buf.push_slice(rhs.as_bytes());
		let string = GC.create_string(InternedString::new_raw_with_hash(buf, hash));
		self.strings.set(string.get_object(), ());
		string
	}
}
