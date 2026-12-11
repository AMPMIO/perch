//! Direct DRM/KMS scanout: two dumb buffers, page-flipped (vsync), with software rotation
//! from the 800x480 logical canvas onto the 480x800 portrait panel.

use std::fs::{File, OpenOptions};
use std::os::fd::{AsFd, AsRawFd, BorrowedFd};
use std::time::Instant;

use drm::buffer::{Buffer, DrmFourcc};
use drm::Device as _;
use drm::control::{
    connector, crtc, dumbbuffer::{DumbBuffer, DumbMapping}, framebuffer, Device as ControlDevice,
    Event as DrmEvent, Mode, PageFlipFlags,
};
use tiny_skia::{IntSize, Pixmap};

use super::{ms, R};

pub struct Card(pub File);
impl AsFd for Card {
    fn as_fd(&self) -> BorrowedFd<'_> {
        self.0.as_fd()
    }
}
impl drm::Device for Card {}
impl ControlDevice for Card {}

impl Card {
    pub fn open() -> R<Self> {
        Ok(Card(OpenOptions::new().read(true).write(true).open("/dev/dri/card0")?))
    }
}

struct Scanout {
    fb: framebuffer::Handle,
    map: DumbMapping<'static>,
    pitch: u32,
}

pub struct Display {
    card: Card,
    crtc: crtc::Handle,
    con: connector::Handle,
    mode: Mode,
    bufs: Vec<Scanout>,
    back: usize,
    pub pw: u32,
    pub ph: u32,
    pub rot: u32,
    pub use_flip: bool,
    pub tiled: bool,
}

impl Display {
    pub fn open(rot: u32) -> R<Self> {
        let card = Card::open()?;
        let res = card.resource_handles()?;
        let con = res
            .connectors()
            .iter()
            .filter_map(|h| card.get_connector(*h, true).ok())
            .find(|c| c.state() == connector::State::Connected)
            .ok_or("no connected display")?;
        let mode = *con.modes().first().ok_or("connector has no modes")?;
        let (w, h) = mode.size();
        let (pw, ph) = (w as u32, h as u32);
        let crtc = con
            .current_encoder()
            .and_then(|e| card.get_encoder(e).ok())
            .and_then(|e| e.crtc())
            .or_else(|| res.crtcs().first().copied())
            .ok_or("no crtc")?;
        let mut bufs = Vec::new();
        for _ in 0..2 {
            let db = card.create_dumb_buffer((pw, ph), DrmFourcc::Xrgb8888, 32)?;
            let fb = card.add_framebuffer(&db, 24, 32)?;
            let pitch = db.pitch();
            let db: &'static mut DumbBuffer = Box::leak(Box::new(db));
            let mut map = card.map_dumb_buffer(db)?;
            map.iter_mut().for_each(|b| *b = 0);
            bufs.push(Scanout { fb, map, pitch });
        }
        // Another DRM master (weston) may still be shutting down: retry for ~5 s.
        let mut tries = 0;
        while let Err(e) = card.set_crtc(crtc, Some(bufs[0].fb), (0, 0), &[con.handle()], Some(mode)) {
            tries += 1;
            if tries > 20 {
                return Err(format!("set_crtc failed ({e}) - is weston still running? stop it first").into());
            }
            let _ = card.acquire_master_lock();
            std::thread::sleep(std::time::Duration::from_millis(250));
        }
        eprintln!("perch: display {pw}x{ph} mode {:?} crtc {:?} rot {rot}", mode.name(), crtc);
        Ok(Display { card, crtc, con: con.handle(), mode, bufs, back: 1, pw, ph, rot, use_flip: true, tiled: true })
    }

    /// Map a physical panel pixel to the logical canvas pixel it shows.
    #[inline(always)]
    fn src_of(rot: u32, pw: u32, ph: u32, px: u32, py: u32) -> (u32, u32) {
        match rot {
            1 => (py, pw - 1 - px),
            3 => (ph - 1 - py, px),
            _ => (px, py),
        }
    }

    /// Copy + rotate + swizzle (RGBA -> XRGB8888) the canvas into the back buffer.
    pub fn blit(&mut self, src: &Pixmap) -> f32 {
        let t = Instant::now();
        let (pw, ph, rot, tiled) = (self.pw, self.ph, self.rot, self.tiled);
        let lw = src.width();
        // Safety: Pixmap storage is a heap Vec<u8>, allocator alignment >= 8; check anyway.
        let (pre, s32, _) = unsafe { src.data().align_to::<u32>() };
        assert!(pre.is_empty(), "pixmap not u32-aligned");
        let buf = &mut self.bufs[self.back];
        let pitch32 = (buf.pitch / 4) as usize;
        let (dpre, d32, _) = unsafe { buf.map.align_to_mut::<u32>() };
        assert!(dpre.is_empty());
        #[inline(always)]
        fn swz(s: u32) -> u32 {
            0xFF00_0000 | ((s & 0xFF) << 16) | (s & 0xFF00) | ((s >> 16) & 0xFF)
        }
        if tiled {
            const T: u32 = 16;
            let mut ty = 0;
            while ty < ph {
                let mut tx = 0;
                while tx < pw {
                    for py in ty..(ty + T).min(ph) {
                        let row = py as usize * pitch32;
                        for px in tx..(tx + T).min(pw) {
                            let (x, y) = Self::src_of(rot, pw, ph, px, py);
                            d32[row + px as usize] = swz(s32[(y * lw + x) as usize]);
                        }
                    }
                    tx += T;
                }
                ty += T;
            }
        } else {
            for py in 0..ph {
                let row = py as usize * pitch32;
                for px in 0..pw {
                    let (x, y) = Self::src_of(rot, pw, ph, px, py);
                    d32[row + px as usize] = swz(s32[(y * lw + x) as usize]);
                }
            }
        }
        ms(t)
    }

    /// Show the back buffer (vsync'd page flip, set_crtc fallback). Returns ms spent waiting.
    pub fn flip(&mut self) -> R<f32> {
        let t = Instant::now();
        let fb = self.bufs[self.back].fb;
        if self.use_flip {
            match self.card.page_flip(self.crtc, fb, PageFlipFlags::EVENT, None) {
                Ok(()) => 'wait: loop {
                    for ev in self.card.receive_events()? {
                        if let DrmEvent::PageFlip(_) = ev {
                            break 'wait;
                        }
                    }
                },
                Err(e) => {
                    eprintln!("perch: page_flip unsupported ({e}); falling back to set_crtc");
                    self.use_flip = false;
                }
            }
        }
        if !self.use_flip {
            self.card.set_crtc(self.crtc, Some(fb), (0, 0), &[self.con], Some(self.mode))?;
        }
        self.back ^= 1;
        Ok(ms(t))
    }
}

pub const DMA_BUF_SYNC_READ: u64 = 1;
#[allow(dead_code)]
pub const DMA_BUF_SYNC_WRITE: u64 = 2;
pub const DMA_BUF_SYNC_START: u64 = 0;
pub const DMA_BUF_SYNC_END: u64 = 4;

/// DMA_BUF_IOCTL_SYNC = _IOW('b', 0, struct dma_buf_sync { u64 flags })
pub fn dma_buf_sync(fd: i32, flags: u64) -> bool {
    let req: u64 = (1u64 << 30) | (8u64 << 16) | ((b'b' as u64) << 8);
    let mut f = flags;
    unsafe { libc::ioctl(fd, req as _, &mut f as *mut u64) == 0 }
}

/// Dump whatever is on the panel right now (any client's buffer) to a PNG, via GETFB + PRIME + mmap.
pub fn scanout_png(out: &str) -> R<()> {
    let card = Card::open()?;
    let res = card.resource_handles()?;
    for &c in res.crtcs() {
        let Some(fbh) = card.get_crtc(c)?.framebuffer() else { continue };
        let fb = card.get_framebuffer(fbh)?;
        let (w, h) = fb.size();
        let pitch = fb.pitch();
        eprintln!("perch: crtc {c:?} fb {w}x{h} pitch {pitch} bpp {} depth {}", fb.bpp(), fb.depth());
        let bh = fb.buffer().ok_or("framebuffer has no buffer handle (need root)")?;
        let fd = card.buffer_to_prime_fd(bh, 0)?;
        let len = (pitch * h) as usize;
        let p = unsafe { libc::mmap(std::ptr::null_mut(), len, libc::PROT_READ, libc::MAP_SHARED, fd.as_raw_fd(), 0) };
        if p == libc::MAP_FAILED {
            return Err(format!("mmap of scanout failed: {}", std::io::Error::last_os_error()).into());
        }
        // Ask the exporter for coherent CPU access before reading (cache maintenance).
        dma_buf_sync(fd.as_raw_fd(), DMA_BUF_SYNC_START | DMA_BUF_SYNC_READ);
        let src = unsafe { std::slice::from_raw_parts(p as *const u8, len) };
        let mut rgba = vec![0u8; (w * h * 4) as usize];
        for y in 0..h {
            for x in 0..w {
                let s = (y * pitch + x * 4) as usize;
                let d = ((y * w + x) * 4) as usize;
                rgba[d] = src[s + 2];
                rgba[d + 1] = src[s + 1];
                rgba[d + 2] = src[s];
                rgba[d + 3] = 255;
            }
        }
        dma_buf_sync(fd.as_raw_fd(), DMA_BUF_SYNC_END | DMA_BUF_SYNC_READ);
        unsafe { libc::munmap(p, len) };
        let pm = Pixmap::from_vec(rgba, IntSize::from_wh(w, h).ok_or("bad size")?).ok_or("pixmap")?;
        pm.save_png(out)?;
        println!("saved {out} ({w}x{h})");
        return Ok(());
    }
    Err("no active crtc".into())
}

/// `perchd info`: list KMS planes and their properties.
pub fn info() -> R<()> {
    use drm::control::Device as _;
    let card = Card::open()?;
    card.set_client_capability(drm::ClientCapability::UniversalPlanes, true)?;
    let _ = card.set_client_capability(drm::ClientCapability::Atomic, true);
    for p in card.plane_handles()? {
        let info = card.get_plane(p)?;
        println!("plane {:?} crtc {:?} fb {:?} formats {}", p, info.crtc(), info.framebuffer(), info.formats().len());
        let props = card.get_properties(p)?;
        let (ids, vals) = props.as_props_and_values();
        for (id, val) in ids.iter().zip(vals.iter()) {
            let pi = card.get_property(*id)?;
            println!("    {:?} = {}  {:?}", pi.name(), val, pi.value_type());
        }
    }
    Ok(())
}
