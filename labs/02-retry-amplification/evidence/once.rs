use std::io;

pub fn send(mut request: impl FnMut(u8) -> io::Result<u16>) -> io::Result<u16> {
    request(1)
}
