#![allow(clippy::too_many_arguments)]

use crate::model::*;
use crate::ui::theme::Theme;
use crate::ui::x11::Canvas;
use crate::ui::AppState;

pub const TAB_BAR_H: i32 = 34;
pub const TOOLBAR_H: i32 = 38;
pub const STATUS_H: i32 = 24;
pub const SIDEBAR_W: i32 = 208;
pub const SHEET_BAR_H: i32 = 28;
pub const FORMULA_BAR_H: i32 = 26;

#[derive(Clone, Debug)]
pub struct HitRect {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
    pub action: HitAction,
}

#[derive(Clone, Debug)]
pub enum HitAction {
    SelectTab(usize),
    CloseTab(usize),
    OpenPrompt,
    ToggleTheme,
    ToggleSidebar,
    PrevUnit,
    NextUnit,
    ZoomOut,
    ZoomIn,
    ZoomReset,
    FocusSearch,
    SelectSheet(usize),
    SelectCell(usize, usize),
    SelectSlide(usize),
    SelectPage(usize),
    JumpOutline(usize),
    ToggleNotes,
}

pub fn render_app(c: &mut Canvas, app: &mut AppState) -> Vec<HitRect> {
    let mut hits = Vec::new();
    let t = if app.dark { Theme::dark() } else { Theme::light() };
    let w = c.width;
    let h = c.height;

    c.clear_clip();
    c.fill_rect(0, 0, w, h, t.desk_bg);

    render_tab_bar(c, app, &t, w, &mut hits);
    render_toolbar(c, app, &t, w, &mut hits);

    let top = TAB_BAR_H + TOOLBAR_H;
    let body_h = (h - top - STATUS_H).max(100);
    let has_doc = app.active_doc().is_some();
    let sb_w = if app.show_sidebar && has_doc { SIDEBAR_W } else { 0 };

    if sb_w > 0 {
        render_sidebar(c, app, &t, 0, top, sb_w, body_h, &mut hits);
    }

    let vx = sb_w;
    let vw = (w - sb_w).max(120);
    c.set_clip(vx, top, vw, body_h);

    if let Some(doc) = app.active_doc().cloned() {
        let scroll = app.active_scroll();
        let zoom = app.active_zoom();
        match &doc.content {
            DocumentContent::Rich(rd) => {
                let max_s = render_rich_doc(c, rd, &doc, &t, vx, top, vw, body_h, scroll, zoom, &app.search_query);
                app.set_max_scroll(max_s);
            }
            DocumentContent::Spreadsheet(wb) => {
                render_spreadsheet(c, wb, app, &t, vx, top, vw, body_h, &mut hits);
            }
            DocumentContent::Presentation(deck) => {
                render_presentation(c, deck, app, &t, vx, top, vw, body_h, &mut hits);
            }
            DocumentContent::Pdf(pdf) => {
                let max_s = render_pdf(c, pdf, app, &t, vx, top, vw, body_h, scroll, zoom, &app.search_query);
                app.set_max_scroll(max_s);
            }
            DocumentContent::Mail(mail) => {
                let max_s = render_mail(c, mail, &doc, &t, vx, top, vw, body_h, scroll, zoom, &app.search_query);
                app.set_max_scroll(max_s);
            }
            DocumentContent::Image(img) => {
                render_image_view(c, img, &t, vx, top, vw, body_h, zoom);
                app.set_max_scroll(0);
            }
            DocumentContent::Hex(hv) => {
                let max_s = render_hex_view(c, hv, &t, vx, top, vw, body_h, scroll);
                app.set_max_scroll(max_s);
            }
        }
    } else {
        render_welcome(c, &t, vx, top, vw, body_h, &mut hits);
    }

    c.clear_clip();
    render_status_bar(c, app, &t, w, h);

    if app.open_prompt {
        render_open_dialog(c, app, &t, w, h);
    }

    hits
}

fn draw_crisp_logo(c: &Canvas, x: i32, y: i32, size: i32, accent: Color, paper: Color) {
    // Minimal folded-corner sheet mark with crisp rule lines
    let w = size - 2;
    let h = size;
    let fold = (size / 3).max(4);
    c.fill_round_rect(x, y, w, h, 2, accent);
    let corner = vec![(x + w - fold, y), (x + w, y + fold), (x + w - fold, y + fold)];
    c.fill_poly(&corner, paper);
    c.draw_line(x + 3, y + h / 2, x + w - 4, y + h / 2, paper, 1);
    c.draw_line(x + 3, y + h / 2 + 4, x + w - 6, y + h / 2 + 4, paper, 1);
}

fn render_tab_bar(c: &mut Canvas, app: &AppState, t: &Theme, w: i32, hits: &mut Vec<HitRect>) {
    c.fill_rect(0, 0, w, TAB_BAR_H, t.tab_bar_bg);
    c.draw_line(0, TAB_BAR_H - 1, w, TAB_BAR_H - 1, t.border, 1);

    // Brand mark
    draw_crisp_logo(c, 12, 8, 17, t.accent, t.tab_bar_bg);
    c.draw_text(34, 22, "Crisp", 13, t.text, true, false, false);

    let mut tx = 86;
    let right_reserve = 92;
    let avail = (w - tx - right_reserve - 32).max(120);
    let tab_count = app.tabs.len().max(1);
    let tab_w = (avail / tab_count as i32).clamp(110, 210);

    for (i, tab) in app.tabs.iter().enumerate() {
        let active = i == app.active;
        let ty = 5;
        let th = TAB_BAR_H - 5;
        if active {
            c.fill_round_rect(tx, ty, tab_w, th + 3, 5, t.tab_active_bg);
            c.draw_line(tx, ty + 3, tx, TAB_BAR_H - 1, t.border, 1);
            c.draw_line(tx + tab_w - 1, ty + 3, tx + tab_w - 1, TAB_BAR_H - 1, t.border, 1);
            c.draw_line(tx + 4, ty, tx + tab_w - 5, ty, t.border, 1);
            // Active subtle format accent line inside top edge
            c.fill_rect(tx + 8, ty + 1, tab_w - 16, 2, tab.doc.format.accent());
        } else if i > 0 && i - 1 != app.active {
            c.draw_line(tx, ty + 6, tx, ty + th - 6, t.border, 1);
        }

        // Format dot
        c.fill_ellipse(tx + 10, ty + 11, 7, 7, tab.doc.format.accent());
        let label = &tab.doc.name;
        c.draw_text_clipped(
            tx + 22, ty + 19, tab_w - 46, label, 12,
            if active { t.text } else { t.text_muted }, active, false, false,
        );

        // Close × button
        let cx = tx + tab_w - 20;
        let cy = ty + 7;
        c.draw_text(cx + 3, cy + 12, "×", 13, t.text_subtle, false, false, false);
        hits.push(HitRect { x: cx, y: cy, w: 16, h: 16, action: HitAction::CloseTab(i) });
        hits.push(HitRect { x: tx, y: ty, w: tab_w - 20, h: th, action: HitAction::SelectTab(i) });

        tx += tab_w + 2;
    }

    // Open "+" button
    c.fill_round_rect(tx + 2, 7, 24, 21, 4, t.tab_hover_bg);
    c.draw_text(tx + 10, 22, "+", 14, t.text_muted, true, false, false);
    hits.push(HitRect { x: tx + 2, y: 7, w: 24, h: 21, action: HitAction::OpenPrompt });

    // Light / Dark theme toggle
    let bx = w - 80;
    c.fill_round_rect(bx, 6, 68, 22, 11, t.tab_active_bg);
    c.stroke_round_rect(bx, 6, 68, 22, 11, t.border);
    let mode_lbl = if t.dark { "Light" } else { "Dark" };
    c.fill_ellipse(bx + 8, 12, 9, 9, if t.dark { Color::hex(0xFBBF24) } else { Color::hex(0x334155) });
    c.draw_text(bx + 22, 21, mode_lbl, 11, t.text, true, false, false);
    hits.push(HitRect { x: bx, y: 6, w: 68, h: 22, action: HitAction::ToggleTheme });
}

fn render_toolbar(c: &mut Canvas, app: &AppState, t: &Theme, w: i32, hits: &mut Vec<HitRect>) {
    let y = TAB_BAR_H;
    c.fill_rect(0, y, w, TOOLBAR_H, t.chrome_bg);
    c.draw_line(0, y + TOOLBAR_H - 1, w, y + TOOLBAR_H - 1, t.border, 1);

    // Sidebar toggle
    let sbx = 10;
    let sby = y + 7;
    if app.show_sidebar {
        c.fill_round_rect(sbx, sby, 26, 24, 4, t.accent_soft);
    }
    c.stroke_round_rect(sbx + 5, sby + 5, 16, 14, 2, if app.show_sidebar { t.accent } else { t.text_muted });
    c.draw_line(sbx + 10, sby + 5, sbx + 10, sby + 18, if app.show_sidebar { t.accent } else { t.text_muted }, 1);
    hits.push(HitRect { x: sbx, y: sby, w: 26, h: 24, action: HitAction::ToggleSidebar });

    let mut x = 46;
    if let Some(doc) = app.active_doc() {
        // Format badge pill
        let flbl = doc.format.label();
        let fw = c.text_width(flbl, 10, true, false, false) + 14;
        c.fill_round_rect(x, y + 9, fw, 20, 4, doc.format.accent());
        c.draw_text(x + 7, y + 23, flbl, 10, t.badge_fg, true, false, false);
        x += fw + 12;

        // Unit navigation (pages / slides / sheets)
        let total = doc.unit_count();
        let cur = app.active_unit() + 1;
        if total > 1 || matches!(doc.content, DocumentContent::Pdf(_) | DocumentContent::Presentation(_)) {
            c.fill_round_rect(x, y + 7, 24, 24, 4, t.tab_hover_bg);
            c.draw_text(x + 8, y + 23, "‹", 15, t.text, true, false, false);
            hits.push(HitRect { x, y: y + 7, w: 24, h: 24, action: HitAction::PrevUnit });
            x += 28;

            let nav_txt = format!("{} / {}", cur, total);
            let nw = c.text_width(&nav_txt, 12, false, false, false) + 16;
            c.draw_text(x + 8, y + 23, &nav_txt, 12, t.text, false, false, false);
            x += nw + 4;

            c.fill_round_rect(x, y + 7, 24, 24, 4, t.tab_hover_bg);
            c.draw_text(x + 9, y + 23, "›", 15, t.text, true, false, false);
            hits.push(HitRect { x, y: y + 7, w: 24, h: 24, action: HitAction::NextUnit });
            x += 36;
        }

        // Zoom controls
        c.fill_round_rect(x, y + 7, 24, 24, 4, t.tab_hover_bg);
        c.draw_text(x + 8, y + 23, "−", 14, t.text, true, false, false);
        hits.push(HitRect { x, y: y + 7, w: 24, h: 24, action: HitAction::ZoomOut });
        x += 28;

        let zlbl = format!("{}%", (app.active_zoom() * 100.0).round() as i32);
        let zw = c.text_width(&zlbl, 12, false, false, false) + 12;
        c.draw_text(x + 6, y + 23, &zlbl, 12, t.text, false, false, false);
        hits.push(HitRect { x, y: y + 7, w: zw, h: 24, action: HitAction::ZoomReset });
        x += zw + 4;

        c.fill_round_rect(x, y + 7, 24, 24, 4, t.tab_hover_bg);
        c.draw_text(x + 7, y + 23, "+", 14, t.text, true, false, false);
        hits.push(HitRect { x, y: y + 7, w: 24, h: 24, action: HitAction::ZoomIn });
        x += 36;

        // PPT notes toggle
        if matches!(doc.content, DocumentContent::Presentation(_)) {
            let nw = 58;
            if app.show_notes {
                c.fill_round_rect(x, y + 7, nw, 24, 4, t.accent_soft);
            }
            c.stroke_round_rect(x, y + 7, nw, 24, 4, t.border);
            c.draw_text(x + 11, y + 23, "Notes", 11, if app.show_notes { t.accent } else { t.text_muted }, true, false, false);
            hits.push(HitRect { x, y: y + 7, w: nw, h: 24, action: HitAction::ToggleNotes });
            let _ = x + nw + 12;
        }
    } else {
        c.draw_text(x, y + 23, "Zero-bloat universal viewer · Microsoft 365 & PDF", 12, t.text_muted, false, false, false);
    }

    // Search box (right-aligned)
    let sw = 216.min((w / 4).max(130));
    let sx = w - sw - 12;
    let sy = y + 7;
    c.fill_round_rect(sx, sy, sw, 24, 5, t.paper_bg);
    c.stroke_round_rect(sx, sy, sw, 24, 5, if app.search_focused { t.accent } else { t.border });
    if app.search_query.is_empty() {
        c.draw_text(sx + 10, sy + 16, "Find in document…  Ctrl+F", 11, t.text_subtle, false, false, false);
    } else {
        let disp = if app.search_focused { format!("{}|", app.search_query) } else { app.search_query.clone() };
        c.draw_text_clipped(sx + 10, sy + 16, sw - 20, &disp, 11, t.text, false, false, false);
    }
    hits.push(HitRect { x: sx, y: sy, w: sw, h: 24, action: HitAction::FocusSearch });
}

fn render_sidebar(
    c: &mut Canvas,
    app: &AppState,
    t: &Theme,
    x: i32,
    y: i32,
    w: i32,
    h: i32,
    hits: &mut Vec<HitRect>,
) {
    c.fill_rect(x, y, w, h, t.sidebar_bg);
    c.draw_line(x + w - 1, y, x + w - 1, y + h, t.border, 1);
    c.set_clip(x, y, w - 1, h);

    let Some(doc) = app.active_doc() else { return };

    let header = match &doc.content {
        DocumentContent::Pdf(_) => "PAGES",
        DocumentContent::Presentation(_) => "SLIDES",
        DocumentContent::Spreadsheet(_) => "SHEETS",
        DocumentContent::Rich(_) => "OUTLINE",
        DocumentContent::Mail(_) => "DETAILS",
        _ => "INFO",
    };
    c.draw_text(x + 14, y + 22, header, 10, t.text_subtle, true, false, false);
    c.draw_line(x + 12, y + 30, x + w - 14, y + 30, t.border_soft, 1);

    let mut cy = y + 40;
    let cur_unit = app.active_unit();

    match &doc.content {
        DocumentContent::Pdf(pdf) => {
            for (i, pg) in pdf.pages.iter().enumerate() {
                if cy > y + h { break; }
                let active = i == cur_unit;
                let tw = 128;
                let th = ((tw as f32) * (pg.height / pg.width.max(1.0))).clamp(64.0, 170.0) as i32;
                let tx = x + (w - tw) / 2;
                if active {
                    c.fill_round_rect(tx - 6, cy - 5, tw + 12, th + 26, 6, t.accent_soft);
                    c.stroke_round_rect(tx - 6, cy - 5, tw + 12, th + 26, 6, t.accent);
                }
                c.fill_rect(tx, cy, tw, th, Color::rgb(255, 255, 255));
                c.stroke_rect(tx, cy, tw, th, t.border, 1);

                // Mini wireframe preview of PDF page ops
                let sc = tw as f32 / pg.width.max(1.0);
                for op in pg.ops.iter().take(80) {
                    match op {
                        DrawOp::FillRect { x: rx, y: ry, w: rw, h: rh, color } => {
                            let dx = tx + (rx * sc) as i32;
                            let dy = cy + (ry * sc) as i32;
                            let dw = ((rw * sc) as i32).max(1);
                            let dh = ((rh * sc) as i32).max(1);
                            c.fill_rect(dx, dy, dw.min(tw), dh.min(th), *color);
                        }
                        DrawOp::Text { x: rx, y: ry, size, text, .. } => {
                            let dx = tx + (rx * sc) as i32;
                            let dy = cy + (ry * sc) as i32;
                            let lw = ((text.len() as f32 * size * 0.45 * sc) as i32).clamp(6, tw - (dx - tx).max(0));
                            if dy >= cy + 2 && dy <= cy + th - 2 && dx >= tx && dx < tx + tw {
                                c.fill_rect(dx, dy - 2, lw.max(2), 2, Color::hex(0x64748B));
                            }
                        }
                        _ => {}
                    }
                }
                let lbl = format!("{}", i + 1);
                let lw = c.text_width(&lbl, 11, active, false, false);
                c.draw_text(tx + (tw - lw) / 2, cy + th + 15, &lbl, 11, if active { t.accent } else { t.text_muted }, active, false, false);
                hits.push(HitRect { x: tx - 6, y: cy - 5, w: tw + 12, h: th + 26, action: HitAction::SelectPage(i) });
                cy += th + 32;
            }
        }
        DocumentContent::Presentation(deck) => {
            for (i, slide) in deck.slides.iter().enumerate() {
                if cy > y + h { break; }
                let active = i == cur_unit;
                let tw = 148;
                let th = ((tw as f32) * (deck.height / deck.width.max(1.0))).clamp(60.0, 110.0) as i32;
                let tx = x + 36;
                if active {
                    c.fill_round_rect(tx - 5, cy - 4, tw + 10, th + 8, 5, t.accent_soft);
                    c.stroke_round_rect(tx - 5, cy - 4, tw + 10, th + 8, 5, t.accent);
                }
                c.draw_text(x + 12, cy + 16, &format!("{}", i + 1), 11, if active { t.accent } else { t.text_subtle }, active, false, false);
                let sbg = slide.bg.unwrap_or(Color::rgb(255, 255, 255));
                c.fill_rect(tx, cy, tw, th, sbg);
                c.stroke_rect(tx, cy, tw, th, t.border, 1);

                let sc = tw as f32 / deck.width.max(1.0);
                for sh in slide.shapes.iter().take(32) {
                    let sx = tx + (sh.x * sc) as i32;
                    let sy = cy + (sh.y * sc) as i32;
                    let sw = ((sh.w * sc) as i32).max(2);
                    let shh = ((sh.h * sc) as i32).max(2);
                    if let Some(f) = sh.fill {
                        c.fill_rect(sx, sy, sw, shh, f);
                    } else if !sh.paras.is_empty() {
                        c.fill_rect(sx, sy + 2, sw.min(tw - 10).max(8), 4, Color::hex(0x64748B));
                    }
                }
                hits.push(HitRect { x: x + 6, y: cy - 4, w: w - 12, h: th + 8, action: HitAction::SelectSlide(i) });
                cy += th + 16;
            }
        }
        DocumentContent::Spreadsheet(wb) => {
            for (i, sh) in wb.sheets.iter().enumerate() {
                let active = i == cur_unit;
                if active {
                    c.fill_round_rect(x + 8, cy, w - 16, 28, 5, t.accent_soft);
                }
                c.fill_rect(x + 16, cy + 10, 8, 8, if active { doc.format.accent() } else { t.text_subtle });
                c.draw_text_clipped(x + 30, cy + 18, w - 50, &sh.name, 12, if active { t.accent } else { t.text }, active, false, false);
                hits.push(HitRect { x: x + 8, y: cy, w: w - 16, h: 28, action: HitAction::SelectSheet(i) });
                cy += 32;
            }
        }
        DocumentContent::Rich(rd) => {
            if rd.outline.is_empty() {
                render_meta_list(c, doc, t, x + 14, cy, w - 28);
            } else {
                for item in rd.outline.iter().take(40) {
                    if cy > y + h - 10 { break; }
                    let ind = ((item.level.saturating_sub(1)) as i32) * 12;
                    c.draw_text_clipped(
                        x + 14 + ind, cy + 13, w - 28 - ind, &item.title,
                        if item.level == 1 { 12 } else { 11 },
                        if item.level == 1 { t.text } else { t.text_muted },
                        item.level == 1, false, false,
                    );
                    hits.push(HitRect { x: x + 8, y: cy, w: w - 16, h: 22, action: HitAction::JumpOutline(item.target) });
                    cy += 22;
                }
            }
        }
        _ => {
            render_meta_list(c, doc, t, x + 14, cy, w - 28);
        }
    }

    c.clear_clip();
}

fn render_meta_list(c: &mut Canvas, doc: &Document, t: &Theme, x: i32, mut y: i32, max_w: i32) {
    let mut rows = vec![
        ("Format", doc.format.family().to_string()),
        ("Size", fmt_bytes(doc.meta.file_size)),
        ("Parse", format!("{:.2} ms", doc.meta.parse_us as f64 / 1000.0)),
    ];
    if let Some(a) = &doc.meta.author { rows.push(("Author", a.clone())); }
    if let Some(s) = &doc.meta.subject { rows.push(("Subject", s.clone())); }
    if let Some(p) = &doc.meta.producer { rows.push(("Producer", p.clone())); }
    for (k, v) in rows {
        c.draw_text(x, y + 10, k, 10, t.text_subtle, true, false, false);
        c.draw_text_clipped(x, y + 25, max_w, &v, 11, t.text, false, false, false);
        y += 38;
    }
}

fn render_rich_doc(
    c: &mut Canvas,
    rd: &RichDoc,
    _doc: &Document,
    t: &Theme,
    vx: i32,
    vy: i32,
    vw: i32,
    vh: i32,
    scroll: i32,
    zoom: f32,
    query: &str,
) -> i32 {
    let page_w = ((740.0 * zoom).round() as i32).min(vw - 48).max(320);
    let px = vx + (vw - page_w) / 2;
    let margin_x = (56.0 * zoom).round() as i32;
    let content_w = (page_w - margin_x * 2).max(180);

    let y_start = vy + 24 - scroll;
    let mut cur_y = y_start + 46;

    // Paper background (generous height covering viewport)
    c.fill_rect(px + 3, y_start + 4, page_w, vh + scroll + 600, t.paper_shadow);
    c.fill_rect(px, y_start, page_w, vh + scroll + 600, t.paper_bg);
    c.stroke_rect(px, y_start, page_w, vh + scroll + 600, t.border_soft, 1);

    if let Some(hdr) = &rd.header {
        c.draw_text_clipped(px + margin_x, y_start + 24, content_w, hdr, 10, t.paper_muted, false, false, false);
        c.draw_line(px + margin_x, y_start + 32, px + margin_x + content_w, y_start + 32, t.border_soft, 1);
    }

    let q_low = query.to_ascii_lowercase();
    for block in &rd.blocks {
        match block {
            Block::Heading { level, runs, .. } => {
                let sz = match level {
                    1 => (26.0 * zoom) as i32,
                    2 => (19.0 * zoom) as i32,
                    3 => (15.5 * zoom) as i32,
                    _ => (13.5 * zoom) as i32,
                };
                if *level == 1 { cur_y += 6; } else { cur_y += 14; }
                let text: String = runs.iter().map(|r| r.text.as_str()).collect();
                let fg = runs.first().and_then(|r| r.style.color).map(|cl| adapt_fg(cl, t)).unwrap_or(t.paper_text);
                cur_y = draw_wrapped_text(c, px + margin_x, cur_y, content_w, &text, sz, fg, true, false, false, &q_low, t, vy, vy + vh);
                if *level == 1 {
                    c.fill_rect(px + margin_x, cur_y - 2, content_w, 2, t.accent);
                    cur_y += 12;
                } else {
                    cur_y += 6;
                }
            }
            Block::Paragraph { runs, indent, .. } => {
                let ind = (indent * zoom) as i32;
                let sz = (13.5 * zoom) as i32;
                cur_y = draw_runs_wrapped(c, px + margin_x + ind, cur_y, content_w - ind, runs, sz, t, &q_low, vy, vy + vh);
                cur_y += 10;
            }
            Block::ListItem { ordered, index, depth, runs } => {
                let ind = 18 + (*depth as i32) * 18;
                let sz = (13.0 * zoom) as i32;
                let marker = if *ordered { format!("{}.", index) } else { "•".to_string() };
                if cur_y >= vy - 30 && cur_y <= vy + vh + 30 {
                    c.draw_text(px + margin_x + ind - 14, cur_y + sz, &marker, sz, t.accent, true, false, false);
                }
                cur_y = draw_runs_wrapped(c, px + margin_x + ind, cur_y, content_w - ind, runs, sz, t, &q_low, vy, vy + vh);
                cur_y += 5;
            }
            Block::Quote { runs } => {
                let start_y = cur_y;
                let sz = (13.0 * zoom) as i32;
                cur_y = draw_runs_wrapped(c, px + margin_x + 18, cur_y + 2, content_w - 22, runs, sz, t, &q_low, vy, vy + vh);
                c.fill_rect(px + margin_x + 4, start_y, 3, (cur_y - start_y).max(14), t.accent);
                cur_y += 12;
            }
            Block::CodeBlock { text, .. } => {
                let sz = (11.5 * zoom).max(10.0) as i32;
                let line_h = sz + 6;
                let lines: Vec<&str> = text.lines().collect();
                let bh = lines.len().max(1) as i32 * line_h + 18;
                if cur_y + bh >= vy && cur_y <= vy + vh {
                    c.fill_round_rect(px + margin_x, cur_y, content_w, bh, 5, t.code_bg);
                    c.stroke_round_rect(px + margin_x, cur_y, content_w, bh, 5, t.border_soft);
                    for (li, line) in lines.iter().enumerate() {
                        let ly = cur_y + 12 + li as i32 * line_h + sz - 2;
                        if ly >= vy - 20 && ly <= vy + vh + 20 {
                            c.draw_text_clipped(px + margin_x + 12, ly, content_w - 24, line, sz, t.paper_text, false, false, true);
                        }
                    }
                }
                cur_y += bh + 12;
            }
            Block::Table { rows, col_widths } => {
                cur_y = draw_table(c, px + margin_x, cur_y, content_w, rows, col_widths, zoom, t, vy, vy + vh);
                cur_y += 14;
            }
            Block::Rule => {
                c.draw_line(px + margin_x, cur_y + 4, px + margin_x + content_w, cur_y + 4, t.border, 1);
                cur_y += 16;
            }
            Block::PageBreak => {
                c.draw_line(px + margin_x, cur_y + 10, px + margin_x + content_w, cur_y + 10, t.border, 1);
                c.draw_text(px + margin_x + content_w / 2 - 28, cur_y + 22, "Page Break", 9, t.text_subtle, false, false, false);
                cur_y += 32;
            }
            Block::Image { width, height, alt, data } => {
                let aspect = (*height as f32 / (*width).max(1) as f32).clamp(0.25, 1.5);
                let dw = (content_w.min(480) as f32 * zoom.min(1.2)) as i32;
                let dh = ((dw as f32 * aspect) as i32).clamp(60, 340);
                if cur_y + dh >= vy && cur_y <= vy + vh {
                    if let Some(im) = data {
                        c.draw_image(im, px + margin_x, cur_y, dw, dh, t.paper_bg);
                        c.stroke_rect(px + margin_x, cur_y, dw, dh, t.border_soft, 1);
                    } else {
                        c.fill_round_rect(px + margin_x, cur_y, dw, dh, 4, t.code_bg);
                        c.stroke_round_rect(px + margin_x, cur_y, dw, dh, 4, t.border);
                        c.draw_text_clipped(px + margin_x + 12, cur_y + dh / 2 + 4, dw - 24, alt, 11, t.paper_muted, false, false, false);
                    }
                }
                cur_y += dh + 14;
            }
        }
    }

    let total_h = (cur_y - y_start) + 60;
    (total_h - vh).max(0)
}

fn draw_table(
    c: &mut Canvas,
    x: i32,
    mut y: i32,
    w: i32,
    rows: &[Vec<TableCell>],
    col_widths: &[f32],
    zoom: f32,
    t: &Theme,
    clip_top: i32,
    clip_bot: i32,
) -> i32 {
    let cols = rows.iter().map(|r| r.len()).max().unwrap_or(1).max(1);
    let widths: Vec<i32> = if col_widths.len() >= cols && col_widths[..cols].iter().sum::<f32>() > 1.0 {
        let sum: f32 = col_widths[..cols].iter().sum();
        let mut acc = 0i32;
        (0..cols)
            .map(|i| {
                if i == cols - 1 {
                    (w - acc).max(24)
                } else {
                    let cw = ((col_widths[i] / sum) * w as f32).round() as i32;
                    acc += cw;
                    cw.max(24)
                }
            })
            .collect()
    } else {
        let cw = w / cols as i32;
        (0..cols)
            .map(|i| if i == cols - 1 { w - i as i32 * cw } else { cw })
            .collect()
    };
    let sz = (12.0 * zoom).clamp(9.0, 18.0) as i32;
    let row_h = (sz + 14).max(24);

    for (ri, row) in rows.iter().enumerate() {
        if y + row_h >= clip_top && y <= clip_bot {
            let is_hdr = ri == 0 || row.first().map(|cl| cl.is_header).unwrap_or(false);
            let bg = if is_hdr {
                t.cell_header_bg
            } else if ri % 2 == 0 {
                t.cell_alt_bg
            } else {
                t.paper_bg
            };
            c.fill_rect(x, y, w, row_h, bg);
            let mut cx = x;
            for (ci, cell) in row.iter().enumerate() {
                let cw = *widths.get(ci).unwrap_or(&(w / cols as i32));
                if let Some(cbg) = cell.bg {
                    if !t.dark || cbg.luminance() < 0.85 {
                        c.fill_rect(cx, y, cw, row_h, cbg);
                    }
                }
                c.stroke_rect(cx, y, cw, row_h, t.grid_line, 1);
                let txt = cell.text();
                c.draw_text_clipped(cx + 8, y + row_h / 2 + sz / 3 + 1, cw - 14, &txt, sz, t.paper_text, is_hdr, false, false);
                cx += cw;
            }
        }
        y += row_h;
    }
    y
}

fn render_spreadsheet(
    c: &mut Canvas,
    wb: &Workbook,
    app: &mut AppState,
    t: &Theme,
    vx: i32,
    vy: i32,
    vw: i32,
    vh: i32,
    hits: &mut Vec<HitRect>,
) {
    let sheet_idx = app.active_unit().min(wb.sheets.len().saturating_sub(1));
    let Some(sheet) = wb.sheets.get(sheet_idx) else { return };
    let zoom = app.active_zoom();

    // Formula bar
    c.fill_rect(vx, vy, vw, FORMULA_BAR_H, t.chrome_bg);
    c.draw_line(vx, vy + FORMULA_BAR_H - 1, vx + vw, vy + FORMULA_BAR_H - 1, t.border, 1);
    let (sel_r, sel_c) = app.sel_cell;
    let cref = format!("{}{}", col_letter(sel_c), sel_r + 1);
    c.draw_text(vx + 12, vy + 17, &cref, 11, t.text, true, false, true);
    c.draw_line(vx + 56, vy + 4, vx + 56, vy + FORMULA_BAR_H - 4, t.border, 1);
    c.draw_text(vx + 66, vy + 17, "fx", 11, t.text_subtle, false, true, true);
    let fval = sheet
        .rows
        .get(sel_r)
        .and_then(|r| r.get(sel_c))
        .map(|cell| cell.formula.as_deref().unwrap_or(&cell.display))
        .unwrap_or("");
    c.draw_text_clipped(vx + 88, vy + 17, vw - 104, fval, 11, t.text, false, false, false);

    // Grid region
    let gx = vx;
    let gy = vy + FORMULA_BAR_H;
    let gh = (vh - FORMULA_BAR_H - SHEET_BAR_H).max(60);
    let row_hdr_w = 46;
    let col_hdr_h = 24;
    let row_h = (23.0 * zoom).clamp(18.0, 42.0) as i32;
    let sz = (12.0 * zoom).clamp(9.0, 18.0) as i32;

    c.set_clip(gx, gy, vw, gh);
    c.fill_rect(gx, gy, vw, gh, t.paper_bg);

    let scroll_y = app.active_scroll();
    let scroll_x = app.scroll_x;
    let first_row = (scroll_y / row_h).max(0) as usize;
    let vis_rows = (gh / row_h) as usize + 3;
    let total_cols = sheet.max_cols.max(12);

    // Corner box
    c.fill_rect(gx, gy, row_hdr_w, col_hdr_h, t.cell_header_bg);
    c.stroke_rect(gx, gy, row_hdr_w, col_hdr_h, t.grid_line, 1);

    let q_low = app.search_query.to_ascii_lowercase();

    // Draw column headers + cells
    let mut cx = gx + row_hdr_w - scroll_x;
    for col in 0..total_cols {
        let cw = (sheet.col_widths.get(col).copied().unwrap_or(96.0) * zoom) as i32;
        if cx + cw >= gx + row_hdr_w && cx <= gx + vw {
            c.fill_rect(cx, gy, cw, col_hdr_h, if col == sel_c { t.cell_sel_bg } else { t.cell_header_bg });
            c.stroke_rect(cx, gy, cw, col_hdr_h, t.grid_line, 1);
            let cl = col_letter(col);
            let lw = c.text_width(&cl, 11, true, false, false);
            c.draw_text(cx + (cw - lw) / 2, gy + 16, &cl, 11, if col == sel_c { t.accent } else { t.text_muted }, true, false, false);

            for off_r in 0..vis_rows {
                let ri = first_row + off_r;
                if ri >= sheet.rows.len().max(40) { break; }
                let ry = gy + col_hdr_h + off_r as i32 * row_h;
                if ry > gy + gh { break; }

                let cell = sheet.rows.get(ri).and_then(|r| r.get(col));
                let is_sel = ri == sel_r && col == sel_c;
                let mut bg = if is_sel {
                    t.cell_sel_bg
                } else if ri == 0 && sheet.frozen_rows > 0 {
                    t.cell_header_bg
                } else if ri % 2 == 1 {
                    t.cell_alt_bg
                } else {
                    t.paper_bg
                };
                if let Some(cl) = cell {
                    if let Some(cbg) = cl.style.bg {
                        if !t.dark || cbg.luminance() < 0.85 {
                            bg = cbg;
                        }
                    }
                    if !q_low.is_empty() && cl.display.to_ascii_lowercase().contains(&q_low) {
                        bg = t.search_hl;
                    }
                }
                c.fill_rect(cx, ry, cw, row_h, bg);
                c.stroke_rect(cx, ry, cw, row_h, if is_sel { t.accent } else { t.grid_line }, if is_sel { 2 } else { 1 });

                if let Some(cl) = cell {
                    if !cl.display.is_empty() {
                        let fg = cl.style.fg.map(|fc| adapt_fg(fc, t)).unwrap_or_else(|| {
                            if cl.kind == CellKind::Error { Color::hex(0xDC2626) }
                            else if cl.kind == CellKind::Bool { t.accent }
                            else { t.paper_text }
                        });
                        let tw = c.text_width(&cl.display, sz, cl.style.bold, cl.style.italic, false).min(cw - 12);
                        let tx = match cl.style.align {
                            Align::Right => cx + cw - tw - 7,
                            Align::Center => cx + (cw - tw) / 2,
                            _ => cx + 7,
                        };
                        c.draw_text_clipped(tx, ry + row_h / 2 + sz / 3 + 1, cw - 12, &cl.display, sz, fg, cl.style.bold, cl.style.italic, false);
                    }
                }
                hits.push(HitRect { x: cx, y: ry, w: cw, h: row_h, action: HitAction::SelectCell(ri, col) });
            }
        }
        cx += cw;
        if cx > gx + vw { break; }
    }

    // Sticky row headers
    for off_r in 0..vis_rows {
        let ri = first_row + off_r;
        if ri >= sheet.rows.len().max(40) { break; }
        let ry = gy + col_hdr_h + off_r as i32 * row_h;
        if ry > gy + gh { break; }
        c.fill_rect(gx, ry, row_hdr_w, row_h, if ri == sel_r { t.cell_sel_bg } else { t.cell_header_bg });
        c.stroke_rect(gx, ry, row_hdr_w, row_h, t.grid_line, 1);
        let rl = format!("{}", ri + 1);
        let lw = c.text_width(&rl, 10, false, false, true);
        c.draw_text(gx + (row_hdr_w - lw) / 2, ry + row_h / 2 + 4, &rl, 10, if ri == sel_r { t.accent } else { t.text_subtle }, ri == sel_r, false, true);
    }

    let max_s = ((sheet.rows.len() as i32 + 4) * row_h - gh).max(0);
    app.set_max_scroll(max_s);

    // Bottom sheet tab strip
    c.set_clip(vx, vy + vh - SHEET_BAR_H, vw, SHEET_BAR_H);
    let sy = vy + vh - SHEET_BAR_H;
    c.fill_rect(vx, sy, vw, SHEET_BAR_H, t.tab_bar_bg);
    c.draw_line(vx, sy, vx + vw, sy, t.border, 1);
    let mut sx = vx + 10;
    for (i, sh) in wb.sheets.iter().enumerate() {
        let sw = c.text_width(&sh.name, 11, i == sheet_idx, false, false) + 24;
        if i == sheet_idx {
            c.fill_rect(sx, sy, sw, SHEET_BAR_H, t.paper_bg);
            c.fill_rect(sx, sy, sw, 2, Color::hex(0x047857));
            c.draw_line(sx, sy, sx, sy + SHEET_BAR_H, t.border, 1);
            c.draw_line(sx + sw, sy, sx + sw, sy + SHEET_BAR_H, t.border, 1);
        }
        c.draw_text(sx + 12, sy + 18, &sh.name, 11, if i == sheet_idx { t.text } else { t.text_muted }, i == sheet_idx, false, false);
        hits.push(HitRect { x: sx, y: sy, w: sw, h: SHEET_BAR_H, action: HitAction::SelectSheet(i) });
        sx += sw + 2;
    }
    c.clear_clip();
}

fn render_presentation(
    c: &mut Canvas,
    deck: &Deck,
    app: &mut AppState,
    t: &Theme,
    vx: i32,
    vy: i32,
    vw: i32,
    vh: i32,
    _hits: &mut Vec<HitRect>,
) {
    let idx = app.active_unit().min(deck.slides.len().saturating_sub(1));
    let Some(slide) = deck.slides.get(idx) else { return };
    app.set_max_scroll(0);

    let notes_h = if app.show_notes && !slide.notes.trim().is_empty() { 82 } else { 0 };
    let stage_h = (vh - notes_h).max(160);
    let pad = 32;
    let fit_w = (vw - pad * 2) as f32 / deck.width.max(1.0);
    let fit_h = (stage_h - pad * 2) as f32 / deck.height.max(1.0);
    let scale = fit_w.min(fit_h) * app.active_zoom().clamp(0.5, 2.0);
    let sw = (deck.width * scale) as i32;
    let sh = (deck.height * scale) as i32;
    let sx = vx + (vw - sw) / 2;
    let sy = vy + (stage_h - sh) / 2;

    c.fill_rect(sx + 4, sy + 5, sw, sh, t.paper_shadow);
    let sbg = slide.bg.unwrap_or(Color::rgb(255, 255, 255));
    c.fill_rect(sx, sy, sw, sh, sbg);
    c.stroke_rect(sx, sy, sw, sh, t.border, 1);

    for shape in &slide.shapes {
        let rx = sx + (shape.x * scale) as i32;
        let ry = sy + (shape.y * scale) as i32;
        let rw = (shape.w * scale) as i32;
        let rh = (shape.h * scale) as i32;

        match shape.kind {
            ShapeKind::RoundRect => {
                if let Some(f) = shape.fill { c.fill_round_rect(rx, ry, rw, rh, 10, f); }
                if let Some(st) = shape.stroke { c.stroke_round_rect(rx, ry, rw, rh, 10, st); }
            }
            ShapeKind::Ellipse => {
                if let Some(f) = shape.fill { c.fill_ellipse(rx, ry, rw, rh, f); }
                if let Some(st) = shape.stroke { c.stroke_ellipse(rx, ry, rw, rh, st, (shape.stroke_w * scale) as i32); }
            }
            ShapeKind::Line => {
                let st = shape.stroke.unwrap_or(t.border);
                c.draw_line(rx, ry, rx + rw, ry + rh, st, (shape.stroke_w * scale).max(1.0) as i32);
            }
            ShapeKind::Image => {
                if let Some(im) = &shape.image {
                    c.draw_image(im, rx, ry, rw, rh, sbg);
                } else {
                    c.fill_rect(rx, ry, rw, rh, t.code_bg);
                    c.stroke_rect(rx, ry, rw, rh, t.border, 1);
                }
            }
            ShapeKind::Table => {
                if let Some(rows) = &shape.table {
                    draw_table(c, rx, ry, rw.max(100), rows, &[], scale, &Theme::light(), vy, vy + stage_h);
                }
            }
            _ => {
                if let Some(f) = shape.fill { c.fill_rect(rx, ry, rw, rh, f); }
                if let Some(st) = shape.stroke { c.stroke_rect(rx, ry, rw, rh, st, (shape.stroke_w * scale).max(1.0) as i32); }
            }
        }

        if !shape.paras.is_empty() {
            let mut ty = ry + (10.0 * scale) as i32;
            let tx_pad = (12.0 * scale) as i32;
            let light_bg = shape.fill.unwrap_or(sbg).luminance() > 0.45;
            for p in &shape.paras {
                let base_sz = p.runs.first().map(|r| if r.style.size > 0.0 { r.style.size } else { 18.0 }).unwrap_or(18.0);
                let sz = (base_sz * scale).clamp(9.0, 56.0) as i32;
                let bold = p.runs.first().map(|r| r.style.bold).unwrap_or(false);
                let italic = p.runs.first().map(|r| r.style.italic).unwrap_or(false);
                let fg = p.runs.first().and_then(|r| r.style.color).unwrap_or(if light_bg { Color::hex(0x181B1F) } else { Color::hex(0xFFFFFF) });
                let mut text = p.plain_text();
                if let Some(b) = &p.bullet {
                    text = format!("{}  {}", b, text);
                }
                let ind = (p.indent * scale) as i32;
                let avail_w = (rw - tx_pad * 2 - ind).max(40);
                if p.align == Align::Center {
                    let tw = c.text_width(&text, sz, bold, italic, false).min(avail_w);
                    c.draw_text_clipped(rx + (rw - tw) / 2, ty + sz, avail_w, &text, sz, fg, bold, italic, false);
                    ty += sz + (10.0 * scale) as i32;
                } else {
                    ty = draw_wrapped_text(c, rx + tx_pad + ind, ty, avail_w, &text, sz, fg, bold, italic, false, "", t, vy, vy + stage_h);
                    ty += (6.0 * scale) as i32;
                }
            }
        }
    }

    if notes_h > 0 {
        let ny = vy + vh - notes_h;
        c.fill_rect(vx, ny, vw, notes_h, t.chrome_bg);
        c.draw_line(vx, ny, vx + vw, ny, t.border, 1);
        c.draw_text(vx + 20, ny + 18, "SPEAKER NOTES", 10, t.text_subtle, true, false, false);
        draw_wrapped_text(c, vx + 20, ny + 26, vw - 40, &slide.notes, 12, t.text, false, false, false, "", t, ny, vy + vh);
    }
}

fn render_pdf(
    c: &mut Canvas,
    pdf: &PdfDoc,
    app: &AppState,
    t: &Theme,
    vx: i32,
    vy: i32,
    vw: i32,
    vh: i32,
    scroll: i32,
    zoom: f32,
    query: &str,
) -> i32 {
    let gap = 24;
    let base_scale = ((vw - 64) as f32 / pdf.pages.first().map(|p| p.width).unwrap_or(612.0).max(1.0)).min(1.45);
    let scale = base_scale * zoom;
    let mut y = vy + 20 - scroll;
    let q_low = query.to_ascii_lowercase();
    let _ = app;

    for pg in &pdf.pages {
        let pw = (pg.width * scale) as i32;
        let ph = (pg.height * scale) as i32;
        let px = vx + (vw - pw) / 2;

        if y + ph >= vy - 40 && y <= vy + vh + 40 {
            c.fill_rect(px + 3, y + 4, pw, ph, t.paper_shadow);
            c.fill_rect(px, y, pw, ph, Color::rgb(255, 255, 255));
            c.stroke_rect(px, y, pw, ph, t.border, 1);

            for op in &pg.ops {
                match op {
                    DrawOp::FillRect { x, y: oy, w, h, color } => {
                        c.fill_rect(px + (x * scale) as i32, y + (oy * scale) as i32, ((w * scale) as i32).max(1), ((h * scale) as i32).max(1), *color);
                    }
                    DrawOp::StrokeRect { x, y: oy, w, h, color, width } => {
                        c.stroke_rect(px + (x * scale) as i32, y + (oy * scale) as i32, ((w * scale) as i32).max(1), ((h * scale) as i32).max(1), *color, (width * scale).max(1.0) as i32);
                    }
                    DrawOp::Line { x1, y1, x2, y2, color, width } => {
                        c.draw_line(
                            px + (x1 * scale) as i32, y + (y1 * scale) as i32,
                            px + (x2 * scale) as i32, y + (y2 * scale) as i32,
                            *color, (width * scale).max(1.0) as i32,
                        );
                    }
                    DrawOp::PolyLine { pts, color, width, closed, fill } => {
                        let ip: Vec<(i32, i32)> = pts.iter().map(|&(a, b)| (px + (a * scale) as i32, y + (b * scale) as i32)).collect();
                        if let Some(fc) = fill {
                            c.fill_poly(&ip, *fc);
                        }
                        if *width > 0.0 {
                            c.stroke_poly(&ip, *color, (*width * scale).max(1.0) as i32, *closed);
                        }
                    }
                    DrawOp::Text { x, y: oy, size, text, color, bold, italic } => {
                        let sz = (size * scale).clamp(8.0, 72.0) as i32;
                        let tx = px + (x * scale) as i32;
                        let ty = y + (oy * scale) as i32;
                        if !q_low.is_empty() && text.to_ascii_lowercase().contains(&q_low) {
                            let hw = c.text_width(text, sz, *bold, *italic, false);
                            c.fill_rect(tx - 2, ty - sz, hw + 4, sz + 4, Color::hex(0xFDE68A));
                        }
                        c.draw_text(tx, ty, text, sz, *color, *bold, *italic, false);
                    }
                    DrawOp::ImageBox { x, y: oy, w, h, label, data } => {
                        let rx = px + (x * scale) as i32;
                        let ry = y + (oy * scale) as i32;
                        let rw = (w * scale) as i32;
                        let rh = (h * scale) as i32;
                        if let Some(im) = data {
                            c.draw_image(im, rx, ry, rw, rh, Color::rgb(255, 255, 255));
                        } else {
                            c.fill_rect(rx, ry, rw, rh, Color::hex(0xF3F4F6));
                            c.stroke_rect(rx, ry, rw, rh, Color::hex(0xD1D5DB), 1);
                            c.draw_text_clipped(rx + 6, ry + rh / 2 + 4, rw - 12, label, 10, Color::hex(0x6B7280), false, false, false);
                        }
                    }
                }
            }
        }
        y += ph + gap;
    }

    let total_h = (y + scroll - vy) + 20;
    (total_h - vh).max(0)
}

fn render_mail(
    c: &mut Canvas,
    mail: &MailDoc,
    doc: &Document,
    t: &Theme,
    vx: i32,
    vy: i32,
    vw: i32,
    vh: i32,
    scroll: i32,
    zoom: f32,
    query: &str,
) -> i32 {
    let mut rd = RichDoc::default();
    rd.blocks.push(Block::Heading { level: 1, runs: vec![Run::plain(&mail.subject)], align: Align::Left });
    for (k, v) in &mail.headers {
        rd.blocks.push(Block::Paragraph {
            runs: vec![
                Run::styled(format!("{}:  ", k), RunStyle { bold: true, color: Some(t.paper_muted), ..Default::default() }),
                Run::plain(v),
            ],
            align: Align::Left,
            indent: 0.0,
        });
    }
    rd.blocks.push(Block::Rule);
    if !mail.attachments.is_empty() {
        let names: Vec<String> = mail.attachments.iter().map(|a| format!("📎 {} ({})", a.name, fmt_bytes(a.size as u64))).collect();
        rd.blocks.push(Block::Quote { runs: vec![Run::plain(names.join("   ·   "))] });
    }
    rd.blocks.extend(mail.body.clone());
    render_rich_doc(c, &rd, doc, t, vx, vy, vw, vh, scroll, zoom, query)
}

fn render_image_view(c: &mut Canvas, img: &RgbaImage, t: &Theme, vx: i32, vy: i32, vw: i32, vh: i32, zoom: f32) {
    let fit = ((vw - 60) as f32 / img.width.max(1) as f32).min((vh - 60) as f32 / img.height.max(1) as f32).min(2.0);
    let sc = fit * zoom;
    let dw = (img.width as f32 * sc) as i32;
    let dh = (img.height as f32 * sc) as i32;
    let dx = vx + (vw - dw) / 2;
    let dy = vy + (vh - dh) / 2;
    c.fill_rect(dx + 3, dy + 4, dw, dh, t.paper_shadow);
    c.draw_image(img, dx, dy, dw, dh, t.paper_bg);
    c.stroke_rect(dx, dy, dw, dh, t.border, 1);
}

fn render_hex_view(c: &mut Canvas, hv: &HexView, t: &Theme, vx: i32, vy: i32, vw: i32, vh: i32, scroll: i32) -> i32 {
    let mut y = vy + 28 - scroll;
    c.draw_text(vx + 28, y, &hv.description, 14, t.text, true, false, false);
    y += 28;
    if !hv.strings.is_empty() {
        c.draw_text(vx + 28, y, "EXTRACTED STRINGS", 10, t.text_subtle, true, false, false);
        y += 18;
        for s in hv.strings.iter().take(40) {
            c.draw_text_clipped(vx + 28, y, vw - 56, s, 12, t.text, false, false, true);
            y += 18;
        }
        y += 16;
    }
    c.draw_text(vx + 28, y, "HEX DUMP", 10, t.text_subtle, true, false, false);
    y += 18;
    for line in &hv.hex_lines {
        if y >= vy - 20 && y <= vy + vh + 20 {
            c.draw_text(vx + 28, y, line, 11, t.text_muted, false, false, true);
        }
        y += 17;
    }
    ((y + scroll - vy) - vh + 40).max(0)
}

fn render_welcome(c: &mut Canvas, t: &Theme, vx: i32, vy: i32, vw: i32, vh: i32, hits: &mut Vec<HitRect>) {
    let cx = vx + vw / 2;
    let cy = vy + vh / 2 - 40;
    draw_crisp_logo(c, cx - 22, cy - 82, 44, t.accent, t.desk_bg);

    let title = "Crisp";
    let tw = c.text_width(title, 34, true, false, false);
    c.draw_text(cx - tw / 2, cy - 2, title, 34, t.text, true, false, false);

    let sub = "Every Microsoft 365 & PDF document — opened in a millisecond.";
    let sw = c.text_width(sub, 14, false, false, false);
    c.draw_text(cx - sw / 2, cy + 28, sub, 14, t.text_muted, false, false, false);

    // Primary Open button
    let bw = 186;
    let bh = 38;
    let bx = cx - bw / 2;
    let by = cy + 54;
    c.fill_round_rect(bx, by, bw, bh, 7, t.accent);
    let ol = "Open Document   Ctrl+O";
    let ow = c.text_width(ol, 12, true, false, false);
    c.draw_text(bx + (bw - ow) / 2, by + 23, ol, 12, Color::rgb(255, 255, 255), true, false, false);
    hits.push(HitRect { x: bx, y: by, w: bw, h: bh, action: HitAction::OpenPrompt });

    // Format family chips
    let chips: &[(&str, u32)] = &[
        ("PDF / XPS", 0xB91C1C),
        ("DOCX / DOC / RTF", 0x1D4ED8),
        ("XLSX / XLS / CSV", 0x047857),
        ("PPTX / PPT / ODP", 0xC2410C),
        ("MSG / EML / ICS", 0x0F766E),
        ("ODT / MD / VSDX", 0x4338CA),
    ];
    let gap = 10;
    let total_w: i32 = chips.iter().map(|(l, _)| c.text_width(l, 11, true, false, false) + 22).sum::<i32>() + (chips.len() as i32 - 1) * gap;
    let mut fx = cx - total_w / 2;
    let fy = by + 62;
    for &(label, hex) in chips {
        let cw = c.text_width(label, 11, true, false, false) + 22;
        c.fill_round_rect(fx, fy, cw, 26, 13, t.chrome_bg);
        c.stroke_round_rect(fx, fy, cw, 26, 13, t.border);
        c.fill_ellipse(fx + 9, fy + 10, 6, 6, Color::hex(hex));
        c.draw_text(fx + 19, fy + 17, label, 10, t.text_muted, true, false, false);
        fx += cw + gap;
    }

    let hint = "Zero crates.io deps · Native X11/Xft · 0.0% idle CPU · Pass file paths on the CLI";
    let hw = c.text_width(hint, 11, false, false, false);
    c.draw_text(cx - hw / 2, fy + 56, hint, 11, t.text_subtle, false, false, false);
}

fn render_status_bar(c: &mut Canvas, app: &AppState, t: &Theme, w: i32, h: i32) {
    let y = h - STATUS_H;
    c.fill_rect(0, y, w, STATUS_H, t.status_bg);
    c.draw_line(0, y, w, y, t.border, 1);

    if let Some(doc) = app.active_doc() {
        let left = format!("{}  ·  {}  ·  {}", doc.path, doc.summary_stats(), fmt_bytes(doc.meta.file_size));
        c.draw_text_clipped(12, y + 16, w - 260, &left, 11, t.text_muted, false, false, false);

        let right = format!(
            "parsed in {:.2} ms  ·  {}%  ·  Crisp v{}",
            doc.meta.parse_us as f64 / 1000.0,
            (app.active_zoom() * 100.0).round() as i32,
            env!("CARGO_PKG_VERSION"),
        );
        let rw = c.text_width(&right, 11, false, false, false);
        c.draw_text(w - rw - 12, y + 16, &right, 11, t.text_subtle, false, false, false);
    } else {
        c.draw_text(12, y + 16, "Ready · Open any PDF, Word, Excel, PowerPoint, Outlook, ODF, RTF, or Markdown file", 11, t.text_muted, false, false, false);
    }
}

fn render_open_dialog(c: &mut Canvas, app: &AppState, t: &Theme, w: i32, h: i32) {
    let dw = 520.min(w - 60);
    let dh = 128;
    let dx = (w - dw) / 2;
    let dy = (h - dh) / 3;
    c.fill_round_rect(dx + 4, dy + 6, dw, dh, 8, t.paper_shadow);
    c.fill_round_rect(dx, dy, dw, dh, 8, t.chrome_bg);
    c.stroke_round_rect(dx, dy, dw, dh, 8, t.accent);

    c.draw_text(dx + 20, dy + 30, "Open Document", 15, t.text, true, false, false);
    c.draw_text(dx + 20, dy + 50, "Enter path to any .pdf, .docx, .doc, .xlsx, .xls, .pptx, .ppt, .csv, .rtf, .msg, .eml, .md", 10, t.text_muted, false, false, false);

    c.fill_round_rect(dx + 20, dy + 62, dw - 40, 32, 5, t.paper_bg);
    c.stroke_round_rect(dx + 20, dy + 62, dw - 40, 32, 5, t.accent);
    let inp = format!("{}|", app.open_input);
    c.draw_text_clipped(dx + 30, dy + 82, dw - 60, &inp, 12, t.text, false, false, true);

    c.draw_text(dx + 20, dy + 114, "Enter to open · Esc to cancel", 10, t.text_subtle, false, false, false);
}

fn draw_runs_wrapped(
    c: &mut Canvas,
    x: i32,
    mut y: i32,
    max_w: i32,
    runs: &[Run],
    base_sz: i32,
    t: &Theme,
    q_low: &str,
    clip_top: i32,
    clip_bot: i32,
) -> i32 {
    // Simple high-speed word-wrapping across styled runs
    let line_h = (base_sz as f32 * 1.52) as i32;
    let mut cx = x;
    let mut drew_any = false;

    for run in runs {
        let sz = if run.style.size > 0.0 {
            ((run.style.size * (base_sz as f32 / 13.0)) as i32).clamp(10, 40)
        } else { base_sz };
        let fg = run.style.color.map(|cl| adapt_fg(cl, t)).unwrap_or(t.paper_text);
        let words: Vec<&str> = run.text.split_inclusive(|ch: char| ch == ' ' || ch == '\n').collect();

        for part in words {
            let nl = part.ends_with('\n');
            let clean = part.trim_end_matches('\n');
            if !clean.is_empty() {
                let ww = c.text_width(clean, sz, run.style.bold, run.style.italic, run.style.mono);
                if cx + ww > x + max_w && cx > x {
                    y += line_h;
                    cx = x;
                }
                if y + sz >= clip_top - 10 && y <= clip_bot + 10 {
                    let hl = (!q_low.is_empty() && clean.to_ascii_lowercase().contains(q_low)) || run.style.bg.is_some();
                    if hl {
                        let bg = if !q_low.is_empty() && clean.to_ascii_lowercase().contains(q_low) {
                            t.search_hl
                        } else {
                            run.style.bg.unwrap()
                        };
                        c.fill_rect(cx - 1, y, ww + 2, sz + 5, bg);
                    } else if run.style.mono {
                        c.fill_round_rect(cx - 2, y + 1, ww + 4, sz + 3, 3, t.code_bg);
                    }
                    c.draw_text(cx, y + sz, clean, sz, fg, run.style.bold, run.style.italic, run.style.mono);
                    if run.style.underline {
                        c.draw_line(cx, y + sz + 2, cx + ww, y + sz + 2, fg, 1);
                    }
                    if run.style.strike {
                        c.draw_line(cx, y + sz / 2 + 2, cx + ww, y + sz / 2 + 2, fg, 1);
                    }
                }
                cx += ww;
                drew_any = true;
            }
            if nl {
                y += line_h;
                cx = x;
            }
        }
    }
    if drew_any { y + line_h } else { y }
}

fn draw_wrapped_text(
    c: &mut Canvas,
    x: i32,
    mut y: i32,
    max_w: i32,
    text: &str,
    sz: i32,
    fg: Color,
    bold: bool,
    italic: bool,
    mono: bool,
    q_low: &str,
    t: &Theme,
    clip_top: i32,
    clip_bot: i32,
) -> i32 {
    let line_h = (sz as f32 * 1.38) as i32;
    for para in text.split('\n') {
        let mut line = String::new();
        for word in para.split_whitespace() {
            let cand = if line.is_empty() { word.to_string() } else { format!("{} {}", line, word) };
            if c.text_width(&cand, sz, bold, italic, mono) > max_w && !line.is_empty() {
                if y + sz >= clip_top - 10 && y <= clip_bot + 10 {
                    if !q_low.is_empty() && line.to_ascii_lowercase().contains(q_low) {
                        let lw = c.text_width(&line, sz, bold, italic, mono);
                        c.fill_rect(x - 1, y, lw + 2, sz + 4, t.search_hl);
                    }
                    c.draw_text(x, y + sz, &line, sz, fg, bold, italic, mono);
                }
                y += line_h;
                line = word.to_string();
            } else {
                line = cand;
            }
        }
        if !line.is_empty() {
            if y + sz >= clip_top - 10 && y <= clip_bot + 10 {
                if !q_low.is_empty() && line.to_ascii_lowercase().contains(q_low) {
                    let lw = c.text_width(&line, sz, bold, italic, mono);
                    c.fill_rect(x - 1, y, lw + 2, sz + 4, t.search_hl);
                }
                c.draw_text(x, y + sz, &line, sz, fg, bold, italic, mono);
            }
            y += line_h;
        }
    }
    y
}

fn adapt_fg(c: Color, t: &Theme) -> Color {
    if t.dark && c.luminance() < 0.25 {
        t.paper_text
    } else if !t.dark && c.luminance() > 0.92 {
        t.paper_text
    } else {
        c
    }
}

pub fn col_letter(mut col: usize) -> String {
    let mut out = String::new();
    loop {
        out.push((b'A' + (col % 26) as u8) as char);
        if col < 26 { break; }
        col = col / 26 - 1;
    }
    out.chars().rev().collect()
}

pub fn fmt_bytes(b: u64) -> String {
    if b < 1024 { format!("{} B", b) }
    else if b < 1024 * 1024 { format!("{:.1} KB", b as f64 / 1024.0) }
    else { format!("{:.2} MB", b as f64 / (1024.0 * 1024.0)) }
}
