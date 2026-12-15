//! Pasting a peer's files on Windows. The clipboard gets an OLE data object
//! with virtual files (`FileGroupDescriptorW` + `FileContents`): Explorer
//! reads every file through a stream while it shows its own progress dialog,
//! and nothing crosses the network unless the files are pasted.

use std::{
    cell::Cell,
    ffi::c_void,
    mem::{ManuallyDrop, size_of},
    os::windows::ffi::OsStrExt,
    ptr, slice,
    sync::{Arc, Mutex, OnceLock, mpsc},
    thread,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use lan_mouse_ipc::RemoteFileOffer;
use lan_mouse_transfer::{
    Endpoint, Entry, EntryKind, FileStream, Manifest, Pool, RemoteErrorKind, TransferError,
};
use windows::{
    Win32::{
        Foundation::{
            DATA_S_SAMEFORMATETC, DV_E_DVASPECT, DV_E_DVTARGETDEVICE, DV_E_FORMATETC, DV_E_LINDEX,
            DV_E_TYMED, E_FAIL, E_NOTIMPL, E_OUTOFMEMORY, E_POINTER, FILETIME,
            OLE_E_ADVISENOTSUPPORTED, S_FALSE, S_OK, STG_E_ACCESSDENIED, STG_E_INVALIDFUNCTION,
        },
        System::{
            Com::{
                COINIT_MULTITHREADED, CoInitializeEx, CoTaskMemAlloc, FORMATETC, IAdviseSink,
                IDataObject, IDataObject_Impl, IEnumFORMATETC, IEnumSTATDATA,
                ISequentialStream_Impl, IStream, IStream_Impl, LOCKTYPE,
                Marshal::CoMarshalInterThreadInterfaceInStream, STATFLAG, STATSTG, STGC, STGMEDIUM,
                STGMEDIUM_0, STREAM_SEEK, STREAM_SEEK_CUR, STREAM_SEEK_END, STREAM_SEEK_SET,
                StructuredStorage::CoGetInterfaceAndReleaseStream,
            },
            DataExchange::RegisterClipboardFormatW,
            Ole::{DROPEFFECT_COPY, OleInitialize, OleSetClipboard, ReleaseStgMedium},
        },
        UI::Shell::{
            CFSTR_FILECONTENTS, CFSTR_FILEDESCRIPTORW, CFSTR_PREFERREDDROPEFFECT,
            CFSTR_ZONEIDENTIFIER, FD_ATTRIBUTES, FD_FILESIZE, FD_PROGRESSUI, FD_UNICODE,
            FD_WRITESTIME, FILEDESCRIPTORW, SHCreateStdEnumFmtEtc,
        },
    },
    core::{BOOL, Error, HRESULT, Interface, PWSTR, Ref, Result, implement, w},
};

use crate::desktop::{file_offer, notify};

const TYMED_HGLOBAL: u32 = 1;
const TYMED_ISTREAM: u32 = 4;
const DVASPECT_CONTENT: u32 = 1;
const DATADIR_GET: u32 = 1;
const STGTY_STREAM: u32 = 2;
const STATFLAG_NONAME: i32 = 1;
const FILE_ATTRIBUTE_DIRECTORY: u32 = 0x10;
const FILE_ATTRIBUTE_NORMAL: u32 = 0x80;
/// Files from the network get the internet zone, so the shell applies the
/// same checks as for downloads (Mark-of-the-Web) to what Explorer writes.
const URLZONE_INTERNET: u32 = 3;
/// `FILEDESCRIPTORW::cFileName` holds at most this many characters.
const MAX_DESCRIPTOR_PATH: usize = 259;
/// A paste asks for the file list more than once; refetching it every time
/// would walk the copied folders on the peer again.
const MANIFEST_REUSE: Duration = Duration::from_secs(10);

/// Puts the peer's offer on the clipboard. Must run on the Tauri UI thread,
/// which pumps the Windows COM apartment.
pub(crate) fn publish(update_id: [u8; 16], offer: &RemoteFileOffer) -> bool {
    let result = (|| -> Result<()> {
        ensure_ole()?;
        let object: IDataObject = FileOfferDataObject {
            context: Arc::new(OfferContext {
                host: offer.host.clone(),
                endpoint: file_offer::endpoint(offer),
                pool: Pool::default(),
            }),
            formats: Formats::register()?,
            update_marker: update_id
                .iter()
                .map(|byte| format!("{byte:02x}"))
                .collect::<String>()
                .into_bytes(),
            manifest: Mutex::new(None),
        }
        .into();
        // Clipboard readers may hold the clipboard open briefly.
        let mut attempts = 0;
        loop {
            match unsafe { OleSetClipboard(&object) } {
                Ok(()) => return Ok(()),
                Err(_) if attempts < 5 => {
                    attempts += 1;
                    thread::sleep(Duration::from_millis(30));
                }
                Err(error) => return Err(error),
            }
        }
    })();
    match result {
        Ok(()) => {
            log::debug!(
                "published {} items offered by {}",
                offer.item_count,
                offer.host
            );
            true
        }
        Err(error) => {
            notify::transfer_failed(&format!(
                "Não foi possível colocar os arquivos de {} na área de transferência do Windows \
                 ({error}).",
                offer.host
            ));
            false
        }
    }
}

fn ensure_ole() -> Result<()> {
    thread_local! {
        static INITIALIZED: Cell<bool> = const { Cell::new(false) };
    }
    if !INITIALIZED.get() {
        // S_FALSE means this thread was already initialized as an STA.
        unsafe { OleInitialize(None)? };
        INITIALIZED.set(true);
    }
    Ok(())
}

struct OfferContext {
    host: String,
    endpoint: Endpoint,
    pool: Pool,
}

impl OfferContext {
    fn report(&self, error: &TransferError) {
        notify::transfer_failed(&file_offer::describe_error(error, &self.host));
    }
}

#[derive(Clone, Copy)]
struct Formats {
    descriptor: u16,
    contents: u16,
    drop_effect: u16,
    zone: u16,
    update_marker: u16,
}

impl Formats {
    fn register() -> Result<Self> {
        let register = |name| match unsafe { RegisterClipboardFormatW(name) } {
            0 => Err(Error::from_win32()),
            format => Ok(format as u16),
        };
        Ok(Self {
            descriptor: register(CFSTR_FILEDESCRIPTORW)?,
            contents: register(CFSTR_FILECONTENTS)?,
            drop_effect: register(CFSTR_PREFERREDDROPEFFECT)?,
            zone: register(CFSTR_ZONEIDENTIFIER)?,
            update_marker: register(w!("application/x-lan-mouse-file-offer"))?,
        })
    }

    fn tymed(&self, format: u16) -> Option<u32> {
        if format == self.contents {
            Some(TYMED_ISTREAM)
        } else if [
            self.descriptor,
            self.drop_effect,
            self.zone,
            self.update_marker,
        ]
        .contains(&format)
        {
            Some(TYMED_HGLOBAL)
        } else {
            None
        }
    }

    fn all(&self) -> [FORMATETC; 5] {
        let format = |format, tymed| FORMATETC {
            cfFormat: format,
            ptd: ptr::null_mut(),
            dwAspect: DVASPECT_CONTENT,
            lindex: -1,
            tymed,
        };
        // The Shell enumerates CFSTR_FILECONTENTS once. The target supplies
        // the selected descriptor's zero-based index when requesting a stream.
        [
            format(self.descriptor, TYMED_HGLOBAL),
            format(self.contents, TYMED_ISTREAM),
            format(self.drop_effect, TYMED_HGLOBAL),
            format(self.zone, TYMED_HGLOBAL),
            format(self.update_marker, TYMED_HGLOBAL),
        ]
    }

    fn validate(&self, format: &FORMATETC) -> HRESULT {
        if !format.ptd.is_null() {
            return DV_E_DVTARGETDEVICE;
        }
        if format.dwAspect != DVASPECT_CONTENT {
            return DV_E_DVASPECT;
        }
        let Some(tymed) = self.tymed(format.cfFormat) else {
            return DV_E_FORMATETC;
        };
        if format.tymed & tymed == 0 {
            return DV_E_TYMED;
        }
        let valid_index = if format.cfFormat == self.contents {
            format.lindex >= 0
        } else {
            format.lindex == -1
        };
        if !valid_index {
            return DV_E_LINDEX;
        }
        S_OK
    }
}

/// The manifest plus the name Explorer gets for each entry.
struct LocalManifest {
    manifest: Manifest,
    /// Relative Windows path per entry, UTF-16 without terminator.
    names: Vec<Vec<u16>>,
}

impl LocalManifest {
    fn new(manifest: Manifest) -> std::result::Result<Self, String> {
        let names = file_offer::local_paths(&manifest)
            .iter()
            .map(|path| path.as_os_str().encode_wide().collect::<Vec<_>>())
            .collect::<Vec<_>>();
        if let Some(long) = names.iter().find(|name| name.len() > MAX_DESCRIPTOR_PATH) {
            return Err(format!(
                "O caminho \"{}\" passa do limite de {MAX_DESCRIPTOR_PATH} caracteres que o \
                 Windows aceita ao colar arquivos de outro computador. Copie uma pasta com \
                 caminhos mais curtos.",
                String::from_utf16_lossy(long)
            ));
        }
        Ok(Self { manifest, names })
    }

    /// `FILEGROUPDESCRIPTORW`: an item count followed by one descriptor per entry.
    fn descriptor(&self) -> Vec<u8> {
        let mut bytes =
            Vec::with_capacity(size_of::<u32>() + self.names.len() * size_of::<FILEDESCRIPTORW>());
        bytes.extend_from_slice(&(self.names.len() as u32).to_ne_bytes());
        for (entry, name) in self.manifest.entries.iter().zip(&self.names) {
            let mut descriptor = FILEDESCRIPTORW {
                dwFlags: (FD_ATTRIBUTES.0 | FD_FILESIZE.0 | FD_PROGRESSUI.0 | FD_UNICODE.0) as u32,
                dwFileAttributes: match entry.kind {
                    EntryKind::Directory => FILE_ATTRIBUTE_DIRECTORY,
                    EntryKind::File => FILE_ATTRIBUTE_NORMAL,
                },
                nFileSizeHigh: (entry.size >> 32) as u32,
                nFileSizeLow: entry.size as u32,
                ..Default::default()
            };
            if let Some(modified) = entry.modified.and_then(filetime) {
                descriptor.dwFlags |= FD_WRITESTIME.0 as u32;
                descriptor.ftLastWriteTime = modified;
            }
            // the struct is packed, so the name is assigned as a whole
            let mut file_name = [0u16; MAX_DESCRIPTOR_PATH + 1];
            file_name[..name.len()].copy_from_slice(name);
            descriptor.cFileName = file_name;
            bytes.extend_from_slice(struct_bytes(&descriptor));
        }
        bytes
    }
}

#[implement(IDataObject)]
struct FileOfferDataObject {
    context: Arc<OfferContext>,
    formats: Formats,
    update_marker: Vec<u8>,
    manifest: Mutex<Option<(Arc<LocalManifest>, Instant)>>,
}

impl FileOfferDataObject {
    /// The file list, fetched from the peer unless a recent one may be reused.
    /// Stream requests always reuse the list Explorer got, since their index
    /// refers to it.
    fn manifest(&self, refresh: bool) -> Result<Arc<LocalManifest>> {
        let mut cached = self.manifest.lock().expect("lock");
        if let Some((manifest, fetched)) = cached.as_ref() {
            if !refresh || fetched.elapsed() < MANIFEST_REUSE {
                return Ok(manifest.clone());
            }
        }
        let manifest = self
            .context
            .pool
            .manifest(&self.context.endpoint)
            .inspect_err(|error| self.context.report(error))
            .map_err(|_| Error::from(E_FAIL))?;
        log::debug!(
            "{} offers {} entries, {} bytes",
            self.context.host,
            manifest.entries.len(),
            manifest.total_bytes()
        );
        let manifest = Arc::new(
            LocalManifest::new(manifest)
                .inspect_err(|message| notify::transfer_failed(message))
                .map_err(|_| Error::from(E_FAIL))?,
        );
        *cached = Some((manifest.clone(), Instant::now()));
        Ok(manifest)
    }
}

impl IDataObject_Impl for FileOfferDataObject_Impl {
    fn GetData(&self, format: *const FORMATETC) -> Result<STGMEDIUM> {
        let format = unsafe { format.as_ref() }.ok_or(Error::from(E_POINTER))?;
        log::trace!(
            "GetData format {} index {} tymed {}",
            format.cfFormat,
            format.lindex,
            format.tymed
        );
        let status = self.formats.validate(format);
        if status != S_OK {
            return Err(status.into());
        }
        if format.cfFormat == self.formats.update_marker {
            hglobal_medium(&self.update_marker)
        } else if format.cfFormat == self.formats.descriptor {
            hglobal_medium(&self.manifest(true)?.descriptor())
        } else if format.cfFormat == self.formats.drop_effect {
            hglobal_medium(&DROPEFFECT_COPY.0.to_ne_bytes())
        } else if format.cfFormat == self.formats.zone {
            hglobal_medium(&URLZONE_INTERNET.to_ne_bytes())
        } else {
            let manifest = self.manifest(false)?;
            let index = usize::try_from(format.lindex).map_err(|_| Error::from(DV_E_LINDEX))?;
            let entry = manifest
                .manifest
                .entries
                .get(index)
                .filter(|entry| entry.kind == EntryKind::File)
                .ok_or(Error::from(DV_E_LINDEX))?;
            let stream = RemoteFileStream {
                context: self.context.clone(),
                entry: entry.clone(),
                display: manifest.manifest.display_path(entry),
                name: manifest.names[index].clone(),
                state: Mutex::new(StreamState::default()),
            };
            let stream = stream_in_mta(move || stream.into())?;
            Ok(STGMEDIUM {
                tymed: TYMED_ISTREAM,
                u: STGMEDIUM_0 {
                    pstm: ManuallyDrop::new(Some(stream)),
                },
                pUnkForRelease: ManuallyDrop::new(None),
            })
        }
    }

    fn GetDataHere(&self, _format: *const FORMATETC, _medium: *mut STGMEDIUM) -> Result<()> {
        Err(E_NOTIMPL.into())
    }

    fn QueryGetData(&self, format: *const FORMATETC) -> HRESULT {
        let Some(format) = (unsafe { format.as_ref() }) else {
            return E_POINTER;
        };
        let status = self.formats.validate(format);
        if status != S_OK || format.cfFormat != self.formats.contents {
            return status;
        }

        // CFSTR_FILECONTENTS uses a descriptor index rather than the usual
        // lindex=-1. Report success only for file entries this object can
        // actually stream; folders and out-of-range indexes are invalid.
        match self.manifest(false) {
            Ok(manifest) => manifest
                .manifest
                .entries
                .get(format.lindex as usize)
                .filter(|entry| entry.kind == EntryKind::File)
                .map_or(DV_E_LINDEX, |_| S_OK),
            Err(error) => error.code(),
        }
    }

    fn GetCanonicalFormatEtc(&self, input: *const FORMATETC, output: *mut FORMATETC) -> HRESULT {
        unsafe {
            if let (Some(input), Some(output)) = (input.as_ref(), output.as_mut()) {
                *output = *input;
                output.ptd = ptr::null_mut();
            }
        }
        DATA_S_SAMEFORMATETC
    }

    /// Explorer reports the outcome of a paste ("Performed DropEffect" and
    /// others) here; a copy needs nothing from it.
    fn SetData(
        &self,
        _format: *const FORMATETC,
        medium: *const STGMEDIUM,
        release: BOOL,
    ) -> Result<()> {
        if release.as_bool() && !medium.is_null() {
            unsafe { ReleaseStgMedium(medium.cast_mut()) };
        }
        Ok(())
    }

    fn EnumFormatEtc(&self, direction: u32) -> Result<IEnumFORMATETC> {
        if direction != DATADIR_GET {
            return Err(E_NOTIMPL.into());
        }
        unsafe { SHCreateStdEnumFmtEtc(&self.formats.all()) }
    }

    fn DAdvise(&self, _: *const FORMATETC, _: u32, _: Ref<'_, IAdviseSink>) -> Result<u32> {
        Err(OLE_E_ADVISENOTSUPPORTED.into())
    }

    fn DUnadvise(&self, _connection: u32) -> Result<()> {
        Err(OLE_E_ADVISENOTSUPPORTED.into())
    }

    fn EnumDAdvise(&self) -> Result<IEnumSTATDATA> {
        Err(OLE_E_ADVISENOTSUPPORTED.into())
    }
}

/// Content of one remote file, fetched from the peer as Explorer reads it.
#[implement(IStream)]
struct RemoteFileStream {
    context: Arc<OfferContext>,
    entry: Entry,
    /// Path on the peer, for error messages.
    display: String,
    /// Relative local path, for `Stat`.
    name: Vec<u16>,
    state: Mutex<StreamState>,
}

#[derive(Default)]
struct StreamState {
    position: u64,
    reader: Option<FileStream>,
}

impl RemoteFileStream {
    fn changed(&self) -> TransferError {
        TransferError::Remote {
            kind: RemoteErrorKind::Changed,
            path: self.display.clone(),
            detail: "size changed".into(),
        }
    }

    fn fill(
        &self,
        state: &mut StreamState,
        buf: &mut [u8],
        total: &mut usize,
    ) -> std::result::Result<(), TransferError> {
        while *total < buf.len() && state.position < self.entry.size {
            let reader = match state.reader.as_mut() {
                Some(reader) => reader,
                None => {
                    let reader = self.context.pool.file(
                        &self.context.endpoint,
                        self.entry.root,
                        &self.entry.components,
                        state.position,
                    )?;
                    if reader.size() != self.entry.size {
                        return Err(self.changed());
                    }
                    state.reader.insert(reader)
                }
            };
            let read = reader.read_chunk(&mut buf[*total..])?;
            if read == 0 {
                return Err(self.changed());
            }
            *total += read;
            state.position += read as u64;
        }
        if state.position >= self.entry.size {
            // read the end marker now so the connection can serve the next file
            if let Some(mut reader) = state.reader.take() {
                reader.finish()?;
                if let Some(connection) = reader.into_connection() {
                    self.context.pool.put(connection);
                }
            }
        }
        Ok(())
    }
}

impl ISequentialStream_Impl for RemoteFileStream_Impl {
    fn Read(&self, pv: *mut c_void, cb: u32, pcbread: *mut u32) -> HRESULT {
        if pv.is_null() {
            return E_POINTER;
        }
        let buf = unsafe { slice::from_raw_parts_mut(pv.cast::<u8>(), cb as usize) };
        let mut state = self.state.lock().expect("lock");
        let mut total = 0;
        let result = self.fill(&mut state, buf, &mut total);
        if !pcbread.is_null() {
            unsafe { *pcbread = total as u32 };
        }
        match result {
            Ok(()) if total < cb as usize => S_FALSE,
            Ok(()) => S_OK,
            Err(error) => {
                state.reader = None;
                self.context.report(&error);
                E_FAIL
            }
        }
    }

    fn Write(&self, _pv: *const c_void, _cb: u32, _pcbwritten: *mut u32) -> HRESULT {
        STG_E_ACCESSDENIED
    }
}

impl IStream_Impl for RemoteFileStream_Impl {
    fn Seek(&self, offset: i64, origin: STREAM_SEEK, new_position: *mut u64) -> Result<()> {
        let mut state = self.state.lock().expect("lock");
        let base = if origin == STREAM_SEEK_SET {
            0
        } else if origin == STREAM_SEEK_CUR {
            state.position as i128
        } else if origin == STREAM_SEEK_END {
            self.entry.size as i128
        } else {
            return Err(STG_E_INVALIDFUNCTION.into());
        };
        let target =
            u64::try_from(base + offset as i128).map_err(|_| Error::from(STG_E_INVALIDFUNCTION))?;
        if target != state.position {
            state.reader = None;
            state.position = target;
        }
        if !new_position.is_null() {
            unsafe { *new_position = target };
        }
        Ok(())
    }

    fn SetSize(&self, _size: u64) -> Result<()> {
        Err(STG_E_ACCESSDENIED.into())
    }

    fn CopyTo(
        &self,
        target: Ref<'_, IStream>,
        cb: u64,
        pcbread: *mut u64,
        pcbwritten: *mut u64,
    ) -> Result<()> {
        let target = target.ok()?;
        let mut buf = vec![0u8; 256 * 1024];
        let (mut read_total, mut written_total) = (0u64, 0u64);
        while read_total < cb {
            let want = (cb - read_total).min(buf.len() as u64) as u32;
            let mut read = 0;
            self.Read(buf.as_mut_ptr().cast(), want, &mut read).ok()?;
            if read == 0 {
                break;
            }
            read_total += read as u64;
            let mut written = 0;
            unsafe { target.Write(buf.as_ptr().cast(), read, Some(&mut written)) }.ok()?;
            written_total += written as u64;
        }
        unsafe {
            if !pcbread.is_null() {
                *pcbread = read_total;
            }
            if !pcbwritten.is_null() {
                *pcbwritten = written_total;
            }
        }
        Ok(())
    }

    fn Commit(&self, _flags: &STGC) -> Result<()> {
        Ok(())
    }

    fn Revert(&self) -> Result<()> {
        Ok(())
    }

    fn LockRegion(&self, _offset: u64, _cb: u64, _lock_type: &LOCKTYPE) -> Result<()> {
        Err(STG_E_INVALIDFUNCTION.into())
    }

    fn UnlockRegion(&self, _offset: u64, _cb: u64, _lock_type: u32) -> Result<()> {
        Err(STG_E_INVALIDFUNCTION.into())
    }

    fn Stat(&self, stat: *mut STATSTG, flags: &STATFLAG) -> Result<()> {
        let stat = unsafe { stat.as_mut() }.ok_or(Error::from(E_POINTER))?;
        *stat = STATSTG {
            r#type: STGTY_STREAM,
            cbSize: self.entry.size,
            mtime: self.entry.modified.and_then(filetime).unwrap_or_default(),
            ..Default::default()
        };
        if flags.0 & STATFLAG_NONAME == 0 {
            stat.pwcsName = co_task_string(&self.name)?;
        }
        Ok(())
    }

    fn Clone(&self) -> Result<IStream> {
        Err(E_NOTIMPL.into())
    }
}

fn hglobal_medium(bytes: &[u8]) -> Result<STGMEDIUM> {
    let memory = global_from_parts(&[bytes]).ok_or(Error::from(E_OUTOFMEMORY))?;
    Ok(STGMEDIUM {
        tymed: TYMED_HGLOBAL,
        u: STGMEDIUM_0 { hGlobal: memory },
        pUnkForRelease: ManuallyDrop::new(None),
    })
}

fn co_task_string(text: &[u16]) -> Result<PWSTR> {
    unsafe {
        let memory = CoTaskMemAlloc((text.len() + 1) * size_of::<u16>()).cast::<u16>();
        if memory.is_null() {
            return Err(E_OUTOFMEMORY.into());
        }
        ptr::copy_nonoverlapping(text.as_ptr(), memory, text.len());
        *memory.add(text.len()) = 0;
        Ok(PWSTR(memory))
    }
}

fn filetime(time: SystemTime) -> Option<FILETIME> {
    const UNIX_EPOCH_AS_FILETIME: u128 = 116_444_736_000_000_000;
    let ticks = time.duration_since(UNIX_EPOCH).ok()?.as_nanos() / 100 + UNIX_EPOCH_AS_FILETIME;
    let ticks = u64::try_from(ticks).ok()?;
    Some(FILETIME {
        dwLowDateTime: ticks as u32,
        dwHighDateTime: (ticks >> 32) as u32,
    })
}

/// A marshaled interface pointer in a stream, safe to hand to another thread.
struct MarshaledStream(IStream);

unsafe impl Send for MarshaledStream {}

type Job = Box<dyn FnOnce() + Send>;

/// Creates a stream in the process' multithreaded apartment and returns a
/// proxy for the calling thread. Explorer's reads then arrive on COM worker
/// threads; a stream created on the Tauri UI thread would be read on the UI
/// thread and freeze the frontend for the whole copy.
fn stream_in_mta(create: impl FnOnce() -> IStream + Send + 'static) -> Result<IStream> {
    static JOBS: OnceLock<Mutex<mpsc::Sender<Job>>> = OnceLock::new();
    let jobs = JOBS.get_or_init(|| {
        let (sender, receiver) = mpsc::channel::<Job>();
        thread::Builder::new()
            .name("clipboard-mta".into())
            .spawn(move || {
                // the thread stays in the MTA, which keeps the apartment alive
                let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
                for job in receiver {
                    job();
                }
            })
            .expect("failed to spawn the clipboard COM thread");
        Mutex::new(sender)
    });
    let (sender, receiver) = mpsc::sync_channel(1);
    jobs.lock()
        .expect("lock")
        .send(Box::new(move || {
            let stream = create();
            let marshaled =
                unsafe { CoMarshalInterThreadInterfaceInStream(&IStream::IID, &stream) }
                    .map(MarshaledStream)
                    .map_err(|error| error.code());
            let _ = sender.send(marshaled);
        }))
        .map_err(|_| Error::from(E_FAIL))?;
    let MarshaledStream(marshaled) = receiver.recv().map_err(|_| Error::from(E_FAIL))??;
    // CoGetInterfaceAndReleaseStream releases the marshaling stream itself
    let marshaled = ManuallyDrop::new(marshaled);
    unsafe { CoGetInterfaceAndReleaseStream(&*marshaled) }
}

fn global_from_parts(parts: &[&[u8]]) -> Option<windows::Win32::Foundation::HGLOBAL> {
    use windows::Win32::{
        Foundation::GlobalFree,
        System::Memory::{GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalUnlock},
    };
    let byte_count = parts.iter().map(|part| part.len()).sum::<usize>();
    unsafe {
        let memory = GlobalAlloc(GMEM_MOVEABLE, byte_count).ok()?;
        let data = GlobalLock(memory) as *mut u8;
        if data.is_null() {
            let _ = GlobalFree(Some(memory));
            return None;
        }
        let mut offset = 0;
        for part in parts {
            ptr::copy_nonoverlapping(part.as_ptr(), data.add(offset), part.len());
            offset += part.len();
        }
        let _ = GlobalUnlock(memory);
        Some(memory)
    }
}

fn struct_bytes<T: Copy>(value: &T) -> &[u8] {
    unsafe { slice::from_raw_parts(value as *const T as *const u8, size_of::<T>()) }
}

#[cfg(test)]
mod tests {
    use std::{
        fs,
        net::{SocketAddr, TcpListener},
        sync::Arc,
        thread,
    };

    use lan_mouse_transfer::{Offer, OfferStore, fingerprint, new_token, serve_connection};
    use windows::Win32::System::Ole::OleGetClipboard;

    use super::*;

    fn formats() -> Formats {
        Formats {
            descriptor: 0xc001,
            contents: 0xc002,
            drop_effect: 0xc003,
            zone: 0xc004,
            update_marker: 0xc005,
        }
    }

    fn request(cf_format: u16, lindex: i32, tymed: u32) -> FORMATETC {
        FORMATETC {
            cfFormat: cf_format,
            ptd: ptr::null_mut(),
            dwAspect: DVASPECT_CONTENT,
            lindex,
            tymed,
        }
    }

    #[test]
    fn validates_ole_format_target_medium_aspect_and_index() {
        let formats = formats();
        assert_eq!(
            formats.validate(&request(formats.descriptor, -1, TYMED_HGLOBAL)),
            S_OK
        );
        assert_eq!(
            formats.validate(&request(formats.contents, 0, TYMED_ISTREAM)),
            S_OK
        );
        assert_eq!(
            formats.validate(&request(formats.descriptor, 0, TYMED_HGLOBAL)),
            DV_E_LINDEX
        );
        assert_eq!(
            formats.validate(&request(formats.contents, -1, TYMED_ISTREAM)),
            DV_E_LINDEX
        );
        assert_eq!(
            formats.validate(&request(0xffff, -1, TYMED_HGLOBAL)),
            DV_E_FORMATETC
        );
        assert_eq!(
            formats.validate(&request(formats.contents, 0, TYMED_HGLOBAL)),
            DV_E_TYMED
        );

        let mut invalid_aspect = request(formats.descriptor, -1, TYMED_HGLOBAL);
        invalid_aspect.dwAspect = 2;
        assert_eq!(formats.validate(&invalid_aspect), DV_E_DVASPECT);

        let mut invalid_target = request(formats.descriptor, -1, TYMED_HGLOBAL);
        invalid_target.ptd = 1usize as _;
        assert_eq!(formats.validate(&invalid_target), DV_E_DVTARGETDEVICE);
    }

    #[test]
    fn remote_file_stream_reads_data_and_reports_eof() {
        let source = tempfile::tempdir().unwrap();
        let path = source.path().join("sample.txt");
        fs::write(&path, b"hello").unwrap();

        let certified = rcgen::generate_simple_self_signed(vec!["lan-mouse".into()]).unwrap();
        let certificate = certified.cert.der().clone();
        let fingerprint = fingerprint(&certificate);
        let tls = lan_mouse_transfer::server_config(
            vec![certificate],
            certified.key_pair.serialize_der(),
        )
        .unwrap();
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr: SocketAddr = listener.local_addr().unwrap();
        let token = new_token();
        let store = OfferStore::default();
        store.replace(Some(Offer::new(token, vec![path])));
        let server = thread::spawn(move || {
            let (stream, _) = listener.accept().unwrap();
            serve_connection(stream, tls, &store).unwrap();
        });

        let context = Arc::new(OfferContext {
            host: "smoke-peer".into(),
            endpoint: Endpoint {
                addr,
                fingerprint,
                token,
            },
            pool: Pool::default(),
        });
        let stream: IStream = RemoteFileStream {
            context: context.clone(),
            entry: Entry {
                root: 0,
                components: Vec::new(),
                kind: EntryKind::File,
                size: 5,
                modified: None,
            },
            display: "sample.txt".into(),
            name: "sample.txt".encode_utf16().collect(),
            state: Mutex::new(StreamState::default()),
        }
        .into();

        let mut data = [0u8; 5];
        let mut read = 0;
        let result = unsafe { stream.Read(data.as_mut_ptr().cast(), 5, Some(&mut read)) };
        assert_eq!(result, S_OK);
        assert_eq!(read, 5);
        assert_eq!(&data, b"hello");

        let mut extra = [0u8; 1];
        let mut read = 1;
        let result = unsafe { stream.Read(extra.as_mut_ptr().cast(), 1, Some(&mut read)) };
        assert_eq!(result, S_FALSE);
        assert_eq!(read, 0);

        drop(stream);
        drop(context);
        server.join().unwrap();
    }

    #[test]
    fn data_object_serves_shell_descriptor_and_file_contents() {
        use windows::Win32::System::Memory::{GlobalLock, GlobalSize, GlobalUnlock};

        ensure_ole().unwrap();

        let source = tempfile::tempdir().unwrap();
        let directory = source.path().join("sample-folder");
        let nested = directory.join("nested");
        fs::create_dir_all(&nested).unwrap();
        let path = nested.join("sample.txt");
        fs::write(&path, b"hello from IDataObject").unwrap();

        let certified = rcgen::generate_simple_self_signed(vec!["lan-mouse".into()]).unwrap();
        let certificate = certified.cert.der().clone();
        let fingerprint = fingerprint(&certificate);
        let tls = lan_mouse_transfer::server_config(
            vec![certificate],
            certified.key_pair.serialize_der(),
        )
        .unwrap();
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr: SocketAddr = listener.local_addr().unwrap();
        let token = new_token();
        let store = OfferStore::default();
        store.replace(Some(Offer::new(token, vec![directory])));
        let server = thread::spawn(move || {
            let (stream, _) = listener.accept().unwrap();
            serve_connection(stream, tls, &store).unwrap();
        });

        let formats = Formats::register().unwrap();
        let context = Arc::new(OfferContext {
            host: "smoke-peer".into(),
            endpoint: Endpoint {
                addr,
                fingerprint,
                token,
            },
            pool: Pool::default(),
        });
        let object: IDataObject = FileOfferDataObject {
            context: context.clone(),
            formats,
            update_marker: b"wayland-independent-ole-smoke".to_vec(),
            manifest: Mutex::new(None),
        }
        .into();
        let enumerator = unsafe { object.EnumFormatEtc(DATADIR_GET) }.unwrap();
        let mut content_formats = 0;
        loop {
            let mut item = [FORMATETC::default()];
            let mut fetched = 0;
            let status = unsafe { enumerator.Next(&mut item, Some(&mut fetched)) };
            if status == S_FALSE {
                assert_eq!(fetched, 0);
                break;
            }
            assert_eq!(status, S_OK);
            assert_eq!(fetched, 1);
            let item = item[0];
            if item.cfFormat == formats.contents {
                content_formats += 1;
                assert_eq!(item.lindex, -1);
            }
        }
        assert_eq!(content_formats, 1);

        let contents_format = request(formats.contents, 2, TYMED_ISTREAM);
        assert_eq!(unsafe { object.QueryGetData(&contents_format) }, S_OK);
        assert_eq!(
            unsafe { object.QueryGetData(&request(formats.contents, 0, TYMED_ISTREAM)) },
            DV_E_LINDEX
        );
        assert_eq!(
            unsafe { object.QueryGetData(&request(formats.contents, 3, TYMED_ISTREAM)) },
            DV_E_LINDEX
        );
        unsafe { OleSetClipboard(&object) }.unwrap();
        let clipboard_object = unsafe { OleGetClipboard() }.unwrap();

        for (index, expected) in [(2, S_OK), (0, DV_E_LINDEX), (3, DV_E_LINDEX)] {
            let format = request(formats.contents, index, TYMED_ISTREAM);
            assert_eq!(unsafe { clipboard_object.QueryGetData(&format) }, expected);
            if expected != S_OK {
                assert!(matches!(
                    unsafe { clipboard_object.GetData(&format) },
                    Err(error) if error.code() == expected
                ));
            }
        }

        let descriptor_format = request(formats.descriptor, -1, TYMED_HGLOBAL);
        assert_eq!(
            unsafe { clipboard_object.QueryGetData(&descriptor_format) },
            S_OK
        );
        let mut descriptor_medium =
            unsafe { clipboard_object.GetData(&descriptor_format) }.unwrap();
        let descriptor_memory = unsafe { descriptor_medium.u.hGlobal };
        let descriptor_size = unsafe { GlobalSize(descriptor_memory) };
        let descriptor_data = unsafe { GlobalLock(descriptor_memory) }.cast::<u8>();
        assert!(!descriptor_data.is_null());
        let descriptor_bytes =
            unsafe { slice::from_raw_parts(descriptor_data, descriptor_size).to_vec() };
        unsafe {
            let _ = GlobalUnlock(descriptor_memory);
            ReleaseStgMedium(&mut descriptor_medium);
        }
        assert_eq!(
            u32::from_ne_bytes(descriptor_bytes[..size_of::<u32>()].try_into().unwrap()),
            3
        );
        assert_eq!(
            descriptor_bytes.len(),
            size_of::<u32>() + 3 * size_of::<FILEDESCRIPTORW>()
        );

        let descriptors = (0..3)
            .map(|index| {
                let offset = size_of::<u32>() + index * size_of::<FILEDESCRIPTORW>();
                unsafe {
                    ptr::read_unaligned(
                        descriptor_bytes[offset..]
                            .as_ptr()
                            .cast::<FILEDESCRIPTORW>(),
                    )
                }
            })
            .collect::<Vec<_>>();
        let descriptor_name = |descriptor: &FILEDESCRIPTORW| {
            let name = unsafe { ptr::read_unaligned(ptr::addr_of!(descriptor.cFileName)) };
            String::from_utf16_lossy(
                &name[..name
                    .iter()
                    .position(|unit| *unit == 0)
                    .unwrap_or(name.len())],
            )
        };
        let descriptor_attributes = |descriptor: &FILEDESCRIPTORW| unsafe {
            ptr::read_unaligned(ptr::addr_of!(descriptor.dwFileAttributes))
        };
        let descriptor_file_size = |descriptor: &FILEDESCRIPTORW| unsafe {
            ptr::read_unaligned(ptr::addr_of!(descriptor.nFileSizeLow))
        };
        assert_eq!(descriptor_name(&descriptors[0]), "sample-folder");
        assert_eq!(
            descriptor_attributes(&descriptors[0]),
            FILE_ATTRIBUTE_DIRECTORY
        );
        assert_eq!(descriptor_name(&descriptors[1]), "sample-folder\\nested");
        assert_eq!(
            descriptor_attributes(&descriptors[1]),
            FILE_ATTRIBUTE_DIRECTORY
        );
        assert_eq!(
            descriptor_name(&descriptors[2]),
            "sample-folder\\nested\\sample.txt"
        );
        assert_eq!(
            descriptor_attributes(&descriptors[2]),
            FILE_ATTRIBUTE_NORMAL
        );
        assert_eq!(
            descriptor_file_size(&descriptors[2]),
            b"hello from IDataObject".len() as u32
        );

        // CFSTR_FILECONTENTS is enumerated once, then the target supplies the
        // selected descriptor index directly to GetData. The first two
        // descriptors are folders, so the file stream is at index two.
        let mut contents_medium = unsafe { clipboard_object.GetData(&contents_format) }.unwrap();
        let stream =
            unsafe { contents_medium.u.pstm.as_ref() }.expect("FileContents returns an IStream");
        let mut data = [0u8; 22];
        let mut read = 0;
        let result =
            unsafe { stream.Read(data.as_mut_ptr().cast(), data.len() as u32, Some(&mut read)) };
        assert_eq!(result, S_OK);
        assert_eq!(read as usize, data.len());
        assert_eq!(&data, b"hello from IDataObject");
        unsafe { ReleaseStgMedium(&mut contents_medium) };

        unsafe { OleSetClipboard(None::<&IDataObject>) }.unwrap();
        drop(clipboard_object);
        drop(object);
        drop(context);
        server.join().unwrap();
    }
}
