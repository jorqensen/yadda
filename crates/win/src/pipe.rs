//! A named pipe that only programs of the same Windows user can talk to, one line per message.
//!
//! Everything is overlapped (asynchronous) underneath: a pipe opened without it can't be read and
//! written at the same time, and waiting for a message couldn't be interrupted.

use std::ffi::c_void;
use std::io::{self, BufRead, BufReader, Read, Write};
use std::sync::Arc;
use std::thread::{self, JoinHandle};

use windows::Win32::Foundation::{
    CloseHandle, ERROR_BROKEN_PIPE, ERROR_IO_PENDING, ERROR_NO_DATA, ERROR_OPERATION_ABORTED,
    ERROR_PIPE_BUSY, ERROR_PIPE_CONNECTED, GENERIC_READ, GENERIC_WRITE, HANDLE, HLOCAL, LocalFree,
    WAIT_OBJECT_0, WIN32_ERROR,
};
use windows::Win32::Security::Authorization::{
    ConvertSidToStringSidW, ConvertStringSecurityDescriptorToSecurityDescriptorW, GetSecurityInfo,
    SDDL_REVISION_1, SE_KERNEL_OBJECT,
};
use windows::Win32::Security::{
    GetTokenInformation, OWNER_SECURITY_INFORMATION, PSECURITY_DESCRIPTOR, PSID,
    SECURITY_ATTRIBUTES, TOKEN_QUERY, TOKEN_USER, TokenUser,
};
use windows::Win32::Storage::FileSystem::{
    CreateFileW, FILE_FLAG_FIRST_PIPE_INSTANCE, FILE_FLAG_OVERLAPPED, FILE_SHARE_NONE,
    OPEN_EXISTING, PIPE_ACCESS_DUPLEX, ReadFile, SECURITY_IDENTIFICATION, SECURITY_SQOS_PRESENT,
    WriteFile,
};
use windows::Win32::System::IO::{CancelIoEx, GetOverlappedResult, OVERLAPPED};
use windows::Win32::System::Pipes::{
    ConnectNamedPipe, CreateNamedPipeW, PIPE_REJECT_REMOTE_CLIENTS, PIPE_UNLIMITED_INSTANCES,
    WaitNamedPipeW,
};
use windows::Win32::System::Threading::{
    CreateEventW, GetCurrentProcess, INFINITE, OpenProcessToken, SetEvent, WaitForMultipleObjects,
    WaitForSingleObject,
};
use windows::core::{Error, HSTRING, PWSTR, Result};

/// The pipe between Yadda and `yadda-mcp.exe`.
pub const AI_PIPE: &str = "yadda-ai";

const BUFFER_SIZE: u32 = 16 * 1024;
/// Far more than any snippet; a longer message ends the connection.
const MAX_MESSAGE: u64 = 8 * 1024 * 1024;
const BUSY_WAIT_MS: u32 = 2000;

/// A handle that's closed on drop.
struct Handle(HANDLE);

// Kernel handles can be used from any thread.
unsafe impl Send for Handle {}
unsafe impl Sync for Handle {}

impl Drop for Handle {
    fn drop(&mut self) {
        let _ = unsafe { CloseHandle(self.0) };
    }
}

/// An event that stays set once it is.
fn event() -> Result<Handle> {
    unsafe { CreateEventW(None, true, false, None) }.map(Handle)
}

/// One end of a connection.
pub struct Pipe {
    handle: Handle,
    /// Ends every read and write once it's set.
    stop: Option<Arc<Handle>>,
}

impl Pipe {
    /// Connects to the pipe called `name`, if this user has a program listening on it.
    pub fn connect(name: &str) -> io::Result<Self> {
        Self::open(name).map_err(io_error)
    }

    fn open(name: &str) -> Result<Self> {
        let user = user_sid()?;
        let path = path(name, &user);
        let open = || unsafe {
            CreateFileW(
                &path,
                GENERIC_READ.0 | GENERIC_WRITE.0,
                FILE_SHARE_NONE,
                None,
                OPEN_EXISTING,
                // The other end can't act as us.
                FILE_FLAG_OVERLAPPED | SECURITY_SQOS_PRESENT | SECURITY_IDENTIFICATION,
                None,
            )
        };
        let handle = match open() {
            Err(e) if is(&e, ERROR_PIPE_BUSY) => {
                let _ = unsafe { WaitNamedPipeW(&path, BUSY_WAIT_MS) };
                open()
            }
            opened => opened,
        };
        let handle = Handle(handle?);
        // Another user may have taken the name first.
        if owner_sid(&handle)? != user {
            return Err(windows::Win32::Foundation::ERROR_ACCESS_DENIED.into());
        }
        Ok(Self { handle, stop: None })
    }

    /// Starts reading, writing or connecting with `start`, and waits until it's done.
    fn transfer(&self, start: impl FnOnce(*mut OVERLAPPED) -> Result<()>) -> Result<usize> {
        if let Some(stop) = &self.stop
            && unsafe { WaitForSingleObject(stop.0, 0) } == WAIT_OBJECT_0
        {
            return Err(ERROR_OPERATION_ABORTED.into());
        }
        let done = event()?;
        let mut overlapped = OVERLAPPED {
            hEvent: done.0,
            ..Default::default()
        };
        match start(&mut overlapped) {
            Err(e) if is(&e, ERROR_IO_PENDING) => {
                if let Some(stop) = &self.stop
                    && unsafe { WaitForMultipleObjects(&[done.0, stop.0], false, INFINITE) }
                        != WAIT_OBJECT_0
                {
                    let _ = unsafe { CancelIoEx(self.handle.0, Some(&overlapped)) };
                }
            }
            started => started?,
        }
        let mut len = 0;
        // Waits even after canceling: Windows uses the buffer until then.
        unsafe { GetOverlappedResult(self.handle.0, &overlapped, &mut len, true) }?;
        Ok(len as usize)
    }

    /// Waits for a program to connect to this end.
    fn accept(&self) -> Result<()> {
        match self.transfer(|o| unsafe { ConnectNamedPipe(self.handle.0, Some(o)) }) {
            // It was faster than us.
            Err(e) if is(&e, ERROR_PIPE_CONNECTED) => Ok(()),
            accepted => accepted.map(drop),
        }
    }
}

impl Read for &Pipe {
    /// Returns 0 once the other end is closed.
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        match self.transfer(|o| unsafe { ReadFile(self.handle.0, Some(buffer), None, Some(o)) }) {
            Err(e) if is(&e, ERROR_BROKEN_PIPE) => Ok(0),
            read => read.map_err(io_error),
        }
    }
}

impl Write for &Pipe {
    fn write(&mut self, data: &[u8]) -> io::Result<usize> {
        self.transfer(|o| unsafe { WriteFile(self.handle.0, Some(data), None, Some(o)) })
            .map_err(io_error)
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

/// Listens on a pipe until it's dropped, which also ends its connections.
pub struct PipeServer {
    stop: Arc<Handle>,
    listener: Option<JoinHandle<()>>,
}

impl PipeServer {
    /// Answers each line sent to the pipe called `name` with the line `answer` returns, if any.
    /// It's called on a thread of the connection.
    pub fn start(
        name: &str,
        answer: impl Fn(&str) -> Option<String> + Send + Sync + 'static,
    ) -> io::Result<Self> {
        let stop = Arc::new(event().map_err(io_error)?);
        let user = user_sid().map_err(io_error)?;
        let instances = Instances {
            security: Security::only(&user).map_err(io_error)?,
            path: path(name, &user),
            stop: stop.clone(),
        };
        let first = instances.create(true).map_err(io_error)?;
        let listener = thread::Builder::new()
            .name("pipe".into())
            .spawn(move || listen(&instances, first, Arc::new(answer)))?;
        Ok(Self {
            stop,
            listener: Some(listener),
        })
    }
}

impl Drop for PipeServer {
    fn drop(&mut self) {
        if let Err(e) = unsafe { SetEvent(self.stop.0) } {
            log::error!("couldn't stop the pipe: {e}");
            return;
        }
        // Only the listener: a connection may be waiting for an answer from this thread.
        if self.listener.take().is_some_and(|l| l.join().is_err()) {
            log::error!("the pipe thread panicked");
        }
    }
}

type Answer = Arc<dyn Fn(&str) -> Option<String> + Send + Sync>;

fn listen(instances: &Instances, first: Pipe, answer: Answer) {
    let mut waiting = first;
    loop {
        match waiting.accept() {
            Ok(()) => {}
            Err(e) if is(&e, ERROR_OPERATION_ABORTED) => return,
            // It left again before we got to it. The end it used can't be used again.
            Err(e) if is(&e, ERROR_NO_DATA) => {}
            Err(e) => {
                log::error!("couldn't listen on the pipe: {e}");
                return;
            }
        }
        // Before anything else, so there's always one to connect to.
        let next = match instances.create(false) {
            Ok(next) => next,
            Err(e) => {
                log::error!("couldn't keep listening on the pipe: {e}");
                return;
            }
        };
        let connection = std::mem::replace(&mut waiting, next);
        let answer = answer.clone();
        let spawned = thread::Builder::new()
            .name("pipe-connection".into())
            .spawn(move || {
                if let Err(e) = serve(&connection, &*answer) {
                    log::info!("a pipe connection ended: {e}");
                }
            });
        if let Err(e) = spawned {
            log::error!("couldn't serve a pipe connection: {e}");
        }
    }
}

fn serve(mut pipe: &Pipe, answer: &dyn Fn(&str) -> Option<String>) -> io::Result<()> {
    let mut reader = BufReader::new(pipe);
    loop {
        let mut line = String::new();
        (&mut reader).take(MAX_MESSAGE).read_line(&mut line)?;
        if !line.ends_with('\n') {
            // Closed, or too long.
            return Ok(());
        }
        if let Some(mut reply) = answer(line.trim_end()) {
            reply.push('\n');
            pipe.write_all(reply.as_bytes())?;
        }
    }
}

/// Makes the ends of the pipe that others connect to; each is for one connection.
struct Instances {
    path: HSTRING,
    security: Security,
    stop: Arc<Handle>,
}

impl Instances {
    /// `first` fails if anyone else already has a pipe with this name.
    fn create(&self, first: bool) -> Result<Pipe> {
        let mut mode = PIPE_ACCESS_DUPLEX | FILE_FLAG_OVERLAPPED;
        if first {
            mode |= FILE_FLAG_FIRST_PIPE_INSTANCE;
        }
        let security = SECURITY_ATTRIBUTES {
            nLength: size_of::<SECURITY_ATTRIBUTES>() as u32,
            lpSecurityDescriptor: self.security.0.0,
            bInheritHandle: false.into(),
        };
        let handle = unsafe {
            CreateNamedPipeW(
                &self.path,
                mode,
                PIPE_REJECT_REMOTE_CLIENTS,
                PIPE_UNLIMITED_INSTANCES,
                BUFFER_SIZE,
                BUFFER_SIZE,
                0,
                Some(&security),
            )
        };
        if handle.is_invalid() {
            return Err(Error::from_thread());
        }
        Ok(Pipe {
            handle: Handle(handle),
            stop: Some(self.stop.clone()),
        })
    }
}

/// Who may use a pipe.
struct Security(PSECURITY_DESCRIPTOR);

// Only read after it's made.
unsafe impl Send for Security {}

impl Security {
    /// Owned by the user `sid`, and closed to everyone else.
    fn only(sid: &str) -> Result<Self> {
        let source = HSTRING::from(format!("O:{sid}D:P(A;;GA;;;{sid})"));
        let mut descriptor = PSECURITY_DESCRIPTOR::default();
        unsafe {
            ConvertStringSecurityDescriptorToSecurityDescriptorW(
                &source,
                SDDL_REVISION_1,
                &mut descriptor,
                None,
            )
        }?;
        Ok(Self(descriptor))
    }
}

impl Drop for Security {
    fn drop(&mut self) {
        free(self.0.0);
    }
}

fn free(memory: *mut c_void) {
    let _ = unsafe { LocalFree(Some(HLOCAL(memory))) };
}

/// Pipe names are shared by the whole PC, so each user has their own.
fn path(name: &str, user: &str) -> HSTRING {
    HSTRING::from(format!(r"\\.\pipe\{name}-{user}"))
}

/// The id of the user we run as, e.g. `S-1-5-21-…`.
fn user_sid() -> Result<String> {
    let mut token = HANDLE::default();
    unsafe { OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) }?;
    let token = Handle(token);
    // A `TOKEN_USER` and the SID it points to, which is at most 68 bytes. Aligned for both.
    let mut buffer = [0u64; 16];
    let mut len = 0;
    unsafe {
        GetTokenInformation(
            token.0,
            TokenUser,
            Some(buffer.as_mut_ptr().cast()),
            size_of_val(&buffer) as u32,
            &mut len,
        )
    }?;
    let user = unsafe { &*buffer.as_ptr().cast::<TOKEN_USER>() };
    sid_text(user.User.Sid)
}

/// The id of the user who made the pipe.
fn owner_sid(pipe: &Handle) -> Result<String> {
    let mut owner = PSID::default();
    let mut descriptor = PSECURITY_DESCRIPTOR::default();
    unsafe {
        GetSecurityInfo(
            pipe.0,
            SE_KERNEL_OBJECT,
            OWNER_SECURITY_INFORMATION,
            Some(&mut owner),
            None,
            None,
            None,
            Some(&mut descriptor),
        )
    }
    .ok()?;
    // Holds the owner, so it's freed after that's read.
    let _descriptor = Security(descriptor);
    sid_text(owner)
}

fn sid_text(sid: PSID) -> Result<String> {
    let mut text = PWSTR::null();
    unsafe { ConvertSidToStringSidW(sid, &mut text) }?;
    let sid = unsafe { text.to_string() };
    free(text.0.cast());
    Ok(sid?)
}

fn is(error: &Error, code: WIN32_ERROR) -> bool {
    error.code() == code.to_hresult()
}

/// With its Windows error code, so its kind is known.
fn io_error(error: Error) -> io::Error {
    WIN32_ERROR::from_error(&error).map_or_else(
        || io::Error::other(error.message()),
        |code| io::Error::from_raw_os_error(code.0 as i32),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn name(test: &str) -> String {
        format!("yadda-test-{test}-{}", std::process::id())
    }

    fn ask(mut pipe: &Pipe, line: &str) -> String {
        pipe.write_all(format!("{line}\n").as_bytes()).unwrap();
        let mut reply = String::new();
        BufReader::new(pipe).read_line(&mut reply).unwrap();
        reply
    }

    #[test]
    fn answers_several_connections() {
        let name = name("answers");
        let _server =
            PipeServer::start(&name, |line| (line != "quiet").then(|| line.to_uppercase()))
                .unwrap();
        let (a, b) = (Pipe::connect(&name).unwrap(), Pipe::connect(&name).unwrap());
        assert_eq!(ask(&b, "hello"), "HELLO\n");
        assert_eq!(ask(&a, "quiet\næøå"), "ÆØÅ\n");
        // More than the pipe's buffer holds.
        let long = "x".repeat(200_000);
        assert_eq!(ask(&a, &long).len(), long.len() + 1);
    }

    #[test]
    fn stopping_ends_connections_and_frees_the_name() {
        let name = name("stops");
        let server = PipeServer::start(&name, |_| None).unwrap();
        assert!(PipeServer::start(&name, |_| None).is_err());
        let pipe = Pipe::connect(&name).unwrap();
        let reader = thread::spawn(move || (&pipe).read(&mut [0; 8]).unwrap());
        thread::sleep(std::time::Duration::from_millis(50));
        drop(server);
        assert_eq!(reader.join().unwrap(), 0);
        let error = Pipe::connect(&name).err().unwrap();
        assert_eq!(error.kind(), io::ErrorKind::NotFound);
        PipeServer::start(&name, |_| None).unwrap();
    }
}
