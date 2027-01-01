//! One picture of a window's area of the screen, through DXGI desktop duplication.
use crate::brain::Rect;
use image::RgbImage;
use windows::{core::Interface, Win32::{Foundation::*, Graphics::{Direct3D::*, Direct3D11::*, Dxgi::*, Gdi::*}}};

struct Dup { mon: isize, r: RECT, dev: ID3D11Device, ctx: ID3D11DeviceContext, dup: IDXGIOutputDuplication }
#[derive(Default)]
pub struct Camera(Option<Dup>);

fn open(mon: HMONITOR) -> Option<Dup> {
    unsafe {
        let f: IDXGIFactory1 = CreateDXGIFactory1().ok()?;
        for a in (0..).map_while(|i| f.EnumAdapters1(i).ok()) {
            for o in (0..).map_while(|i| a.EnumOutputs(i).ok()) {
                let d = o.GetDesc().ok()?;
                if d.Monitor != mon || d.Rotation.0 > Common::DXGI_MODE_ROTATION_IDENTITY.0 { continue; }
                let (mut dev, mut ctx) = (None, None);
                D3D11CreateDevice(&a, D3D_DRIVER_TYPE_UNKNOWN, HMODULE::default(), D3D11_CREATE_DEVICE_FLAG(0), None, D3D11_SDK_VERSION,
                    Some(&mut dev), None, Some(&mut ctx)).ok()?;
                let dev: ID3D11Device = dev?;
                let dup = o.cast::<IDXGIOutput1>().ok()?.DuplicateOutput(&dev).ok()?;
                return Some(Dup { mon: mon.0 as isize, r: d.DesktopCoordinates, dev, ctx: ctx?, dup });
            }
        }
        None
    }
}

impl Camera {
    /// `area` is in screen pixels; the result is `width` wide.
    pub fn shot(&mut self, area: Rect, width: u32) -> Option<RgbImage> {
        let c = POINT { x: (area.l + area.r) / 2, y: (area.t + area.b) / 2 };
        let mon = unsafe { MonitorFromPoint(c, MONITOR_DEFAULTTONEAREST) };
        if self.0.as_ref().is_none_or(|d| d.mon != mon.0 as isize) { self.0 = open(mon); }
        let r = self.0.as_ref()?.grab(area, width);
        match r { Ok(i) => i, Err(_) => { self.0 = None; None } } // lost (mode change, secure screen): reopen next time
    }
}

impl Dup {
    fn grab(&self, a: Rect, width: u32) -> windows::core::Result<Option<RgbImage>> {
        unsafe {
            for _ in 0..5 {
                let (mut info, mut res) = (DXGI_OUTDUPL_FRAME_INFO::default(), None);
                match self.dup.AcquireNextFrame(100, &mut info, &mut res) {
                    Err(e) if e.code() == DXGI_ERROR_WAIT_TIMEOUT => continue,
                    x => x?,
                }
                if info.LastPresentTime == 0 { self.dup.ReleaseFrame()?; continue; } // only the mouse moved
                let tex: ID3D11Texture2D = res.unwrap().cast()?;
                let mut d = D3D11_TEXTURE2D_DESC::default();
                tex.GetDesc(&mut d);
                d.Usage = D3D11_USAGE_STAGING;
                d.BindFlags = 0;
                d.MiscFlags = 0;
                d.CPUAccessFlags = D3D11_CPU_ACCESS_READ.0 as u32;
                let mut copy = None;
                self.dev.CreateTexture2D(&d, None, Some(&mut copy))?;
                let copy = copy.unwrap();
                self.ctx.CopyResource(&copy, &tex);
                self.dup.ReleaseFrame()?;
                let mut m = D3D11_MAPPED_SUBRESOURCE::default();
                self.ctx.Map(&copy, 0, D3D11_MAP_READ, 0, Some(&mut m))?;
                let px = std::slice::from_raw_parts(m.pData as *const u8, m.RowPitch as usize * d.Height as usize);
                let i = shrink(px, m.RowPitch as usize, (d.Width, d.Height), (a.l - self.r.left, a.t - self.r.top, a.r - self.r.left, a.b - self.r.top), width);
                self.ctx.Unmap(&copy, 0);
                return Ok(i);
            }
            Ok(None)
        }
    }
}

/// Crops BGRA pixels and averages them down.
fn shrink(px: &[u8], pitch: usize, (w, h): (u32, u32), (l, t, r, b): (i32, i32, i32, i32), width: u32) -> Option<RgbImage> {
    let (l, t, r, b) = (l.max(0) as u32, t.max(0) as u32, r.clamp(0, w as i32) as u32, b.clamp(0, h as i32) as u32);
    if r <= l + 100 || b <= t + 100 { return None; }
    let (sw, sh) = (r - l, b - t);
    let width = width.min(sw);
    let height = (sh as u64 * width as u64 / sw as u64) as u32;
    let mut sum = 0u64;
    let i = RgbImage::from_fn(width, height, |x, y| {
        let (x0, x1) = (l + x * sw / width, l + ((x + 1) * sw / width));
        let (y0, y1) = (t + y * sh / height, t + ((y + 1) * sh / height));
        let (mut c, mut n) = ([0u32; 3], 0);
        for yy in y0..y1.max(y0 + 1) { for xx in x0..x1.max(x0 + 1) {
            let o = yy as usize * pitch + xx as usize * 4;
            for k in 0..3 { c[k] += px[o + 2 - k] as u32; }
            n += 1;
        } }
        sum += (c[0] + c[1] + c[2]) as u64;
        image::Rgb(c.map(|v| (v / n) as u8))
    });
    (sum > 0).then_some(i) // all black: the capture was blocked
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn shrinks_and_crops() {
        let px: Vec<u8> = (0..400 * 300).flat_map(|i| if i % 400 < 200 { [0, 0, 200, 255] } else { [100, 0, 0, 255] }).collect();
        let i = shrink(&px, 1600, (400, 300), (0, 0, 400, 300), 100).unwrap();
        assert_eq!((i.dimensions(), i.get_pixel(10, 10).0, i.get_pixel(90, 70).0), ((100, 75), [200, 0, 0], [0, 0, 100]));
        assert_eq!(shrink(&px, 1600, (400, 300), (200, 0, 900, 300), 100).unwrap().get_pixel(1, 1).0, [0, 0, 100]);
    }
    /// Takes one picture of the main screen and only looks at its size and speed.
    #[test] #[ignore] fn real_screen() {
        let r = crate::watch::monitors().into_iter().find(|m| m.primary).unwrap().r;
        let mut c = Camera::default();
        for _ in 0..3 {
            let t = std::time::Instant::now();
            let i = c.shot(r, 960);
            println!("{:?} in {:?}", i.map(|i| i.dimensions()), t.elapsed());
            std::thread::sleep(std::time::Duration::from_millis(300));
        }
    }
}
