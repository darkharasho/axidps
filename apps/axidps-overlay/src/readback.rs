//! Reading the windows' pixels back from the GPU without waiting for it.
//!
//! `read_to_image` stalls the host until the GPU has finished the frame, then allocates a new
//! image per window and flips it on the CPU: 2-20 ms a frame in game, on the thread that also
//! runs the page, so hovers and page changes lag behind. Here the frame is read into a
//! pixel-pack buffer with a fence after it, and copied into the shared memory on a later tick
//! once the fence says the GPU is done. The two buffers are kept and reused.

use std::sync::Arc;
use std::time::Instant;

use axidps_overlay_shm::{self as fmt, Table};
use glow::HasContext;

/// One window's pixels for `Shm::publish`: tightly packed RGBA rows, bottom-up when `flip`
/// (GL's order).
pub struct Pixels<'a> {
    pub data: &'a [u8],
    pub w: usize,
    pub h: usize,
    pub flip: bool,
}

impl Pixels<'_> {
    /// The first `n` bytes of row `i`, counted from the top.
    pub fn row(&self, i: usize, n: usize) -> &[u8] {
        let r = if self.flip { self.h - 1 - i } else { i };
        let o = r * self.w * 4;
        &self.data[o..o + n]
    }
}

struct Pending {
    pbo: usize,
    fence: glow::Fence,
    table: Table,
    /// Each window's (offset in the buffer, width, height).
    rects: Vec<(usize, usize, usize)>,
    len: usize,
    paint_us: u32,
    /// Main-thread time spent on this frame's readback so far.
    spent_us: u32,
}

pub struct Readback {
    gl: Arc<glow::Context>,
    pbos: [glow::Buffer; 2],
    cap: [usize; 2],
    next: usize,
    pending: Option<Pending>,
}

impl Readback {
    pub fn new(gl: Arc<glow::Context>) -> Result<Self, String> {
        let pbos = unsafe { [gl.create_buffer()?, gl.create_buffer()?] };
        Ok(Readback {
            gl,
            pbos,
            cap: [0; 2],
            next: 0,
            pending: None,
        })
    }

    /// Whether a frame is still on its way back.
    pub fn busy(&self) -> bool {
        self.pending.is_some()
    }

    /// Start reading the frame just painted: one read per window of `table`, from the bound
    /// framebuffer (the caller's `prepare_for_rendering`). On an error nothing is pending and
    /// the caller should read the old way from now on.
    pub fn start(&mut self, table: Table, paint_us: u32) -> Result<(), String> {
        let t0 = Instant::now();
        let gl = &self.gl;
        let mut rects = Vec::with_capacity(table.windows.len());
        let mut len = 0;
        for w in &table.windows {
            let r = w.atlas;
            let (rw, rh) = (r.w.max(0) as usize, r.h.max(0) as usize);
            rects.push((len, rw, rh));
            len += rw * rh * 4;
        }
        let i = self.next;
        self.next ^= 1;
        unsafe {
            // Clear anything left over so the check below is about these calls only.
            while gl.get_error() != glow::NO_ERROR {}
            gl.bind_buffer(glow::PIXEL_PACK_BUFFER, Some(self.pbos[i]));
            if self.cap[i] < len {
                // Room to spare, so windows growing a little don't reallocate every frame.
                let cap = (len + len / 4).max(1 << 20);
                gl.buffer_data_size(glow::PIXEL_PACK_BUFFER, cap as i32, glow::STREAM_READ);
                self.cap[i] = cap;
            }
            // OSMesa misrenders after a read unless no vertex array is bound (Servo's own
            // read_to_image does this; servo/servo#18606).
            gl.bind_vertex_array(None);
            for (w, &(off, rw, rh)) in table.windows.iter().zip(&rects) {
                if rw == 0 || rh == 0 {
                    continue;
                }
                let r = w.atlas;
                // GL reads from the bottom-left of the viewport.
                gl.read_pixels(
                    r.x,
                    fmt::MAX_H as i32 - r.y - r.h,
                    r.w,
                    r.h,
                    glow::RGBA,
                    glow::UNSIGNED_BYTE,
                    glow::PixelPackData::BufferOffset(off as u32),
                );
            }
            gl.bind_buffer(glow::PIXEL_PACK_BUFFER, None);
            let fence = gl.fence_sync(glow::SYNC_GPU_COMMANDS_COMPLETE, 0);
            gl.flush();
            let err = gl.get_error();
            let fence = match fence {
                Ok(f) if err == glow::NO_ERROR => f,
                Ok(f) => {
                    gl.delete_sync(f);
                    return Err(format!("GL error 0x{err:x}"));
                }
                Err(e) => return Err(e),
            };
            self.pending = Some(Pending {
                pbo: i,
                fence,
                table,
                rects,
                len,
                paint_us,
                spent_us: t0.elapsed().as_micros() as u32,
            });
        }
        Ok(())
    }

    /// The pending frame, once the GPU is done with it (or straight away, waiting, with `wait`):
    /// `f` gets its table, pixels, paint time and the main-thread time its readback took.
    /// Returns whether a frame was handed over. With nothing pending, or still on its way and
    /// not `wait`, nothing happens.
    pub fn finish(
        &mut self,
        wait: bool,
        f: impl FnOnce(&Table, &[Option<Pixels>], u32, u32),
    ) -> bool {
        let Some(p) = self.pending.take() else {
            return false;
        };
        let t0 = Instant::now();
        let gl = &self.gl;
        unsafe {
            // 1 s at most: a GPU that takes longer has bigger trouble; the frame is dropped.
            let timeout = if wait { 1_000_000_000 } else { 0 };
            let s = gl.client_wait_sync(p.fence, 0, timeout);
            match s {
                glow::ALREADY_SIGNALED | glow::CONDITION_SATISFIED => {}
                glow::TIMEOUT_EXPIRED if !wait => {
                    self.pending = Some(p);
                    return false;
                }
                _ => {
                    gl.delete_sync(p.fence);
                    return false;
                }
            }
            gl.delete_sync(p.fence);
            if p.len == 0 {
                let none: Vec<Option<Pixels>> = p.rects.iter().map(|_| None).collect();
                f(&p.table, &none, p.paint_us, p.spent_us);
                return true;
            }
            gl.bind_buffer(glow::PIXEL_PACK_BUFFER, Some(self.pbos[p.pbo]));
            let ptr =
                gl.map_buffer_range(glow::PIXEL_PACK_BUFFER, 0, p.len as i32, glow::MAP_READ_BIT);
            if ptr.is_null() {
                gl.bind_buffer(glow::PIXEL_PACK_BUFFER, None);
                return false;
            }
            let data = std::slice::from_raw_parts(ptr as *const u8, p.len);
            let pix: Vec<Option<Pixels>> = p
                .rects
                .iter()
                .map(|&(off, w, h)| {
                    (w > 0 && h > 0).then(|| Pixels {
                        data: &data[off..off + w * h * 4],
                        w,
                        h,
                        flip: true,
                    })
                })
                .collect();
            let spent = p.spent_us + t0.elapsed().as_micros() as u32;
            f(&p.table, &pix, p.paint_us, spent);
            gl.unmap_buffer(glow::PIXEL_PACK_BUFFER);
            gl.bind_buffer(glow::PIXEL_PACK_BUFFER, None);
        }
        true
    }

    /// Drop the pending frame (the overlay was hidden).
    pub fn cancel(&mut self) {
        if let Some(p) = self.pending.take() {
            unsafe { self.gl.delete_sync(p.fence) };
        }
    }
}
