use std::{alloc::{Allocator, Global, Layout}, fmt::Debug, mem::MaybeUninit, ptr::NonNull};

use crate::{
    collections::DynArrayIter, dbg_println, hashing::{GlobalHashMethod, HashMethod, Hashable}, memory::{GC, Gc},
};

#[derive(Debug)]
pub struct DynArray<T, A: Allocator = Global>
where
    T: Debug,
{
    data: Option<NonNull<T>>,
    count: usize,
    capacity: usize,
    init_value: Option<T>,
    alloc: A
}

impl<T: Debug> Default for DynArray<T, Global>
{
    fn default() -> Self {
        Self {
            data: None,
            count: 0,
            capacity: 0,
            init_value: None,
            alloc: Global
        }
    }
}

impl<T: Debug> DynArray<T, Global> {
	pub const fn new() -> Self {
		Self::new_in(Global)
	}

	pub fn new_with_cap(cap: usize) -> Self {
		Self::new_in_with_cap(cap, Global)
	}

	pub const fn new_with_init(init_value: T) -> Self {
    	Self::new_in_with_init(init_value, Global)
    }

    pub fn new_with_cap_and_init(cap: usize, init_value: T) -> Self {
    	Self::new_in_with_cap_and_init(cap, init_value, Global)
    }
}

#[allow(dead_code)]
impl<T: Debug> DynArray<T, &Gc>
{
	pub const fn new_gc() -> Self {
		Self::new_in(&GC)
	}

	pub fn new_gc_with_cap(cap: usize) -> Self {
		Self::new_in_with_cap(cap, &GC)
    }

    pub const fn new_gc_with_init(init_value: T) -> Self {
    	Self::new_in_with_init(init_value, &GC)
    }

    pub fn new_gc_with_cap_and_init(cap: usize, init_value: T) -> Self {
    	Self::new_in_with_cap_and_init(cap, init_value, &GC)
    }
}

/// SAFETY: This is a simple "dynamic array" with minimal safety. It is up to the user to ensure that the data inside is initialized and valid for reading.
impl<T, A: Allocator> DynArray<T, A>
where
    T: Debug,
{
	pub const fn new_in(alloc: A) -> Self {
		Self {
   			data: None,
            count: 0,
            capacity: 0,
            init_value: None,
            alloc: alloc,
		}
	}

	pub fn new_in_with_cap(cap: usize, alloc: A) -> Self {
        let mut me = Self::new_in(alloc);
        if cap > 0 {
            me.grow_array_to(cap);
        }
        me
    }

    pub const fn new_in_with_init(init_value: T, alloc: A) -> Self {
        Self {
            data: None,
            count: 0,
            capacity: 0,
            init_value: Some(init_value),
            alloc
        }
    }

    pub fn new_in_with_cap_and_init(cap: usize, init_value: T, alloc: A) -> Self {
        let mut me = Self::new_in_with_init(init_value, alloc);
        me.grow_array_to(cap);
        me
    }

    pub(crate) const fn get_raw_ptr(&self) -> Option<NonNull<T>> {
        self.data
    }

    /// BE CAREFUL
    pub(crate) const unsafe fn set_count(&mut self, new_count: usize) {
        self.count = new_count;
    }

    pub const fn get_count(&self) -> usize {
        self.count
    }

    pub const fn get_capacity(&self) -> usize {
        self.capacity
    }

    pub const fn next_growth_capacity(&self) -> usize {
        const MIN_CAP: usize = 16;
        const GROW_FACTOR: usize = 2;
        if self.capacity < MIN_CAP {
            MIN_CAP
        } else {
            self.capacity * GROW_FACTOR
        }
    }

    pub fn grow_array(&mut self) {
        self.grow_array_to(self.next_growth_capacity())
    }

    // Insert val at the specified index.
    pub fn insert(&mut self, index: usize, val: T) {
        if self.capacity < index + 1 {
            self.grow_array_to(index + 1);
        }
        // SAFETY: we can unwrap here, since the above statement guarantees that we have data at this point.
        let data = unsafe { self.data.unwrap_unchecked() };

        // SAFETY: index is guaranteed to be less than self.count, and we already grew the arroy is it was out of bounds.
        unsafe {
            let value = data.add(index);

            if index < self.count {
                // Shift everything over once for our element to be inserted.
                value.copy_to(value.add(1), self.count - index);
            }

            value.write(val);
            self.count += 1;
        }
    }

    pub fn push(&mut self, val: T) {
        if self.capacity < self.count + 1 {
            self.grow_array();
        }
        // SAFETY: we can unwrap here, since the above statement guarantees that we have data at this point.
        let data = unsafe { self.data.unwrap_unchecked() };

        // SAFETY: since we check for capacity at the top, we are not going out of bounds here.
        unsafe {
            data.add(self.count).write(val);
            self.count += 1;
        }
    }

    pub fn push_ptr(&mut self, val: *const T, count: usize) {
        if self.capacity < self.count + count {
            self.grow_array_to(self.count + count);
        }
        // SAFETY: we can unwrap here, since the above statement guarantees that we have data at this point.
        let data = unsafe { self.data.unwrap_unchecked() };

        // SAFETY: since we check for capacity at the top, we are not going out of bounds here.
        unsafe {
            let mut base = data.add(self.count);
            val.copy_to_nonoverlapping(base.as_mut(), count);
            self.count += count
        }
    }

    pub fn push_array(&mut self, other: &DynArray<T, A>) {
        if let Some(other_data) = other.data {
            self.push_ptr(other_data.as_ptr(), other.count)
        }
    }

    pub fn copy_read(&self, index: usize) -> T {
        debug_assert!(index < self.count, "Index out of bounds: {}", index);
        debug_assert!(self.data.is_some(), "Tried to read from empty array!");

        // SAFETY: In debug mode we are guaranteed to have data here, in release mode this isn't supposed to happen (lol)
        let data = unsafe { self.data.unwrap_unchecked() };

        // SAFETY: we already checked that index < self.count
        unsafe { data.add(index).read() }
    }

    pub fn replace(&mut self, index: usize, new_val: T) {
        debug_assert!(index < self.count, "Index out of bounds: {}", index);
        // SAFETY: we can unwrap here, since the above statement guarantees that we have data at this point.
        let data = unsafe { self.data.unwrap_unchecked() };
        // SAFETY: we already checked that index < self.count, so we are guaranteed to be in-bounds and initialized.
        unsafe {
            let value = data.add(index);
            // Drop the old value at index
            std::ptr::drop_in_place(value.as_ptr());
            value.write(new_val)
        }
    }

    /// Gets a reference to the value at the given offset within the capacity of the array.
    /// SAFETY: this lets you get a value out of self.count bounds, but inside self.capacity. You are responsible for making sure the value is initialized
    pub unsafe fn get_memory_unchecked(&self, offset: usize) -> &T {
        debug_assert!(
            offset < self.capacity,
            "Index out of bounds: {} (count: {})",
            offset,
            self.count
        );
        // SAFETY: we can unwrap here, since the above statement guarantees that we have data at this point.
        let data = unsafe { self.data.unwrap_unchecked() };
        // SAFETY: we already checked that index < self.capacity
        unsafe { data.add(offset).as_ref() }
    }

    /// Gets a mutable reference to the value at the given offset within the capacity of the array.
    /// SAFETY: this lets you get a value out of self.count bounds, but inside self.capacity. You are responsible for making sure the value is initialized
    pub unsafe fn get_memory_mut_unchecked(&self, offset: usize) -> &mut T {
        debug_assert!(
            offset < self.capacity,
            "Index out of bounds: {} (count: {})",
            offset,
            self.count
        );
        // SAFETY: we can unwrap here, since the above statement guarantees that we have data at this point.
        let data = unsafe { self.data.unwrap_unchecked() };
        // SAFETY: we already checked that index < self.capacity
        unsafe { data.add(offset).as_mut() }
    }

    /// Gets a reference to the value at the given index within the element count of the array.
    pub fn get(&self, index: usize) -> &T {
        debug_assert!(
            index < self.count,
            "Index out of bounds: {} (count: {})",
            index,
            self.count
        );
        // SAFETY: we can unwrap here, since the above statement guarantees that we have data at this point.
        let data = unsafe { self.data.unwrap_unchecked() };
        // SAFETY: we already checked that index < self.count
        unsafe { data.add(index).as_ref() }
    }

    /// Gets a mutable reference to the value at the given index within the element count of the array.
    #[allow(dead_code)]
    pub fn get_mut(&mut self, index: usize) -> &mut T {
        debug_assert!(
            index < self.count,
            "Index out of bounds: {} (count: {})",
            index,
            self.count
        );
        // SAFETY: we can unwrap here, since the above statement guarantees that we have data at this point.
        let data = unsafe { self.data.unwrap_unchecked() };
        // SAFETY: we already checked that index < self.count
        unsafe { data.add(index).as_mut() }
    }

    pub const fn as_slice(&self) -> &[T] {
        if let Some(data) = self.data {
            // SAFETY: we just checked that data is valid
            unsafe { std::slice::from_raw_parts(data.as_ptr(), self.count) }
        } else {
            &[]
        }
    }

    pub const fn as_mut_slice(&mut self) -> &mut [T] {
        if let Some(data) = self.data {
            // SAFETY: we just checked that data is valid
            unsafe { std::slice::from_raw_parts_mut(data.as_ptr(), self.count) }
        } else {
            &mut []
        }
    }

    pub fn iter<'a>(&'a self) -> std::slice::Iter<'a, T> {
        if self.data.is_none() {
            return [].iter();
        }

        self.as_slice().iter()
    }

    pub fn iter_mut<'a>(&'a mut self) -> std::slice::IterMut<'a, T> {
        if self.data.is_none() {
            return [].iter_mut();
        }

        self.as_mut_slice().iter_mut()
    }

    /// An iterator over the memory of the array (the whole capacity), which may contain uninitialized values.
    pub fn memory_iter<'a>(&'a self) -> std::slice::Iter<'a, MaybeUninit<T>> {
        if let Some(data) = self.data {
            // SAFETY: we just checked that data is valid
            unsafe { std::slice::from_raw_parts(data.as_ptr().cast(), self.capacity) }.iter()
        } else {
            [].iter()
        }
    }

    /// An iterator over the memory of the array (the whole capacity), which may contain uninitialized values.
    /// This aditionally is a mutable iterator, so be careful.
    pub fn memory_iter_mut<'a>(&'a self) -> std::slice::IterMut<'a, MaybeUninit<T>> {
        if let Some(data) = self.data {
            // SAFETY: we just checked that data is valid
            unsafe {
                std::slice::from_raw_parts_mut(data.as_ptr().cast(), self.capacity).iter_mut()
            }
        } else {
            [].iter_mut()
        }
    }

    fn realloc(&mut self, to: usize) {
    	let old_cap = self.capacity;
	    let old_layout = Layout::array::<T>(old_cap).unwrap();

     	let new_cap = to;
	    let new_layout = Layout::array::<T>(new_cap).unwrap();

		let data = self.data;

	    if new_cap == 0 {
			// If new_cap is 0, treat it as a dealloc operation.

			if let Some(ptr) = data {
				// SAFETY: ptr is guaranteed to be allocated via the same allocator, and the layout is guaranteed to be correct.
	            unsafe {
	                self.alloc.deallocate(ptr.cast(), old_layout);
	            }
	        }
			self.data = None;
			self.capacity = 0;
            return;
	    }

	    let ptr = if let Some(ptr) = data {
			ptr
	    } else {
			// If data is null, allocate new block for it.

			let block = self.alloc.allocate(new_layout).expect("Unable to allocate memory!");
			self.data = Some(block.cast());
			self.capacity = new_cap;
			return;
		};


	   let block = if new_cap > old_cap {
	        // SAFETY: we just checked that ptr is not null, so we can safely grow it.
	        let block = unsafe {
	            self.alloc.grow(ptr.cast(), old_layout, new_layout)
	                .expect("Unable to allocate memory!")
	        };
	        block
	    } else {
	        // SAFETY: we just checked that ptr is not null, so we can safely shrink it.
	        let block = unsafe {
	            self.alloc.shrink(ptr.cast(), old_layout, new_layout)
	                .unwrap()
	        };
	        block
	    };
		self.data = Some(block.cast());
		self.capacity = new_cap;
    }

    fn grow_array_to(&mut self, to: usize) {
    	let old_cap = self.capacity;
        self.realloc(to);
        if to == 0 {
        	return;
        }

        // Copy init value to each new slot
        if let Some(init) = &self.init_value {
            // SAFETY: in the block above, we either set self.data to the just allocated block, or return. So this is guranteed to be valid.
            let data = unsafe { self.data.unwrap_unchecked() };
            let copy_start = old_cap;
            let copy_end = self.capacity;
            for i in copy_start..copy_end {
                // SAFETY: data is guaranteed to be valid, and we are iterating up to self.capacity, so we are in bounds.
                unsafe {
                    (init as *const T).copy_to_nonoverlapping(data.as_ptr().add(i), 1);
                }
            }
        }
    }

    pub fn remove_at(&mut self, index: usize) -> T {
        debug_assert!(self.data.is_some(), "Cannot remove data from empty array!");
        debug_assert!(
            index < self.count,
            "Index out of bounds: {} (count: {})",
            index,
            self.count
        );

        // SAFETY: we can unwrap here, since the asserts above guarantees that we have data at this point.
        let data = unsafe { self.data.unwrap_unchecked() };
        unsafe {
            let val_pointer = data.add(index);
            let val = val_pointer.read();
            val_pointer
                .add(1)
                .copy_to(val_pointer, self.count - (index + 1));
            self.count -= 1;
            val
        }
    }

    pub fn pop(&mut self) -> T {
        debug_assert!(self.count > 0, "Cannot pop from an empty array!");
        self.remove_at(self.get_count() - 1)
    }

    pub fn remove_predicate(&mut self, predicate: impl Fn(&T) -> bool) -> Result<T, &'static str> {
        let mut index_to_remove = None;
        for (i, value) in self.iter().enumerate() {
            if predicate(value) {
                index_to_remove = Some(i);
                break;
            }
        }

        if let Some(index) = index_to_remove {
            Ok(self.remove_at(index))
        } else {
            Err("No element found!")
        }
    }
}

impl<T> DynArray<T>
where
    T: std::fmt::Debug + PartialEq,
{
    pub fn remove_value(&mut self, val: T) -> Result<T, &'static str> {
        let mut index_to_remove = None;
        for (i, value) in self.iter().enumerate() {
            if val == *value {
                index_to_remove = Some(i);
                break;
            }
        }

        if let Some(index) = index_to_remove {
            Ok(self.remove_at(index))
        } else {
            Err("No element found!")
        }
    }
}


impl<T: Debug + Clone, A: Allocator + Clone> Clone for DynArray<T, A>
{
    fn clone(&self) -> Self {
        let mut new_array = if let Some(init) = &self.init_value {
            Self::new_in_with_cap_and_init(self.count, init.clone(), self.alloc.clone())
        } else {
            Self::new_in_with_cap(self.count, self.alloc.clone())
        };

        if let None = self.data {
            return new_array;
        } else if let Some(data) = self.data {
            // SAFETY: we just checked that data is valid, and freshly allocated new_array.
            unsafe {
                let new_data = new_array.data.unwrap_unchecked();
                data.copy_to_nonoverlapping(new_data, self.count);
            }
        }

        new_array.count = self.count;
        new_array
    }
}

// Specialization to make string conversion and raw byte handling easier
impl DynArray<u8> {
    pub unsafe fn read_cast<A>(&self, byte_offset: usize) -> A {
        debug_assert!(
            byte_offset < self.count,
            "Index out of bounds: {} (count: {})",
            byte_offset,
            self.count
        );
        // SAFETY: we can unwrap here, since the above statement guarantees that we have data at this point.
        let data = unsafe { self.data.unwrap_unchecked() };

        // SAFETY: we are guaranteed to be in bounds here.
        unsafe { data.add(byte_offset).cast::<A>().read() }
    }

    pub fn from_str(str: &str) -> Self {
        let mut me = Self::new_in_with_cap(str.len(), Global);
        me.push_ptr(str.as_ptr(), str.len());
        me
    }

    pub const unsafe fn as_str(&self) -> &str {
        let bytes = self.as_bytes();
        unsafe { str::from_utf8_unchecked(bytes) }
    }

    const fn as_bytes(&self) -> &[u8] {
    	if let Some(data) = self.data{
    		// SAFETY: data is always guaranteed to be non-null and aligned.
     		unsafe {std::slice::from_raw_parts(data.as_ptr(), self.count) }
    	} else {
     		&[]
     	}
    }
}

impl Hashable for DynArray<u8> {
    fn get_hash(&self) -> u32 {
       	let bytes = self.as_bytes();
        GlobalHashMethod::hash(bytes)
    }
}

impl PartialEq for DynArray<u8> {
    fn eq(&self, other: &Self) -> bool {
        self.get_hash() == other.get_hash()
    }
}

impl<T: std::fmt::Debug, A: Allocator> Drop for DynArray<T, A> {
    fn drop(&mut self) {
        let data = if let Some(data) = self.data {
        	data
        } else {
        	return;
        };

        dbg_println!("DEBUG DYNARRAY DROP: {:?}", data);

        if self.init_value.is_some() {
            // SAFETY: self.as_mut_slice() will return an empty slice if data is none or count is 0, so this is guaranteed to be safe.
            unsafe {
                std::ptr::drop_in_place(self.as_mut_slice());
            }
        } else {
            // If we don't have an init value, we only drop up until self.count which is guaranteed to be initialized.

            // SAFETY: we only drop up to self.count, so no uninitialized memory will be dropped.
            unsafe {
                let values = std::slice::from_raw_parts_mut(data.as_ptr(), self.count);
                std::ptr::drop_in_place(values);
            }
        }

        // SAFETY: data is guaranteed to be valid at this point.
        unsafe {
        	self.alloc.deallocate(data.cast(), Layout::array::<T>(self.capacity).expect("Unable to create layout for DynArray data!"));
        }

        self.data = None;
        self.capacity = 0;
        self.count = 0;
    }
}

impl<T> IntoIterator for DynArray<T>
where
    T: Debug,
{
    type Item = T;
    type IntoIter = DynArrayIter<T>;

    fn into_iter(self) -> Self::IntoIter {
        DynArrayIter::new(self)
    }
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn test_push() {
		let mut vec = DynArray::new();
		vec.push("hello");
		vec.push("world");

		assert_eq!(vec.get(0), &"hello");
		assert_eq!(vec.get(1), &"world");
	}

	#[test]
	fn test_pop() {
		let mut vec = DynArray::new();
		vec.push("hello");
		vec.push("world");

		let last = vec.pop();
		assert_eq!(last, "world");

		vec.push("everyone");

		assert_eq!(vec.get(0), &"hello");
		assert_eq!(vec.get(1), &"everyone");
	}

	#[test]
	fn test_insert() {
		let mut vec = DynArray::new();
		vec.push("hello");
		vec.push("world");

		vec.insert(1, "dear");

		assert_eq!(vec.get(0), &"hello");
		assert_eq!(vec.get(1), &"dear");
		assert_eq!(vec.get(2), &"world");
	}

	#[test]
	fn test_remove_at() {
		let mut vec = DynArray::new();
		vec.push("hello");
		vec.push("world");

		vec.remove_at(1);

		vec.push("mom");

		assert_eq!(vec.get(0), &"hello");
		assert_eq!(vec.get(1), &"mom");
	}

	#[test]
	fn test_remove_predicate() -> Result<(), Box<dyn std::error::Error>> {
		let mut vec = DynArray::new();
		vec.push("Caspar Copernicus");
		vec.push("Janus Jensen");
		vec.push("Frederik Frederikssen");

		let removed = vec.remove_predicate(|x| x.starts_with("J"))?;
		assert_eq!(removed, "Janus Jensen");

		assert_eq!(vec.get(0), &"Caspar Copernicus");
		assert_eq!(vec.get(1), &"Frederik Frederikssen");
		Ok(())
	}

	#[test]
	fn test_growth() {
		let mut vec = DynArray::new();

		let ceil = 1000;

		for i in 0..ceil {
			vec.push(i);
		}

		for i in 0..ceil {
			assert_eq!(*vec.get(i), i);
		}
	}
}
