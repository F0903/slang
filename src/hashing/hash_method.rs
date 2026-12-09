pub trait HashMethod {
	const INITIAL: u32;

	fn update(state: u32, data: &[u8]) -> u32;
	fn hash(data: &[u8]) -> u32 {
		Self::update(Self::INITIAL, data)
	}
}
