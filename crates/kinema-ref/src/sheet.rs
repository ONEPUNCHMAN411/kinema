//! Labelled contact sheets: one PNG per twelve cells, each cell a 160x90 thumbnail scaled
//! to 320x180, labelled with its time and the segment it falls in. Drawn with the repo's
//! own raster and type code.

use crate::RefError;
use kinema_doc::{Align, Blend, Rgba};
use kinema_raster::{Canvas, TextDraw};

pub const COLS: u32 = 4;
pub const ROWS: u32 = 3;
/// Cells per sheet.
pub const PER_SHEET: usize = (COLS * ROWS) as usize;
const CELL_W: u32 = 320;
const CELL_H: u32 = 180;
const LABEL_H: u32 = 28;
const THUMB_W: usize = 160;
const THUMB_H: usize = 90;

/// One thumbnail with its label. `rgb` is 160x90 RGB, row-major.
pub struct Cell {
    pub rgb: Vec<u8>,
    pub label: String,
}

/// Draw up to [`PER_SHEET`] cells into one PNG.
pub fn sheet_png(cells: &[Cell]) -> Result<Vec<u8>, RefError> {
    let w = COLS * CELL_W;
    let h = ROWS * (CELL_H + LABEL_H);
    let mut canvas = Canvas::new(w, h);
    canvas.fill(Rgba {
        r: 17,
        g: 17,
        b: 17,
        a: 255,
    });
    for (i, cell) in cells.iter().take(PER_SHEET).enumerate() {
        if cell.rgb.len() != THUMB_W * THUMB_H * 3 {
            return Err(RefError::new(
                "ref-sheet",
                "a contact-sheet cell is not a 160x90 thumbnail",
                "cells come from analyze::thumb_rgb",
            ));
        }
        let x0 = (i as u32 % COLS) * CELL_W;
        let y0 = (i as u32 / COLS) * (CELL_H + LABEL_H);
        for y in 0..CELL_H {
            let sy = (y as usize * THUMB_H) / CELL_H as usize;
            for x in 0..CELL_W {
                let sx = (x as usize * THUMB_W) / CELL_W as usize;
                let o = (sy * THUMB_W + sx) * 3;
                let at = (((y0 + y) * w + x0 + x) * 4) as usize;
                canvas.data[at..at + 4].copy_from_slice(&[
                    cell.rgb[o],
                    cell.rgb[o + 1],
                    cell.rgb[o + 2],
                    255,
                ]);
            }
        }
        canvas.draw_text_block(&TextDraw {
            text: &cell.label,
            box_x: (x0 + 8) as f64,
            box_y: (y0 + CELL_H + 6) as f64,
            box_w: (CELL_W - 16) as f64,
            font: "Lato",
            weight: 400,
            italic: false,
            size: 14.0,
            tracking: 0.0,
            line_height: 16.0,
            align: Align::Left,
            color: Rgba {
                r: 235,
                g: 235,
                b: 235,
                a: 255,
            },
            alpha: 1.0,
            mode: Blend::Normal,
            anim: None,
            time: 0.0,
        });
    }
    canvas.to_png().map_err(|e| {
        RefError::new(
            "ref-sheet",
            format!("{e:?}"),
            "the sheet could not be encoded",
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_sheet_is_a_png_of_the_grid_size() {
        let cells: Vec<Cell> = (0..PER_SHEET + 2)
            .map(|i| Cell {
                rgb: vec![(i * 9) as u8; THUMB_W * THUMB_H * 3],
                label: format!("{i}.0s  static"),
            })
            .collect();
        let png = sheet_png(&cells).expect("a sheet encodes");
        assert_eq!(&png[1..4], b"PNG");
        // IHDR: width then height, big-endian, right after the 8-byte signature and chunk header.
        let w = u32::from_be_bytes([png[16], png[17], png[18], png[19]]);
        let h = u32::from_be_bytes([png[20], png[21], png[22], png[23]]);
        assert_eq!(w, COLS * CELL_W);
        assert_eq!(h, ROWS * (CELL_H + LABEL_H));
    }

    #[test]
    fn a_cell_that_is_not_a_thumbnail_is_refused() {
        let bad = vec![Cell {
            rgb: vec![0; 10],
            label: String::new(),
        }];
        assert_eq!(sheet_png(&bad).unwrap_err().code, "ref-sheet");
    }
}
