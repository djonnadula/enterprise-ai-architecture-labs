//! A deliberately small HTTP fixture. Only the lab process is a client.
//! One GET, no body, one final response per connection. Never bind off loopback.
use std::{
    io::{self, BufRead, BufReader, Write},
    net::{SocketAddr, TcpListener, TcpStream},
    sync::atomic::{AtomicBool, Ordering},
    thread,
    time::Duration,
};

const TIMEOUT: Duration = Duration::from_secs(5);

#[derive(Clone, Copy, Debug)]
pub(super) struct Headers {
    pub id: u64,
    pub gateway: u8,
    pub sdk: u8,
}

fn setup(stream: &TcpStream) -> io::Result<()> {
    stream.set_read_timeout(Some(TIMEOUT))?;
    stream.set_write_timeout(Some(TIMEOUT))
}

fn invalid() -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, "invalid lab HTTP exchange")
}

pub(super) fn get(addr: SocketAddr, h: Headers) -> io::Result<u16> {
    let mut stream = TcpStream::connect_timeout(&addr, TIMEOUT)?;
    setup(&stream)?;
    write!(
        stream,
        "GET /stock HTTP/1.1\r\nHost: {addr}\r\nX-Trace-Id: {}\r\nX-Gateway-Attempt: {}\r\nX-Sdk-Attempt: {}\r\nConnection: close\r\n\r\n",
        h.id, h.gateway, h.sdk
    )?;
    let mut status = String::new();
    let mut reader = BufReader::new(stream);
    reader.read_line(&mut status)?;
    let mut line = String::new();
    loop {
        line.clear();
        if reader.read_line(&mut line)? == 0 {
            return Err(invalid());
        }
        if line == "\r\n" {
            break;
        }
    }
    status
        .strip_prefix("HTTP/1.1 ")
        .and_then(|s| s.split_whitespace().next())
        .and_then(|s| s.parse().ok())
        .ok_or_else(invalid)
}

fn receive(stream: &TcpStream) -> io::Result<Headers> {
    let mut lines = BufReader::new(stream).lines();
    if lines.next().transpose()?.as_deref() != Some("GET /stock HTTP/1.1") {
        return Err(invalid());
    }
    let (mut id, mut gateway, mut sdk) = (None, None, None);
    for line in lines {
        let line = line?;
        if line.is_empty() {
            return Ok(Headers {
                id: id.ok_or_else(invalid)?,
                gateway: gateway.ok_or_else(invalid)?,
                sdk: sdk.ok_or_else(invalid)?,
            });
        }
        let (key, val) = line.split_once(": ").ok_or_else(invalid)?;
        match key {
            "X-Trace-Id" => id = val.parse().ok(),
            "X-Gateway-Attempt" => gateway = val.parse().ok(),
            "X-Sdk-Attempt" => sdk = val.parse().ok(),
            _ => {}
        }
    }
    Err(invalid())
}

pub(super) fn serve(
    listener: TcpListener,
    stop: &AtomicBool,
    mut handle: impl FnMut(Headers) -> io::Result<u16>,
) -> io::Result<()> {
    listener.set_nonblocking(true)?;
    while !stop.load(Ordering::Acquire) {
        let mut stream = match listener.accept() {
            Ok((s, _)) => s,
            Err(e) if e.kind() == io::ErrorKind::WouldBlock => {
                thread::park_timeout(Duration::from_millis(1));
                continue;
            }
            Err(e) => return Err(e),
        };
        stream.set_nonblocking(false)?;
        setup(&stream)?;
        let status = handle(receive(&stream)?)?;
        let reason = match status {
            200 => "OK",
            404 => "Not Found",
            503 => "Service Unavailable",
            _ => return Err(invalid()),
        };
        write!(
            stream,
            "HTTP/1.1 {status} {reason}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
        )?;
    }
    Ok(())
}
