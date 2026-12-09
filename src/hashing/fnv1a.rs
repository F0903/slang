use super::HashMethod;

#[derive(Debug)]
pub struct FNV1a;

impl HashMethod for FNV1a {
	const INITIAL: u32 = 2166136261;

	#[inline]
	fn update(mut state: u32, data: &[u8]) -> u32 {
		for &byte in data {
			state ^= byte as u32;
			state = state.wrapping_mul(16777619);
		}
		state
	}
}
