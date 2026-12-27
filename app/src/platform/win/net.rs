//! Brings things from the Internet with what Windows has for it, its certificates and its proxy included.

use super::wide;
use crate::Fallible;
use std::ffi::c_void;
use windows::core::{w, Error, Result, PCWSTR};
use windows::Win32::Networking::WinHttp::*;

/// How long anybody gets to answer, in milliseconds.
const PATIENCE: i32 = 20_000;
/// How much it asks for each time, in bytes.
const PIECE: usize = 32 * 1024;
const FINE: u32 = 200;

/// Something of WinHTTP that has to be given back.
struct Handle(*mut c_void);

impl Handle {
    fn new(it: *mut c_void) -> Result<Self> {
        if it.is_null() {
            Err(Error::from_thread())
        } else {
            Ok(Self(it))
        }
    }
}

impl Drop for Handle {
    fn drop(&mut self) {
        // SAFETY: it is open, and nobody uses it any more.
        let _ = unsafe { WinHttpCloseHandle(self.0) };
    }
}

/// An address in the parts that WinHTTP wants.
struct Address {
    host: Vec<u16>,
    port: u16,
    path: Vec<u16>,
    is_secure: bool,
}

/// The shape of the addresses that this program asks for: with a name, perhaps a port, and a path.
fn take_apart(address: &str) -> Option<Address> {
    let (is_secure, rest) = match address.split_once("://")? {
        ("https", rest) => (true, rest),
        ("http", rest) => (false, rest),
        _ => return None,
    };
    let (place, path) = rest.split_once('/')?;
    let usual = if is_secure { 443 } else { 80 };
    let (host, port) = match place.split_once(':') {
        Some((host, port)) => (host, port.parse().ok()?),
        None => (place, usual),
    };
    Some(Address { host: wide(host), port, path: wide(&format!("/{path}")), is_secure })
}

/// Asks for an address and passes on what comes, piece by piece. If it is sent somewhere else it goes there,
/// but never from a secure address to one that is not.
pub fn fetch(address: &str, take: &mut dyn FnMut(&[u8]) -> Fallible) -> Fallible {
    let to = take_apart(address).ok_or("that is not an address")?;
    let agent = wide(concat!("DeskBuddy/", env!("CARGO_PKG_VERSION")));
    let how = if to.is_secure { WINHTTP_FLAG_SECURE } else { WINHTTP_OPEN_REQUEST_FLAGS(0) };
    // SAFETY: the texts end in zero and outlive the calls, and every handle goes after the ones that were
    // made with it: they are given back in the opposite order.
    let (_session, _connection, request) = unsafe {
        let kind = WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY;
        let nothing = PCWSTR::null();
        let session = Handle::new(WinHttpOpen(PCWSTR(agent.as_ptr()), kind, nothing, nothing, 0))?;
        WinHttpSetTimeouts(session.0, PATIENCE, PATIENCE, PATIENCE, PATIENCE)?;
        let host = PCWSTR(to.host.as_ptr());
        let connection = Handle::new(WinHttpConnect(session.0, host, to.port, 0))?;
        let path = PCWSTR(to.path.as_ptr());
        let request = WinHttpOpenRequest(
            connection.0,
            w!("GET"),
            path,
            nothing,
            nothing,
            std::ptr::null(),
            how,
        );
        let request = Handle::new(request)?;
        WinHttpSendRequest(request.0, None, None, 0, 0, 0)?;
        WinHttpReceiveResponse(request.0, std::ptr::null_mut())?;
        (session, connection, request)
    };
    let answer = answer_of(&request)?;
    if answer != FINE {
        return Err(format!("it answers {answer}").into());
    }
    let mut piece = vec![0u8; PIECE];
    loop {
        let mut length = 0;
        // SAFETY: it writes no more than there is room for, and says how much in a variable of ours.
        unsafe {
            WinHttpReadData(request.0, piece.as_mut_ptr() as _, PIECE as u32, &mut length)?;
        }
        if length == 0 {
            return Ok(());
        }
        take(&piece[..length as usize])?;
    }
}

/// The number that the other side answers with.
fn answer_of(request: &Handle) -> Result<u32> {
    let (mut answer, mut size) = (0u32, size_of::<u32>() as u32);
    let what = WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER;
    let to = &mut answer as *mut u32 as *mut c_void;
    // SAFETY: the answer is a number of ours, of the size that it says.
    unsafe {
        let name = PCWSTR::null();
        WinHttpQueryHeaders(request.0, what, name, Some(to), &mut size, std::ptr::null_mut())?;
    }
    Ok(answer)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn takes_an_address_apart() {
        let it = take_apart("https://github.com/one/two?x=1").unwrap();
        assert_eq!((it.port, it.is_secure), (443, true));
        assert_eq!((it.host, it.path), (wide("github.com"), wide("/one/two?x=1")));
        let it = take_apart("http://127.0.0.1:8080/x").unwrap();
        assert_eq!((it.host, it.port, it.is_secure), (wide("127.0.0.1"), 8080, false));
        for odd in ["github.com/x", "ftp://x/y", "https://github.com", "http://x:port/y", ""] {
            assert!(take_apart(odd).is_none(), "{odd}");
        }
    }
}
