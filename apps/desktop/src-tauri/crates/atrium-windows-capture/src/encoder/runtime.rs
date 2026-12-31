//! Only COM vtables and constants come from the MF projection. Calling its
//! free functions would add load-time imports to the desktop executable.
use std::ffi::c_void;
use windows::{
    core::{s, w, Interface, Result, HRESULT, PCWSTR},
    Win32::{
        Foundation::{FreeLibrary, E_FAIL, HMODULE},
        Media::MediaFoundation::{
            IMFAttributes, IMFByteStream, IMFMediaBuffer, IMFMediaType, IMFSample, IMFSinkWriter,
            IMFSinkWriterCallback, MFTranscodeContainerType_MPEG4, MFSTARTUP_NOSOCKET,
            MF_LOW_LATENCY, MF_SINK_WRITER_ASYNC_CALLBACK, MF_TRANSCODE_CONTAINERTYPE, MF_VERSION,
        },
        System::{
            Com::IStream,
            LibraryLoader::{GetProcAddress, LoadLibraryExW, LOAD_LIBRARY_SEARCH_SYSTEM32},
        },
    },
};

struct Module(HMODULE);

impl Drop for Module {
    fn drop(&mut self) {
        // SAFETY: each Module owns exactly one successful LoadLibraryExW.
        unsafe {
            let _ = FreeLibrary(self.0);
        }
    }
}

type Raw = *mut c_void;
type Out = *mut Raw;
type Startup = unsafe extern "system" fn(u32, u32) -> HRESULT;
type Shutdown = unsafe extern "system" fn() -> HRESULT;
type Create = unsafe extern "system" fn(Out) -> HRESULT;
type Attributes = unsafe extern "system" fn(Out, u32) -> HRESULT;
type Buffer = unsafe extern "system" fn(u32, Out) -> HRESULT;
type Stream = unsafe extern "system" fn(Raw, Out) -> HRESULT;
type Writer = unsafe extern "system" fn(PCWSTR, Raw, Raw, Out) -> HRESULT;

pub(super) struct Runtime {
    shutdown: Shutdown,
    media_type: Create,
    sample: Create,
    attributes: Attributes,
    buffer: Buffer,
    stream: Stream,
    writer: Writer,
    _readwrite: Module,
    _platform: Module,
}

impl Runtime {
    pub(super) fn start() -> Result<Self> {
        // SAFETY: fixed system DLLs and literal exports, with signatures from
        // the Win32 MF bindings. No function pointer escapes the module owners.
        unsafe {
            let load = |name| LoadLibraryExW(name, None, LOAD_LIBRARY_SEARCH_SYSTEM32).map(Module);
            let platform = mf!("Load mfplat.dll", load(w!("mfplat.dll")))?;
            let readwrite = mf!("Load mfreadwrite.dll", load(w!("mfreadwrite.dll")))?;
            macro_rules! resolve {
                ($dll:ident, $name:literal, $signature:ty) => {{
                    let proc = mf!($name, GetProcAddress($dll.0, s!($name)).ok_or(E_FAIL))?;
                    std::mem::transmute::<unsafe extern "system" fn() -> isize, $signature>(proc)
                }};
            }
            let startup = resolve!(platform, "MFStartup", Startup);
            let shutdown = resolve!(platform, "MFShutdown", Shutdown);
            let media_type = resolve!(platform, "MFCreateMediaType", Create);
            let sample = resolve!(platform, "MFCreateSample", Create);
            let attributes = resolve!(platform, "MFCreateAttributes", Attributes);
            let buffer = resolve!(platform, "MFCreateMemoryBuffer", Buffer);
            let stream = resolve!(platform, "MFCreateMFByteStreamOnStream", Stream);
            let writer = resolve!(readwrite, "MFCreateSinkWriterFromURL", Writer);
            // No fallible work between successful startup and installing Drop.
            startup(MF_VERSION, MFSTARTUP_NOSOCKET).ok()?;
            Ok(Self {
                shutdown,
                media_type,
                sample,
                attributes,
                buffer,
                stream,
                writer,
                _readwrite: readwrite,
                _platform: platform,
            })
        }
    }

    pub(super) fn media_type(&self) -> Result<IMFMediaType> {
        // SAFETY: MFCreateMediaType returns an owned IMFMediaType.
        unsafe { create(|out| (self.media_type)(out)) }
    }

    pub(super) fn sample(&self) -> Result<IMFSample> {
        // SAFETY: MFCreateSample returns an owned IMFSample.
        unsafe { create(|out| (self.sample)(out)) }
    }

    pub(super) fn buffer(&self, len: u32) -> Result<IMFMediaBuffer> {
        // SAFETY: MFCreateMemoryBuffer returns an owned IMFMediaBuffer.
        unsafe { create(|out| (self.buffer)(len, out)) }
    }

    pub(super) fn writer(
        &self,
        stream: &IStream,
        callback: &IMFSinkWriterCallback,
    ) -> Result<IMFSinkWriter> {
        // SAFETY: each out type matches the export; borrowed COM arguments
        // remain alive through each call. The sink retains its own references.
        unsafe {
            let bytes: IMFByteStream = mf!(
                "MFCreateMFByteStreamOnStream",
                create(|out| (self.stream)(stream.as_raw(), out))
            )?;
            let attrs: IMFAttributes = create(|out| (self.attributes)(out, 3))?;
            attrs.SetGUID(&MF_TRANSCODE_CONTAINERTYPE, &MFTranscodeContainerType_MPEG4)?;
            attrs.SetUnknown(&MF_SINK_WRITER_ASYNC_CALLBACK, callback)?;
            // Request minimal encoder lookahead even for very short recordings.
            mf!("MF_LOW_LATENCY", attrs.SetUINT32(&MF_LOW_LATENCY, 1))?;
            mf!(
                "MFCreateSinkWriterFromURL",
                create(|out| (self.writer)(PCWSTR::null(), bytes.as_raw(), attrs.as_raw(), out))
            )
        }
    }
}

impl Drop for Runtime {
    fn drop(&mut self) {
        // SAFETY: balanced startup on the caller's MTA thread. Both modules
        // are still loaded, and the encoder has released all MF interfaces.
        unsafe {
            let _ = (self.shutdown)();
        }
    }
}

/// Caller must supply a COM factory transferring one reference to T on success.
unsafe fn create<T: Interface>(factory: impl FnOnce(Out) -> HRESULT) -> Result<T> {
    let mut raw = std::ptr::null_mut();
    factory(&mut raw).ok()?;
    if raw.is_null() {
        return Err(E_FAIL.into());
    }
    // SAFETY: the factory contract above guarantees an owned, typed reference.
    Ok(unsafe { T::from_raw(raw) })
}
