//! Turns a layout into a web page with one drawing per sheet.
//!
//! The drawings are SVG, a text format for pictures that browsers understand.
//! Each drawing uses millimetres as its unit, so the numbers written into it
//! are the same numbers the layout holds; the browser scales it to the page.

use crate::layout::{Layout, Rect, SheetLayout, tally};

const STYLE: &str = "
  body { font-family: sans-serif; color: #222; max-width: 1100px; margin: 2em auto; padding: 0 1em; }
  section { break-inside: avoid; margin-top: 2em; }
  svg { display: block; }
  text { text-anchor: middle; }
  .warning { color: #b00020; font-weight: bold; }
  .sheet { fill: #cfcfcf; }
  .part { fill: #f1dcae; stroke: #333; stroke-width: 2; }
  .offcut { fill: #fff; stroke: #999; stroke-width: 2; stroke-dasharray: 14 10; }
  .offcut-label { fill: #888; }
  .cut line { stroke: #c62828; }
  .cut circle { fill: #fff; stroke: #c62828; stroke-width: 2; }
  .cut text { fill: #c62828; font-weight: bold; }
";

/// Builds the whole page.
pub fn page(layout: &Layout, summary: &[String]) -> String {
    let mut html = String::new();
    html.push_str("<!DOCTYPE html>\n<html lang=\"en\">\n<head>\n<meta charset=\"utf-8\">\n");
    html.push_str("<title>Cutting layout</title>\n");
    html.push_str(&format!("<style>{STYLE}</style>\n</head>\n<body>\n"));
    html.push_str("<h1>Cutting layout</h1>\n");

    for line in summary {
        let class = if line.starts_with("NOT CUT") {
            " class=\"warning\""
        } else {
            ""
        };
        html.push_str(&format!("<p{class}>{}</p>\n", escape(line)));
    }
    html.push_str(
        "<p>Sizes are in millimetres. The red lines are the saw cuts; make them in the numbered order. \
         Dashed rectangles are offcuts.</p>\n",
    );

    // Every drawing uses the same scale, so the longest sheet fills the page
    // width and shorter sheets are drawn narrower.
    let longest = layout
        .sheets
        .iter()
        .map(|sheet| sheet.length)
        .max()
        .unwrap_or(1);

    for (index, sheet) in layout.sheets.iter().enumerate() {
        html.push_str(&format!(
            "<section>\n<h2>Sheet {}: {} × {}{}</h2>\n",
            index + 1,
            sheet.length,
            sheet.width,
            if sheet.bought { " (to buy)" } else { "" },
        ));
        html.push_str(&drawing(sheet, longest));

        let parts: Vec<String> = tally(sheet.placed.iter().map(|placed| placed.piece.label()))
            .into_iter()
            .map(|(count, label)| format!("{count} × {label}"))
            .collect();
        html.push_str(&format!(
            "<p>Parts: {}</p>\n</section>\n",
            escape(&parts.join(", "))
        ));
    }

    html.push_str("</body>\n</html>\n");
    html
}

/// Draws one sheet. `longest` is the length of the longest sheet on the page.
fn drawing(sheet: &SheetLayout, longest: u32) -> String {
    // Text and line sizes are in millimetres too, so base them on the sheet
    // size to keep them readable once the browser has scaled the drawing.
    let text_size = longest as f64 / 70.0;
    let margin = text_size / 2.0;

    let mut svg = String::new();
    svg.push_str(&format!(
        "<svg viewBox=\"{:.1} {:.1} {:.1} {:.1}\" style=\"width: {:.1}%\">\n",
        -margin,
        -margin,
        sheet.length as f64 + 2.0 * margin,
        sheet.width as f64 + 2.0 * margin,
        sheet.length as f64 * 100.0 / longest as f64,
    ));

    // The bare sheet goes underneath; everything else is drawn over it.
    svg.push_str(&format!(
        "<rect class=\"sheet\" x=\"0\" y=\"0\" width=\"{}\" height=\"{}\"/>\n",
        sheet.length, sheet.width
    ));

    for offcut in &sheet.offcuts {
        svg.push_str(&rectangle("offcut", offcut));
        // Only label offcuts big enough to be worth keeping.
        if offcut.w.min(offcut.h) >= 50 {
            let size = format!("{} × {}", offcut.w, offcut.h);
            svg.push_str(&label(
                "offcut-label",
                offcut,
                &["offcut", &size],
                text_size,
            ));
        }
    }

    for placed in &sheet.placed {
        let piece = &placed.piece;
        let size = format!("{} × {}", piece.length, piece.width);
        svg.push_str(&rectangle("part", &placed.rect));
        svg.push_str(&label(
            "part-label",
            &placed.rect,
            &[&piece.name, &size],
            text_size,
        ));
    }

    // Cuts go on top: a red line down the middle of the strip the blade
    // removes. The cut's number sits in a circle a third of the way along,
    // clear of the names written in the middle of the parts.
    for (index, cut) in sheet.cuts.iter().enumerate() {
        let strip = cut.strip;
        let (start_x, start_y, end_x, end_y, thickness) = if cut.runs_down {
            let x = strip.x as f64 + strip.w as f64 / 2.0;
            (x, strip.y as f64, x, (strip.y + strip.h) as f64, strip.w)
        } else {
            let y = strip.y as f64 + strip.h as f64 / 2.0;
            (strip.x as f64, y, (strip.x + strip.w) as f64, y, strip.h)
        };
        let badge_x = start_x + (end_x - start_x) / 3.0;
        let badge_y = start_y + (end_y - start_y) / 3.0;
        svg.push_str(&format!(
            "<g class=\"cut\">\
             <line x1=\"{start_x}\" y1=\"{start_y}\" x2=\"{end_x}\" y2=\"{end_y}\" stroke-width=\"{}\"/>\
             <circle cx=\"{badge_x:.1}\" cy=\"{badge_y:.1}\" r=\"{:.1}\"/>\
             <text x=\"{badge_x:.1}\" y=\"{badge_y:.1}\" dy=\"0.35em\" font-size=\"{:.1}\">{}</text>\
             </g>\n",
            thickness.max(2), // keep even a very thin blade visible
            text_size * 0.5,
            text_size * 0.6,
            index + 1,
        ));
    }

    svg.push_str("</svg>\n");
    svg
}

fn rectangle(class: &str, rect: &Rect) -> String {
    format!(
        "<rect class=\"{class}\" x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\"/>\n",
        rect.x, rect.y, rect.w, rect.h
    )
}

/// Writes two lines of text in the middle of a rectangle, shrunk to fit and
/// turned on its side when the rectangle is taller than it is wide.
fn label(class: &str, rect: &Rect, lines: &[&str; 2], text_size: f64) -> String {
    let upright = rect.h > rect.w;
    let (long_side, short_side) = if upright {
        (rect.h, rect.w)
    } else {
        (rect.w, rect.h)
    };

    // A letter is roughly 0.6 times as wide as the text is tall. Use that to
    // find the biggest text that still fits both along and across.
    let letters = lines[0]
        .chars()
        .count()
        .max(lines[1].chars().count())
        .max(1);
    let fits_along = long_side as f64 * 0.9 / (letters as f64 * 0.6);
    let fits_across = short_side as f64 / 3.0;
    let size = text_size.min(fits_along).min(fits_across);

    let middle_x = rect.x as f64 + rect.w as f64 / 2.0;
    let middle_y = rect.y as f64 + rect.h as f64 / 2.0;
    let turn = if upright {
        format!(" transform=\"rotate(-90 {middle_x} {middle_y})\"")
    } else {
        String::new()
    };

    // `dy` moves each line relative to the one before, in units of the text
    // height: the first line sits just above the middle, the second below.
    format!(
        "<text class=\"{class}\" font-size=\"{size:.1}\" y=\"{middle_y}\"{turn}>\
         <tspan x=\"{middle_x}\" dy=\"-0.3em\">{}</tspan>\
         <tspan x=\"{middle_x}\" dy=\"1.15em\">{}</tspan>\
         </text>\n",
        escape(lines[0]),
        escape(lines[1]),
    )
}

/// Replaces the characters that have a special meaning in HTML, so a part
/// called `Top & bottom` or `<spare>` shows up as written.
fn escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::input;
    use crate::layout::best_layout;

    #[test]
    fn sheets_to_buy_are_marked() {
        let job = input::parse(
            "sheet, 1000, 500, buy\nsheet, 600, 300\npart, Top, 900, 400\npart, Rail, 550, 250",
        )
        .unwrap();
        let html = page(&best_layout(&job), &[]);

        assert_eq!(html.matches("<h2>").count(), 2);
        assert!(html.contains(": 1000 × 500 (to buy)</h2>"));
        assert!(html.contains(": 600 × 300</h2>"));
    }

    #[test]
    fn page_shows_every_sheet_part_and_cut() {
        let job = input::parse(
            "sheet, 1000, 500\npart, Top & <bottom>, 400, 300, 2\npart, Rail, 400, 100",
        )
        .unwrap();
        let layout = best_layout(&job);
        let html = page(
            &layout,
            &[
                "A summary line.".to_string(),
                "NOT CUT: 1 × Thing.".to_string(),
            ],
        );

        assert_eq!(html.matches("<svg").count(), 1);
        assert_eq!(html.matches("class=\"part\"").count(), 3);
        assert_eq!(
            html.matches("class=\"cut\"").count(),
            layout.sheets[0].cuts.len()
        );
        assert!(html.contains("<h2>Sheet 1: 1000 × 500</h2>"));
        assert!(html.contains("<p>A summary line.</p>"));
        assert!(html.contains("<p class=\"warning\">NOT CUT: 1 × Thing.</p>"));
        assert!(html.contains(
            "<p>Parts: 2 × Top &amp; &lt;bottom&gt; (400 × 300), 1 × Rail (400 × 100)</p>"
        ));
        // The awkward name is escaped inside the drawing as well.
        assert!(!html.contains("<bottom>"));
    }
}
