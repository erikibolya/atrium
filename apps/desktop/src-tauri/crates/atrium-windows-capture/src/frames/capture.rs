use super::{
    latest::{Latest, POOL_SIZE},
    pixels,
};
use crate::Error;
use std::sync::{Arc, OnceLock};
use std::task::Poll;
use std::time::Instant;
use windows::{
    core::{IInspectable, Interface},
    Foundation::TypedEventHandler,
    Graphics::{
        Capture::{
            Direct3D11CaptureFrame, Direct3D11CaptureFramePool, GraphicsCaptureItem,
            GraphicsCaptureSession,
        },
        DirectX::{Direct3D11::IDirect3DDevice, DirectXPixelFormat},
        SizeInt32,
    },
    Win32::{
        Graphics::{
            Direct3D::D3D_DRIVER_TYPE_HARDWARE,
            Direct3D11::*,
            Dxgi::{
                Common::{DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_SAMPLE_DESC},
                IDXGIDevice, DXGI_ERROR_WAS_STILL_DRAWING,
            },
        },
        System::WinRT::Direct3D11::{
            CreateDirect3D11DeviceFromDXGIDevice, IDirect3DDxgiInterfaceAccess,
        },
    },
};

// Install each guard immediately, including during partially failed startup.
struct Close<T>(T, fn(&T) -> windows::core::Result<()>);

impl<T> Drop for Close<T> {
    fn drop(&mut self) {
        let _ = (self.1)(&self.0);
    }
}

struct Source {
    item: GraphicsCaptureItem,
    token: i64,
    ended: Arc<OnceLock<Instant>>,
}

impl Source {
    fn watch(item: GraphicsCaptureItem) -> Result<Self, Error> {
        let ended = Arc::new(OnceLock::new());
        let signal = ended.clone();
        let handler = TypedEventHandler::<GraphicsCaptureItem, IInspectable>::new(move |_, _| {
            signal.get_or_init(Instant::now);
            Ok(())
        });
        let token = item.Closed(&handler).map_err(|_| Error::Failed)?;
        Ok(Self { item, token, ended })
    }

    fn size(&self) -> Result<SizeInt32, Error> {
        if self.ended.get().is_some() {
            return Err(Error::SourceLost);
        }
        self.item.Size().map_err(|_| Error::Failed)
    }

    fn check_size(&self, actual: SizeInt32, expected: SizeInt32) -> Result<(), Error> {
        if actual != expected {
            self.ended.get_or_init(Instant::now);
        }
        if self.ended.get().is_some() {
            return Err(Error::SourceLost);
        }
        Ok(())
    }
}

impl Drop for Source {
    fn drop(&mut self) {
        let _ = self.item.RemoveClosed(self.token);
    }
}

pub struct Frames {
    // Drop in declaration order: stop production before closing pool and device.
    _session: Close<GraphicsCaptureSession>,
    latest: Latest<Close<Direct3D11CaptureFrame>>,
    pool: Close<Direct3D11CaptureFramePool>,
    source: Source,
    gpu: Readback,
    _device: Close<IDirect3DDevice>,
    size: SizeInt32,
    pending: bool,
}

impl Frames {
    pub fn supported() -> bool {
        if !GraphicsCaptureSession::IsSupported().unwrap_or(false) {
            return false;
        }
        // Verify hardware, BGRA readback and the free-threaded API without
        // choosing a source or starting a capture session.
        let Ok((_gpu, device)) = Readback::new((16, 16)) else {
            return false;
        };
        Direct3D11CaptureFramePool::CreateFreeThreaded(
            &device.0,
            DirectXPixelFormat::B8G8R8A8UIntNormalized,
            POOL_SIZE,
            SizeInt32 {
                Width: 16,
                Height: 16,
            },
        )
        .and_then(|pool| pool.Close())
        .is_ok()
    }

    pub fn start(
        item: GraphicsCaptureItem,
        expected: (u32, u32),
        authorize: impl FnOnce() -> Result<(), Error>,
    ) -> Result<Self, Error> {
        if !GraphicsCaptureSession::IsSupported().unwrap_or(false) {
            return Err(Error::Unavailable);
        }
        let source = Source::watch(item)?;
        let size = source.size()?;
        let dimensions = pixels::size(size.Width, size.Height)?;
        if dimensions != expected {
            return Err(Error::SourceLost);
        }
        let (gpu, device) = Readback::new(dimensions).map_err(|_| Error::Unavailable)?;
        let pool = Direct3D11CaptureFramePool::CreateFreeThreaded(
            &device.0,
            DirectXPixelFormat::B8G8R8A8UIntNormalized,
            POOL_SIZE,
            size,
        )
        .map_err(|_| Error::Unavailable)?;
        let pool = Close(pool, Direct3D11CaptureFramePool::Close);
        let session = pool
            .0
            .CreateCaptureSession(&source.item)
            .map_err(|_| Error::Failed)?;
        let session = Close(session, GraphicsCaptureSession::Close);
        source.check_size(source.size()?, size)?;
        authorize()?;
        session.0.StartCapture().map_err(|_| Error::Failed)?;
        let frames = Self {
            _session: session,
            latest: Latest::new(),
            pool,
            source,
            gpu,
            _device: device,
            size,
            pending: false,
        };
        frames.check_source()?;
        Ok(frames)
    }

    pub fn ended_at(&self) -> Option<Instant> {
        self.source.ended.get().copied()
    }

    fn check_source(&self) -> Result<(), Error> {
        self.source.check_size(self.source.size()?, self.size)
    }

    pub fn refresh(&mut self) -> Result<(), Error> {
        self.check_source()?;
        self.latest.refresh(|| {
            let frame = match self.pool.0.TryGetNextFrame() {
                Ok(frame) => Close(frame, Direct3D11CaptureFrame::Close),
                // windows-core projects S_OK + null as Error::empty().
                Err(e) if e.code().is_ok() => return Ok(None),
                Err(_) => return Err(Error::Failed),
            };
            self.source
                .check_size(frame.0.ContentSize().map_err(|_| Error::Failed)?, self.size)?;
            let time = frame.0.SystemRelativeTime().map_err(|_| Error::Failed)?;
            Ok(Some((time.Duration, frame)))
        })
    }

    pub fn try_frame(&mut self) -> Result<Poll<Option<Vec<u8>>>, Error> {
        if self.pending {
            self.check_source()?;
        } else {
            self.refresh()?;
            let Some(frame) = self.latest.take() else {
                return Ok(Poll::Ready(None));
            };
            self.gpu.submit(&frame.0)?;
            self.pending = true;
        }
        let Some(bytes) = self.gpu.read()? else {
            return Ok(Poll::Pending);
        };
        self.pending = false;
        Ok(Poll::Ready(Some(bytes)))
    }
}

struct Readback {
    dimensions: (u32, u32),
    context: ID3D11DeviceContext,
    staging: ID3D11Texture2D,
}

impl Readback {
    fn new((width, height): (u32, u32)) -> windows::core::Result<(Self, Close<IDirect3DDevice>)> {
        let (mut device, mut context) = (None, None);
        // SAFETY: default hardware adapter, no software module; both output
        // slots live through the call and take ownership of returned references.
        unsafe {
            D3D11CreateDevice(
                None,
                D3D_DRIVER_TYPE_HARDWARE,
                Default::default(),
                D3D11_CREATE_DEVICE_BGRA_SUPPORT,
                None,
                D3D11_SDK_VERSION,
                Some(&mut device),
                None,
                Some(&mut context),
            )?;
        }
        let device = device.ok_or_else(windows::core::Error::empty)?;
        let context = context.ok_or_else(windows::core::Error::empty)?;
        let desc = D3D11_TEXTURE2D_DESC {
            Width: width,
            Height: height,
            MipLevels: 1,
            ArraySize: 1,
            Format: DXGI_FORMAT_B8G8R8A8_UNORM,
            SampleDesc: DXGI_SAMPLE_DESC {
                Count: 1,
                Quality: 0,
            },
            Usage: D3D11_USAGE_STAGING,
            CPUAccessFlags: D3D11_CPU_ACCESS_READ.0 as u32,
            ..Default::default()
        };
        let mut staging = None;
        // SAFETY: valid single-subresource staging descriptor and output;
        // no initial data is read. Map is gated by a full texture copy.
        unsafe { device.CreateTexture2D(&desc, None, Some(&mut staging))? };
        let staging = staging.ok_or_else(windows::core::Error::empty)?;
        let dxgi: IDXGIDevice = device.cast()?;
        // SAFETY: live DXGI interface of the same device as the staging texture.
        let wrapped: IDirect3DDevice =
            unsafe { CreateDirect3D11DeviceFromDXGIDevice(&dxgi)? }.cast()?;
        Ok((
            Self {
                dimensions: (width, height),
                context,
                staging,
            },
            Close(wrapped, IDirect3DDevice::Close),
        ))
    }

    fn submit(&self, frame: &Direct3D11CaptureFrame) -> Result<(), Error> {
        let surface = frame.Surface().map_err(|_| Error::Failed)?;
        let access: IDirect3DDxgiInterfaceAccess = surface.cast().map_err(|_| Error::Failed)?;
        // SAFETY: frame and surface remain checked out until submission ends;
        // GetInterface queries the IID of the typed, owned COM reference.
        let texture: ID3D11Texture2D =
            unsafe { access.GetInterface() }.map_err(|_| Error::Failed)?;
        let mut desc = D3D11_TEXTURE2D_DESC::default();
        // SAFETY: live texture, writable descriptor.
        unsafe { texture.GetDesc(&mut desc) };
        if (desc.Width, desc.Height) != self.dimensions
            || desc.Format != DXGI_FORMAT_B8G8R8A8_UNORM
            || desc.ArraySize != 1
            || desc.MipLevels != 1
            || desc.SampleDesc.Count != 1
            || desc.SampleDesc.Quality != 0
        {
            return Err(Error::Failed);
        }
        // SAFETY: pool was created on this device. Both textures are unmapped,
        // distinct and match in format, dimensions, samples and subresources.
        unsafe {
            self.context.CopyResource(&self.staging, &texture);
            self.context.Flush();
        }
        Ok(())
    }

    fn read(&self) -> Result<Option<Vec<u8>>, Error> {
        let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
        // SAFETY: staging is CPU-readable, unmapped, and has subresource 0.
        // The worker exclusively owns the context and the output is writable.
        let result = unsafe {
            self.context.Map(
                &self.staging,
                0,
                D3D11_MAP_READ,
                D3D11_MAP_FLAG_DO_NOT_WAIT.0 as u32,
                Some(&mut mapped),
            )
        };
        if let Err(e) = result {
            return super::map_failure(e.code() == DXGI_ERROR_WAS_STILL_DRAWING);
        }
        let _guard = Unmap(self);
        // SAFETY: Map succeeded after a full, same-size BGRA8 copy with
        // matching ContentSize. D3D guarantees RowPitch-spaced top-down rows
        // until Unmap; compact bounds the span and excludes all padding.
        unsafe {
            pixels::compact(
                mapped.pData.cast(),
                mapped.RowPitch as usize,
                self.dimensions,
            )
        }
        .map(Some)
    }
}

struct Unmap<'a>(&'a Readback);

impl Drop for Unmap<'_> {
    fn drop(&mut self) {
        // SAFETY: created exactly once per successful Map, on its context
        // and subresource, after which no borrowed pixel data escapes.
        unsafe { self.0.context.Unmap(&self.0.staging, 0) }
    }
}
