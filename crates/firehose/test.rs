use primitive_types::U256;
fn main() {
    let mut buf = [0u8; 32];
    let u = U256::from(123);
    u.to_big_endian(&mut buf);
}
