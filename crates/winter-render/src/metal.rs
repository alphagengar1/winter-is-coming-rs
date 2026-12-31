//! The Metal side: one [`Gpu`] for the whole app, one [`DisplayRenderer`] per display.
//!
//! Per frame and display: three draw calls (flakes behind piles, piles, everything else), one
//! instance buffer write, pile rows only where a pile changed. The pile draw fills its shape as
//! smooth snow or, for the other seasons, with single pieces lying on it (a [`PileLook`]). Up to three frames in flight; if the
//! GPU falls behind, a frame is skipped instead of blocking the main thread. Nothing allocates per
//! frame once the buffers have grown to the scene's size.
//!
//! A frame can also be drawn off screen into an [`Image`] ([`Frame::finish_image`]): the same three
//! draw calls into a texture that is read back, for the snapshot tool.

use std::ptr::NonNull;
use std::time::Instant;

use objc2::rc::{autoreleasepool, Retained};
use objc2::runtime::ProtocolObject;
use objc2_app_kit::NSView;
use objc2_core_foundation::CGSize;
use objc2_foundation::NSString;
use objc2_metal::{
    MTLBlendFactor, MTLBlitCommandEncoder, MTLBuffer, MTLClearColor, MTLCommandBuffer, MTLCommandBufferStatus,
    MTLCommandEncoder, MTLCommandQueue, MTLCreateSystemDefaultDevice, MTLDevice, MTLDrawable, MTLLibrary,
    MTLLoadAction, MTLOrigin, MTLPixelFormat, MTLPrimitiveType, MTLRegion, MTLRenderCommandEncoder,
    MTLRenderPassDescriptor, MTLRenderPipelineDescriptor, MTLRenderPipelineState, MTLResource, MTLResourceOptions,
    MTLSamplerDescriptor, MTLSamplerMinMagFilter, MTLSamplerState, MTLSize, MTLStorageMode, MTLStoreAction,
    MTLTexture, MTLTextureDescriptor, MTLTextureUsage,
};
use objc2_quartz_core::{CAMetalDrawable, CAMetalLayer};

use winter_core::{Flake, Grain, Rect, SurfaceManager};

use crate::atlas::{Atlas, SlotRect};
use crate::batch::SpriteBatch;
use crate::looks::{PileLook, PileUniforms, SeasonLook};
use crate::particles::{push_flakes, push_loose, push_pieces, push_powder, SnowTint};
use crate::piles::{PileInstance, PileSet, SLOTS};
use crate::sprite::{layer, Sprite, SpriteSink};
use crate::textures::register_builtin;

type Device = ProtocolObject<dyn MTLDevice>;
type Buffer = ProtocolObject<dyn MTLBuffer>;
type Texture = ProtocolObject<dyn MTLTexture>;
type CommandBuffer = ProtocolObject<dyn MTLCommandBuffer>;

const SHADERS: &str = include_str!("shaders.metal");
/// Atlas side to start with; the snow art fits in 256 px. Grows by doubling as festive art arrives.
const ATLAS_START: u32 = 256;
const ATLAS_MAX: u32 = 2048;

/// Uniforms shared by every shader. Matches `ViewU` in shaders.metal.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
struct ViewUniforms {
    origin: [f32; 2],
    size: [f32; 2],
    atlas: [f32; 2],
    shade: f32,
    halo: f32,
}

const _: () = assert!(std::mem::size_of::<ViewUniforms>() == 32);

/// Shared GPU state: device, queue, pipelines, the sprite atlas. One per app.
pub struct Gpu {
    device: Retained<Device>,
    queue: Retained<ProtocolObject<dyn MTLCommandQueue>>,
    sprite_pso: Retained<ProtocolObject<dyn MTLRenderPipelineState>>,
    pile_pso: Retained<ProtocolObject<dyn MTLRenderPipelineState>>,
    sampler: Retained<ProtocolObject<dyn MTLSamplerState>>,
    atlas: Atlas,
    atlas_tex: Option<Retained<Texture>>,
    atlas_tex_side: u32,
    slot_buf: Option<Retained<Buffer>>,
    slot_cap: usize,
    slots_written: usize,
}

fn pipeline(
    device: &Device,
    lib: &ProtocolObject<dyn MTLLibrary>,
    vs: &str,
    fs: &str,
) -> Result<Retained<ProtocolObject<dyn MTLRenderPipelineState>>, String> {
    let v = lib.newFunctionWithName(&NSString::from_str(vs)).ok_or(format!("missing {vs}"))?;
    let f = lib.newFunctionWithName(&NSString::from_str(fs)).ok_or(format!("missing {fs}"))?;
    let desc = MTLRenderPipelineDescriptor::new();
    desc.setVertexFunction(Some(&v));
    desc.setFragmentFunction(Some(&f));
    let att = unsafe { desc.colorAttachments().objectAtIndexedSubscript(0) };
    att.setPixelFormat(MTLPixelFormat::BGRA8Unorm);
    // Everything is premultiplied: source over, and additive when the source alpha is 0
    att.setBlendingEnabled(true);
    att.setSourceRGBBlendFactor(MTLBlendFactor::One);
    att.setSourceAlphaBlendFactor(MTLBlendFactor::One);
    att.setDestinationRGBBlendFactor(MTLBlendFactor::OneMinusSourceAlpha);
    att.setDestinationAlphaBlendFactor(MTLBlendFactor::OneMinusSourceAlpha);
    device.newRenderPipelineStateWithDescriptor_error(&desc).map_err(|e| e.localizedDescription().to_string())
}

impl Gpu {
    /// Create the device, queue, pipelines and the built-in snow textures.
    pub fn new() -> Result<Self, String> {
        let device = MTLCreateSystemDefaultDevice().ok_or("no Metal device")?;
        let queue = device.newCommandQueue().ok_or("no command queue")?;
        let lib = device
            .newLibraryWithSource_options_error(&NSString::from_str(SHADERS), None)
            .map_err(|e| format!("shader compile: {}", e.localizedDescription()))?;
        let sprite_pso = pipeline(&device, &lib, "sprite_vs", "sprite_fs")?;
        let pile_pso = pipeline(&device, &lib, "pile_vs", "pile_fs")?;
        let sd = MTLSamplerDescriptor::new();
        sd.setMinFilter(MTLSamplerMinMagFilter::Linear);
        sd.setMagFilter(MTLSamplerMinMagFilter::Linear);
        let sampler = device.newSamplerStateWithDescriptor(&sd).ok_or("no sampler")?;
        let mut atlas = Atlas::new(ATLAS_START, ATLAS_MAX);
        register_builtin(&mut atlas);
        Ok(Self {
            device,
            queue,
            sprite_pso,
            pile_pso,
            sampler,
            atlas,
            atlas_tex: None,
            atlas_tex_side: 0,
            slot_buf: None,
            slot_cap: 0,
            slots_written: 0,
        })
    }

    pub fn device(&self) -> &Device {
        &self.device
    }

    /// Register art in the shared atlas (see [`SpriteSink::atlas_slot`]). Usable outside a frame.
    pub fn atlas_slot(&mut self, key: &str, w: u32, h: u32, rgba: &[u8]) -> u16 {
        self.atlas.insert(key, w, h, rgba)
    }

    pub fn atlas_side(&self) -> u32 {
        self.atlas.side()
    }

    /// Copy new art and slot rectangles to the GPU. Called before each frame is encoded.
    fn sync_atlas(&mut self) {
        let side = self.atlas.side();
        if self.atlas_tex_side != side {
            let desc = unsafe {
                MTLTextureDescriptor::texture2DDescriptorWithPixelFormat_width_height_mipmapped(
                    MTLPixelFormat::RGBA8Unorm,
                    side as usize,
                    side as usize,
                    false,
                )
            };
            desc.setUsage(MTLTextureUsage::ShaderRead);
            let Some(tex) = self.device.newTextureWithDescriptor(&desc) else { return };
            if let Some(old) = self.atlas_tex.take() {
                // Slots keep their pixel positions: copy the old atlas into the top-left corner.
                // Rare (a few times per run at most), so wait for it before writing new art.
                if let Some(cb) = self.queue.commandBuffer() {
                    if let Some(blit) = cb.blitCommandEncoder() {
                        let s = self.atlas_tex_side as usize;
                        unsafe {
                            blit.copyFromTexture_sourceSlice_sourceLevel_sourceOrigin_sourceSize_toTexture_destinationSlice_destinationLevel_destinationOrigin(
                                &old, 0, 0, MTLOrigin { x: 0, y: 0, z: 0 }, MTLSize { width: s, height: s, depth: 1 },
                                &tex, 0, 0, MTLOrigin { x: 0, y: 0, z: 0 },
                            );
                        }
                        blit.endEncoding();
                    }
                    cb.commit();
                    cb.waitUntilCompleted();
                }
            }
            self.atlas_tex = Some(tex);
            self.atlas_tex_side = side;
        }
        if self.atlas.has_pending() {
            let tex = self.atlas_tex.as_ref().expect("atlas texture");
            for up in self.atlas.take_uploads() {
                let r = up.rect;
                let region = MTLRegion {
                    origin: MTLOrigin { x: r.x as usize, y: r.y as usize, z: 0 },
                    size: MTLSize { width: r.w as usize, height: r.h as usize, depth: 1 },
                };
                unsafe {
                    tex.replaceRegion_mipmapLevel_withBytes_bytesPerRow(
                        region,
                        0,
                        NonNull::new(up.pixels.as_ptr() as *mut _).unwrap(),
                        r.w as usize * 4,
                    );
                }
            }
        }
        let n = self.atlas.slot_count();
        if n > self.slot_cap {
            let cap = n.next_power_of_two().max(64);
            self.slot_buf = new_buffer(&self.device, cap * std::mem::size_of::<SlotRect>());
            self.slot_cap = if self.slot_buf.is_some() { cap } else { 0 };
            self.slots_written = 0;
        }
        if let Some(buf) = &self.slot_buf {
            if self.slots_written < n {
                let dst = unsafe { buffer_slice::<SlotRect>(buf, self.slot_cap) };
                dst[self.slots_written..n].copy_from_slice(&self.atlas.slots()[self.slots_written..n]);
                self.slots_written = n;
            }
        }
    }
}

fn new_buffer(device: &Device, bytes: usize) -> Option<Retained<Buffer>> {
    device.newBufferWithLength_options(bytes.max(16), MTLResourceOptions::StorageModeShared | MTLResourceOptions::CPUCacheModeWriteCombined)
}

/// # Safety
/// `buf` must be a shared-storage buffer of at least `len` `T`s that the GPU is not reading.
#[allow(clippy::mut_from_ref)] // the memory belongs to the GPU buffer, not to the Rust reference
unsafe fn buffer_slice<T>(buf: &Buffer, len: usize) -> &mut [T] {
    debug_assert!(buf.length() >= len * std::mem::size_of::<T>());
    std::slice::from_raw_parts_mut(buf.contents().as_ptr() as *mut T, len)
}

/// Grow `buf` to hold `need` items (by powers of two); returns true if it was replaced
fn ensure<T>(device: &Device, buf: &mut Option<Retained<Buffer>>, cap: &mut usize, need: usize, min: usize) -> bool {
    if need <= *cap && buf.is_some() {
        return false;
    }
    let n = need.next_power_of_two().max(min);
    *buf = new_buffer(device, n * std::mem::size_of::<T>());
    *cap = if buf.is_some() { n } else { 0 };
    true
}

#[derive(Default)]
struct FrameRes {
    sprites: Option<Retained<Buffer>>,
    sprite_cap: usize,
    piles: Option<Retained<Buffer>>,
    pile_cap: usize,
    data: Option<Retained<Buffer>>,
    data_cap: usize,
    in_flight: Option<Retained<CommandBuffer>>,
}

impl FrameRes {
    fn busy(&self) -> bool {
        self.in_flight.as_ref().is_some_and(|cb| {
            let s = cb.status();
            s != MTLCommandBufferStatus::Completed && s != MTLCommandBufferStatus::Error
        })
    }
}

/// What one frame cost and did.
#[derive(Clone, Copy, Debug, Default)]
pub struct FrameStats {
    /// CPU time to turn the scene into GPU work, ms. Add it to the simulation time for `QualityGovernor`.
    pub cpu_ms: f64,
    /// False when nothing changed (or the GPU was behind) and no frame was submitted
    pub drawn: bool,
    pub sprites: usize,
    pub piles: usize,
}

/// One frame drawn off screen ([`Frame::finish_image`]) instead of into the display's layer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Image {
    pub width: u32,
    pub height: u32,
    /// Premultiplied RGBA8, top row first, no padding between rows
    pub rgba: Vec<u8>,
}

/// One display's transparent overlay layer and its per-frame buffers.
pub struct DisplayRenderer {
    layer: Retained<CAMetalLayer>,
    view: Rect,
    scale: f64,
    frames: [FrameRes; SLOTS],
    next: usize,
    batch: SpriteBatch,
    piles: PileSet,
    piles_this_frame: bool,
    light: bool,
    /// How the piles are filled: `None` is smooth snow, otherwise single pieces with this look
    pile_look: Option<PileLook>,
    /// Something changed that a submitted frame has not shown yet
    dirty: bool,
    /// The last submitted frame had content on it
    showing: bool,
    idle_frames: u32,
    trimmed: bool,
}

/// Frames with nothing to show before the layer gives back its drawables
const TRIM_AFTER: u32 = 120;

impl DisplayRenderer {
    /// `view` is the display rectangle in global points; `scale` its backing scale (2 on Retina).
    pub fn new(gpu: &Gpu, view: Rect, scale: f64) -> Self {
        let layer = CAMetalLayer::new();
        layer.setDevice(Some(&gpu.device));
        layer.setPixelFormat(MTLPixelFormat::BGRA8Unorm);
        layer.setFramebufferOnly(true);
        layer.setOpaque(false);
        // Three drawables: each is a full-display surface (7.6 MB for a 1710x1112 point display at
        // 1x), but with two the window server still holds the previous one at the next display-link
        // tick, so `nextDrawable` blocks the main thread for a whole frame and the rate halves.
        layer.setMaximumDrawableCount(3);
        let mut r = Self {
            layer,
            view,
            scale,
            frames: Default::default(),
            next: 0,
            batch: SpriteBatch::with_capacity(256),
            piles: PileSet::new(),
            piles_this_frame: false,
            light: false,
            pile_look: None,
            dirty: true,
            showing: false,
            idle_frames: 0,
            trimmed: false,
        };
        r.set_view(view, scale);
        r
    }

    pub fn layer(&self) -> &CAMetalLayer {
        &self.layer
    }

    /// Make `view` (the overlay window's content view) host this renderer's layer.
    pub fn attach(&self, view: &NSView) {
        view.setLayer(Some(&self.layer));
        view.setWantsLayer(true);
    }

    pub fn view(&self) -> Rect {
        self.view
    }

    /// The display moved, resized or changed scale
    pub fn set_view(&mut self, view: Rect, scale: f64) {
        self.view = view;
        self.scale = scale;
        self.layer.setContentsScale(scale);
        if !self.trimmed {
            self.layer.setDrawableSize(self.drawable_size());
        }
        self.dirty = true;
    }

    fn drawable_size(&self) -> CGSize {
        CGSize { width: (self.view.width * self.scale).round().max(1.0), height: (self.view.height * self.scale).round().max(1.0) }
    }

    /// Start a frame. Push sprites into it, then call [`Frame::finish`].
    pub fn begin<'a>(&'a mut self, gpu: &'a mut Gpu) -> Frame<'a> {
        let t0 = Instant::now();
        self.batch.clear();
        self.piles_this_frame = false;
        // If the GPU still reads this slot's buffers, the frame is built (cheap) but not submitted
        let slot = (!self.frames[self.next].busy()).then_some(self.next);
        Frame { r: self, gpu, t0, slot }
    }

    /// Give back every buffer and drawable (display hidden, app paused or snow switched off).
    /// The next frame recreates what it needs.
    pub fn release(&mut self) {
        for f in &mut self.frames {
            if let Some(cb) = f.in_flight.take() {
                cb.waitUntilCompleted();
            }
            *f = FrameRes::default();
        }
        self.batch = SpriteBatch::with_capacity(0);
        self.piles.clear();
        self.trim();
        self.showing = false;
        self.dirty = true;
    }

    /// Shrink the drawables to 1x1 and hide the layer (nothing to show)
    fn trim(&mut self) {
        if !self.trimmed {
            self.layer.setHidden(true);
            self.layer.setDrawableSize(CGSize { width: 1.0, height: 1.0 });
            self.trimmed = true;
        }
    }

    fn untrim(&mut self) {
        if self.trimmed {
            self.trimmed = false;
            self.layer.setDrawableSize(self.drawable_size());
            self.layer.setHidden(false);
        }
    }
}

/// One frame being built for one display. Implements [`SpriteSink`] for festive and play art.
pub struct Frame<'a> {
    r: &'a mut DisplayRenderer,
    gpu: &'a mut Gpu,
    t0: Instant,
    slot: Option<usize>,
}

impl SpriteSink for Frame<'_> {
    #[inline(always)]
    fn push(&mut self, s: Sprite) {
        self.r.batch.push(s);
    }
    fn atlas_slot(&mut self, key: &str, w: u32, h: u32, rgba: &[u8]) -> u16 {
        self.gpu.atlas.insert(key, w, h, rgba)
    }
}

impl Frame<'_> {
    /// This display's rectangle in global points
    pub fn view(&self) -> Rect {
        self.r.view
    }

    /// Falling flakes for this display. `light_background` tints them for light desktops.
    pub fn flakes(&mut self, flakes: &[Flake], light_background: bool) {
        let v = self.r.view;
        push_flakes(&mut self.r.batch, flakes, v, SnowTint::for_background(light_background));
    }

    /// Powder, fragments and cursor-trail particles (shared by all displays; culled to this one)
    pub fn powder(&mut self, grains: &[Grain], light_background: bool) {
        let v = self.r.view;
        push_powder(&mut self.r.batch, grains, v, SnowTint::for_background(light_background));
    }

    /// A season's falling pieces for this display, drawn with its look
    pub fn pieces(&mut self, flakes: &[Flake], look: &SeasonLook, light_background: bool) {
        let v = self.r.view;
        push_pieces(&mut self.r.batch, flakes, v, look, light_background);
    }

    /// A season's loose bits: what is knocked off a pile, splash droplets and the cursor trail
    /// (shared by all displays; culled to this one)
    pub fn loose(&mut self, grains: &[Grain], look: &SeasonLook, light_background: bool) {
        let v = self.r.view;
        push_loose(&mut self.r.batch, grains, v, look, light_background);
    }

    /// Fireflies for this display (summer nights), drawn with their look. Only flies that glow are
    /// drawn. Over a dark desktop their light is added; over a light one they are drawn normally.
    pub fn fireflies(&mut self, flies: &[winter_core::Firefly], look: &crate::looks::FireflyLook, light_background: bool) {
        let v = self.r.view;
        crate::particles::push_fireflies(&mut self.r.batch, flies, v, look, light_background);
    }

    /// Every pile that reaches into this display. Only piles whose snow changed are re-encoded.
    pub fn piles(&mut self, surfaces: &SurfaceManager, light_background: bool) {
        self.piles_filled(surfaces, light_background, None);
    }

    /// The same piles, drawn as heaps of single pieces with `look` instead of as smooth snow
    pub fn piles_as(&mut self, surfaces: &SurfaceManager, light_background: bool, look: &PileLook) {
        self.piles_filled(surfaces, light_background, Some(*look));
    }

    fn piles_filled(&mut self, surfaces: &SurfaceManager, light_background: bool, look: Option<PileLook>) {
        let r = &mut *self.r;
        r.piles.plan(surfaces, r.view);
        r.piles_this_frame = true;
        if light_background != r.light {
            r.light = light_background;
            r.dirty = true;
        }
        if look != r.pile_look {
            r.pile_look = look;
            r.dirty = true;
        }
        r.dirty |= r.piles.changed();
        let Some(k) = self.slot else { return };
        if r.piles.instances().is_empty() {
            return;
        }
        let f = &mut r.frames[k];
        if ensure::<[u8; 4]>(&self.gpu.device, &mut f.data, &mut f.data_cap, r.piles.capacity(), 1024) {
            r.piles.invalidate_slot(k);
        }
        if let Some(buf) = &f.data {
            let data = unsafe { buffer_slice::<[u8; 4]>(buf, f.data_cap) };
            r.piles.write(surfaces, k, data);
        }
    }

    /// Submit the frame if anything changed or anything moves. Returns what it cost.
    pub fn finish(self) -> FrameStats {
        let Frame { r, gpu, t0, slot } = self;
        if !r.piles_this_frame && !r.piles.instances().is_empty() {
            r.piles.clear();
            r.dirty = true;
        }
        let sprites = r.batch.len();
        let piles = r.piles.instances().len();
        let content = sprites > 0 || piles > 0;
        let mut stats = FrameStats { cpu_ms: 0.0, drawn: false, sprites, piles };
        // Moving sprites always need a frame; static piles only when they changed; an empty
        // display needs one clear frame after its content goes, then nothing.
        let want = sprites > 0 || (content && r.dirty) || (!content && r.showing);
        if !content {
            r.idle_frames = r.idle_frames.saturating_add(1);
            if !r.showing && r.idle_frames > TRIM_AFTER {
                r.trim();
                r.batch.shrink(256);
            }
        } else {
            r.idle_frames = 0;
            r.untrim();
        }
        if want {
            if let Some(k) = slot {
                stats.drawn = autoreleasepool(|_| r.submit(gpu, k));
                if stats.drawn {
                    r.next = (k + 1) % SLOTS;
                    r.dirty = false;
                    r.showing = content;
                }
            }
        }
        stats.cpu_ms = t0.elapsed().as_secs_f64() * 1000.0;
        stats
    }

    /// Draw the frame into a picture instead of the display's layer (the snapshot tool). Always
    /// draws, whether or not anything changed, with the same three draw calls as [`Frame::finish`],
    /// and waits for the GPU. The layer needs no view or window. `None` when the GPU still reads
    /// this frame's buffers (an on-screen frame not yet finished) or Metal gives no texture.
    pub fn finish_image(self) -> Option<Image> {
        let Frame { r, gpu, t0: _, slot } = self;
        if !r.piles_this_frame && !r.piles.instances().is_empty() {
            r.piles.clear();
            r.dirty = true;
        }
        let k = slot?;
        let image = autoreleasepool(|_| r.submit_image(gpu, k));
        if image.is_some() {
            r.next = (k + 1) % SLOTS;
        }
        image
    }
}

/// What [`DisplayRenderer::prepare`] leaves for [`DisplayRenderer::encode`]
struct Prepared {
    atlas: Retained<Texture>,
    slots: Retained<Buffer>,
    /// Where each layer starts in the sprite buffer (plus the end)
    starts: [u32; layer::COUNT + 1],
    draw_piles: bool,
}

impl DisplayRenderer {
    /// On screen: draw into the layer's next drawable and present it
    fn submit(&mut self, gpu: &mut Gpu, k: usize) -> bool {
        let Some(p) = self.prepare(gpu, k) else { return false };
        let Some(drawable) = self.layer.nextDrawable() else { return false };
        let Some(cb) = self.encode(gpu, k, &p, &drawable.texture()) else { return false };
        let drawable: Retained<ProtocolObject<dyn MTLDrawable>> = ProtocolObject::from_retained(drawable);
        cb.presentDrawable(&drawable);
        cb.commit();
        self.frames[k].in_flight = Some(cb);
        true
    }

    /// Off screen: draw into a texture of the drawable's size, wait for the GPU and read it back
    fn submit_image(&mut self, gpu: &mut Gpu, k: usize) -> Option<Image> {
        let p = self.prepare(gpu, k)?;
        let size = self.drawable_size();
        let (w, h) = (size.width as usize, size.height as usize);
        let desc = unsafe {
            MTLTextureDescriptor::texture2DDescriptorWithPixelFormat_width_height_mipmapped(MTLPixelFormat::BGRA8Unorm, w, h, false)
        };
        desc.setUsage(MTLTextureUsage::RenderTarget);
        // Managed: the GPU's copy is brought back to main memory by the blit below, on every Mac
        desc.setStorageMode(MTLStorageMode::Managed);
        let target = gpu.device.newTextureWithDescriptor(&desc)?;
        let cb = self.encode(gpu, k, &p, &target)?;
        let blit = cb.blitCommandEncoder()?;
        let resource: &ProtocolObject<dyn MTLResource> = ProtocolObject::from_ref(&*target);
        blit.synchronizeResource(resource);
        blit.endEncoding();
        cb.commit();
        cb.waitUntilCompleted();
        if cb.status() != MTLCommandBufferStatus::Completed {
            return None;
        }
        let mut rgba = vec![0u8; w * h * 4];
        let region = MTLRegion { origin: MTLOrigin { x: 0, y: 0, z: 0 }, size: MTLSize { width: w, height: h, depth: 1 } };
        unsafe {
            target.getBytes_bytesPerRow_fromRegion_mipmapLevel(NonNull::new(rgba.as_mut_ptr().cast()).unwrap(), w * 4, region, 0);
        }
        // The texture is BGRA
        for px in rgba.chunks_exact_mut(4) {
            px.swap(0, 2);
        }
        Some(Image { width: w as u32, height: h as u32, rgba })
    }

    /// Bring the atlas up to date and copy this frame's sprites and pile instances into slot `k`'s buffers
    fn prepare(&mut self, gpu: &mut Gpu, k: usize) -> Option<Prepared> {
        gpu.sync_atlas();
        let (Some(atlas), Some(slots)) = (gpu.atlas_tex.clone(), gpu.slot_buf.clone()) else { return None };
        let device = gpu.device.clone();
        let f = &mut self.frames[k];

        let n = self.batch.len();
        ensure::<Sprite>(&device, &mut f.sprites, &mut f.sprite_cap, n, 1024);
        let starts = match &f.sprites {
            Some(b) if n > 0 => self.batch.write_ordered(unsafe { buffer_slice::<Sprite>(b, f.sprite_cap) }),
            _ => [0; layer::COUNT + 1],
        };
        let inst = self.piles.instances();
        ensure::<PileInstance>(&device, &mut f.piles, &mut f.pile_cap, inst.len(), 64);
        if let Some(b) = &f.piles {
            let dst = unsafe { buffer_slice::<PileInstance>(b, f.pile_cap) };
            dst[..inst.len()].copy_from_slice(inst);
        }
        let draw_piles = !inst.is_empty() && f.data.is_some() && f.piles.is_some();
        Some(Prepared { atlas, slots, starts, draw_piles })
    }

    /// Encode the frame's three draws (sprites behind the piles, the piles, everything else) into
    /// `target`, cleared to transparent first. The caller presents or reads back, and commits.
    fn encode(&self, gpu: &Gpu, k: usize, p: &Prepared, target: &Texture) -> Option<Retained<CommandBuffer>> {
        let f = &self.frames[k];
        let inst = self.piles.instances();
        let cb = gpu.queue.commandBuffer()?;
        let pass = MTLRenderPassDescriptor::new();
        let ca = unsafe { pass.colorAttachments().objectAtIndexedSubscript(0) };
        ca.setTexture(Some(target));
        ca.setLoadAction(MTLLoadAction::Clear);
        ca.setStoreAction(MTLStoreAction::Store);
        ca.setClearColor(MTLClearColor { red: 0.0, green: 0.0, blue: 0.0, alpha: 0.0 });
        let enc = cb.renderCommandEncoderWithDescriptor(&pass)?;

        let v = self.view;
        let side = gpu.atlas_tex_side as f32;
        let u = ViewUniforms {
            origin: [v.min_x as f32, v.min_y as f32],
            size: [v.width as f32, v.height as f32],
            atlas: [side, side],
            shade: if self.light { 0.9 } else { 0.75 },
            halo: if self.light { 0.34 } else { 0.14 },
        };
        let u_ptr = NonNull::from(&u).cast();
        let u_len = std::mem::size_of::<ViewUniforms>();
        unsafe {
            enc.setVertexBytes_length_atIndex(u_ptr, u_len, 2);
            enc.setFragmentBytes_length_atIndex(u_ptr, u_len, 2);
            enc.setFragmentTexture_atIndex(Some(&p.atlas), 0);
            enc.setFragmentSamplerState_atIndex(Some(&gpu.sampler), 0);
            enc.setVertexBuffer_offset_atIndex(Some(&p.slots), 0, 1);
            enc.setVertexBuffer_offset_atIndex(f.sprites.as_deref(), 0, 0);
        }
        let draw_sprites = |from: u32, to: u32| {
            if to > from {
                unsafe {
                    enc.drawPrimitives_vertexStart_vertexCount_instanceCount_baseInstance(
                        MTLPrimitiveType::TriangleStrip, 0, 4, (to - from) as usize, from as usize,
                    );
                }
            }
        };
        let behind_piles = p.starts[layer::PILES as usize];
        enc.setRenderPipelineState(&gpu.sprite_pso);
        draw_sprites(0, behind_piles);
        if p.draw_piles {
            let fill = match &self.pile_look {
                Some(look) => PileUniforms::pieces(look, self.light, gpu.atlas.slots()),
                None => PileUniforms::SNOW,
            };
            enc.setRenderPipelineState(&gpu.pile_pso);
            unsafe {
                enc.setFragmentBytes_length_atIndex(NonNull::from(&fill).cast(), std::mem::size_of::<PileUniforms>(), 3);
                enc.setVertexBuffer_offset_atIndex(f.piles.as_deref(), 0, 0);
                enc.setFragmentBuffer_offset_atIndex(f.data.as_deref(), 0, 0);
                enc.drawPrimitives_vertexStart_vertexCount_instanceCount_baseInstance(
                    MTLPrimitiveType::TriangleStrip, 0, 4, inst.len(), 0,
                );
                enc.setVertexBuffer_offset_atIndex(f.sprites.as_deref(), 0, 0);
            }
            enc.setRenderPipelineState(&gpu.sprite_pso);
        }
        draw_sprites(behind_piles, p.starts[layer::COUNT]);
        enc.endEncoding();
        Some(cb)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use winter_core::DisplayInfo;

    /// A pile that lies still is only redrawn when something marks the frame dirty. A change of
    /// fill (pieces to snow at a switch to winter, snow to pieces, one look to another) must do
    /// that, or the pile would keep its old fill until something next lands on it.
    #[test]
    fn a_changed_pile_look_marks_the_frame_dirty() {
        let Ok(mut gpu) = Gpu::new() else { return };
        let view = Rect::new(0.0, 0.0, 200.0, 100.0);
        let mut sm = SurfaceManager::new(&[DisplayInfo::new(1, view)], 5);
        let field = &mut sm.ground_mut(0).field;
        for c in 0..field.count() {
            field.add_height(c, 6.0);
        }
        let leaves = PileLook {
            slots: [0; 4],
            variants: 1,
            piece: 12.0,
            squash: 0.6,
            cover: 0.85,
            tints: 1,
            dark: [[200, 90, 30]; 8],
            light: [[160, 70, 20]; 8],
            bed_dark: [60, 40, 20, 255],
            bed_light: [60, 40, 20, 255],
        };
        let petals = PileLook { piece: 8.0, ..leaves };
        let mut r = DisplayRenderer::new(&gpu, view, 1.0);
        // One frame's pile call, starting from "everything is shown": does it ask for a redraw?
        let mut asks_redraw = |look: Option<&PileLook>| {
            r.dirty = false;
            let mut f = r.begin(&mut gpu);
            match look {
                Some(look) => f.piles_as(&sm, false, look),
                None => f.piles(&sm, false),
            }
            assert_eq!(f.r.piles.instances().len(), 1, "the ground's pile is planned");
            f.r.dirty
        };
        assert!(asks_redraw(None), "a new pile");
        assert!(!asks_redraw(None), "snow that lies still needs no redraw");
        assert!(asks_redraw(Some(&leaves)), "snow to pieces");
        assert!(!asks_redraw(Some(&leaves)), "the same look again");
        assert!(asks_redraw(Some(&petals)), "one look to another");
        assert!(asks_redraw(None), "pieces back to snow");
        assert!(!asks_redraw(None));
    }
}
