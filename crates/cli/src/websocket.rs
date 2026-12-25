//! The server side of WebSocket (RFC 6455), as much as a local service needs:
//! text messages, no extensions, no encryption.

use std::io::{self, BufRead, BufReader, Read, Write};
use std::net::TcpStream;
use std::time::Duration;

use crate::mcp::base64;

/// Largest message; the rest of the program sets a smaller limit for
/// strangers.
const MOST: usize = 64 << 20;
const GUID: &str = "258EAFA5-E914-47DA-95CA-C5AB0DC85B11";

pub enum Message {
    Text(String),
    /// The other side is gone or wants to go.
    Closed,
}

pub struct Reader(BufReader<TcpStream>);

/// Writes; messages from several threads do not mix, since only one thread
/// has it.
pub struct Writer(pub(crate) TcpStream);

fn bad(why: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, why)
}

/// Answer the handshake. Returns the two directions and the `Origin`.
pub fn accept(stream: TcpStream) -> io::Result<(Reader, Writer, Option<String>)> {
    stream.set_read_timeout(Some(Duration::from_secs(10)))?;
    stream.set_nodelay(true)?;
    let mut writer = stream.try_clone()?;
    let mut reader = BufReader::new(stream);
    let mut head = Vec::new();
    loop {
        let mut line = String::new();
        let n = (&mut reader).take(8192).read_line(&mut line)?;
        if n == 0 || head.len() > 100 {
            return Err(bad("no handshake"));
        }
        let line = line.trim_end();
        if line.is_empty() {
            break;
        }
        head.push(line.to_owned());
    }
    let field = |name: &str| {
        let mut all = head.iter().skip(1).filter_map(|l| l.split_once(':'));
        let found = all.find(|(k, _)| k.trim().eq_ignore_ascii_case(name));
        found.map(|(_, v)| v.trim().to_owned())
    };
    let upgrade = field("Upgrade").is_some_and(|v| v.eq_ignore_ascii_case("websocket"));
    let Some(key) = field("Sec-WebSocket-Key").filter(|_| upgrade && head[0].starts_with("GET "))
    else {
        let text = "this port speaks WebSocket only\n";
        let length = text.len();
        write!(
            writer,
            "HTTP/1.1 426 Upgrade Required\r\nUpgrade: websocket\r\nConnection: close\r\nContent-Length: {length}\r\n\r\n{text}"
        )?;
        return Err(bad("no WebSocket"));
    };
    let answer = base64(&sha1(format!("{key}{GUID}").as_bytes()));
    write!(
        writer,
        "HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Accept: {answer}\r\n\r\n"
    )?;
    // A program may be silent for as long as it wants.
    writer.set_read_timeout(None)?;
    writer.set_write_timeout(Some(Duration::from_secs(5)))?;
    Ok((Reader(reader), Writer(writer), field("Origin")))
}

impl Reader {
    /// The next message. Pings are answered through `pong`.
    pub fn next(&mut self, pong: &mut dyn FnMut(Vec<u8>)) -> Message {
        self.read(pong).unwrap_or(Message::Closed)
    }

    fn read(&mut self, pong: &mut dyn FnMut(Vec<u8>)) -> io::Result<Message> {
        let mut whole = Vec::new();
        loop {
            let mut head = [0; 2];
            self.0.read_exact(&mut head)?;
            let (last, kind) = (head[0] & 0x80 != 0, head[0] & 0x0f);
            if head[1] & 0x80 == 0 {
                return Err(bad("clients have to mask"));
            }
            let length = match head[1] & 0x7f {
                126 => {
                    let mut b = [0; 2];
                    self.0.read_exact(&mut b)?;
                    u64::from(u16::from_be_bytes(b))
                }
                127 => {
                    let mut b = [0; 8];
                    self.0.read_exact(&mut b)?;
                    u64::from_be_bytes(b)
                }
                n => u64::from(n),
            };
            let length = usize::try_from(length).unwrap_or(usize::MAX);
            if length.saturating_add(whole.len()) > MOST {
                return Err(bad("the message is too long"));
            }
            let mut mask = [0; 4];
            self.0.read_exact(&mut mask)?;
            let mut data = Vec::new();
            (&mut self.0).take(length as u64).read_to_end(&mut data)?;
            if data.len() < length {
                return Err(bad("the message ends early"));
            }
            data.iter_mut()
                .zip(mask.iter().cycle())
                .for_each(|(b, m)| *b ^= m);
            match kind {
                0 | 1 => {
                    whole.append(&mut data);
                    if last {
                        let text = String::from_utf8(whole).map_err(|_| bad("not UTF-8"))?;
                        return Ok(Message::Text(text));
                    }
                }
                8 => return Ok(Message::Closed),
                9 => pong(data),
                10 => {}
                _ => return Err(bad("only text is understood")),
            }
        }
    }
}

impl Writer {
    fn frame(&mut self, kind: u8, data: &[u8]) -> io::Result<()> {
        let mut out = vec![0x80 | kind];
        match data.len() {
            n @ 0..126 => out.push(n as u8),
            n @ 126..65536 => {
                out.push(126);
                out.extend((n as u16).to_be_bytes());
            }
            n => {
                out.push(127);
                out.extend((n as u64).to_be_bytes());
            }
        }
        out.extend(data);
        self.0.write_all(&out)
    }

    pub fn text(&mut self, text: &str) -> io::Result<()> {
        self.frame(1, text.as_bytes())
    }

    pub fn pong(&mut self, data: &[u8]) -> io::Result<()> {
        self.frame(10, data)
    }

    /// 1000 is a normal end, 1001 that the server stops.
    pub fn close(&mut self, code: u16) {
        let _ = self.frame(8, &code.to_be_bytes());
        let _ = self.0.shutdown(std::net::Shutdown::Both);
    }
}

/// Only for the handshake, which is no secret.
fn sha1(data: &[u8]) -> [u8; 20] {
    let mut h: [u32; 5] = [0x67452301, 0xefcdab89, 0x98badcfe, 0x10325476, 0xc3d2e1f0];
    let mut padded = data.to_vec();
    padded.push(0x80);
    while padded.len() % 64 != 56 {
        padded.push(0);
    }
    padded.extend((data.len() as u64 * 8).to_be_bytes());
    for block in padded.as_chunks::<64>().0 {
        let mut w = [0u32; 80];
        for (w, b) in w.iter_mut().zip(block.as_chunks::<4>().0) {
            *w = u32::from_be_bytes(*b);
        }
        for i in 16..80 {
            w[i] = (w[i - 3] ^ w[i - 8] ^ w[i - 14] ^ w[i - 16]).rotate_left(1);
        }
        let [mut a, mut b, mut c, mut d, mut e] = h;
        for (i, w) in w.iter().enumerate() {
            let (f, k) = match i {
                0..20 => ((b & c) | (!b & d), 0x5a827999),
                20..40 => (b ^ c ^ d, 0x6ed9eba1),
                40..60 => ((b & c) | (b & d) | (c & d), 0x8f1bbcdc),
                _ => (b ^ c ^ d, 0xca62c1d6u32),
            };
            let t = a.rotate_left(5).wrapping_add(f).wrapping_add(e);
            let t = t.wrapping_add(k).wrapping_add(*w);
            (e, d, c, b, a) = (d, c, b.rotate_left(30), a, t);
        }
        for (h, v) in h.iter_mut().zip([a, b, c, d, e]) {
            *h = h.wrapping_add(v);
        }
    }
    let mut out = [0; 20];
    for (o, v) in out.as_chunks_mut::<4>().0.iter_mut().zip(h) {
        *o = v.to_be_bytes();
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_answer_of_the_handshake_is_that_of_the_standard() {
        let key = format!("dGhlIHNhbXBsZSBub25jZQ=={GUID}");
        assert_eq!(
            base64(&sha1(key.as_bytes())),
            "s3pPLMBiTxaQ9kYGzzhZRbK+xOo="
        );
        let empty = "2jmj7l5rSw0yVb/vlWAYkK/YBwk=";
        assert_eq!(base64(&sha1(b"")), empty);
    }
}
