use std::sync::{Arc, atomic::AtomicBool};

use crate::{RickifyApp, app::SeedColor};

pub const GIF_FRAMERATE: u32 = 8;
pub const GIF_RESOLUTION: u32 = 400;
pub const GIF_MAX_FRAMES: u32 = 140;
pub const GIF_MIN_FRAMES: u32 = 100;
pub const GIF_SPEED: f32 = 1.5;

#[derive(Clone, Debug)]
pub enum GifStatus {
    None,
    Recording,
    Complete,
    Error(String),
}

impl GifStatus {
    fn is_recording(&self) -> bool {
        matches!(self, GifStatus::Recording)
    }

    fn not_recording(&self) -> bool {
        matches!(self, GifStatus::None)
    }
}

struct InFlight {
    buffer: wgpu::Buffer,
    ready: Arc<AtomicBool>,
}

pub struct GifRecorder {
    pub id: u32,
    pub status: GifStatus,
    pub frame_count: u32,
    inflight: Option<InFlight>,
    should_stop: bool,
}

mod web_export {
    use wasm_bindgen::prelude::*;

    #[wasm_bindgen]
    extern "C" {
        #[wasm_bindgen(js_name = morphExportStart)]
        pub fn start(width: u32, height: u32, fps: f32);

        #[wasm_bindgen(js_name = morphExportPushFrame)]
        pub fn push_frame(rgba: &[u8]);

        #[wasm_bindgen(js_name = morphExportFinish)]
        pub fn finish(name: &str);

        #[wasm_bindgen(js_name = morphExportCancel)]
        pub fn cancel();
    }
}

impl GifRecorder {
    pub fn new() -> Self {
        Self {
            id: 0,
            status: GifStatus::None,
            frame_count: 0,
            inflight: None,
            should_stop: false,
        }
    }

    pub fn is_recording(&self) -> bool {
        self.status.is_recording()
    }

    pub fn not_recording(&self) -> bool {
        self.status.not_recording()
    }

    fn poll_inflight(&mut self) -> Option<Vec<u8>> {
        if let Some(inflight) = &self.inflight {
            if inflight.ready.load(std::sync::atomic::Ordering::Acquire) {
                let slice = inflight.buffer.slice(..);
                let mapped = slice.get_mapped_range();
                let width = GIF_RESOLUTION;
                let height = GIF_RESOLUTION;
                let bpp = 4u32;
                let unpadded_bytes_per_row = width * bpp;
                let align = wgpu::COPY_BYTES_PER_ROW_ALIGNMENT;
                let padded_bytes_per_row = unpadded_bytes_per_row.div_ceil(align) * align;

                let mut rgba = Vec::with_capacity((width * height * 4) as usize);
                for y in 0..height as usize {
                    let start = y * padded_bytes_per_row as usize;
                    let end = start + unpadded_bytes_per_row as usize;
                    rgba.extend_from_slice(&mapped[start..end]);
                }
                drop(mapped);
                inflight.buffer.unmap();
                self.inflight = None;
                Some(rgba)
            } else {
                None
            }
        } else {
            None
        }
    }

    pub fn try_write_frame(&mut self) -> Result<bool, Box<dyn std::error::Error>> {
        if let Some(rgba) = self.poll_inflight() {
            web_export::push_frame(&rgba);
            Ok(true)
        } else {
            Ok(false)
        }
    }

    pub fn init_encoder(
        &mut self,
        _active_colors: &[SeedColor],
    ) -> Result<(), Box<dyn std::error::Error>> {
        web_export::start(
            GIF_RESOLUTION,
            GIF_RESOLUTION,
            GIF_FRAMERATE as f32 * GIF_SPEED,
        );
        self.frame_count = 0;
        self.should_stop = false;
        self.status = GifStatus::Recording;
        Ok(())
    }

    pub fn finish(&mut self, name: String) -> bool {
        web_export::finish(&name);
        self.status = GifStatus::Complete;
        true
    }

    pub fn no_inflight(&self) -> bool {
        self.inflight.is_none()
    }

    pub fn stop(&mut self) {
        if matches!(self.status, GifStatus::Recording) {
            web_export::cancel();
        }
        self.status = GifStatus::None;
        self.frame_count = 0;
        self.should_stop = false;
        self.inflight = None;
        self.id += 1;
    }

    pub fn should_stop(&self) -> bool {
        if self.frame_count < GIF_MIN_FRAMES {
            false
        } else if self.frame_count >= GIF_MAX_FRAMES {
            true
        } else {
            self.should_stop
        }
    }

    pub(crate) fn get_name(&self, name: String, reverse: bool) -> String {
        if reverse {
            format!("unrickify_{}", name)
        } else {
            format!("rickify_{}", name)
        }
    }
}

impl RickifyApp {
    pub fn get_color_image_data(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
    ) -> Result<(), Box<dyn std::error::Error>> {
        let width = self.size.0;
        let height = self.size.1;
        let bpp = 4u32;
        let unpadded_bytes_per_row = width * bpp;
        let align = wgpu::COPY_BYTES_PER_ROW_ALIGNMENT;
        let padded_bytes_per_row = unpadded_bytes_per_row.div_ceil(align) * align;
        let buffer_size = padded_bytes_per_row as u64 * height as u64;

        let readback = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("color readback"),
            size: buffer_size,
            usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });

        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("copy color_tex -> buffer"),
        });

        encoder.copy_texture_to_buffer(
            wgpu::TexelCopyTextureInfo {
                texture: &self.color_tex,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            wgpu::TexelCopyBufferInfo {
                buffer: &readback,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(padded_bytes_per_row),
                    rows_per_image: Some(height),
                },
            },
            wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
        );

        queue.submit(Some(encoder.finish()));

        let ready = Arc::new(AtomicBool::new(false));
        let slice = readback.slice(..);
        let ready_in_cb = Arc::clone(&ready);

        slice.map_async(wgpu::MapMode::Read, move |res| {
            if res.is_ok() {
                ready_in_cb.store(true, std::sync::atomic::Ordering::Release);
            }
        });

        self.gif_recorder.inflight = Some(InFlight {
            buffer: readback,
            ready,
        });

        Ok(())
    }
}
