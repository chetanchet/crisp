pub mod render;
pub mod theme;
pub mod x11;

use crate::formats::load_document;
use crate::model::{Document, DocumentContent};
use crate::ui::render::{render_app, HitAction, HitRect};
use crate::ui::x11::{
    Canvas, XButtonEvent, XClientMessageEvent, XConfigureEvent, XKeyEvent,
    BUTTON_PRESS, CLIENT_MESSAGE, CONFIGURE_NOTIFY, CTRL_MASK, EXPOSE, KEY_PRESS,
};

pub struct Tab {
    pub doc: Document,
    pub scroll: i32,
    pub max_scroll: i32,
    pub zoom: f32,
    pub unit: usize, // page / slide / sheet index
}

pub struct AppState {
    pub tabs: Vec<Tab>,
    pub active: usize,
    pub dark: bool,
    pub show_sidebar: bool,
    pub show_notes: bool,
    pub sel_cell: (usize, usize),
    pub scroll_x: i32,
    pub search_query: String,
    pub search_focused: bool,
    pub open_prompt: bool,
    pub open_input: String,
}

impl AppState {
    pub fn new(docs: Vec<Document>, dark: bool) -> Self {
        let tabs = docs
            .into_iter()
            .map(|doc| Tab { doc, scroll: 0, max_scroll: 0, zoom: 1.0, unit: 0 })
            .collect();
        Self {
            tabs,
            active: 0,
            dark,
            show_sidebar: true,
            show_notes: true,
            sel_cell: (0, 0),
            scroll_x: 0,
            search_query: String::new(),
            search_focused: false,
            open_prompt: false,
            open_input: String::new(),
        }
    }

    pub fn active_doc(&self) -> Option<&Document> {
        self.tabs.get(self.active).map(|t| &t.doc)
    }

    pub fn active_scroll(&self) -> i32 {
        self.tabs.get(self.active).map(|t| t.scroll).unwrap_or(0)
    }

    pub fn set_max_scroll(&mut self, ms: i32) {
        if let Some(t) = self.tabs.get_mut(self.active) {
            t.max_scroll = ms.max(0);
            t.scroll = t.scroll.clamp(0, t.max_scroll);
        }
    }

    pub fn active_zoom(&self) -> f32 {
        self.tabs.get(self.active).map(|t| t.zoom).unwrap_or(1.0)
    }

    pub fn active_unit(&self) -> usize {
        self.tabs.get(self.active).map(|t| t.unit).unwrap_or(0)
    }

    pub fn scroll_by(&mut self, dy: i32) {
        if let Some(t) = self.tabs.get_mut(self.active) {
            t.scroll = (t.scroll + dy).clamp(0, t.max_scroll.max(0));
        }
    }

    pub fn zoom_by(&mut self, delta: f32) {
        if let Some(t) = self.tabs.get_mut(self.active) {
            t.zoom = (t.zoom + delta).clamp(0.4, 3.0);
        }
    }

    pub fn set_unit(&mut self, u: usize) {
        if let Some(t) = self.tabs.get_mut(self.active) {
            let max = t.doc.unit_count().saturating_sub(1);
            t.unit = u.min(max);
            t.scroll = 0;
            self.scroll_x = 0;
            self.sel_cell = (0, 0);
        }
    }

    pub fn jump_pdf_page(&mut self, page_idx: usize, canvas_w: i32) {
        let Some(t) = self.tabs.get_mut(self.active) else { return };
        let DocumentContent::Pdf(pdf) = &t.doc.content else { return };
        let base_scale = ((canvas_w - 64) as f32 / pdf.pages.first().map(|p| p.width).unwrap_or(612.0).max(1.0)).min(1.45);
        let scale = base_scale * t.zoom;
        let mut y = 0i32;
        for (i, pg) in pdf.pages.iter().enumerate() {
            if i == page_idx { break; }
            y += (pg.height * scale) as i32 + 24;
        }
        t.unit = page_idx.min(pdf.pages.len().saturating_sub(1));
        t.scroll = y;
    }

    pub fn open_file(&mut self, path: &str) -> Result<(), String> {
        let doc = load_document(path)?;
        self.tabs.push(Tab { doc, scroll: 0, max_scroll: 0, zoom: 1.0, unit: 0 });
        self.active = self.tabs.len() - 1;
        Ok(())
    }
}

pub fn run_gui(
    paths: &[String],
    dark: bool,
    width: i32,
    height: i32,
    initial_unit: usize,
    capture_out: Option<&str>,
) -> Result<(), String> {
    let mut docs = Vec::new();
    for p in paths {
        match load_document(p) {
            Ok(d) => docs.push(d),
            Err(e) => eprintln!("crisp: failed to open {}: {}", p, e),
        }
    }

    let mut app = AppState::new(docs, dark);
    if initial_unit > 0 {
        app.set_unit(initial_unit);
    }

    let title = match app.active_doc() {
        Some(d) => format!("{} — Crisp", d.name),
        None => "Crisp".to_string(),
    };

    let mut canvas = Canvas::open(&title, width, height)?;

    // First draw (and immediate PNG capture if requested)
    let mut hits = render_app(&mut canvas, &mut app);
    canvas.present();
    if let Some(out) = capture_out {
        canvas.sync();
        // Re-render once so Xft caches and layout scroll bounds are fully settled
        let _ = render_app(&mut canvas, &mut app);
        canvas.present();
        canvas.save_png(out)?;
        return Ok(());
    }

    // Event loop: 0.0% idle CPU via poll() on X11 fd
    let mut running = true;
    while running {
        if !canvas.wait_event(250) {
            continue;
        }
        let mut dirty = false;
        while let Some(ev) = canvas.next_event() {
            match ev.type_ {
                EXPOSE => dirty = true,
                CONFIGURE_NOTIFY => {
                    let cev: XConfigureEvent = unsafe { std::mem::transmute_copy(&ev) };
                    canvas.resize(cev.width, cev.height);
                    dirty = true;
                }
                CLIENT_MESSAGE => {
                    let mev: XClientMessageEvent = unsafe { std::mem::transmute_copy(&ev) };
                    if mev.data[0] as u64 == canvas.wm_delete {
                        running = false;
                    }
                }
                BUTTON_PRESS => {
                    let bev: XButtonEvent = unsafe { std::mem::transmute_copy(&ev) };
                    match bev.button {
                        4 => { app.scroll_by(-60); dirty = true; } // wheel up
                        5 => { app.scroll_by(60); dirty = true; }  // wheel down
                        6 => { app.scroll_x = (app.scroll_x - 60).max(0); dirty = true; }
                        7 => { app.scroll_x += 60; dirty = true; }
                        1 => {
                            app.search_focused = false;
                            if let Some(action) = hit_test(&hits, bev.x, bev.y) {
                                handle_action(&mut app, action, &canvas);
                                dirty = true;
                            }
                        }
                        _ => {}
                    }
                }
                KEY_PRESS => {
                    let mut kev: XKeyEvent = unsafe { std::mem::transmute_copy(&ev) };
                    let ctrl = (kev.state & CTRL_MASK) != 0;
                    let (ks, txt) = canvas.lookup_key(&mut kev);
                    if handle_key(&mut app, ks, &txt, ctrl, &canvas, &mut running) {
                        dirty = true;
                    }
                }
                _ => {}
            }
        }
        if dirty && running {
            if let Some(d) = app.active_doc() {
                canvas.set_title(&format!("{} — Crisp", d.name));
            } else {
                canvas.set_title("Crisp");
            }
            hits = render_app(&mut canvas, &mut app);
            canvas.present();
        }
    }

    Ok(())
}

fn hit_test(hits: &[HitRect], x: i32, y: i32) -> Option<HitAction> {
    for h in hits.iter().rev() {
        if x >= h.x && x <= h.x + h.w && y >= h.y && y <= h.y + h.h {
            return Some(h.action.clone());
        }
    }
    None
}

fn handle_action(app: &mut AppState, action: HitAction, canvas: &Canvas) {
    match action {
        HitAction::SelectTab(i) => { if i < app.tabs.len() { app.active = i; app.sel_cell = (0, 0); app.scroll_x = 0; } }
        HitAction::CloseTab(i) => {
            if i < app.tabs.len() {
                app.tabs.remove(i);
                if app.active >= app.tabs.len() && !app.tabs.is_empty() {
                    app.active = app.tabs.len() - 1;
                }
            }
        }
        HitAction::OpenPrompt => { app.open_prompt = true; app.open_input.clear(); }
        HitAction::ToggleTheme => app.dark = !app.dark,
        HitAction::ToggleSidebar => app.show_sidebar = !app.show_sidebar,
        HitAction::PrevUnit => {
            let cur = app.active_unit();
            if cur > 0 {
                if matches!(app.active_doc().map(|d| &d.content), Some(DocumentContent::Pdf(_))) {
                    app.jump_pdf_page(cur - 1, canvas.width - if app.show_sidebar { 208 } else { 0 });
                } else {
                    app.set_unit(cur - 1);
                }
            }
        }
        HitAction::NextUnit => {
            let cur = app.active_unit();
            if matches!(app.active_doc().map(|d| &d.content), Some(DocumentContent::Pdf(_))) {
                app.jump_pdf_page(cur + 1, canvas.width - if app.show_sidebar { 208 } else { 0 });
            } else {
                app.set_unit(cur + 1);
            }
        }
        HitAction::ZoomOut => app.zoom_by(-0.1),
        HitAction::ZoomIn => app.zoom_by(0.1),
        HitAction::ZoomReset => { if let Some(t) = app.tabs.get_mut(app.active) { t.zoom = 1.0; } }
        HitAction::FocusSearch => app.search_focused = true,
        HitAction::SelectSheet(i) => app.set_unit(i),
        HitAction::SelectSlide(i) => app.set_unit(i),
        HitAction::SelectPage(i) => app.jump_pdf_page(i, canvas.width - if app.show_sidebar { 208 } else { 0 }),
        HitAction::SelectCell(r, c) => app.sel_cell = (r, c),
        HitAction::JumpOutline(blk) => {
            if let Some(t) = app.tabs.get_mut(app.active) {
                t.scroll = (blk as i32 * 38).clamp(0, t.max_scroll.max(0));
            }
        }
        HitAction::ToggleNotes => app.show_notes = !app.show_notes,
    }
}

fn handle_key(app: &mut AppState, ks: u64, txt: &str, ctrl: bool, canvas: &Canvas, running: &mut bool) -> bool {
    const XK_ESCAPE: u64 = 0xFF1B;
    const XK_RETURN: u64 = 0xFF0D;
    const XK_BACKSPACE: u64 = 0xFF08;
    const XK_LEFT: u64 = 0xFF51;
    const XK_UP: u64 = 0xFF52;
    const XK_RIGHT: u64 = 0xFF53;
    const XK_DOWN: u64 = 0xFF54;
    const XK_PGUP: u64 = 0xFF55;
    const XK_PGDN: u64 = 0xFF56;
    const XK_HOME: u64 = 0xFF50;
    const XK_END: u64 = 0xFF57;

    if app.open_prompt {
        match ks {
            XK_ESCAPE => { app.open_prompt = false; return true; }
            XK_BACKSPACE => { app.open_input.pop(); return true; }
            XK_RETURN => {
                let p = app.open_input.trim().to_string();
                app.open_prompt = false;
                if !p.is_empty() {
                    let _ = app.open_file(&p);
                }
                return true;
            }
            _ => {
                if !ctrl && !txt.is_empty() && txt.chars().all(|c| !c.is_control()) {
                    app.open_input.push_str(txt);
                    return true;
                }
            }
        }
        return false;
    }

    if app.search_focused {
        match ks {
            XK_ESCAPE => { app.search_focused = false; app.search_query.clear(); return true; }
            XK_BACKSPACE => { app.search_query.pop(); return true; }
            XK_RETURN => { app.search_focused = false; return true; }
            _ => {
                if !ctrl && !txt.is_empty() && txt.chars().all(|c| !c.is_control()) {
                    app.search_query.push_str(txt);
                    return true;
                }
            }
        }
        return false;
    }

    if ctrl {
        match txt.to_ascii_lowercase().as_str() {
            "q" => { *running = false; return false; }
            "o" => { app.open_prompt = true; app.open_input.clear(); return true; }
            "f" => { app.search_focused = true; return true; }
            "d" => { app.dark = !app.dark; return true; }
            "b" => { app.show_sidebar = !app.show_sidebar; return true; }
            "w" => { handle_action(app, HitAction::CloseTab(app.active), canvas); return true; }
            "=" | "+" => { app.zoom_by(0.1); return true; }
            "-" => { app.zoom_by(-0.1); return true; }
            "0" => { if let Some(t) = app.tabs.get_mut(app.active) { t.zoom = 1.0; } return true; }
            _ => {}
        }
        if ks == b'+' as u64 || ks == b'=' as u64 { app.zoom_by(0.1); return true; }
        if ks == b'-' as u64 { app.zoom_by(-0.1); return true; }
        if ks == b'0' as u64 { if let Some(t) = app.tabs.get_mut(app.active) { t.zoom = 1.0; } return true; }
    }

    let is_deck = matches!(app.active_doc().map(|d| &d.content), Some(DocumentContent::Presentation(_)));
    match ks {
        XK_DOWN => {
            if is_deck { app.set_unit(app.active_unit() + 1); }
            else { app.scroll_by(64); }
            true
        }
        XK_UP => {
            if is_deck { app.set_unit(app.active_unit().saturating_sub(1)); }
            else { app.scroll_by(-64); }
            true
        }
        XK_RIGHT => {
            if is_deck { app.set_unit(app.active_unit() + 1); }
            else { app.scroll_x += 72; }
            true
        }
        XK_LEFT => {
            if is_deck { app.set_unit(app.active_unit().saturating_sub(1)); }
            else { app.scroll_x = (app.scroll_x - 72).max(0); }
            true
        }
        XK_PGDN => {
            if is_deck { app.set_unit(app.active_unit() + 1); }
            else { app.scroll_by(canvas.height - 140); }
            true
        }
        XK_PGUP => {
            if is_deck { app.set_unit(app.active_unit().saturating_sub(1)); }
            else { app.scroll_by(-(canvas.height - 140)); }
            true
        }
        XK_HOME => { if let Some(t) = app.tabs.get_mut(app.active) { t.scroll = 0; } true }
        XK_END => { if let Some(t) = app.tabs.get_mut(app.active) { t.scroll = t.max_scroll; } true }
        _ => false,
    }
}
