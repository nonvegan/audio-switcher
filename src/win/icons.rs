//! Pictures: the devices' own icons, with the small marks on top.

use std::ffi::c_void;

use windows::Win32::Graphics::Gdi::{
    BI_RGB, BITMAPINFO, BITMAPINFOHEADER, CreateBitmap, DIB_RGB_COLORS, DeleteObject, GetDC, GetDIBits, HBITMAP,
    ReleaseDC,
};
use windows::Win32::System::Environment::ExpandEnvironmentStringsW;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateIconFromResourceEx, CreateIconIndirect, DestroyIcon, GetIconInfo, HICON, ICONINFO, IMAGE_ICON,
    LR_DEFAULTCOLOR, LoadImageW, PrivateExtractIconsW,
};
use windows::core::{HSTRING, PCWSTR, Result};

use super::util::instance;

pub const FAVOURITE: &[u8] = include_bytes!("../../assets/f.png");
pub const DEFAULT: &[u8] = include_bytes!("../../assets/e.png");
pub const COMMUNICATIONS: &[u8] = include_bytes!("../../assets/c.png");
pub const ADD: &[u8] = include_bytes!("../../assets/add.png");
pub const EDIT: &[u8] = include_bytes!("../../assets/edit.png");
pub const DELETE: &[u8] = include_bytes!("../../assets/delete.png");

/// What Windows shows for a digital output. Used when a device has no usable icon.
const FALLBACK: (&str, i32) = ("%windir%\\system32\\mmres.dll", -3013);

/// An icon that gives its memory back when it is no longer used.
pub struct Icon(HICON);

impl Icon {
    pub fn handle(&self) -> HICON {
        self.0
    }

    /// Our own icon, which `build.rs` puts into the program as number 1.
    pub fn app(size: i32) -> Result<Icon> {
        let number_1 = PCWSTR(std::ptr::without_provenance(1));
        let icon = unsafe { LoadImageW(Some(instance()), number_1, IMAGE_ICON, size, size, LR_DEFAULTCOLOR)? };
        Ok(Icon(HICON(icon.0)))
    }

    pub fn png(bytes: &[u8], size: i32) -> Result<Icon> {
        const ICON_FORMAT: u32 = 0x0003_0000;
        unsafe { CreateIconFromResourceEx(bytes, true, ICON_FORMAT, size, size, LR_DEFAULTCOLOR) }.map(Icon)
    }

    /// The icon of a device, from a place such as `%windir%\system32\mmres.dll,-3010` or `C:\some.ico`.
    pub fn device(place: &str, size: i32) -> Option<Icon> {
        let (file, number) = match place.rsplit_once(',') {
            Some((file, number)) => (file, number.trim().parse().unwrap_or(0)),
            None => (place, 0),
        };
        Icon::from_file(file, number, size).or_else(|| Icon::from_file(FALLBACK.0, FALLBACK.1, size))
    }

    pub fn from_file(file: &str, number: i32, size: i32) -> Option<Icon> {
        if file.is_empty() {
            return None;
        }
        let mut path = [0; 260];
        let used = unsafe { ExpandEnvironmentStringsW(&HSTRING::from(file), Some(&mut path)) };
        if used == 0 || used as usize > path.len() {
            return None;
        }
        let mut icon = [HICON::default()];
        unsafe { PrivateExtractIconsW(&path, number, size, size, Some(&mut icon), None, 0) };
        (!icon[0].is_invalid()).then_some(Icon(icon[0]))
    }
}

impl Drop for Icon {
    fn drop(&mut self) {
        let _ = unsafe { DestroyIcon(self.0) };
    }
}

/// A square picture as bytes: blue, green, red and opacity for each point, from the top left.
pub struct Picture {
    size: i32,
    bytes: Vec<u8>,
}

#[derive(Clone, Copy)]
pub enum Corner {
    TopRight,
    BottomRight,
}

impl Picture {
    pub fn from_icon(icon: &Icon, size: i32) -> Result<Picture> {
        let mut info = ICONINFO::default();
        unsafe { GetIconInfo(icon.handle(), &mut info)? };
        let bytes = read_bitmap(info.hbmColor, size);
        let mask = read_bitmap(info.hbmMask, size);
        unsafe {
            let _ = DeleteObject(info.hbmColor.into());
            let _ = DeleteObject(info.hbmMask.into());
        }
        let mut picture = Picture { size, bytes };
        // Old icons have no opacity. Their mask is black where the picture is.
        if picture.points().all(|point| point[3] == 0) {
            for (point, mask) in picture.points().zip(mask.as_chunks::<4>().0) {
                point[3] = if mask[0] == 0 { 255 } else { 0 };
            }
        }
        Ok(picture)
    }

    /// For devices that can't be used now.
    pub fn fade(&mut self) {
        self.points().for_each(|point| point[3] /= 2);
    }

    /// Draws a small mark over a corner.
    pub fn mark(&mut self, mark: &Picture, corner: Corner) {
        let left = self.size - mark.size;
        let top = match corner {
            Corner::TopRight => 0,
            Corner::BottomRight => self.size - mark.size,
        };
        if left < 0 {
            return;
        }
        for (index, over) in mark.bytes.as_chunks::<4>().0.iter().enumerate() {
            let (x, y) = (index as i32 % mark.size + left, index as i32 / mark.size + top);
            let start = ((y * self.size + x) * 4) as usize;
            blend(&mut self.bytes[start..start + 4], over);
        }
    }

    pub fn to_icon(&self) -> Result<Icon> {
        let bits = |bytes: &[u8]| bytes.as_ptr() as *const c_void;
        // With real opacity the mask doesn't matter, but there has to be one.
        let mask = vec![0u8; (self.size * self.size) as usize];
        unsafe {
            let info = ICONINFO {
                fIcon: true.into(),
                hbmColor: CreateBitmap(self.size, self.size, 1, 32, Some(bits(&self.bytes))),
                hbmMask: CreateBitmap(self.size, self.size, 1, 1, Some(bits(&mask))),
                ..Default::default()
            };
            let icon = CreateIconIndirect(&info);
            let _ = DeleteObject(info.hbmColor.into());
            let _ = DeleteObject(info.hbmMask.into());
            icon.map(Icon)
        }
    }

    fn points(&mut self) -> std::slice::IterMut<'_, [u8; 4]> {
        self.bytes.as_chunks_mut::<4>().0.iter_mut()
    }
}

/// Lays one see-through point over another.
fn blend(under: &mut [u8], over: &[u8; 4]) {
    let over_opacity = u32::from(over[3]);
    let under_opacity = u32::from(under[3]) * (255 - over_opacity) / 255;
    let opacity = over_opacity + under_opacity;
    if opacity == 0 {
        return;
    }
    for colour in 0..3 {
        let sum = u32::from(over[colour]) * over_opacity + u32::from(under[colour]) * under_opacity;
        under[colour] = (sum / opacity) as u8;
    }
    under[3] = opacity as u8;
}

fn read_bitmap(bitmap: HBITMAP, size: i32) -> Vec<u8> {
    let mut bytes = vec![0; (size * size * 4) as usize];
    let mut info = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: size,
            biHeight: -size, // Negative: the first row is the top one.
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        ..Default::default()
    };
    unsafe {
        let screen = GetDC(None);
        GetDIBits(screen, bitmap, 0, size as u32, Some(bytes.as_mut_ptr().cast()), &mut info, DIB_RGB_COLORS);
        ReleaseDC(None, screen);
    }
    bytes
}
