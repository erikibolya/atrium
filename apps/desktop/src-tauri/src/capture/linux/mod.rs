//! Linux uses the desktop's source picker, including on Wayland. A portal
//! screen/window is a choice of source type, never a cached desktop surface.

mod input;
mod portal;
mod video;

use ashpd::desktop::screencast::SourceType;
use gst::prelude::*;

use super::error::{CaptureCommandError, CaptureResult};
use super::geometry::RectF;
use super::media::{
    validate_snapshot_request, video_capabilities_unavailable, CaptureBackend, CaptureCapabilities,
    CaptureSourceInfo, CapturedImage, CapturedThumbnail, SnapshotRequest, SystemCaptureBackend,
    ThumbnailRequest,
};
use super::{image, plan};
use input::{Frame, Input};
pub(super) use video::Recorder;

const BACKEND: &str = "xdg-desktop-portal";

fn unavailable() -> CaptureCommandError {
    CaptureCommandError::new(
        "capture_backend_unavailable",
        "Screen sharing is unavailable.",
    )
}

fn failed() -> CaptureCommandError {
    CaptureCommandError::new("capture_failed", "The screen share could not be read.")
}

fn invalid_source() -> CaptureCommandError {
    CaptureCommandError::new("invalid_source", "The selected source is not available.")
}

fn plugins(names: &[&str]) -> bool {
    gst::init().is_ok()
        && names
            .iter()
            .all(|name| gst::ElementFactory::find(name).is_some())
}

fn sources() -> SourceType {
    if plugins(&["pipewiresrc", "videoconvert", "appsink"]) {
        portal::available()
    } else {
        SourceType::empty()
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Source {
    Screen,
    Window,
}

impl Source {
    fn parse(id: &str) -> CaptureResult<Self> {
        match id {
            "portal:screen" => Ok(Self::Screen),
            "portal:window" => Ok(Self::Window),
            _ => Err(invalid_source()),
        }
    }

    fn kind(self) -> SourceType {
        match self {
            Self::Screen => SourceType::MONITOR,
            Self::Window => SourceType::WINDOW,
        }
    }

    fn info(self, width: u32, height: u32) -> CaptureSourceInfo {
        let (kind, title) = match self {
            Self::Screen => ("screen", "Shared screen"),
            Self::Window => ("window", "Shared window"),
        };
        CaptureSourceInfo {
            id: format!("portal:{kind}"),
            kind: kind.to_owned(),
            title: title.to_owned(),
            bounds: RectF::new(0.0, 0.0, width.into(), height.into()),
            scale_factor: 1.0,
            primary: false,
            preview_data_url: None,
        }
    }
}

impl CaptureBackend for SystemCaptureBackend {
    fn backend_name(&self) -> &str {
        BACKEND
    }

    fn platform(&self) -> &str {
        "linux"
    }

    fn capabilities(&self) -> CaptureCapabilities {
        let available = sources();
        let regions = available.contains(SourceType::MONITOR);
        let windows = available.contains(SourceType::WINDOW);
        CaptureCapabilities {
            screenshots: regions || windows,
            regions,
            windows,
            video: video_capabilities_unavailable(),
            backend: BACKEND.into(),
            platform: self.platform().into(),
            unavailable_reason: (!(regions || windows)).then(|| unavailable().code),
        }
    }

    fn list_sources(&self) -> CaptureResult<Vec<CaptureSourceInfo>> {
        let available = sources();
        let choices: Vec<_> = [Source::Screen, Source::Window]
            .into_iter()
            .filter(|s| available.contains(s.kind()))
            // Until consent there is only a normalized unit rectangle.
            .map(|s| s.info(1, 1))
            .collect();
        if choices.is_empty() {
            Err(unavailable())
        } else {
            Ok(choices)
        }
    }

    fn capture_thumbnail(&self, _: &ThumbnailRequest) -> CaptureResult<CapturedThumbnail> {
        Err(CaptureCommandError::new(
            "capture_consent_required",
            "Use the system picker to share a source.",
        ))
    }

    fn capture_snapshot(&self, request: &SnapshotRequest) -> CaptureResult<CapturedImage> {
        validate_snapshot_request(request)?;
        let source = Source::parse(request.source_id.as_deref().unwrap_or_default())?;
        if (request.mode == "window") != (source == Source::Window)
            || (request.mode == "screen" && request.region.is_some())
        {
            return Err(invalid_source());
        }
        // Release PipeWire and the grant before compressing the frozen frame.
        let frame = Input::open(source, false)?.first()?;
        snapshot(source, request, frame)
    }
}

fn snapshot(
    source: Source,
    request: &SnapshotRequest,
    frame: Frame,
) -> CaptureResult<CapturedImage> {
    let plan = plan::build_plan(request, &[source.info(frame.width, frame.height)])?;
    let pixels = if let Some(rect) = plan
        .crop
        .or((request.mode == "region").then_some(plan.target))
    {
        image::crop_bgra(
            frame.width,
            frame.height,
            &frame.pixels,
            rect.x as u32,
            rect.y as u32,
            rect.width,
            rect.height,
        )?
    } else {
        frame.pixels
    };
    Ok(CapturedImage {
        mime: "image/png".into(),
        bytes: image::encode_png_bgra(plan.width, plan.height, &pixels)?,
        width: plan.width,
        height: plan.height,
        logical_width: plan.logical_width,
        logical_height: plan.logical_height,
        scale_factor: plan.scale_factor,
        mode: plan.mode,
        source_id: Some(plan.source.id),
        source_name: plan.source.title,
    })
}

/// Always stop streaming before releasing a portal or a file descriptor.
struct Pipeline(gst::Pipeline);

impl Pipeline {
    fn play(elements: &[&gst::Element]) -> CaptureResult<Self> {
        let pipeline = Self(gst::Pipeline::new());
        pipeline
            .0
            .add_many(elements.iter().copied())
            .map_err(|_| failed())?;
        gst::Element::link_many(elements.iter().copied()).map_err(|_| failed())?;
        pipeline
            .0
            .set_state(gst::State::Playing)
            .map_err(|_| failed())?;
        Ok(pipeline)
    }

    fn error(&self) -> bool {
        self.0
            .bus()
            .is_none_or(|bus| bus.pop_filtered(&[gst::MessageType::Error]).is_some())
    }
}

impl Drop for Pipeline {
    fn drop(&mut self) {
        let _ = self.0.set_state(gst::State::Null);
    }
}

#[cfg(test)]
mod tests;
