use slot_gfx::{Compositor, TexId};
use slot_ui::{text, UndoFace, MENU_PAD};

use crate::app::App;
use crate::link_start::LinkFail;

const FIVE_GHZ: &str =
    "is hosting on 5 GHz, which the Brick can't join. Host the game and they can join you.";
const FIRMWARE: &str = "Link play needs fw_xr829_bt.bin in the BIOS folder.";
const PX: f32 = 30.0;
const MIN_PX: f32 = 18.0;
const INK: [u8; 3] = [0xf6, 0xf4, 0xef];
const EDGE: f32 = 40.0;
const MAX_H: f32 = 100.0;

pub fn line(fail: LinkFail) -> &'static str {
    match fail {
        LinkFail::FiveGhz => FIVE_GHZ,
        _ => FIRMWARE,
    }
}

pub fn sentences(fail: LinkFail, host: &str) -> Vec<String> {
    let mut out: Vec<String> = line(fail)
        .split_inclusive(". ")
        .map(|s| s.trim_end().to_string())
        .collect();
    if fail == LinkFail::FiveGhz {
        out[0] = format!("{host} {}", out[0]);
    }
    out
}

fn unbroken(layout: &text::Layout, sentence: &str) -> bool {
    let upper = sentence.to_uppercase();
    let words: Vec<&str> = upper.split_whitespace().collect();
    layout.lines.join(" ") == words.join(" ")
}

fn line_h(px: f32) -> f32 {
    text::label_font()
        .and_then(|f| f.horizontal_line_metrics(px))
        .map_or(px, |m| m.new_line_size)
}

fn layout(sentences: &[String], max_w: f32, max_h: f32) -> Option<text::Layout> {
    let font = text::label_font()?;
    let mut px = PX;
    loop {
        let fitted: Vec<text::Layout> = sentences
            .iter()
            .map(|s| text::fit_even(font, s, max_w, px, px))
            .collect();
        let whole = fitted.iter().zip(sentences).all(|(l, s)| unbroken(l, s));
        let lines: Vec<String> = fitted.iter().flat_map(|l| l.lines.clone()).collect();
        if px <= MIN_PX || (whole && lines.len() as f32 * line_h(px) <= max_h) {
            return Some(text::Layout {
                tracking: fitted.first().map_or(0.0, |l| l.tracking),
                lines,
                px,
            });
        }
        px -= 1.0;
    }
}

pub fn face(sentences: &[String], max_w: f32, max_h: f32) -> UndoFace {
    let (Some(font), Some(layout)) = (text::label_font(), layout(sentences, max_w, max_h)) else {
        return UndoFace {
            rgba: Vec::new(),
            w: 0,
            h: 0,
        };
    };
    let ink = layout
        .lines
        .iter()
        .map(|l| text::line_width(font, l, layout.px, layout.tracking))
        .fold(0.0, f32::max);
    let w = ink.ceil() as u32 + 2 * MENU_PAD;
    let h = (line_h(layout.px) * layout.lines.len() as f32).ceil() as u32;
    let mut rgba = vec![0u8; (w * h * 4) as usize];
    text::draw_centred(&mut rgba, w, h, &layout, INK);
    UndoFace { rgba, w, h }
}

#[derive(Default)]
pub struct FailFace {
    tex: Option<TexId>,
    shown: Vec<String>,
}

impl FailFace {
    pub fn sync(&mut self, app: &mut App, compositor: &mut Compositor) {
        let Some(lines) = app.brick_link_lines() else {
            return;
        };
        if lines == self.shown {
            return;
        }
        let f = face(&lines, app.canvas().w - 2.0 * EDGE, MAX_H);
        let tex = match self.tex {
            Some(id) => {
                compositor.update_texture(id, f.w, f.h, &f.rgba);
                id
            }
            None => {
                let id = compositor.create_texture(f.w, f.h, &f.rgba);
                self.tex = Some(id);
                id
            }
        };
        app.set_brick_link_face((tex, f.w, f.h));
        self.shown = lines;
    }
}
