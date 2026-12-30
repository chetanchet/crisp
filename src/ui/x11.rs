#![allow(dead_code, non_camel_case_types, non_snake_case, clippy::too_many_arguments)]

use crate::model::{Color, RgbaImage};
use std::collections::HashMap;
use std::ffi::{c_char, c_int, c_long, c_uchar, c_uint, c_ulong, c_void, CString};
use std::ptr;

pub type Display = c_void;
pub type Visual = c_void;
pub type Colormap = c_ulong;
pub type Window = c_ulong;
pub type Pixmap = c_ulong;
pub type Drawable = c_ulong;
pub type GC = *mut c_void;
pub type Atom = c_ulong;
pub type XftDraw = c_void;
pub type XftFont = c_void;

#[repr(C)]
#[derive(Clone, Copy)]
pub struct XRenderColor {
    pub red: u16,
    pub green: u16,
    pub blue: u16,
    pub alpha: u16,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct XftColor {
    pub pixel: c_ulong,
    pub color: XRenderColor,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct XGlyphInfo {
    pub width: u16,
    pub height: u16,
    pub x: i16,
    pub y: i16,
    pub xOff: i16,
    pub yOff: i16,
}

#[repr(C)]
pub struct XEvent {
    pub type_: c_int,
    pub pad: [c_long; 24],
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct XKeyEvent {
    pub type_: c_int,
    pub serial: c_ulong,
    pub send_event: c_int,
    pub display: *mut Display,
    pub window: Window,
    pub root: Window,
    pub subwindow: Window,
    pub time: c_ulong,
    pub x: c_int,
    pub y: c_int,
    pub x_root: c_int,
    pub y_root: c_int,
    pub state: c_uint,
    pub keycode: c_uint,
    pub same_screen: c_int,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct XButtonEvent {
    pub type_: c_int,
    pub serial: c_ulong,
    pub send_event: c_int,
    pub display: *mut Display,
    pub window: Window,
    pub root: Window,
    pub subwindow: Window,
    pub time: c_ulong,
    pub x: c_int,
    pub y: c_int,
    pub x_root: c_int,
    pub y_root: c_int,
    pub state: c_uint,
    pub button: c_uint,
    pub same_screen: c_int,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct XMotionEvent {
    pub type_: c_int,
    pub serial: c_ulong,
    pub send_event: c_int,
    pub display: *mut Display,
    pub window: Window,
    pub root: Window,
    pub subwindow: Window,
    pub time: c_ulong,
    pub x: c_int,
    pub y: c_int,
    pub x_root: c_int,
    pub y_root: c_int,
    pub state: c_uint,
    pub is_hint: c_char,
    pub same_screen: c_int,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct XConfigureEvent {
    pub type_: c_int,
    pub serial: c_ulong,
    pub send_event: c_int,
    pub display: *mut Display,
    pub event: Window,
    pub window: Window,
    pub x: c_int,
    pub y: c_int,
    pub width: c_int,
    pub height: c_int,
    pub border_width: c_int,
    pub above: Window,
    pub override_redirect: c_int,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct XClientMessageEvent {
    pub type_: c_int,
    pub serial: c_ulong,
    pub send_event: c_int,
    pub display: *mut Display,
    pub window: Window,
    pub message_type: Atom,
    pub format: c_int,
    pub data: [c_long; 5],
}

#[repr(C)]
pub struct XRectangle {
    pub x: i16,
    pub y: i16,
    pub width: u16,
    pub height: u16,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct XPoint {
    pub x: i16,
    pub y: i16,
}

#[repr(C)]
pub struct XImage {
    pub width: c_int,
    pub height: c_int,
    pub xoffset: c_int,
    pub format: c_int,
    pub data: *mut c_char,
    pub byte_order: c_int,
    pub bitmap_unit: c_int,
    pub bitmap_bit_order: c_int,
    pub bitmap_pad: c_int,
    pub depth: c_int,
    pub bytes_per_line: c_int,
    pub bits_per_pixel: c_int,
    pub red_mask: c_ulong,
    pub green_mask: c_ulong,
    pub blue_mask: c_ulong,
    pub obdata: *mut c_void,
    pub f_create_image: *mut c_void,
    pub f_destroy_image: Option<extern "C" fn(*mut XImage) -> c_int>,
    pub f_get_pixel: *mut c_void,
    pub f_put_pixel: *mut c_void,
    pub f_sub_image: *mut c_void,
    pub f_add_pixel: *mut c_void,
}

#[repr(C)]
struct PollFd {
    fd: c_int,
    events: i16,
    revents: i16,
}

pub const KEY_PRESS: c_int = 2;
pub const BUTTON_PRESS: c_int = 4;
pub const BUTTON_RELEASE: c_int = 5;
pub const MOTION_NOTIFY: c_int = 6;
pub const EXPOSE: c_int = 12;
pub const CONFIGURE_NOTIFY: c_int = 22;
pub const CLIENT_MESSAGE: c_int = 33;

pub const CTRL_MASK: c_uint = 1 << 2;
pub const SHIFT_MASK: c_uint = 1 << 0;
pub const ALT_MASK: c_uint = 1 << 3;

const ZPIXMAP: c_int = 2;
const POLLIN: i16 = 0x0001;

extern "C" {
    fn XOpenDisplay(name: *const c_char) -> *mut Display;
    fn XCloseDisplay(display: *mut Display) -> c_int;
    fn XDefaultScreen(display: *mut Display) -> c_int;
    fn XDefaultRootWindow(display: *mut Display) -> Window;
    fn XDefaultVisual(display: *mut Display, screen: c_int) -> *mut Visual;
    fn XDefaultColormap(display: *mut Display, screen: c_int) -> Colormap;
    fn XDefaultDepth(display: *mut Display, screen: c_int) -> c_int;
    fn XConnectionNumber(display: *mut Display) -> c_int;
    fn XCreateSimpleWindow(
        display: *mut Display, parent: Window, x: c_int, y: c_int,
        width: c_uint, height: c_uint, border_width: c_uint,
        border: c_ulong, background: c_ulong,
    ) -> Window;
    fn XSelectInput(display: *mut Display, w: Window, mask: c_long) -> c_int;
    fn XStoreName(display: *mut Display, w: Window, name: *const c_char) -> c_int;
    fn XMapWindow(display: *mut Display, w: Window) -> c_int;
    fn XDestroyWindow(display: *mut Display, w: Window) -> c_int;
    fn XInternAtom(display: *mut Display, name: *const c_char, only_if_exists: c_int) -> Atom;
    fn XSetWMProtocols(display: *mut Display, w: Window, protocols: *mut Atom, count: c_int) -> c_int;
    fn XCreateGC(display: *mut Display, d: Drawable, valuemask: c_ulong, values: *mut c_void) -> GC;
    fn XFreeGC(display: *mut Display, gc: GC) -> c_int;
    fn XCreatePixmap(display: *mut Display, d: Drawable, w: c_uint, h: c_uint, depth: c_uint) -> Pixmap;
    fn XFreePixmap(display: *mut Display, pixmap: Pixmap) -> c_int;
    fn XCopyArea(
        display: *mut Display, src: Drawable, dst: Drawable, gc: GC,
        src_x: c_int, src_y: c_int, w: c_uint, h: c_uint, dst_x: c_int, dst_y: c_int,
    ) -> c_int;
    fn XSetForeground(display: *mut Display, gc: GC, fg: c_ulong) -> c_int;
    fn XSetLineAttributes(display: *mut Display, gc: GC, lw: c_uint, line_style: c_int, cap: c_int, join: c_int) -> c_int;
    fn XFillRectangle(display: *mut Display, d: Drawable, gc: GC, x: c_int, y: c_int, w: c_uint, h: c_uint) -> c_int;
    fn XDrawRectangle(display: *mut Display, d: Drawable, gc: GC, x: c_int, y: c_int, w: c_uint, h: c_uint) -> c_int;
    fn XDrawLine(display: *mut Display, d: Drawable, gc: GC, x1: c_int, y1: c_int, x2: c_int, y2: c_int) -> c_int;
    fn XFillArc(display: *mut Display, d: Drawable, gc: GC, x: c_int, y: c_int, w: c_uint, h: c_uint, a1: c_int, a2: c_int) -> c_int;
    fn XDrawArc(display: *mut Display, d: Drawable, gc: GC, x: c_int, y: c_int, w: c_uint, h: c_uint, a1: c_int, a2: c_int) -> c_int;
    fn XFillPolygon(display: *mut Display, d: Drawable, gc: GC, pts: *const XPoint, n: c_int, shape: c_int, mode: c_int) -> c_int;
    fn XDrawLines(display: *mut Display, d: Drawable, gc: GC, pts: *const XPoint, n: c_int, mode: c_int) -> c_int;
    fn XSetClipRectangles(display: *mut Display, gc: GC, ox: c_int, oy: c_int, rects: *const XRectangle, n: c_int, ord: c_int) -> c_int;
    fn XSetClipMask(display: *mut Display, gc: GC, pixmap: Pixmap) -> c_int;
    fn XPending(display: *mut Display) -> c_int;
    fn XNextEvent(display: *mut Display, ev: *mut XEvent) -> c_int;
    fn XFlush(display: *mut Display) -> c_int;
    fn XSync(display: *mut Display, discard: c_int) -> c_int;
    fn XLookupString(ev: *mut XKeyEvent, buf: *mut c_char, bytes: c_int, keysym: *mut c_ulong, status: *mut c_void) -> c_int;
    fn XCreateImage(
        display: *mut Display, visual: *mut Visual, depth: c_uint, format: c_int,
        offset: c_int, data: *mut c_char, width: c_uint, height: c_uint,
        bitmap_pad: c_int, bytes_per_line: c_int,
    ) -> *mut XImage;
    fn XPutImage(
        display: *mut Display, d: Drawable, gc: GC, image: *mut XImage,
        src_x: c_int, src_y: c_int, dst_x: c_int, dst_y: c_int, width: c_uint, height: c_uint,
    ) -> c_int;
    fn XGetImage(
        display: *mut Display, d: Drawable, x: c_int, y: c_int,
        width: c_uint, height: c_uint, plane_mask: c_ulong, format: c_int,
    ) -> *mut XImage;

    fn XftDrawCreate(dpy: *mut Display, drawable: Drawable, visual: *mut Visual, cmap: Colormap) -> *mut XftDraw;
    fn XftDrawDestroy(draw: *mut XftDraw);
    fn XftDrawChange(draw: *mut XftDraw, drawable: Drawable);
    fn XftDrawSetClipRectangles(draw: *mut XftDraw, x: c_int, y: c_int, rects: *const XRectangle, n: c_int) -> c_int;
    fn XftDrawSetClip(draw: *mut XftDraw, r: *mut c_void) -> c_int;
    fn XftFontOpenName(dpy: *mut Display, screen: c_int, name: *const c_char) -> *mut XftFont;
    fn XftFontClose(dpy: *mut Display, font: *mut XftFont);
    fn XftTextExtentsUtf8(dpy: *mut Display, font: *mut XftFont, string: *const c_uchar, len: c_int, extents: *mut XGlyphInfo);
    fn XftDrawStringUtf8(
        draw: *mut XftDraw, color: *const XftColor, font: *mut XftFont,
        x: c_int, y: c_int, string: *const c_uchar, len: c_int,
    );

    fn poll(fds: *mut PollFd, nfds: c_ulong, timeout: c_int) -> c_int;
    fn compress2(dest: *mut c_uchar, dest_len: *mut c_ulong, src: *const c_uchar, src_len: c_ulong, level: c_int) -> c_int;
    fn malloc(size: usize) -> *mut c_void;
}

#[derive(Clone, Copy, Hash, PartialEq, Eq)]
pub struct FontKey {
    pub size_px: u16,
    pub bold: bool,
    pub italic: bool,
    pub mono: bool,
}

pub struct Canvas {
    pub dpy: *mut Display,
    pub screen: c_int,
    pub visual: *mut Visual,
    pub cmap: Colormap,
    pub depth: c_int,
    pub win: Window,
    pub pixmap: Pixmap,
    pub gc: GC,
    pub xft: *mut XftDraw,
    pub wm_delete: Atom,
    pub width: i32,
    pub height: i32,
    fonts: HashMap<FontKey, *mut XftFont>,
}

impl Canvas {
    pub fn open(title: &str, width: i32, height: i32) -> Result<Self, String> {
        unsafe {
            let dpy = XOpenDisplay(ptr::null());
            if dpy.is_null() {
                return Err("Cannot open X11 display (is DISPLAY set?)".to_string());
            }
            let screen = XDefaultScreen(dpy);
            let root = XDefaultRootWindow(dpy);
            let visual = XDefaultVisual(dpy, screen);
            let cmap = XDefaultColormap(dpy, screen);
            let depth = XDefaultDepth(dpy, screen);

            let win = XCreateSimpleWindow(
                dpy, root, 0, 0, width as c_uint, height as c_uint, 0, 0, 0xF1F0EC,
            );
            let ctitle = CString::new(title).unwrap();
            XStoreName(dpy, win, ctitle.as_ptr());

            let mask: c_long = (1 << 0) // KeyPress
                | (1 << 2) // ButtonPress
                | (1 << 3) // ButtonRelease
                | (1 << 6) // PointerMotion
                | (1 << 15) // Exposure
                | (1 << 17); // StructureNotify
            XSelectInput(dpy, win, mask);

            let atom_name = CString::new("WM_DELETE_WINDOW").unwrap();
            let mut wm_delete = XInternAtom(dpy, atom_name.as_ptr(), 0);
            XSetWMProtocols(dpy, win, &mut wm_delete, 1);

            let gc = XCreateGC(dpy, win, 0, ptr::null_mut());
            let pixmap = XCreatePixmap(dpy, win, width as c_uint, height as c_uint, depth as c_uint);
            let xft = XftDrawCreate(dpy, pixmap, visual, cmap);

            XMapWindow(dpy, win);
            XFlush(dpy);

            Ok(Self {
                dpy, screen, visual, cmap, depth, win, pixmap, gc, xft, wm_delete,
                width, height,
                fonts: HashMap::new(),
            })
        }
    }

    pub fn set_title(&self, title: &str) {
        if let Ok(ct) = CString::new(title) {
            unsafe { XStoreName(self.dpy, self.win, ct.as_ptr()); }
        }
    }

    pub fn resize(&mut self, w: i32, h: i32) {
        let w = w.max(320);
        let h = h.max(240);
        if w == self.width && h == self.height { return; }
        self.width = w;
        self.height = h;
        unsafe {
            XFreePixmap(self.dpy, self.pixmap);
            self.pixmap = XCreatePixmap(self.dpy, self.win, w as c_uint, h as c_uint, self.depth as c_uint);
            XftDrawChange(self.xft, self.pixmap);
        }
    }

    pub fn present(&self) {
        unsafe {
            XCopyArea(
                self.dpy, self.pixmap, self.win, self.gc,
                0, 0, self.width as c_uint, self.height as c_uint, 0, 0,
            );
            XFlush(self.dpy);
        }
    }

    pub fn sync(&self) {
        unsafe { XSync(self.dpy, 0); }
    }

    pub fn wait_event(&self, timeout_ms: i32) -> bool {
        unsafe {
            if XPending(self.dpy) > 0 {
                return true;
            }
            let mut pfd = PollFd {
                fd: XConnectionNumber(self.dpy),
                events: POLLIN,
                revents: 0,
            };
            let rc = poll(&mut pfd, 1, timeout_ms);
            rc > 0 && XPending(self.dpy) > 0
        }
    }

    pub fn next_event(&self) -> Option<XEvent> {
        unsafe {
            if XPending(self.dpy) == 0 {
                return None;
            }
            let mut ev = std::mem::zeroed::<XEvent>();
            XNextEvent(self.dpy, &mut ev);
            Some(ev)
        }
    }

    pub fn lookup_key(&self, ev: &mut XKeyEvent) -> (u64, String) {
        unsafe {
            let mut buf = [0u8; 32];
            let mut keysym: c_ulong = 0;
            let len = XLookupString(ev, buf.as_mut_ptr() as *mut c_char, 32, &mut keysym, ptr::null_mut());
            let s = if len > 0 {
                String::from_utf8_lossy(&buf[..len as usize]).into_owned()
            } else {
                String::new()
            };
            (keysym as u64, s)
        }
    }

    pub fn set_clip(&self, x: i32, y: i32, w: i32, h: i32) {
        let rect = XRectangle {
            x: x.max(0) as i16,
            y: y.max(0) as i16,
            width: w.max(0) as u16,
            height: h.max(0) as u16,
        };
        unsafe {
            XSetClipRectangles(self.dpy, self.gc, 0, 0, &rect, 1, 0);
            XftDrawSetClipRectangles(self.xft, 0, 0, &rect, 1);
        }
    }

    pub fn clear_clip(&self) {
        unsafe {
            XSetClipMask(self.dpy, self.gc, 0);
            XftDrawSetClip(self.xft, ptr::null_mut());
        }
    }

    pub fn fill_rect(&self, x: i32, y: i32, w: i32, h: i32, c: Color) {
        if w <= 0 || h <= 0 { return; }
        unsafe {
            XSetForeground(self.dpy, self.gc, c.to_x11());
            XFillRectangle(self.dpy, self.pixmap, self.gc, x, y, w as c_uint, h as c_uint);
        }
    }

    pub fn stroke_rect(&self, x: i32, y: i32, w: i32, h: i32, c: Color, lw: i32) {
        if w <= 0 || h <= 0 { return; }
        unsafe {
            XSetForeground(self.dpy, self.gc, c.to_x11());
            XSetLineAttributes(self.dpy, self.gc, lw.max(1) as c_uint, 0, 1, 0);
            XDrawRectangle(self.dpy, self.pixmap, self.gc, x, y, (w - 1).max(0) as c_uint, (h - 1).max(0) as c_uint);
        }
    }

    pub fn fill_round_rect(&self, x: i32, y: i32, w: i32, h: i32, r: i32, c: Color) {
        let r = r.min(w / 2).min(h / 2).max(0);
        if r == 0 {
            self.fill_rect(x, y, w, h, c);
            return;
        }
        let d = (r * 2) as c_uint;
        unsafe {
            XSetForeground(self.dpy, self.gc, c.to_x11());
            XFillRectangle(self.dpy, self.pixmap, self.gc, x + r, y, (w - 2 * r) as c_uint, h as c_uint);
            XFillRectangle(self.dpy, self.pixmap, self.gc, x, y + r, w as c_uint, (h - 2 * r) as c_uint);
            XFillArc(self.dpy, self.pixmap, self.gc, x, y, d, d, 90 * 64, 90 * 64);
            XFillArc(self.dpy, self.pixmap, self.gc, x + w - 2 * r, y, d, d, 0, 90 * 64);
            XFillArc(self.dpy, self.pixmap, self.gc, x, y + h - 2 * r, d, d, 180 * 64, 90 * 64);
            XFillArc(self.dpy, self.pixmap, self.gc, x + w - 2 * r, y + h - 2 * r, d, d, 270 * 64, 90 * 64);
        }
    }

    pub fn stroke_round_rect(&self, x: i32, y: i32, w: i32, h: i32, r: i32, c: Color) {
        let r = r.min(w / 2).min(h / 2).max(0);
        if r == 0 {
            self.stroke_rect(x, y, w, h, c, 1);
            return;
        }
        let d = (r * 2) as c_uint;
        unsafe {
            XSetForeground(self.dpy, self.gc, c.to_x11());
            XSetLineAttributes(self.dpy, self.gc, 1, 0, 1, 0);
            XDrawLine(self.dpy, self.pixmap, self.gc, x + r, y, x + w - r, y);
            XDrawLine(self.dpy, self.pixmap, self.gc, x + r, y + h - 1, x + w - r, y + h - 1);
            XDrawLine(self.dpy, self.pixmap, self.gc, x, y + r, x, y + h - r);
            XDrawLine(self.dpy, self.pixmap, self.gc, x + w - 1, y + r, x + w - 1, y + h - r);
            XDrawArc(self.dpy, self.pixmap, self.gc, x, y, d, d, 90 * 64, 90 * 64);
            XDrawArc(self.dpy, self.pixmap, self.gc, x + w - 2 * r - 1, y, d, d, 0, 90 * 64);
            XDrawArc(self.dpy, self.pixmap, self.gc, x, y + h - 2 * r - 1, d, d, 180 * 64, 90 * 64);
            XDrawArc(self.dpy, self.pixmap, self.gc, x + w - 2 * r - 1, y + h - 2 * r - 1, d, d, 270 * 64, 90 * 64);
        }
    }

    pub fn fill_ellipse(&self, x: i32, y: i32, w: i32, h: i32, c: Color) {
        if w <= 0 || h <= 0 { return; }
        unsafe {
            XSetForeground(self.dpy, self.gc, c.to_x11());
            XFillArc(self.dpy, self.pixmap, self.gc, x, y, w as c_uint, h as c_uint, 0, 360 * 64);
        }
    }

    pub fn stroke_ellipse(&self, x: i32, y: i32, w: i32, h: i32, c: Color, lw: i32) {
        if w <= 0 || h <= 0 { return; }
        unsafe {
            XSetForeground(self.dpy, self.gc, c.to_x11());
            XSetLineAttributes(self.dpy, self.gc, lw.max(1) as c_uint, 0, 1, 0);
            XDrawArc(self.dpy, self.pixmap, self.gc, x, y, w as c_uint, h as c_uint, 0, 360 * 64);
        }
    }

    pub fn draw_line(&self, x1: i32, y1: i32, x2: i32, y2: i32, c: Color, lw: i32) {
        unsafe {
            XSetForeground(self.dpy, self.gc, c.to_x11());
            XSetLineAttributes(self.dpy, self.gc, lw.max(1) as c_uint, 0, 1, 0);
            XDrawLine(self.dpy, self.pixmap, self.gc, x1, y1, x2, y2);
        }
    }

    pub fn fill_poly(&self, pts: &[(i32, i32)], c: Color) {
        if pts.len() < 3 { return; }
        let xp: Vec<XPoint> = pts.iter().map(|&(x, y)| XPoint { x: x as i16, y: y as i16 }).collect();
        unsafe {
            XSetForeground(self.dpy, self.gc, c.to_x11());
            XFillPolygon(self.dpy, self.pixmap, self.gc, xp.as_ptr(), xp.len() as c_int, 0, 0);
        }
    }

    pub fn stroke_poly(&self, pts: &[(i32, i32)], c: Color, lw: i32, closed: bool) {
        if pts.len() < 2 { return; }
        let mut xp: Vec<XPoint> = pts.iter().map(|&(x, y)| XPoint { x: x as i16, y: y as i16 }).collect();
        if closed && !pts.is_empty() {
            xp.push(xp[0]);
        }
        unsafe {
            XSetForeground(self.dpy, self.gc, c.to_x11());
            XSetLineAttributes(self.dpy, self.gc, lw.max(1) as c_uint, 0, 1, 0);
            XDrawLines(self.dpy, self.pixmap, self.gc, xp.as_ptr(), xp.len() as c_int, 0);
        }
    }

    pub fn draw_image(&self, img: &RgbaImage, dst_x: i32, dst_y: i32, dst_w: i32, dst_h: i32, bg: Color) {
        if dst_w <= 0 || dst_h <= 0 || img.width == 0 || img.height == 0 { return; }
        let dw = dst_w as usize;
        let dh = dst_h as usize;
        let byte_count = dw * dh * 4;
        unsafe {
            let buf = malloc(byte_count) as *mut u8;
            if buf.is_null() { return; }
            for y in 0..dh {
                let sy = (y as u64 * img.height as u64 / dh as u64) as usize;
                for x in 0..dw {
                    let sx = (x as u64 * img.width as u64 / dw as u64) as usize;
                    let si = (sy * img.width as usize + sx) * 4;
                    let di = (y * dw + x) * 4;
                    let r = img.pixels[si];
                    let g = img.pixels[si + 1];
                    let b = img.pixels[si + 2];
                    let a = img.pixels[si + 3];
                    let c = Color::rgba(r, g, b, a).blend_over(bg);
                    // BGRA layout for little-endian X11 TrueColor ZPixmap
                    *buf.add(di) = c.b;
                    *buf.add(di + 1) = c.g;
                    *buf.add(di + 2) = c.r;
                    *buf.add(di + 3) = 255;
                }
            }
            let ximg = XCreateImage(
                self.dpy, self.visual, self.depth as c_uint, ZPIXMAP, 0,
                buf as *mut c_char, dst_w as c_uint, dst_h as c_uint, 32, 0,
            );
            if !ximg.is_null() {
                XPutImage(self.dpy, self.pixmap, self.gc, ximg, 0, 0, dst_x, dst_y, dst_w as c_uint, dst_h as c_uint);
                if let Some(destroy) = (*ximg).f_destroy_image {
                    destroy(ximg);
                }
            }
        }
    }

    pub fn font(&mut self, size_px: i32, bold: bool, italic: bool, mono: bool) -> *mut XftFont {
        let key = FontKey {
            size_px: size_px.clamp(8, 72) as u16,
            bold,
            italic,
            mono,
        };
        if let Some(&f) = self.fonts.get(&key) {
            return f;
        }
        let family = if mono { "Liberation Mono" } else { "Liberation Sans" };
        let weight = if bold { ":weight=bold" } else { ":weight=regular" };
        let slant = if italic { ":slant=italic" } else { "" };
        let spec = format!("{}:pixelsize={}{}{}:antialias=true", family, key.size_px, weight, slant);
        let cspec = CString::new(spec).unwrap();
        let mut f = unsafe { XftFontOpenName(self.dpy, self.screen, cspec.as_ptr()) };
        if f.is_null() {
            let fallback = CString::new(format!("DejaVu Sans:pixelsize={}", key.size_px)).unwrap();
            f = unsafe { XftFontOpenName(self.dpy, self.screen, fallback.as_ptr()) };
        }
        self.fonts.insert(key, f);
        f
    }

    pub fn text_width(&mut self, text: &str, size_px: i32, bold: bool, italic: bool, mono: bool) -> i32 {
        let font = self.font(size_px, bold, italic, mono);
        if font.is_null() || text.is_empty() { return 0; }
        let mut ext = XGlyphInfo { width: 0, height: 0, x: 0, y: 0, xOff: 0, yOff: 0 };
        unsafe {
            XftTextExtentsUtf8(self.dpy, font, text.as_ptr(), text.len() as c_int, &mut ext);
        }
        ext.xOff as i32
    }

    pub fn draw_text(&mut self, x: i32, baseline_y: i32, text: &str, size_px: i32, c: Color, bold: bool, italic: bool, mono: bool) {
        let font = self.font(size_px, bold, italic, mono);
        if font.is_null() || text.is_empty() { return; }
        let xfc = XftColor {
            pixel: c.to_x11(),
            color: XRenderColor {
                red: (c.r as u16) * 257,
                green: (c.g as u16) * 257,
                blue: (c.b as u16) * 257,
                alpha: 0xFFFF,
            },
        };
        unsafe {
            XftDrawStringUtf8(self.xft, &xfc, font, x, baseline_y, text.as_ptr(), text.len() as c_int);
        }
    }

    pub fn draw_text_clipped(&mut self, x: i32, baseline_y: i32, max_w: i32, text: &str, size_px: i32, c: Color, bold: bool, italic: bool, mono: bool) {
        if max_w <= 6 { return; }
        let tw = self.text_width(text, size_px, bold, italic, mono);
        if tw <= max_w {
            self.draw_text(x, baseline_y, text, size_px, c, bold, italic, mono);
            return;
        }
        let mut end = text.len();
        while end > 0 {
            let candidate = format!("{}…", &text[..end]);
            if self.text_width(&candidate, size_px, bold, italic, mono) <= max_w {
                self.draw_text(x, baseline_y, &candidate, size_px, c, bold, italic, mono);
                return;
            }
            end = text[..end].char_indices().last().map(|(i, _)| i).unwrap_or(0);
        }
    }

    /// Capture the current pixmap directly to a crisp PNG file (used by --capture CLI flag).
    pub fn save_png(&self, path: &str) -> Result<(), String> {
        unsafe {
            XSync(self.dpy, 0);
            let img = XGetImage(
                self.dpy, self.pixmap, 0, 0,
                self.width as c_uint, self.height as c_uint,
                !0u64, ZPIXMAP,
            );
            if img.is_null() {
                return Err("XGetImage failed".to_string());
            }
            let w = (*img).width as usize;
            let h = (*img).height as usize;
            let bpl = (*img).bytes_per_line as usize;
            let ptr = (*img).data as *const u8;
            let mut raw = Vec::with_capacity((w * 3 + 1) * h);
            for y in 0..h {
                raw.push(0); // filter byte None
                for x in 0..w {
                    let off = y * bpl + x * 4;
                    let b = *ptr.add(off);
                    let g = *ptr.add(off + 1);
                    let r = *ptr.add(off + 2);
                    raw.push(r);
                    raw.push(g);
                    raw.push(b);
                }
            }
            if let Some(destroy) = (*img).f_destroy_image {
                destroy(img);
            }
            write_png_rgb(path, w as u32, h as u32, &raw)
        }
    }
}

impl Drop for Canvas {
    fn drop(&mut self) {
        unsafe {
            for (_, f) in self.fonts.drain() {
                if !f.is_null() {
                    XftFontClose(self.dpy, f);
                }
            }
            XftDrawDestroy(self.xft);
            XFreePixmap(self.dpy, self.pixmap);
            XFreeGC(self.dpy, self.gc);
            XDestroyWindow(self.dpy, self.win);
            XCloseDisplay(self.dpy);
        }
    }
}

fn write_png_rgb(path: &str, w: u32, h: u32, filtered_rgb: &[u8]) -> Result<(), String> {
    let mut comp_len = (filtered_rgb.len() as c_ulong) + (filtered_rgb.len() as c_ulong / 100) + 64;
    let mut comp = vec![0u8; comp_len as usize];
    let rc = unsafe {
        compress2(
            comp.as_mut_ptr(),
            &mut comp_len,
            filtered_rgb.as_ptr(),
            filtered_rgb.len() as c_ulong,
            6,
        )
    };
    if rc != 0 {
        return Err(format!("zlib compress2 failed: {}", rc));
    }
    comp.truncate(comp_len as usize);

    let mut png = Vec::with_capacity(comp.len() + 128);
    png.extend_from_slice(&[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A]);
    let mut ihdr = Vec::with_capacity(13);
    ihdr.extend_from_slice(&w.to_be_bytes());
    ihdr.extend_from_slice(&h.to_be_bytes());
    ihdr.extend_from_slice(&[8, 2, 0, 0, 0]);
    push_png_chunk(&mut png, b"IHDR", &ihdr);
    push_png_chunk(&mut png, b"IDAT", &comp);
    push_png_chunk(&mut png, b"IEND", &[]);

    std::fs::write(path, png).map_err(|e| format!("failed to write PNG '{}': {}", path, e))
}

fn push_png_chunk(out: &mut Vec<u8>, ctype: &[u8; 4], data: &[u8]) {
    out.extend_from_slice(&(data.len() as u32).to_be_bytes());
    out.extend_from_slice(ctype);
    out.extend_from_slice(data);
    let mut crc = crc32(0, ctype);
    crc = crc32(crc, data);
    out.extend_from_slice(&crc.to_be_bytes());
}

fn crc32(seed: u32, data: &[u8]) -> u32 {
    let mut c = !seed;
    for &b in data {
        c ^= b as u32;
        for _ in 0..8 {
            c = if c & 1 != 0 { 0xEDB88320 ^ (c >> 1) } else { c >> 1 };
        }
    }
    !c
}
