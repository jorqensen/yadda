//! Downloads over HTTPS, with the user's proxy settings. Blocks, so not for the UI thread.

use std::ffi::c_void;
use std::io;

use windows::Win32::Networking::WinHttp::{
    URL_COMPONENTS, WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, WINHTTP_FLAG_SECURE,
    WINHTTP_INTERNET_SCHEME_HTTPS, WINHTTP_OPEN_REQUEST_FLAGS, WINHTTP_QUERY_FLAG_NUMBER,
    WINHTTP_QUERY_STATUS_CODE, WinHttpCloseHandle, WinHttpConnect, WinHttpCrackUrl, WinHttpOpen,
    WinHttpOpenRequest, WinHttpQueryHeaders, WinHttpReadData, WinHttpReceiveResponse,
    WinHttpSendRequest, WinHttpSetTimeouts,
};
use windows::core::{HSTRING, PCWSTR, PWSTR, w};

const TIMEOUT_MS: i32 = 30_000;
const OK: u32 = 200;

/// A session, connection or request.
struct Handle(*mut c_void);

impl Handle {
    fn new(handle: *mut c_void) -> io::Result<Self> {
        if handle.is_null() {
            return Err(io::Error::last_os_error());
        }
        Ok(Self(handle))
    }
}

impl Drop for Handle {
    fn drop(&mut self) {
        let _ = unsafe { WinHttpCloseHandle(self.0) };
    }
}

struct Url {
    host: HSTRING,
    port: u16,
    path: HSTRING,
    secure: bool,
}

fn split(url: &str) -> io::Result<Url> {
    let url: Vec<u16> = url.encode_utf16().collect();
    // The lengths ask for pointers into `url`.
    let mut parts = URL_COMPONENTS {
        dwStructSize: size_of::<URL_COMPONENTS>() as u32,
        dwHostNameLength: u32::MAX,
        dwUrlPathLength: u32::MAX,
        dwExtraInfoLength: u32::MAX,
        ..Default::default()
    };
    unsafe { WinHttpCrackUrl(&url, 0, &mut parts) }?;
    let text = |start: PWSTR, len: u32| {
        if start.is_null() {
            return HSTRING::new();
        }
        // SAFETY: points into `url`, which is still alive, with this length.
        HSTRING::from_wide(unsafe { std::slice::from_raw_parts(start.0, len as usize) })
    };
    Ok(Url {
        host: text(parts.lpszHostName, parts.dwHostNameLength),
        port: parts.nPort,
        // What follows a `?` comes right after the path.
        path: text(
            parts.lpszUrlPath,
            parts.dwUrlPathLength + parts.dwExtraInfoLength,
        ),
        secure: parts.nScheme == WINHTTP_INTERNET_SCHEME_HTTPS,
    })
}

/// Downloads what's at `url`, which can't be more than `max` bytes. Follows redirects, but never
/// from HTTPS to HTTP. Without HTTPS it only connects to this PC, for tests.
pub fn download(url: &str, max: usize) -> io::Result<Vec<u8>> {
    let url = split(url)?;
    if !url.secure && url.host != "127.0.0.1" {
        return Err(io::Error::other("the address isn't HTTPS"));
    }
    let flags = if url.secure {
        WINHTTP_FLAG_SECURE
    } else {
        WINHTTP_OPEN_REQUEST_FLAGS(0)
    };
    // SAFETY: the strings and buffers outlive the calls, and the handles are closed in the
    // opposite order.
    unsafe {
        let session = Handle::new(WinHttpOpen(
            w!("Yadda"),
            WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
            None,
            None,
            0,
        ))?;
        WinHttpSetTimeouts(session.0, TIMEOUT_MS, TIMEOUT_MS, TIMEOUT_MS, TIMEOUT_MS)?;
        let connection = Handle::new(WinHttpConnect(session.0, &url.host, url.port, 0))?;
        let request = Handle::new(WinHttpOpenRequest(
            connection.0,
            w!("GET"),
            &url.path,
            None,
            None,
            std::ptr::null(),
            flags,
        ))?;
        WinHttpSendRequest(request.0, None, None, 0, 0, 0)?;
        WinHttpReceiveResponse(request.0, std::ptr::null_mut())?;

        let mut status = 0u32;
        let mut size = size_of::<u32>() as u32;
        WinHttpQueryHeaders(
            request.0,
            WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
            PCWSTR::null(),
            Some((&raw mut status).cast()),
            &mut size,
            std::ptr::null_mut(),
        )?;
        if status != OK {
            return Err(io::Error::other(format!("the server answered {status}")));
        }

        let mut contents = Vec::new();
        let mut buffer = vec![0u8; 64 * 1024];
        loop {
            let mut read = 0;
            WinHttpReadData(
                request.0,
                buffer.as_mut_ptr().cast(),
                buffer.len() as u32,
                &mut read,
            )?;
            if read == 0 {
                return Ok(contents);
            }
            contents.extend_from_slice(&buffer[..read as usize]);
            if contents.len() > max {
                return Err(io::Error::other("the file is too big"));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::thread;

    use super::*;

    /// Answers one request, and returns the address and what was asked.
    fn serve(answer: &'static str) -> (String, thread::JoinHandle<String>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/a/b?c=d", listener.local_addr().unwrap());
        let server = thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut asked = Vec::new();
            while !asked.ends_with(b"\r\n\r\n") {
                let mut byte = [0];
                stream.read_exact(&mut byte).unwrap();
                asked.push(byte[0]);
            }
            stream.write_all(answer.as_bytes()).unwrap();
            String::from_utf8(asked).unwrap()
        });
        (url, server)
    }

    #[test]
    fn downloads_a_file() {
        let (url, server) =
            serve("HTTP/1.1 200 OK\r\nContent-Length: 5\r\nConnection: close\r\n\r\nhello");
        assert_eq!(download(&url, 5).unwrap(), b"hello");
        let asked = server.join().unwrap();
        assert!(asked.starts_with("GET /a/b?c=d HTTP/1.1\r\n"), "{asked}");
        assert!(asked.contains("User-Agent: Yadda\r\n"), "{asked}");
    }

    #[test]
    fn refuses_what_it_should() {
        let (url, server) =
            serve("HTTP/1.1 200 OK\r\nContent-Length: 5\r\nConnection: close\r\n\r\nhello");
        assert!(download(&url, 4).is_err());
        server.join().unwrap();
        let (url, server) =
            serve("HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
        let error = download(&url, 5).unwrap_err().to_string();
        assert!(error.contains("404"), "{error}");
        server.join().unwrap();
        assert!(download("http://example.com/", 5).is_err());
        assert!(download("nonsense", 5).is_err());
    }
}
