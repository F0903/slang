use std::ptr::NonNull;

use super::{callframe::CallFrame, opcode::OpCode};
#[cfg(debug_assertions)]
use crate::debug::disassemble_instruction;
use crate::{
	collections::{DynArray, HashTable, Stack}, compiler::{Compiler, FunctionType}, dbg_println, debug::disassemble_chunk, error::{Error, Result}, memory::gc::{GC, Gc, GcPtr, MarkRoots, RootMarker, ScopedRoot}, value::{
		ObjectType, Value, ValueType, object::{self, Closure, Function, InternedString, NativeFunction, ObjectRef},
	}, vm::object_allocator::ObjectAllocator,
};

pub const STACK_MAX: usize = 1024;
pub const MAX_CALLFRAMES: usize = 256;


#[derive(Debug)]
pub struct Vm {
	stack: Stack<Value, STACK_MAX>,
	globals: HashTable<ObjectRef<InternedString>, Value>,
	callframes: Stack<CallFrame, MAX_CALLFRAMES>,
	open_upvalues: Option<ObjectRef<object::Upvalue>>,
}

impl Vm {
	pub fn new() -> GcPtr<Self> {
		let me = GcPtr::alloc(Self {
			stack: Stack::new(),
			globals: HashTable::new(),
			callframes: Stack::new(),
			open_upvalues: None,
		});
		// SAFETY: Since Vm's can only be created via heap allocation, its address is guaranteed to be stable.
		GC.add_root_marker(RootMarker::new(me.as_dyn()));
		me
	}

	pub fn register_native_function(&mut self, function: NativeFunction) {
		let func_name = self.intern(&function.name);
		let func = self.alloc_native_function(function);
		let func_value = func.get_object().upcast().to_value();
		self.globals.set(func_name.get_object(), func_value);
	}

	pub fn register_native_functions(&mut self, functions: &[NativeFunction]) {
		for function in functions {
			self.register_native_function(*function);
		}
	}

	pub fn get_stack_trace(&self) -> String {
		let mut str_buf = String::new();
		for frame in self.callframes.top_iter() {
			// Since this is a debug function, it doesn't matter that we are cloning here
			let mut frame = frame.clone();
			let function = frame.get_closure().get_function();

			// SAFETY: The instruction pointer is guaranteed to be valid as long as the CallFrame is alive.
			let instruction = unsafe {
				let ip_offset = frame.get_ip().offset_from(
					function
						.get_chunk()
						.get_code_ptr()
						.expect("chunk code pointer was null!"),
				);
				frame.sub_ip((ip_offset as usize) - 1);
				frame.get_ip().read()
			}; // -1 to get the previous instruction that failed

			let function_name = function.get_name();
			str_buf.push_str(&format!(
				"[line {}] in {}",
				function.get_chunk().get_line_number(instruction as usize),
				function_name
					.as_ref()
					.map(|name| name.as_str())
					.unwrap_or("<script>")
			));
		}
		str_buf
	}

	#[inline]
	fn read_byte(&mut self) -> u8 {
		// SAFETY: The instruction pointer is guaranteed to be valid as long as the CallFrame is alive.
		unsafe {
			let frame = self.callframes.top_mut();
			let val = frame.get_ip().read();
			frame.add_ip(1);
			val
		}
	}

	#[inline]
	fn read_double(&mut self) -> u16 {
		// SAFETY: The instruction pointer is guaranteed to be valid as long as the CallFrame is alive.
		unsafe {
			let frame = self.callframes.top_mut();
			let val = frame.get_ip().cast::<u16>().read();
			frame.add_ip(2);
			val
		}
	}

	#[inline]
	fn read_quad(&mut self) -> u32 {
		// SAFETY: The instruction pointer is guaranteed to be valid as long as the CallFrame is alive.
		unsafe {
			let frame = self.callframes.top_mut();
			let val = frame.get_ip().cast::<u32>().read();
			frame.add_ip(4);
			val
		}
	}

	/// Reads a constant from the chunk with a u8 index.
	#[allow(dead_code)]
	#[inline]
	fn read_constant(&mut self) -> Value {
		let index = self.read_byte();
		let frame = self.callframes.top_mut();
		frame
			.get_closure()
			.get_function()
			.get_chunk()
			.get_constant(index as u32)
			.clone()
	}

	/// Reads a constant from the chunk with a u16 index.
	#[inline]
	fn read_constant_double(&mut self) -> Value {
		let index = self.read_double();
		let frame = self.callframes.top_mut();
		frame
			.get_closure()
			.get_function()
			.get_chunk()
			.get_constant(index as u32)
			.clone()
	}

	/// Reads a constant from the chunk with a u32 index.
	#[inline]
	fn read_constant_quad(&mut self) -> Value {
		let index = self.read_quad();
		let frame = self.callframes.top_mut();
		frame
			.get_closure()
			.get_function()
			.get_chunk()
			.get_constant(index)
			.clone()
	}

	fn call(&mut self, closure: ObjectRef<Closure>, arg_count: u8) -> Result<()> {
		let function = closure.function.clone();
		if arg_count != function.get_arity() {
			return Err(Error::Runtime(format!(
				"Expected {} arguments, got {} for function '{}'",
				function.get_arity(),
				arg_count,
				function
					.get_name()
					.as_ref()
					.map(|x| x.as_str())
					.unwrap_or("<script>")
			)));
		}

		if self.callframes.count() >= MAX_CALLFRAMES {
			return Err(Error::Runtime("Call stack overflow".to_owned()));
		}

		dbg_println!(
			"CALLING FUNCTION: {} with {} args",
			function
				.get_name()
				.as_ref()
				.map(|x| x.as_str())
				.unwrap_or("<script>"),
			arg_count
		);
		#[cfg(debug_assertions)]
		disassemble_chunk(
			function.get_chunk(),
			function
				.get_name()
				.as_ref()
				.map(|x| x.as_str())
				.unwrap_or("<script>"),
		);

		let stack_base = self.stack.get_mut_at(0) as *mut Value;
		// SAFETY: This will always be in-bounds, as we are guaranteed to have at least `arg_count` slots in the stack.
		let callframe_slots = unsafe { stack_base.add(self.stack.count() - arg_count as usize) };
		dbg_println!("STACK BASE -> {:?}", stack_base);
		dbg_println!("CALLFRAME SLOTS -> {:?}", callframe_slots);

		// SAFETY: the stack will always be valid here
		let nn = unsafe { NonNull::new_unchecked(callframe_slots) };

		self.callframes.push(CallFrame::new(
			closure,
			function
				.get_chunk()
				.get_code_ptr()
				.expect("chunk code pointer was null!"),
			nn,
		));
		Ok(())
	}

	#[inline]
	fn native_call(&mut self, native_func: ObjectRef<NativeFunction>, arg_count: u8) -> Result<()> {
		if arg_count != native_func.arity {
			return Err(Error::Runtime(format!(
				"Expected {} arguments, got {} for function '{}'",
				native_func.arity, arg_count, native_func.name
			)));
		}

		let args = self.stack.pop_n(arg_count as usize);
		let result = (native_func.function)(args)?;
		self.stack.push(result);
		Ok(())
	}

	#[inline]
	fn call_value(&mut self, callee: Value, arg_count: u8) -> Result<()> {
		match callee.get_type() {
			ValueType::Object => {
				let object = callee.as_object();
				match object.get_type() {
					ObjectType::Closure => self.call(object.as_closure(), arg_count),
					ObjectType::NativeFunction => {
						self.native_call(object.as_native_function(), arg_count)
					}
					_ => Err(Error::Runtime(format!("'{}' not callable!", callee))),
				}
			}
			_ => Err(Error::Runtime(format!("'{}' not callable!", callee))),
		}
	}

	fn capture_upvalue(&mut self, index: u16) -> ObjectRef<object::Upvalue> {
		let frame = self.callframes.top_mut();
		let local = frame.get_slot_mut(index as usize);

		dbg_println!("CAPTURING UPVALUE FOR '{}'", local);

		let mut previous_upvalue = None;
		let mut upvalue = self.open_upvalues;
		while let Some(upvalue_ref) = upvalue
			&& upvalue_ref.addr_gt_addr(local)
		{
			previous_upvalue = Some(upvalue_ref);
			upvalue = upvalue_ref.get_next();
		}

		if let Some(upvalue_ref) = upvalue
			&& upvalue_ref.addr_eq_addr(local)
		{
			return upvalue_ref;
		}

		let local_ptr: NonNull<Value> = local.into();
		let new_upvalue = if let Some(upvalue_ref) = upvalue {
			self.alloc_upvalue(object::Upvalue::new_with_next(local_ptr, upvalue_ref))
		} else {
			self.alloc_upvalue(object::Upvalue::new(local_ptr))
		};

		if previous_upvalue.is_none() {
			self.open_upvalues = Some(new_upvalue.get_object());
		} else {
			previous_upvalue
				.unwrap()
				.set_next(Some(new_upvalue.get_object()));
		}

		new_upvalue.get_object()
	}

	#[inline]
	fn close_upvalues(&mut self, stack_slot: NonNull<Value>) {
		while let Some(open_upvalues) = self.open_upvalues
			&& open_upvalues.get_location_raw() >= stack_slot
		{
			let mut upvalue = open_upvalues;
			upvalue.close();
			self.open_upvalues = upvalue.get_next();
		}
	}

	pub fn interpret(&mut self, source: &[u8]) -> Result<()> {
		// Compile the source code into a Function object
		let function = {
			let mut compiler = Compiler::new(source, FunctionType::Script, self);
			compiler
				.compile()
				.map_err(|e| Error::CompileTime(e.to_string()))?
		};
		let closure = self.alloc_closure(Closure::new(function, DynArray::new()));

		// Push the closure onto the stack
		self.stack.push(closure.get_object().upcast().to_value());

		// Create the initial call frame for the main function
		self.callframes.push(CallFrame::new(
			closure.get_object(),
			closure
				.get_function()
				.get_chunk()
				.get_code_ptr()
				.expect("chunk code pointer was null!"),
			self.stack.get_mut_at(0).into(),
		));
		// Call the initial main function, setting the instruction pointer to the start of the function
		self.call(closure.get_object(), 0)?;

		loop {
			// SAFETY: The instruction pointer is guaranteed to be valid as long as the CallFrame is alive.
			#[cfg(debug_assertions)]
			unsafe {
				let frame = self.callframes.top_mut();
				let offset = frame.get_ip().offset_from(
					frame
						.get_closure()
						.get_function()
						.get_chunk()
						.get_code_ptr()
						.expect("chunk code pointer was null!"),
				);
				disassemble_instruction(
					&frame.get_closure().get_function().get_chunk(),
					offset as usize,
				);
			}
			let instruction = self.read_byte();
			match OpCode::from_code(instruction) {
				OpCode::CloseUpvalue => {
					// We need a reference to the stack slot, so we can not use pop here and just pass the owned value.
					let top = self.stack.top_ref();
					self.close_upvalues(top.into());
					self.stack.pop();
				}
				OpCode::SetUpvalue => {
					let slot = self.read_double();
					let frame = self.callframes.top_mut();
					dbg_println!("SET UPVALUE FRAME: {:?}", frame);
					let new_value = self.stack.peek(0);
					dbg_println!("SETTING UPVALUE {} TO: {:?}", slot, new_value);
					frame
						.get_closure()
						.get_upvalue(slot as usize)
						.set(new_value.clone());
				}
				OpCode::GetUpvalue => {
					let slot = self.read_double();
					let frame = self.callframes.top_ref();
					dbg_println!("GET UPVALUE FRAME: {:?}", frame);
					let upvalue = frame.get_closure().get_upvalue(slot as usize);
					let value = upvalue.get_value();
					dbg_println!("GET UPVALUE = {:?}", value);
					self.stack.push(value.clone());
				}
				OpCode::Closure => {
					let function = self.read_constant_double().as_object().as_function();
					dbg_println!("CLOSURE FUNCTION: {:?}", function);

					// Create and fill upvalue array for Closure object based on
					// the amount of upvalue references the Function has
					let mut closure_upvalues =
						DynArray::new_with_cap(function.get_upvalue_count() as usize);
					for _ in 0..function.get_upvalue_count() {
						let is_local = self.read_byte() != 0;
						let index = self.read_double();
						if is_local {
							let upvalue = self.capture_upvalue(index);
							closure_upvalues.push(upvalue);
						} else {
							let frame = self.callframes.top_ref();
							let upvalue = frame.get_closure().get_upvalue(index as usize);
							closure_upvalues.push(upvalue);
						}
					}

					dbg_println!("CLOSURE UPVALUES: {:?}", closure_upvalues);
					let closure =
						self.alloc_closure(Closure::new(function.clone(), closure_upvalues));
					self.stack.push(closure.get_object().upcast().to_value());
				}
				OpCode::Return => {
					let result = self.stack.pop();
					let frame: CallFrame = self.callframes.pop();
					self.close_upvalues(frame.get_slots_raw());
					if self.callframes.count() == 1 {
						self.stack.pop(); // Pop the "main" function itself (exiting the program)
						return Ok(());
					}
					self.stack
						.pop_n(frame.get_closure().get_function().get_arity() as usize + 1); // Pop arguments and the function itself
					self.stack.push(result);
				}
				OpCode::Call => {
					let arg_count = self.read_byte();
					let callee = self.stack.peek(arg_count as usize);
					if let Err(e) = self.call_value(callee.clone(), arg_count) {
						return Err(Error::Runtime(format!("Function call failed: {}", e)));
					}
				}
				OpCode::Backjump => {
					let offset = self.read_double();
					let frame = self.callframes.top_mut();
					frame.sub_ip(offset as usize);
				}
				OpCode::Jump => {
					let offset = self.read_double();
					let frame = self.callframes.top_mut();
					frame.add_ip(offset as usize);
				}
				OpCode::JumpIfTrue => {
					let offset = self.read_double();
					let frame = self.callframes.top_mut();
					if !self.stack.peek(0).is_falsey() {
						frame.add_ip(offset as usize);
					}
				}
				OpCode::JumpIfFalse => {
					let offset = self.read_double();
					let frame = self.callframes.top_mut();
					if self.stack.peek(0).is_falsey() {
						frame.add_ip(offset as usize);
					}
				}
				OpCode::SetLocal => {
					let slot = self.read_double();
					let frame = self.callframes.top_mut();
					let value = self.stack.peek(0).clone();
					dbg_println!(
						"SETTING LOCAL {:?} + {:?} = {:?}",
						frame.get_slots_raw(),
						slot,
						value
					);
					frame.set_slot(slot as usize, value);
				}
				OpCode::GetLocal => {
					let slot = self.read_double();
					let frame = self.callframes.top_ref();
					let local = frame.get_slot_ref(slot as usize);
					dbg_println!(
						"GETTING LOCAL {:?} + {:?} -> {:?}",
						frame.get_slots_raw(),
						slot,
						local
					);
					self.stack.push(local.clone());
				}
				OpCode::PopN => {
					let n = self.read_double();
					self.stack.pop_n(n as usize);
				}
				OpCode::Pop => {
					self.stack.pop();
				}
				OpCode::SetGlobal => {
					let name_string = self.read_constant_quad().as_object().as_string();
					let value = self.stack.peek(0).clone();
					dbg_println!("SETTING GLOBAL {} = {}", name_string, value);
					if self.globals.set(name_string, value) {
						// If the variable did not already exist at this point, return error
						self.globals.delete(name_string);
						return Err(Error::Runtime(format!(
							"Undefined variable '{}'",
							name_string
						)));
					}
				}
				OpCode::GetGlobal => {
					dbg_println!("DEBUG GLOBALS:\n{}", self.globals);
					let name_string = self.read_constant_quad().as_object().as_string();
					let global = self.globals.get(&name_string);
					match global {
						Some(global) => {
							let global_value = global.value.clone();
							dbg_println!("GETTING GLOBAL: {} = ({})", name_string, global_value);
							self.stack.push(global_value);
						}
						None => {
							return Err(Error::Runtime(format!(
								"Undefined variable '{}'",
								name_string
							)));
						}
					}
				}
				OpCode::DefineGlobal => {
					let name_string = self.read_constant_quad().as_object().as_string();
					let global_value = self.stack.peek(0).clone();
					dbg_println!("DEFINING GLOBAL: {} = ({})", name_string, global_value);
					self.globals.set(name_string, global_value);
					self.stack.pop();
				}
				OpCode::Constant => {
					let constant = self.read_constant_quad().clone();
					dbg_println!("PUSHING CONSTANT: {}", constant);
					self.stack.push(constant);
				}
				OpCode::None => self.stack.push(Value::none()),
				OpCode::True => self.stack.push(Value::bool(true)),
				OpCode::False => self.stack.push(Value::bool(false)),
				OpCode::Is => {
					let b = self.stack.pop();
			        let a = self.stack.pop();
			        crate::dbg_println!("BINARY_OP: {} == {}", a, b);
					self.stack.push(Value::bool(a == b));
				},
				OpCode::IsNot => {
					let b = self.stack.pop();
			        let a = self.stack.pop();
			        crate::dbg_println!("BINARY_OP: {} != {}", a, b);
					self.stack.push(Value::bool(a != b));
				},
				OpCode::Greater => {
					let b = self.stack.pop();
			        let a = self.stack.pop();
			        crate::dbg_println!("BINARY_OP: {} > {}", a, b);
					self.stack.push(Value::bool(a > b));
				},
				OpCode::GreaterEqual => {
					let b = self.stack.pop();
			        let a = self.stack.pop();
			        crate::dbg_println!("BINARY_OP: {} >= {}", a, b);
					self.stack.push(Value::bool(a >= b));
				},
				OpCode::Less => {
					let b = self.stack.pop();
			        let a = self.stack.pop();
			        crate::dbg_println!("BINARY_OP: {} < {}", a, b);
					self.stack.push(Value::bool(a < b));
				},
				OpCode::LessEqual => {
					let b = self.stack.pop();
			        let a = self.stack.pop();
			        crate::dbg_println!("BINARY_OP: {} <= {}", a, b);
					self.stack.push(Value::bool(a <= b));
				},
				OpCode::Add => {
					let b = self.stack.pop();
					let a = self.stack.pop();
					crate::dbg_println!("BINARY_OP: {} + {}", a, b);
					let result = a.add(b, self)?;
					self.stack.push(result);
				}
				OpCode::Subtract => {
					let b = self.stack.pop();
					let a = self.stack.pop();
					crate::dbg_println!("BINARY_OP: {} - {}", a, b);
					let result = a.sub(b, self)?;
					self.stack.push(result);
				},
				OpCode::Multiply => {
					let b = self.stack.pop();
					let a = self.stack.pop();
					crate::dbg_println!("BINARY_OP: {} * {}", a, b);
					let result = a.mul(b, self)?;
					self.stack.push(result);
				},
				OpCode::Divide => {
					let b = self.stack.pop();
					let a = self.stack.pop();
					crate::dbg_println!("BINARY_OP: {} / {}", a, b);
					let result = a.div(b, self)?;
					self.stack.push(result);
				},
				OpCode::Not => {
					let val = self.stack.pop();
					self.stack.push(Value::bool(val.is_falsey()));
				}
				OpCode::Negate => {
					let val = self.stack.top_mut_offset(0);
					*val = val.neg()?;
				}
			}
		}
	}
}

impl ObjectAllocator for Vm {
	fn intern(&mut self, s: &str) -> ScopedRoot<ObjectRef<InternedString>> {
		GC.string_interner().make_string(s)
	}

	fn concat_strings(&mut self, lhs: &str, rhs: &str) -> ScopedRoot<ObjectRef<InternedString>> {
    	GC.string_interner().concat_strings(lhs, rhs)
	}

	fn alloc_function(&mut self, func: Function) -> ScopedRoot<ObjectRef<Function>> {
		GC.create_function(func)
	}

	fn alloc_native_function(&mut self, func: NativeFunction) -> ScopedRoot<ObjectRef<NativeFunction>> {
		GC.create_native_function(func)
	}

	fn alloc_closure(&mut self, closure: Closure) -> ScopedRoot<ObjectRef<Closure>> {
    	GC.create_closure(closure)
	}

	fn alloc_upvalue(&mut self, upvalue: object::Upvalue) -> ScopedRoot<ObjectRef<object::Upvalue>> {
    	GC.create_upvalue(upvalue)
	}
}

impl Drop for Vm {
	fn drop(&mut self) {
		dbg_println!("DEBUG DROP VM");
		// SAFETY: Since Vm's can only be created via heap allocation, its address is guaranteed to be stable.
		GC.remove_root_marker_by_address((self as *const Self).addr());
	}
}

impl MarkRoots for Vm {
	fn mark_roots(&mut self, gc: &Gc) {
		// MARK STACK
		for value in self.stack.bottom_iter().cloned() {
			gc.mark_value(value);
		}

		// MARK GLOBALS
		for entry in self.globals.entries() {
			gc.mark_value(entry.key.to_value());
			gc.mark_value(entry.value);
		}

		// MARK CALLFRAME CLOSURES
		for callframe in self.callframes.bottom_iter() {
			let object = callframe.get_closure().upcast();
			gc.mark_object(object);
		}

		// MARK OPEN UPVALUES
		if let Some(upvalue) = self.open_upvalues {
			let mut upvalue = Some(upvalue);
			while let Some(up) = upvalue {
				gc.mark_object(up.upcast());
				upvalue = up.get_next();
			}
		}
	}
}
