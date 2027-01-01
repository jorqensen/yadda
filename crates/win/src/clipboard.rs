//! Clipboard access: snapshot/restore of every format, and plain-text get/set.
//!
//! The clipboard is opened without an owner window (`OpenClipboard(None)`). An owner window
//! would receive `WM_DESTROYCLIPBOARD` via `SendMessage` whenever another app empties the
//! clipboard, which hangs that app unless our thread pumps messages.

use std::thread;
use std::time::Duration;

use windows::Win32::Foundation::{GlobalFree, HANDLE, HGLOBAL};
use windows::Win32::System::DataExchange::{
    CloseClipboard, EmptyClipboard, EnumClipboardFormats, GetClipboardData,
    GetClipboardSequenceNumber, OpenClipboard, RegisterClipboardFormatW, SetClipboardData,
};
use windows::Win32::System::Memory::{
    GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalSize, GlobalUnlock,
};
use windows::Win32::System::Ole::{
    CF_BITMAP, CF_DSPBITMAP, CF_DSPENHMETAFILE, CF_DSPMETAFILEPICT, CF_ENHMETAFILE,
    CF_METAFILEPICT, CF_OWNERDISPLAY, CF_PALETTE, CF_UNICODETEXT,
};
use windows::core::{Error, Result, w};

/// Keeps the clipboard open; closes it on drop.
struct Open;

impl Open {
    /// Other apps hold the clipboard briefly, so retry for a short while.
    fn new() -> Result<Self> {
        let mut last = None;
        for _ in 0..20 {
            match unsafe { OpenClipboard(None) } {
                Ok(()) => return Ok(Self),
                Err(e) => last = Some(e),
            }
            thread::sleep(Duration::from_millis(10));
        }
        Err(last.unwrap_or_else(Error::from_thread))
    }
}

impl Drop for Open {
    fn drop(&mut self) {
        if let Err(e) = unsafe { CloseClipboard() } {
            log::warn!("CloseClipboard failed: {e}");
        }
    }
}

/// A copy of everything on the clipboard that can be copied as bytes.
///
/// GDI-handle formats (bitmaps, metafiles, palettes) are skipped. Images still survive,
/// because Windows synthesizes `CF_BITMAP` from the `CF_DIB` bytes, which are kept.
pub struct Snapshot {
    items: Vec<(u32, Vec<u8>)>,
}

impl Snapshot {
    pub fn take() -> Result<Self> {
        let _open = Open::new()?;
        let mut items = Vec::new();
        let mut format = 0;
        loop {
            format = unsafe { EnumClipboardFormats(format) };
            if format == 0 {
                break;
            }
            if is_handle_format(format) {
                continue;
            }
            match unsafe { GetClipboardData(format) } {
                Ok(handle) => {
                    if let Some(bytes) = read_global(handle) {
                        items.push((format, bytes));
                    }
                }
                Err(e) => log::debug!("skipping clipboard format {format}: {e}"),
            }
        }
        Ok(Self { items })
    }

    /// Replaces the clipboard with `text`, like [`set_text`], or leaves it as it was.
    /// Returns the clipboard sequence number after the change.
    pub fn replace(&self, text: &str) -> Result<u32> {
        let open = Open::new()?;
        if let Err(e) = write_text(text) {
            // Still open, so nothing else can have been copied.
            if let Err(e) = self.write() {
                log::error!("couldn't put the clipboard back: {e}");
            }
            return Err(e);
        }
        // Closing the clipboard bumps the sequence number, so read it afterwards.
        drop(open);
        Ok(sequence_number())
    }

    /// Puts the snapshot back, unless the clipboard changed since `sequence`: returns false then.
    /// An error means that nothing was changed, so it can be tried again.
    pub fn restore(&self, sequence: u32) -> Result<bool> {
        let _open = Open::new()?;
        // Checked while it's open, so nothing can be copied in between.
        if sequence_number() != sequence {
            return Ok(false);
        }
        self.write()?;
        Ok(true)
    }

    /// Must be called while the clipboard is open. Formats that fail are logged and skipped.
    fn write(&self) -> Result<()> {
        unsafe { EmptyClipboard() }?;
        for (format, bytes) in &self.items {
            if let Err(e) = set_bytes(*format, bytes) {
                log::warn!("couldn't restore clipboard format {format}: {e}");
            }
        }
        if !self.items.is_empty() {
            exclude_from_history();
        }
        Ok(())
    }
}

/// Replaces the clipboard with `text`, hidden from clipboard history.
pub fn set_text(text: &str) -> Result<()> {
    let _open = Open::new()?;
    write_text(text)
}

/// Must be called while the clipboard is open.
fn write_text(text: &str) -> Result<()> {
    unsafe { EmptyClipboard() }?;
    let bytes: Vec<u8> = text
        .encode_utf16()
        .chain(std::iter::once(0))
        .flat_map(u16::to_le_bytes)
        .collect();
    set_bytes(u32::from(CF_UNICODETEXT.0), &bytes)?;
    exclude_from_history();
    Ok(())
}

/// The clipboard's text, if it has any.
pub fn get_text() -> Option<String> {
    let _open = Open::new().ok()?;
    let handle = unsafe { GetClipboardData(u32::from(CF_UNICODETEXT.0)) }.ok()?;
    let bytes = read_global(handle)?;
    let units: Vec<u16> = bytes
        .as_chunks::<2>()
        .0
        .iter()
        .map(|&b| u16::from_le_bytes(b))
        .take_while(|&u| u != 0)
        .collect();
    Some(String::from_utf16_lossy(&units))
}

pub fn sequence_number() -> u32 {
    unsafe { GetClipboardSequenceNumber() }
}

/// Asks Windows clipboard history (Win+V) and clipboard managers to ignore this content.
fn exclude_from_history() {
    let format =
        unsafe { RegisterClipboardFormatW(w!("ExcludeClipboardContentFromMonitorProcessing")) };
    if format != 0
        && let Err(e) = set_bytes(format, &[0; 4])
    {
        log::debug!("couldn't mark clipboard as excluded from history: {e}");
    }
}

fn is_handle_format(format: u32) -> bool {
    let handle_formats = [
        CF_BITMAP,
        CF_DSPBITMAP,
        CF_DSPENHMETAFILE,
        CF_DSPMETAFILEPICT,
        CF_ENHMETAFILE,
        CF_METAFILEPICT,
        CF_OWNERDISPLAY,
        CF_PALETTE,
    ];
    // 0x300..=0x3FF is CF_GDIOBJFIRST..=CF_GDIOBJLAST.
    handle_formats.iter().any(|f| u32::from(f.0) == format) || (0x300..=0x3FF).contains(&format)
}

fn read_global(handle: HANDLE) -> Option<Vec<u8>> {
    let global = HGLOBAL(handle.0);
    let size = unsafe { GlobalSize(global) };
    if size == 0 {
        return None;
    }
    let ptr = unsafe { GlobalLock(global) };
    if ptr.is_null() {
        return None;
    }
    // SAFETY: GlobalLock returned a pointer to `size` bytes, valid until GlobalUnlock.
    let bytes = unsafe { std::slice::from_raw_parts(ptr.cast::<u8>(), size) }.to_vec();
    // GlobalUnlock reports "failure" when the lock count reaches zero; that's expected.
    let _ = unsafe { GlobalUnlock(global) };
    Some(bytes)
}

/// Must be called while the clipboard is open and after EmptyClipboard.
fn set_bytes(format: u32, bytes: &[u8]) -> Result<()> {
    let global = unsafe { GlobalAlloc(GMEM_MOVEABLE, bytes.len().max(1)) }?;
    let ptr = unsafe { GlobalLock(global) };
    if ptr.is_null() {
        let err = Error::from_thread();
        let _ = unsafe { GlobalFree(Some(global)) };
        return Err(err);
    }
    // SAFETY: the block holds at least `bytes.len()` bytes and is locked.
    unsafe { std::ptr::copy_nonoverlapping(bytes.as_ptr(), ptr.cast::<u8>(), bytes.len()) };
    let _ = unsafe { GlobalUnlock(global) };
    match unsafe { SetClipboardData(format, Some(HANDLE(global.0))) } {
        // The system owns the memory now.
        Ok(_) => Ok(()),
        Err(e) => {
            let _ = unsafe { GlobalFree(Some(global)) };
            Err(e)
        }
    }
}
