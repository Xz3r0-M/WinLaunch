//! Extract an executable's primary icon without launching the application.
use cpui::Bitmap;
use std::{mem::size_of, os::windows::ffi::OsStrExt, path::Path, ptr};
use windows::{
    Win32::{
        Graphics::Gdi::{
            BI_RGB, BITMAPINFO, BITMAPINFOHEADER, CreateCompatibleDC, CreateDIBSection,
            DIB_RGB_COLORS, DeleteDC, DeleteObject, GdiFlush, HBITMAP, HDC, HGDIOBJ, SelectObject,
        },
        UI::{
            Shell::ExtractIconExW,
            WindowsAndMessaging::{DI_NORMAL, DestroyIcon, DrawIconEx, HICON},
        },
    },
    core::PCWSTR,
};

const SIDE: i32 = 32;
const LEN: usize = SIDE as usize * SIDE as usize * 4;

struct Icon(HICON);
impl Drop for Icon {
    fn drop(&mut self) {
        // SAFETY: ExtractIconExW transfers ownership of each returned icon to us.
        unsafe {
            let _ = DestroyIcon(self.0);
        }
    }
}
struct MemoryDc(HDC);
impl Drop for MemoryDc {
    fn drop(&mut self) {
        // SAFETY: This is a memory DC created and used only on this thread.
        unsafe {
            let _ = DeleteDC(self.0);
        }
    }
}
struct Dib(HBITMAP);
impl Drop for Dib {
    fn drop(&mut self) {
        // SAFETY: The selected object guard restores the previous bitmap first.
        unsafe {
            let _ = DeleteObject(self.0.into());
        }
    }
}
struct Selection(HDC, HGDIOBJ);
impl Drop for Selection {
    fn drop(&mut self) {
        // SAFETY: Both the DC and the previous object are live until this guard drops.
        unsafe {
            let _ = SelectObject(self.0, self.1);
        }
    }
}

// Blur the actual alpha silhouette once on the icon worker. Composite black
// behind straight RGBA, keeping opaque pixels and transparent corners intact.
fn add_shadow(pixels: &mut [u8]) {
    let n = SIDE as usize;
    let mut horizontal = [0u16; SIDE as usize * SIDE as usize];
    for y in 0..n {
        for x in 0..n {
            let mut sum = 0;
            for sx in x.saturating_sub(2)..=(x + 2).min(n - 1) {
                sum += pixels[(y * n + sx) * 4 + 3] as u16;
            }
            horizontal[y * n + x] = sum;
        }
    }
    for y in 0..n {
        for x in 0..n {
            let i = 4 * (y * n + x);
            let a = pixels[i + 3] as u32;
            if a == 255 {
                continue;
            }
            let sum: u32 = (y.saturating_sub(4)..=y)
                .map(|sy| horizontal[sy * n + x] as u32)
                .sum();
            let alpha = a + (255 - a) * sum / (255 * 25 * 3);
            if let Some(divisor) = std::num::NonZeroU32::new(alpha) {
                for channel in &mut pixels[i..i + 3] {
                    *channel = (*channel as u32 * a / divisor) as u8;
                }
                pixels[i + 3] = alpha as u8;
            }
        }
    }
}

pub(super) fn extract(path: &Path) -> Option<Bitmap> {
    if crate::discovery::is_shortcut(path) {
        return crate::discovery::with_link(path, |item| {
            let explicit = item.icon_path.as_deref().filter(|p| {
                matches!(p.components().next(), Some(std::path::Component::Prefix(prefix))
                    if matches!(prefix.kind(), std::path::Prefix::Disk(_)))
            });
            Ok(explicit
                .and_then(|p| from_resource(p, item.icon_index))
                .or_else(|| from_resource(&item.target, 0)))
        })
        .ok()
        .flatten();
    }
    from_resource(path, 0)
}
fn from_resource(path: &Path, index: i32) -> Option<Bitmap> {
    if !path.is_absolute() {
        return None;
    }
    let mut wide: Vec<_> = path.as_os_str().encode_wide().collect();
    if wide.contains(&0) {
        return None;
    }
    wide.push(0);
    let mut handle = HICON::default();
    // SAFETY: A terminated path and a single writable HICON slot for one large icon.
    let count = unsafe { ExtractIconExW(PCWSTR(wide.as_ptr()), index, Some(&mut handle), None, 1) };
    if count != 1 || handle.0.is_null() {
        return None;
    }
    let icon = Icon(handle);
    let info = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: SIDE,
            biHeight: -SIDE,
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        ..Default::default()
    };
    // SAFETY: This DC is private to this call. A top-down 32-bit DIB has exactly
    // SIDE * 4 bytes per row and no padding. GdiFlush completes writes before CPU access.
    unsafe {
        let raw = CreateCompatibleDC(None);
        if raw.0.is_null() {
            return None;
        }
        let dc = MemoryDc(raw);
        let mut pixels = ptr::null_mut();
        let dib =
            Dib(CreateDIBSection(Some(dc.0), &info, DIB_RGB_COLORS, &mut pixels, None, 0).ok()?);
        if pixels.is_null() {
            return None;
        }
        let old = SelectObject(dc.0, dib.0.into());
        if old.0.is_null() || old.0 as isize == -1 {
            return None;
        }
        let _selected = Selection(dc.0, old);
        let paint = |shade: u8| -> Option<Vec<u8>> {
            ptr::write_bytes(pixels.cast::<u8>(), shade, LEN);
            DrawIconEx(dc.0, 0, 0, icon.0, SIDE, SIDE, 0, None, DI_NORMAL).ok()?;
            if !GdiFlush().as_bool() {
                return None;
            }
            Some(std::slice::from_raw_parts(pixels.cast::<u8>(), LEN).to_vec())
        };
        let mut dark = paint(0)?;
        let light = paint(255)?;
        if !straight_rgba(&mut dark, &light) {
            return None;
        }
        add_shadow(&mut dark);
        Bitmap::from_rgba(SIDE as u32, SIDE as u32, dark)
    }
}

// The difference between white and black composites gives the transparency, even
// for classic AND-mask icons whose fourth byte is not alpha. CPUI wants straight RGBA.
fn straight_rgba(dark: &mut [u8], light: &[u8]) -> bool {
    let mut visible = false;
    for (d, w) in dark
        .as_chunks_mut::<4>()
        .0
        .iter_mut()
        .zip(light.as_chunks::<4>().0)
    {
        let alpha = 255 - w[1].saturating_sub(d[1]);
        if alpha == 0 {
            *d = [0; 4];
            continue;
        }
        visible = true;
        let a = u32::from(alpha);
        let straight = |v: u8| ((u32::from(v) * 255 + a / 2) / a).min(255) as u8;
        *d = [straight(d[2]), straight(d[1]), straight(d[0]), alpha];
    }
    visible
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn shadow_is_offset_and_respects_transparency() {
        let mut data = vec![0; super::LEN];
        let row = super::SIDE as usize * 4;
        let pos = row * 8 + 24;
        data[pos..pos + 4].copy_from_slice(&[11, 99, 33, 255]);
        super::add_shadow(&mut data);
        assert_eq!(&data[pos..pos + 4], &[11, 99, 33, 255]);
        assert!(data[pos + row * 2 + 3] > 0);
        assert_eq!(data[pos - row + 3], 0);
        assert_eq!(data[3], 0);
    }
    #[test]
    fn converts_mask_and_partial_alpha() {
        let mut dark = [0, 0, 0, 0, 12, 34, 56, 0, 0, 64, 128, 128];
        assert!(straight_rgba(
            &mut dark,
            &[255, 255, 255, 0, 12, 34, 56, 0, 127, 191, 255, 255]
        ));
        assert_eq!(dark, [0, 0, 0, 0, 56, 34, 12, 255, 255, 128, 0, 128]);
        assert!(!straight_rgba(&mut [0; 4], &[255; 4]));
    }
}
