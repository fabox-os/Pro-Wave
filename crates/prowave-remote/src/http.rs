//! The HTTP the remote page needs: reading one `GET` request with its headers (bounded, as it
//! comes from the network) and answering it.
use std::io::{self, BufRead, Write};

/// The most bytes of request line and headers.
const MAX_HEAD: usize = 8 * 1024;

#[derive(Debug, Default)]
pub(crate) struct Request {
    pub path: String,
    headers: Vec<(String, String)>,
}

impl Request {
    /// A header's value; names compare without case.
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.as_str())
    }
}

/// Reads one request. Only `GET` is served; a head longer than [`MAX_HEAD`] is refused.
pub(crate) fn read_request(r: &mut impl BufRead) -> io::Result<Request> {
    let bad = |why: &str| io::Error::new(io::ErrorKind::InvalidData, why.to_string());
    let mut left = MAX_HEAD;
    let mut line = |r: &mut dyn BufRead| -> io::Result<String> {
        let mut bytes = Vec::new();
        loop {
            let chunk = r.fill_buf()?;
            if chunk.is_empty() {
                return Err(bad("the request ended early"));
            }
            let end = chunk.iter().position(|&b| b == b'\n');
            let take = end.map_or(chunk.len(), |i| i + 1);
            if take > left {
                return Err(bad("the request head is too long"));
            }
            left -= take;
            bytes.extend_from_slice(&chunk[..take]);
            r.consume(take);
            if end.is_some() {
                break;
            }
        }
        let text = String::from_utf8(bytes).map_err(|_| bad("not UTF-8"))?;
        Ok(text.trim_end_matches(['\r', '\n']).to_string())
    };
    let first = line(r)?;
    let mut parts = first.split(' ');
    let (method, path, version) = (parts.next(), parts.next(), parts.next());
    if method != Some("GET") || !version.is_some_and(|v| v.starts_with("HTTP/1.")) {
        return Err(bad("only HTTP/1 GET is served"));
    }
    let mut request = Request {
        path: path.unwrap_or_default().to_string(),
        headers: Vec::new(),
    };
    loop {
        let header = line(r)?;
        if header.is_empty() {
            return Ok(request);
        }
        if let Some((name, value)) = header.split_once(':') {
            request
                .headers
                .push((name.trim().to_string(), value.trim().to_string()));
        }
    }
}

/// Writes a whole response and asks for the connection to be closed.
pub(crate) fn respond(
    w: &mut impl Write,
    status: &str,
    content_type: &str,
    body: &[u8],
) -> io::Result<()> {
    write!(
        w,
        "HTTP/1.1 {status}\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\n\
         Connection: close\r\nCache-Control: no-store\r\nX-Content-Type-Options: nosniff\r\n\
         Referrer-Policy: no-referrer\r\nContent-Security-Policy: default-src 'none'; \
         script-src 'self'; style-src 'self'; connect-src 'self'; base-uri 'none'; \
         form-action 'none'; frame-ancestors 'none'\r\n\r\n",
        body.len()
    )?;
    w.write_all(body)
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn a_get_request_is_read_with_its_headers() {
        let raw =
            b"GET /remote.js HTTP/1.1\r\nHost: 192.168.1.4:47800\r\nUPGRADE: websocket\r\n\r\nrest";
        let r = read_request(&mut raw.as_slice()).unwrap();
        assert_eq!(r.path, "/remote.js");
        assert_eq!(r.header("host"), Some("192.168.1.4:47800"));
        assert_eq!(r.header("Upgrade"), Some("websocket"));
        assert_eq!(r.header("origin"), None);
    }

    #[test]
    fn other_methods_long_heads_and_cut_requests_are_refused() {
        let post = b"POST / HTTP/1.1\r\n\r\n";
        assert!(read_request(&mut post.as_slice()).is_err());
        let long = format!("GET / HTTP/1.1\r\nX: {}\r\n\r\n", "a".repeat(9000));
        assert!(read_request(&mut long.as_bytes()).is_err());
        assert!(read_request(&mut b"GET / HTTP/1.1\r\nHost: x".as_slice()).is_err());
        assert!(read_request(&mut b"".as_slice()).is_err());
    }
}
