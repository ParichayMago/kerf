//! Turns a layout into a web page with one drawing per sheet.
//!
//! The drawings are SVG, a text format for pictures that browsers understand.
//! Each drawing uses millimetres as its unit, so the numbers written into it
//! are the same numbers the layout holds; the browser scales it to the page.
//! When printed, every sheet gets a page of its own, turned sideways, with
//! its cutting list under the drawing.

use crate::layout::{Cut, Edge, Layout, Rect, SheetLayout, tally};

/// The room on a printed page, in millimetres like all the sizes here. On
/// A4 paper turned sideways, Chrome leaves 277 by 190 inside the 10 mm
/// margins the print rules ask for. Safari sets its own margins and prints a
/// header and a footer, which leaves about 177 of height. The page is planned
/// for the smaller, so that it fits either way.
const PRINT_WIDTH: f64 = 277.0;
const PRINT_HEIGHT: f64 = 175.0;

/// What a sheet's page holds besides its drawing: a heading above, then
/// below it a few lines of notes and the cutting list in columns. `print_style`
/// writes these sizes into the print rules, and `drawing_height` adds them up
/// to find how tall the drawing may be, so the two always agree.
const HEADING_LINE: f64 = 7.0;
const HEADING_GAP: f64 = 3.0;
const TEXT_LINE: f64 = 5.0;
const NOTES_GAP: f64 = 2.0;
const LIST_COLUMNS: usize = 3;

/// How many letters are sure to fit on one printed line of a heading and of
/// ordinary text. A line usually holds a good many more; guessing low only
/// costs the drawing a little height, while guessing high would push the end
/// of the cutting list on to the next page.
const HEADING_LETTERS: usize = 80;
const TEXT_LETTERS: usize = 120;

/// Height left unused at the foot of the page, because browsers do not all
/// round sizes the same way.
const SPARE_HEIGHT: f64 = 5.0;

/// The drawing is never made shorter than this, however long the cutting
/// list is. A list too long for the room that leaves runs on to a second
/// page; that takes more than 33 cuts on one sheet.
const SMALLEST_DRAWING: f64 = 90.0;

/// How tall the part names should come out on that paper, in millimetres.
/// Cut numbers are a little bigger still.
const PRINT_TEXT: f64 = 4.0;

const STYLE: &str = "
  body { font-family: sans-serif; color: #222; max-width: 1100px; margin: 2em auto; padding: 0 1em; }
  section { margin-top: 2em; }
  svg { display: block; width: 100%; max-height: 90vh; }
  text { text-anchor: middle; }
  .warning { color: #b00020; font-weight: bold; }
  .sheet { fill: #cfcfcf; }
  .part { fill: #f1dcae; stroke: #333; stroke-width: 2; }
  .offcut { fill: #fff; stroke: #999; stroke-width: 2; stroke-dasharray: 14 10; }
  .offcut-label { fill: #888; }
  .cut, .pointer line { stroke: #c62828; }
  .pointer circle { fill: #c62828; }
  .number circle { fill: #fff; stroke: #c62828; stroke-width: 3; }
  .number text { fill: #c62828; font-weight: bold; }
  .cuts { width: 100%; table-layout: fixed; border-collapse: collapse; }
  .cuts td { padding: 0 1em 0 0; vertical-align: top; }
";

/// The rules for printing. Everything on a sheet's page is given a fixed
/// size here, so that `drawing_height` can tell how much room is left for
/// the drawing. A row of the cutting list is one line of text, `TEXT_LINE`
/// tall, and is never split between two pages.
///
/// `drawing_heights` holds the height each sheet's drawing may have, in the
/// order of the sheets. Each gets a rule of its own, which finds its sheet
/// by the name `page` gives the sheet's section: `sheet-1`, `sheet-2`, ...
fn print_style(drawing_heights: &[f64]) -> String {
    // In `format!` text, `{{` and `}}` stand for a single brace.
    let mut style = format!(
        "
  @page {{ size: landscape; margin: 10mm; }}
  @media print {{
    body {{ max-width: none; margin: 0; padding: 0; font-size: 10pt; line-height: {TEXT_LINE}mm; }}
    section {{ break-before: page; margin-top: 0; }}
    h2 {{ font-size: 14pt; line-height: {HEADING_LINE}mm; margin: 0 0 {HEADING_GAP}mm; }}
    section p {{ margin: {NOTES_GAP}mm 0; }}
    .cuts tr {{ break-inside: avoid; page-break-inside: avoid; }}
    .screen-only {{ display: none; }}
"
    );
    for (index, height) in drawing_heights.iter().enumerate() {
        style.push_str(&format!(
            "    #sheet-{} svg {{ max-height: {height:.0}mm; }}\n",
            index + 1
        ));
    }
    style.push_str("  }\n");
    style
}

/// How many printed lines a piece of text takes up when a line is sure to
/// hold `letters` of it.
fn printed_lines(text: &str, letters: usize) -> usize {
    text.chars().count().div_ceil(letters).max(1)
}

/// How tall a sheet's drawing may be when printed, so that the heading, the
/// notes and the cutting list all fit on the page with it.
fn drawing_height(heading_lines: usize, note_lines: usize, cuts: usize) -> f64 {
    let heading = heading_lines as f64 * HEADING_LINE + HEADING_GAP;
    let notes = note_lines as f64 * TEXT_LINE + 2.0 * NOTES_GAP;
    let list_rows = cuts.div_ceil(LIST_COLUMNS);
    let list = list_rows as f64 * TEXT_LINE;
    (PRINT_HEIGHT - heading - notes - list - SPARE_HEIGHT).max(SMALLEST_DRAWING)
}

/// Builds the whole page. The job's name goes in every heading, so that
/// printed pages from different jobs can be told apart.
pub fn page(job_name: &str, layout: &Layout, summary: &[String]) -> String {
    let job_name = escape(job_name);

    // The sheets come first, although they go last on the page, because
    // the print rules at the top need to know how tall each drawing may be.
    let mut sheets = String::new();
    let mut drawing_heights = Vec::new();

    for (index, sheet) in layout.sheets.iter().enumerate() {
        let heading = format!(
            "{job_name}, sheet {} of {}: {}{}",
            index + 1,
            layout.sheets.len(),
            sheet.label(),
            if sheet.bought { " (to buy)" } else { "" },
        );

        // The notes under the drawing: a line about trimming on a sheet
        // that is trimmed, then the parts, which may need several lines.
        let parts: Vec<String> = tally(sheet.placed.iter().map(|placed| placed.piece.label()))
            .into_iter()
            .map(|(count, label)| format!("{count} × {label}"))
            .collect();
        let parts = format!("Parts: {}", parts.join(", "));
        let mut note_lines = printed_lines(&parts, TEXT_LETTERS);
        // The trimming cuts are the first two on a sheet that has them.
        let trimming = if sheet.trim > 0 {
            let trimming = format!(
                "First trim {trim} mm off the top edge and the left end (cuts 1 and 2). \
                 No part comes within {trim} mm of the other two edges.",
                trim = sheet.trim
            );
            note_lines += printed_lines(&trimming, TEXT_LETTERS);
            format!("{trimming}<br>\n")
        } else {
            String::new()
        };

        // The drawing gets whatever height the rest of the page leaves.
        let height = drawing_height(
            printed_lines(&heading, HEADING_LETTERS),
            note_lines,
            sheet.cuts.len(),
        );

        drawing_heights.push(height);

        sheets.push_str(&format!(
            "<section id=\"sheet-{}\">\n<h2>{heading}</h2>\n",
            index + 1
        ));
        sheets.push_str(&drawing(sheet, height));
        sheets.push_str(&format!("<p>{trimming}{}</p>\n", escape(&parts)));
        sheets.push_str(&cutting_list(sheet));
        sheets.push_str("</section>\n");
    }

    let mut html = String::new();
    html.push_str("<!DOCTYPE html>\n<html lang=\"en\">\n<head>\n<meta charset=\"utf-8\">\n");
    html.push_str(&format!("<title>Cutting layout: {job_name}</title>\n"));
    html.push_str(&format!(
        "<style>{STYLE}{}</style>\n</head>\n<body>\n",
        print_style(&drawing_heights)
    ));
    html.push_str(&format!("<h1>Cutting layout: {job_name}</h1>\n"));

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
         Dashed rectangles are offcuts.</p>\n\
         <p>The list under each drawing says what to set for every cut and where to measure it from. \
         A rip is measured from the top edge of the piece being cut, as the drawing shows it, \
         and a cross-cut from its left end. \
         &ldquo;From cut 3&rdquo; means that edge is the one cut 3 left; \
         &ldquo;from the sheet edge&rdquo; or &ldquo;sheet end&rdquo; means it is the sheet&rsquo;s own. \
         The wood between that edge and the blade comes out at the size given, \
         except for a trim, which is measured to the edge you keep.</p>\n\
         <p class=\"screen-only\">When printed, each sheet fills a page of its own, turned sideways, \
         with its cutting list under the drawing. \
         If the pages come out upright, choose Landscape in the print dialog.</p>\n",
    );

    html.push_str(&sheets);
    html.push_str("</body>\n</html>\n");
    html
}

/// Lists a sheet's cuts in the order they are made, each with the size to
/// set and the edge to measure it from. The list is numbered by the browser,
/// starting from 1, which matches the numbers on the drawing.
///
/// The lines are kept short, so that three columns of them fit across the
/// printed page and the list can share that page with the drawing. The page's
/// opening paragraphs say how to read them.
///
/// The columns are those of a table. Browsers can flow a plain list into
/// columns by themselves, but Safari does not do so when it prints, and the
/// list then came out in one long column that ran on to a second page.
fn cutting_list(sheet: &SheetLayout) -> String {
    let mut lines = Vec::new();
    for (index, cut) in sheet.cuts.iter().enumerate() {
        // The trimming cuts are the first two on a sheet that has them.
        let trimming = sheet.trim > 0 && index < 2;
        // A cut along the sheet is measured from the top edge of the piece
        // being cut, a cut across from its left end. The line says whose
        // edge that is: the sheet's own, or one an earlier cut left.
        let edge = match (cut.from, cut.runs_down) {
            (Edge::Sheet, false) if trimming => "the top edge".to_string(),
            (Edge::Sheet, true) if trimming => "the left end".to_string(),
            (Edge::Sheet, false) => "the sheet edge".to_string(),
            (Edge::Sheet, true) => "the sheet end".to_string(),
            (Edge::Cut(earlier), _) => format!("cut {}", earlier + 1),
        };
        let kind = if trimming {
            "Trim"
        } else if cut.runs_down {
            "Cross-cut"
        } else {
            "Rip"
        };
        lines.push(format!(
            "{}. {kind}: <b>{}</b> from {edge}",
            index + 1,
            cut.setting
        ));
    }

    // The list reads down the first column, then down the second, then down
    // the third, with the columns as near the same length as they can be.
    let rows = lines.len().div_ceil(LIST_COLUMNS);
    let mut html = String::from("<table class=\"cuts\">\n");
    for row in 0..rows {
        html.push_str("<tr>");
        for column in 0..LIST_COLUMNS {
            // `get` gives `None` past the end of the list, where the last
            // column runs out before the others.
            let line = lines.get(column * rows + row).map_or("", String::as_str);
            html.push_str(&format!("<td>{line}</td>"));
        }
        html.push_str("</tr>\n");
    }
    html.push_str("</table>\n");
    html
}

/// Draws one sheet. `print_height` is how tall the drawing may be on the
/// printed page, in millimetres.
fn drawing(sheet: &SheetLayout, print_height: f64) -> String {
    // Text sizes are in sheet millimetres like everything else, and shrink
    // with the drawing. A full sheet printed on A4 comes out at about a ninth
    // of its real size, so text that should be 4 mm tall on paper has to be
    // about 35 mm tall on the sheet.
    let paper_scale = (PRINT_WIDTH / sheet.length as f64).min(print_height / sheet.width as f64);
    let text_size = PRINT_TEXT / paper_scale;
    let number_size = text_size * 1.15;
    let circle_radius = text_size * 0.8;

    // The border left around the sheet. A cut's number is a circle centred
    // on its line, and the two trimming cuts run so close to the top and
    // left edges that their circles reach past them. On a trimmed sheet the
    // border has to be wide enough to show those circles and their outlines
    // whole.
    let mut margin = text_size / 2.0;
    if sheet.trim > 0 {
        for cut in &sheet.cuts[..2] {
            let (start, _, _) = cut_line(cut);
            let from_edge = if cut.runs_down { start.0 } else { start.1 };
            margin = margin.max(circle_radius + 2.0 - from_edge);
        }
    }

    let mut svg = String::new();
    svg.push_str(&format!(
        "<svg viewBox=\"{:.1} {:.1} {:.1} {:.1}\">\n",
        -margin,
        -margin,
        sheet.length as f64 + 2.0 * margin,
        sheet.width as f64 + 2.0 * margin,
    ));

    // The bare sheet goes underneath; everything else is drawn over it.
    svg.push_str(&format!(
        "<rect class=\"sheet\" x=\"0\" y=\"0\" width=\"{}\" height=\"{}\"/>\n",
        sheet.length, sheet.width
    ));

    // Remember where the writing goes, to keep the cut numbers off it.
    let mut labels: Vec<Patch> = Vec::new();

    for offcut in &sheet.offcuts {
        svg.push_str(&rectangle("offcut", offcut));
        // Only offcuts with room for full-size writing get their size
        // written in; smaller ones are scraps, and tiny text helps nobody.
        let size = format!("{} × {}", offcut.w, offcut.h);
        let label = label("offcut-label", offcut, "offcut", &size, text_size);
        if label.text_height >= text_size {
            svg.push_str(&label.svg);
            labels.push(label.patch);
        }
    }

    for placed in &sheet.placed {
        let piece = &placed.piece;
        let size = format!("{} × {}", piece.length, piece.width);
        let label = label("part-label", &placed.rect, &piece.name, &size, text_size);
        svg.push_str(&rectangle("part", &placed.rect));
        svg.push_str(&label.svg);
        labels.push(label.patch);
    }

    // Cuts go on top: a red line down the middle of the strip the blade
    // removes. All the lines are drawn before any of the numbers, so that
    // no line runs across another cut's number.
    let mut lines: Vec<Line> = Vec::new();
    for cut in &sheet.cuts {
        let (start, end, thickness) = cut_line(cut);
        svg.push_str(&format!(
            "<line class=\"cut\" x1=\"{}\" y1=\"{}\" x2=\"{}\" y2=\"{}\" stroke-width=\"{}\"/>\n",
            start.0,
            start.1,
            end.0,
            end.1,
            thickness.max(2), // keep even a very thin blade visible
        ));
        lines.push((start, end));
    }

    // Each cut's number goes in a circle on its line. A number with no room
    // on its line stands beside it, joined by a thin pointer to a dot on
    // the line. The pointers go under all the circles, as the lines do.
    let numbers = number_positions(
        &lines,
        circle_radius,
        &labels,
        (sheet.length as f64, sheet.width as f64),
    );
    for number in &numbers {
        if let Some((dot_x, dot_y)) = number.points_at {
            svg.push_str(&format!(
                "<g class=\"pointer\">\
                 <line x1=\"{dot_x:.1}\" y1=\"{dot_y:.1}\" x2=\"{:.1}\" y2=\"{:.1}\" stroke-width=\"{:.1}\"/>\
                 <circle cx=\"{dot_x:.1}\" cy=\"{dot_y:.1}\" r=\"{:.1}\"/>\
                 </g>\n",
                number.x,
                number.y,
                circle_radius * POINTER_WIDTH,
                circle_radius * DOT_SIZE,
            ));
        }
    }
    for (index, number) in numbers.iter().enumerate() {
        svg.push_str(&format!(
            "<g class=\"number\">\
             <circle cx=\"{x:.1}\" cy=\"{y:.1}\" r=\"{circle_radius:.1}\"/>\
             <text x=\"{x:.1}\" y=\"{y:.1}\" dy=\"0.35em\" font-size=\"{number_size:.1}\">{}</text>\
             </g>\n",
            index + 1,
            x = number.x,
            y = number.y,
        ));
    }

    svg.push_str("</svg>\n");
    svg
}

/// The line that stands for a cut: where it starts and ends, down the middle
/// of the strip the blade removes, and how wide that strip is.
fn cut_line(cut: &Cut) -> ((f64, f64), (f64, f64), u32) {
    let strip = cut.strip;
    if cut.runs_down {
        let x = strip.x as f64 + strip.w as f64 / 2.0;
        (
            (x, strip.y as f64),
            (x, (strip.y + strip.h) as f64),
            strip.w,
        )
    } else {
        let y = strip.y as f64 + strip.h as f64 / 2.0;
        (
            (strip.x as f64, y),
            ((strip.x + strip.w) as f64, y),
            strip.h,
        )
    }
}

fn rectangle(class: &str, rect: &Rect) -> String {
    format!(
        "<rect class=\"{class}\" x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\"/>\n",
        rect.x, rect.y, rect.w, rect.h
    )
}

/// A cut's line on the drawing: where it starts and where it ends.
type Line = ((f64, f64), (f64, f64));

/// The sizes of the things that mark a cut, as shares of the radius of the
/// circle its number is written in: the gap kept between two numbers, the
/// dot a pointer ends in, and how thick a pointer is drawn.
const NUMBER_GAP: f64 = 0.25;
const DOT_SIZE: f64 = 0.2;
const POINTER_WIDTH: f64 = 0.09;

/// A patch of the drawing that has writing on it.
struct Patch {
    left: f64,
    top: f64,
    right: f64,
    bottom: f64,
}

impl Patch {
    /// A patch of the given size with its middle at (`x`, `y`).
    fn centred(x: f64, y: f64, width: f64, height: f64) -> Patch {
        Patch {
            left: x - width / 2.0,
            top: y - height / 2.0,
            right: x + width / 2.0,
            bottom: y + height / 2.0,
        }
    }

    /// Whether a circle would cover any of this patch.
    fn is_under(&self, circle: &Disc) -> bool {
        let nearest_x = circle.x.clamp(self.left, self.right);
        let nearest_y = circle.y.clamp(self.top, self.bottom);
        (circle.x - nearest_x).hypot(circle.y - nearest_y) < circle.radius
    }
}

/// A round patch of the drawing: a cut's number in its circle, or part of
/// the pointer that joins a number to its line.
struct Disc {
    x: f64,
    y: f64,
    radius: f64,
}

impl Disc {
    /// Whether two discs are at least `gap` apart.
    fn is_clear_of(&self, other: &Disc, gap: f64) -> bool {
        (self.x - other.x).hypot(self.y - other.y) >= self.radius + other.radius + gap
    }

    /// Whether the disc lies over any of a cut's line.
    fn covers(&self, line: &Line) -> bool {
        let (x, y) = nearest_point(line, (self.x, self.y), 0.0);
        (self.x - x).hypot(self.y - y) < self.radius
    }
}

/// The point on a line nearest to `point`, keeping `inset` away from the
/// line's ends where the line is long enough for that.
fn nearest_point(line: &Line, point: (f64, f64), inset: f64) -> (f64, f64) {
    let (start, end) = *line;
    let inset_of = |from: f64, to: f64| {
        let (low, high) = (from.min(to), from.max(to));
        if high - low < 2.0 * inset {
            let middle = (low + high) / 2.0;
            (middle, middle)
        } else {
            (low + inset, high - inset)
        }
    };
    let (left, right) = inset_of(start.0, end.0);
    let (top, bottom) = inset_of(start.1, end.1);
    (point.0.clamp(left, right), point.1.clamp(top, bottom))
}

/// Where a cut's number is written.
#[derive(Debug, PartialEq)]
struct Number {
    /// The middle of its circle.
    x: f64,
    y: f64,
    /// For a number that stands beside its line, the spot on the line that
    /// its pointer runs to. A number on its line has none.
    points_at: Option<(f64, f64)>,
}

/// Chooses where to write the number of every cut, so that no two numbers
/// touch and each can be told to belong to its own line. `lines` are the
/// cuts' lines in the order the cuts are made, and the answer is in the same
/// order. `sheet` is the length and width of the sheet.
///
/// A number goes on its line, as near the middle as it can without covering
/// a label or coming too near another number. The shortest lines choose
/// first, because they have the fewest places to offer, and the long lines
/// that pass them move their numbers along out of the way. A line with no
/// free place left has its number put beside it, with a pointer.
fn number_positions(
    lines: &[Line],
    radius: f64,
    labels: &[Patch],
    sheet: (f64, f64),
) -> Vec<Number> {
    let length_of = |line: &Line| (line.1.0 - line.0.0).abs() + (line.1.1 - line.0.1).abs();
    let mut shortest_first: Vec<usize> = (0..lines.len()).collect();
    shortest_first.sort_by(|&a, &b| length_of(&lines[a]).total_cmp(&length_of(&lines[b])));

    let mut numbers: Vec<Option<Number>> = lines.iter().map(|_| None).collect();
    // The numbers and pointers placed so far.
    let mut taken: Vec<Disc> = Vec::new();

    for index in shortest_first {
        let line = &lines[index];
        let number = on_the_line(line, radius, labels, &taken)
            .or_else(|| beside_the_line(index, lines, radius, labels, &taken, sheet))
            // A sheet with no free place anywhere: the middle of the line
            // is as good as any other.
            .unwrap_or_else(|| Number {
                x: (line.0.0 + line.1.0) / 2.0,
                y: (line.0.1 + line.1.1) / 2.0,
                points_at: None,
            });

        if let Some(dot) = number.points_at {
            taken.extend(pointer(dot, (number.x, number.y), radius));
        }
        taken.push(Disc {
            x: number.x,
            y: number.y,
            radius,
        });
        numbers[index] = Some(number);
    }

    numbers.into_iter().flatten().collect()
}

/// Finds a place for a number on its own line: as near the middle as
/// possible, clear of the numbers already placed and, if it can be, of the
/// labels too. On a crowded sheet covering part of a label is better than
/// leaving the line. Gives nothing when other numbers leave no room at all.
fn on_the_line(line: &Line, radius: f64, labels: &[Patch], taken: &[Disc]) -> Option<Number> {
    let (start, end) = *line;
    let middle = ((start.0 + end.0) / 2.0, (start.1 + end.1) / 2.0);
    // A cut runs either straight down or straight along, so one of these is zero.
    let length = (end.0 - start.0) + (end.1 - start.1);
    // How far one millimetre along the line moves us in x and in y.
    let (step_x, step_y) = if length > 0.0 {
        ((end.0 - start.0) / length, (end.1 - start.1) / length)
    } else {
        (0.0, 0.0)
    };

    // Try the middle first, then step outwards on both sides, stopping one
    // radius short of the ends so the whole circle stays on the line. A line
    // shorter than the circle is wide has only its middle to offer.
    let furthest = (length / 2.0 - radius).max(0.0);
    let mut distances = Vec::new();
    let mut distance = 0.0;
    while distance < furthest {
        distances.push(distance);
        distance += radius / 4.0;
    }
    distances.push(furthest);

    let gap = radius * NUMBER_GAP;
    let mut on_a_label = None;
    for distance in distances {
        for side in [1.0, -1.0] {
            let circle = Disc {
                x: middle.0 + step_x * distance * side,
                y: middle.1 + step_y * distance * side,
                radius,
            };
            if !taken.iter().all(|other| circle.is_clear_of(other, gap)) {
                continue;
            }
            let number = Number {
                x: circle.x,
                y: circle.y,
                points_at: None,
            };
            if !labels.iter().any(|label| label.is_under(&circle)) {
                return Some(number);
            }
            // Remember the first spot that at least misses the other numbers.
            on_a_label.get_or_insert(number);
        }
    }
    on_a_label
}

/// Finds a place for a number beside its line, for when the line itself is
/// full: the nearest free spot on the sheet, or one a little further off if
/// that keeps the number from covering a label or another cut's line. On a
/// sheet so crowded that every pointer would have to pass under some other
/// number, a number that stands clear with part of its pointer hidden still
/// reads better than two numbers on top of each other.
fn beside_the_line(
    index: usize,
    lines: &[Line],
    radius: f64,
    labels: &[Patch],
    taken: &[Disc],
    sheet: (f64, f64),
) -> Option<Number> {
    let line = &lines[index];
    let gap = radius * NUMBER_GAP;
    let step = radius / 2.0;
    let mut best: Option<(f64, Number)> = None;

    // Every spot on a grid across the sheet where the whole circle fits.
    let mut y = radius;
    while y <= sheet.1 - radius {
        let mut x = radius;
        while x <= sheet.0 - radius {
            let spot = (x, y);
            x += step;

            let circle = Disc {
                x: spot.0,
                y: spot.1,
                radius,
            };
            // The pointer runs to the nearest spot on the line, kept off
            // the line's very end, where another cut usually meets it.
            let dot = nearest_point(line, spot, 2.0 * radius * DOT_SIZE);
            let reach = (spot.0 - dot.0).hypot(spot.1 - dot.1);

            // The spot has to be far enough off for the pointer to show,
            // and near enough to have a chance of being the best.
            let mut cost = reach;
            if reach < 2.0 * radius || best.as_ref().is_some_and(|(least, _)| cost >= *least) {
                continue;
            }
            if !taken.iter().all(|other| circle.is_clear_of(other, gap)) {
                continue;
            }

            if labels.iter().any(|label| label.is_under(&circle)) {
                cost += 2.0 * radius;
            }
            let on_another_line = lines
                .iter()
                .enumerate()
                .any(|(other, line)| other != index && circle.covers(line));
            if on_another_line {
                cost += 4.0 * radius;
            }
            let pointer_is_hidden = pointer(dot, spot, radius)
                .iter()
                .any(|part| !taken.iter().all(|other| part.is_clear_of(other, 0.0)));
            if pointer_is_hidden {
                cost += 12.0 * radius;
            }

            if best.as_ref().is_none_or(|(least, _)| cost < *least) {
                let number = Number {
                    x: spot.0,
                    y: spot.1,
                    points_at: Some(dot),
                };
                best = Some((cost, number));
            }
        }
        y += step;
    }
    best.map(|(_, number)| number)
}

/// The room a pointer takes up, as a row of small discs: from its dot on
/// the cut's line to the rim of the number's circle.
fn pointer(dot: (f64, f64), number: (f64, f64), radius: f64) -> Vec<Disc> {
    let dot_radius = radius * DOT_SIZE;
    let reach = (number.0 - dot.0).hypot(number.1 - dot.1);
    let mut discs = Vec::new();
    let mut along = 0.0;
    while along < reach - radius {
        let share = along / reach;
        discs.push(Disc {
            x: dot.0 + (number.0 - dot.0) * share,
            y: dot.1 + (number.1 - dot.1) * share,
            radius: dot_radius,
        });
        along += dot_radius;
    }
    discs
}

/// A piece of writing for the drawing.
struct Label {
    /// The SVG that draws it.
    svg: String,
    /// The part of the drawing it covers.
    patch: Patch,
    /// How tall its letters are, in sheet millimetres.
    text_height: f64,
}

/// Writes a name and a size in the middle of a rectangle, shrunk to fit and
/// turned on its side when the rectangle is taller than it is wide.
fn label(class: &str, rect: &Rect, name: &str, size: &str, text_size: f64) -> Label {
    let upright = rect.h > rect.w;
    let (long_side, short_side) = if upright {
        (rect.h as f64, rect.w as f64)
    } else {
        (rect.w as f64, rect.h as f64)
    };

    // A letter is roughly 0.6 times as wide as the text is tall, and a line
    // of text needs about 1.5 times its height. Use that to find the biggest
    // text that still fits both along and across the rectangle.
    let biggest_text = |letters: usize, lines: f64| {
        let fits_along = long_side * 0.9 / (letters.max(1) as f64 * 0.6);
        let fits_across = short_side / (lines * 1.5);
        text_size.min(fits_along).min(fits_across)
    };

    // Name above size reads best, but in a narrow strip putting them side by
    // side on one line allows bigger text.
    let one_line = format!("{name} ({size})");
    let (name_letters, size_letters) = (name.chars().count(), size.chars().count());
    let stacked = biggest_text(name_letters.max(size_letters), 2.0);
    let side_by_side = biggest_text(one_line.chars().count(), 1.0);

    let middle_x = rect.x as f64 + rect.w as f64 / 2.0;
    let middle_y = rect.y as f64 + rect.h as f64 / 2.0;
    let turn = if upright {
        format!(" transform=\"rotate(-90 {middle_x} {middle_y})\"")
    } else {
        String::new()
    };

    // `dy` moves a line of text down by a share of the text height. One line
    // moves down a little to sit centred on the middle; with two lines the
    // first sits just above the middle and the second just below.
    let (text_height, letters, lines, tspans) = if side_by_side > stacked {
        let tspans = format!(
            "<tspan x=\"{middle_x}\" dy=\"0.35em\">{}</tspan>",
            escape(&one_line)
        );
        (side_by_side, one_line.chars().count(), 1.0, tspans)
    } else {
        let tspans = format!(
            "<tspan x=\"{middle_x}\" dy=\"-0.3em\">{}</tspan><tspan x=\"{middle_x}\" dy=\"1.15em\">{}</tspan>",
            escape(name),
            escape(size),
        );
        (stacked, name_letters.max(size_letters), 2.0, tspans)
    };
    let svg = format!(
        "<text class=\"{class}\" font-size=\"{text_height:.1}\" y=\"{middle_y}\"{turn}>{tspans}</text>\n"
    );

    // The space the writing takes up, turned the same way as the text.
    let along = letters as f64 * 0.6 * text_height;
    let across = lines * 1.2 * text_height;
    let patch = if upright {
        Patch::centred(middle_x, middle_y, across, along)
    } else {
        Patch::centred(middle_x, middle_y, along, across)
    };
    Label {
        svg,
        patch,
        text_height,
    }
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

    /// Finds `name="..."` after the first occurrence of `after` and returns
    /// the numbers inside the quotes.
    fn numbers_in(svg: &str, after: &str, name: &str) -> Vec<f64> {
        let rest = &svg[svg.find(after).expect(after) + after.len()..];
        let start = rest.find(&format!("{name}=\"")).expect(name) + name.len() + 2;
        let end = start + rest[start..].find('"').unwrap();
        rest[start..end]
            .split(' ')
            .map(|number| number.parse().unwrap())
            .collect()
    }

    #[test]
    fn writing_is_big_enough_to_read_on_a4_whatever_the_sheet_size() {
        for (length, width) in [
            (2440, 1220),
            (800, 400),
            (1220, 1220),
            (600, 1200),
            (3050, 1525),
        ] {
            // One part taking up a quarter of the sheet, so there are cuts to number.
            let job = input::parse(&format!(
                "sheet, {length}, {width}\npart, Panel, {}, {}",
                length / 2,
                width / 2
            ))
            .unwrap();
            let sheet = &best_layout(&job).sheets[0];

            // Try the drawing with a page almost to itself, and squeezed as
            // far as a long cutting list can squeeze it.
            let roomy = drawing_height(1, 1, sheet.cuts.len());
            for height in [roomy, SMALLEST_DRAWING] {
                let svg = drawing(sheet, height);

                // The browser shrinks the drawing until it fits the space it
                // has both ways, so the smaller of the two scales applies.
                let view_box = numbers_in(&svg, "<svg", "viewBox");
                let paper_scale = (PRINT_WIDTH / view_box[2]).min(height / view_box[3]);

                let cut_number = numbers_in(&svg, "<circle", "font-size")[0] * paper_scale;
                let part_name =
                    numbers_in(&svg, "class=\"part-label\"", "font-size")[0] * paper_scale;
                assert!(
                    cut_number >= 4.0,
                    "{length} × {width} at {height} mm: cut numbers are {cut_number:.1} mm"
                );
                assert!(
                    part_name >= 3.5,
                    "{length} × {width} at {height} mm: part names are {part_name:.1} mm"
                );
            }
        }
    }

    #[test]
    fn the_numbers_of_the_trimming_cuts_are_shown_whole_and_stay_readable() {
        let job = input::parse("trim, 10\nsheet, 2440, 1220, buy\npart, Panel, 1220, 610").unwrap();
        let height = 130.0;
        let svg = drawing(&best_layout(&job).sheets[0], height);
        let view_box = numbers_in(&svg, "<svg", "viewBox");

        // Cut 1 runs along the top edge, 10 mm in. Its circle is far bigger
        // than that, so it reaches above the sheet but must stay in the picture.
        let middle = numbers_in(&svg, "<circle", "cy")[0];
        let radius = numbers_in(&svg, "<circle", "r")[0];
        assert!(middle - radius < 0.0, "the circle reaches above the sheet");
        assert!(
            middle - radius > view_box[1],
            "the circle's top at {:.1} is cut off by the picture's edge at {:.1}",
            middle - radius,
            view_box[1]
        );

        let paper_scale = (PRINT_WIDTH / view_box[2]).min(height / view_box[3]);
        let cut_number = numbers_in(&svg, "<circle", "font-size")[0] * paper_scale;
        assert!(cut_number >= 4.0, "cut numbers are {cut_number:.1} mm");
    }

    #[test]
    fn a_trimmed_sheet_says_to_trim_it_first() {
        let job = input::parse(
            "trim, 10\nsheet, 1000, 500, buy\nsheet, 600, 300\npart, Top, 900, 400\npart, Rail, 550, 250",
        )
        .unwrap();
        let html = page("shed", &best_layout(&job), &[]);

        // Only the bought sheet is trimmed; the one in the garage is not.
        assert_eq!(html.matches("<h2>").count(), 2);
        assert_eq!(
            html.matches("First trim 10 mm off the top edge and the left end (cuts 1 and 2).")
                .count(),
            1
        );
    }

    #[test]
    fn each_sheet_prints_on_its_own_sideways_page() {
        let job = input::parse("sheet, 1000, 500, 2\npart, Top, 900, 400, 2").unwrap();
        let html = page("shed", &best_layout(&job), &[]);

        assert_eq!(html.matches("<section").count(), 2);
        assert!(html.contains("@page { size: landscape; margin: 10mm; }"));
        assert!(html.contains("section { break-before: page;"));
        // Nothing else starts a new page: the cutting list stays with its
        // drawing.
        assert_eq!(html.matches("break-before").count(), 1);

        // Each sheet's page holds its heading, its drawing and its cutting
        // list, in that order.
        for sheet in html.split("<section").skip(1) {
            let heading = sheet.find("<h2>").unwrap();
            let drawing = sheet.find("<svg").unwrap();
            let list = sheet.find("<table class=\"cuts\">").unwrap();
            let end = sheet.find("</section>").unwrap();
            assert!(heading < drawing && drawing < list && list < end);
        }
    }

    #[test]
    fn the_drawing_leaves_room_on_its_page_for_the_cutting_list() {
        // A page is planned as 175 mm tall. The heading takes 10, two lines
        // of notes 14 and a spare 5 is kept. Eighteen cuts in three columns
        // make six rows of 5 mm, which leaves 116 for the drawing.
        assert_eq!(drawing_height(1, 2, 18), 116.0);
        // One more cut starts a seventh row.
        assert_eq!(drawing_height(1, 2, 19), 111.0);
        // A second line of heading or of notes costs the drawing its height.
        assert_eq!(drawing_height(2, 2, 18), 109.0);
        assert_eq!(drawing_height(1, 3, 18), 111.0);
        // However long the list, the drawing keeps a size worth looking at.
        assert_eq!(drawing_height(1, 2, 200), SMALLEST_DRAWING);

        // The print rules use the sizes that sum was made with.
        let style = print_style(&[116.0, 136.0]);
        assert!(style.contains(
            "body { max-width: none; margin: 0; padding: 0; font-size: 10pt; line-height: 5mm; }"
        ));
        assert!(style.contains("h2 { font-size: 14pt; line-height: 7mm; margin: 0 0 3mm; }"));
        assert!(style.contains("section p { margin: 2mm 0; }"));
        // Every drawing is held to the height worked out for its sheet.
        assert!(style.contains("#sheet-1 svg { max-height: 116mm; }"));
        assert!(style.contains("#sheet-2 svg { max-height: 136mm; }"));

        // The bookcase's first sheet is that page: one line of heading, a
        // line about trimming, a line of parts and eighteen cuts.
        let job = input::parse(include_str!("../examples/bookcase.txt")).unwrap();
        let layout = best_layout(&job);
        assert_eq!(layout.sheets[0].cuts.len(), 18);
        let html = page("bookcase", &layout, &[]);
        assert!(html.contains("<section id=\"sheet-1\">"));
        assert!(html.contains("#sheet-1 svg { max-height: 116mm; }"));
    }

    #[test]
    fn the_cutting_list_prints_in_columns_without_the_browser_arranging_it() {
        // Safari ignores columns made by the browser when it prints, and
        // split a line of the list across two pages. So the columns are a
        // table's, and a row of the table may not be split.
        let job = input::parse(include_str!("../examples/bookcase.txt")).unwrap();
        let html = page("bookcase", &best_layout(&job), &[]);

        assert!(!html.contains("column"));
        assert!(!html.contains("<ol"));
        assert!(html.contains(".cuts tr { break-inside: avoid; page-break-inside: avoid; }"));

        // Eighteen cuts make six rows of three, read down each column. A
        // row is one line of text, so those six rows are the 30 mm that
        // `drawing_height` allows for them.
        let sheet_1 = html.split("<section").nth(1).unwrap();
        assert_eq!(sheet_1.matches("<tr>").count(), 6);
        assert!(sheet_1.contains(
            "<tr><td>1. Trim: <b>10</b> from the top edge</td>\
             <td>7. Cross-cut: <b>1800</b> from cut 2</td>\
             <td>13. Cross-cut: <b>280</b> from cut 12</td></tr>"
        ));

        // The second sheet has four cuts: two rows, and nothing in the
        // third column.
        let sheet_2 = html.split("<section").nth(2).unwrap();
        assert!(sheet_2.contains(
            "<tr><td>1. Trim: <b>10</b> from the top edge</td>\
             <td>3. Rip: <b>590</b> from cut 1</td><td></td></tr>"
        ));
        assert!(sheet_2.contains(
            "<tr><td>2. Trim: <b>10</b> from the left end</td>\
             <td>4. Cross-cut: <b>1790</b> from cut 2</td><td></td></tr>"
        ));
    }

    #[test]
    fn long_notes_are_counted_as_several_printed_lines() {
        assert_eq!(printed_lines("", 120), 1);
        assert_eq!(printed_lines(&"a".repeat(120), 120), 1);
        assert_eq!(printed_lines(&"a".repeat(121), 120), 2);
        // Letters are counted, not bytes: "×" takes two bytes.
        assert_eq!(printed_lines(&"×".repeat(120), 120), 1);
    }

    /// The lines of the first cutting list on a page, without their tags.
    fn cutting_list_lines(html: &str) -> Vec<String> {
        let table = &html[html.find("<table").unwrap()..html.find("</table>").unwrap()];
        // Each row of the table is a line of text here: split it into cells.
        let rows: Vec<Vec<&str>> = table
            .lines()
            .filter_map(|row| row.strip_prefix("<tr><td>")?.strip_suffix("</td></tr>"))
            .map(|row| row.split("</td><td>").collect())
            .collect();

        // The list reads down each column in turn.
        let mut lines = Vec::new();
        for column in 0..LIST_COLUMNS {
            for row in &rows {
                if !row[column].is_empty() {
                    lines.push(row[column].replace("<b>", "").replace("</b>", ""));
                }
            }
        }
        lines
    }

    #[test]
    fn the_cutting_list_gives_every_cut_its_size_and_the_edge_to_measure_from() {
        let job = input::parse("trim, 10\nsheet, 1000, 500, buy\npart, Top, 600, 300").unwrap();
        let html = page("shed", &best_layout(&job), &[]);
        assert_eq!(
            cutting_list_lines(&html),
            [
                "1. Trim: 10 from the top edge",
                "2. Trim: 10 from the left end",
                "3. Rip: 300 from cut 1",
                "4. Cross-cut: 600 from cut 2",
            ]
        );
        // The size stands out from the words around it.
        assert!(html.contains("<td>3. Rip: <b>300</b> from cut 1</td>"));

        let job = input::parse(
            "sheet, 1200, 400\npart, Side, 700, 400, grain\npart, Rail, 350, 100, grain",
        )
        .unwrap();
        let html = page("shed", &best_layout(&job), &[]);
        assert_eq!(
            cutting_list_lines(&html),
            [
                "1. Cross-cut: 700 from the sheet end",
                "2. Cross-cut: 350 from cut 1",
                "3. Rip: 100 from the sheet edge",
            ]
        );
    }

    #[test]
    fn the_cutting_list_has_a_line_for_every_cut_on_the_drawing() {
        let job = input::parse(include_str!("../examples/bookcase.txt")).unwrap();
        let layout = best_layout(&job);
        let html = page("bookcase", &layout, &[]);

        let cuts: usize = layout.sheets.iter().map(|sheet| sheet.cuts.len()).sum();
        assert_eq!(html.matches("</b> from ").count(), cuts);
        assert_eq!(html.matches("class=\"cut\"").count(), cuts);
    }

    /// The sheet the made-up lines below are drawn on.
    const SHEET: (f64, f64) = (1000.0, 600.0);

    fn on_its_line(x: f64, y: f64) -> Number {
        Number {
            x,
            y,
            points_at: None,
        }
    }

    /// The circles drawn for the cut numbers, in the order of the cuts:
    /// the middle of each and its radius.
    fn numbers_drawn(svg: &str) -> Vec<(f64, f64, f64)> {
        svg.split("<g class=\"number\">")
            .skip(1)
            .map(|number| {
                (
                    numbers_in(number, "<circle", "cx")[0],
                    numbers_in(number, "<circle", "cy")[0],
                    numbers_in(number, "<circle", "r")[0],
                )
            })
            .collect()
    }

    #[test]
    fn a_cut_number_goes_in_the_middle_of_a_clear_line() {
        let numbers = number_positions(&[((100.0, 50.0), (100.0, 450.0))], 20.0, &[], SHEET);
        assert_eq!(numbers, [on_its_line(100.0, 250.0)]);
    }

    #[test]
    fn a_cut_number_moves_along_its_line_to_stay_off_a_label() {
        // A label sits right beside the middle of an upright cut line.
        let label = Patch::centred(130.0, 250.0, 60.0, 80.0);
        let line = ((100.0, 50.0), (100.0, 450.0));
        let numbers = number_positions(&[line], 20.0, &[label], SHEET);
        let number = &numbers[0];

        assert_eq!(number.x, 100.0, "the number stays on its line");
        assert_eq!(number.points_at, None);
        assert!(
            (70.0..=430.0).contains(&number.y),
            "the circle stays between the ends of the line"
        );
        // The label reaches from 210 to 290 down the line.
        assert!((number.y - 250.0).abs() >= 60.0);
    }

    #[test]
    fn a_cut_number_covers_a_label_rather_than_another_number() {
        // The label lies over the whole of the long line, and a short line
        // crosses its middle.
        let label = Patch::centred(250.0, 100.0, 500.0, 50.0);
        let long = ((0.0, 100.0), (500.0, 100.0));
        let short = ((250.0, 70.0), (250.0, 130.0));
        let numbers = number_positions(&[long, short], 20.0, &[label], SHEET);

        assert_eq!(numbers[1], on_its_line(250.0, 100.0));
        assert_eq!(numbers[0].y, 100.0);
        assert_eq!(numbers[0].points_at, None);
        assert!((numbers[0].x - 250.0).abs() >= 40.0);
    }

    #[test]
    fn a_short_line_keeps_its_number_and_the_long_lines_beside_it_move_theirs() {
        // Two long cuts 103 apart with a short cut between them, near the
        // middle of both, as on sheet 2 of the cabinet. The long cuts are
        // made first, but the short one has only one place for its number.
        let above = ((0.0, 300.0), (700.0, 300.0));
        let below = ((0.0, 403.0), (700.0, 403.0));
        let between = ((360.0, 301.5), (360.0, 401.5));
        let numbers = number_positions(&[above, below, between], 35.0, &[], SHEET);

        assert_eq!(numbers[2], on_its_line(360.0, 351.5));
        for long in &numbers[..2] {
            assert_eq!(long.points_at, None);
            let apart = (long.x - 360.0).hypot(long.y - 351.5);
            assert!(apart > 70.0, "only {apart:.1} from the short cut's number");
        }
        assert_eq!(numbers[0].y, 300.0);
        assert_eq!(numbers[1].y, 403.0);
    }

    #[test]
    fn a_number_with_no_room_on_its_line_stands_beside_it_with_a_pointer() {
        // Three short cuts side by side, 30 apart: too close for three
        // circles 40 across, and too short to move a number along.
        let lines = [
            ((300.0, 200.0), (300.0, 250.0)),
            ((330.0, 200.0), (330.0, 250.0)),
            ((360.0, 200.0), (360.0, 250.0)),
        ];
        let numbers = number_positions(&lines, 20.0, &[], SHEET);

        assert_eq!(numbers[0], on_its_line(300.0, 225.0));
        assert_eq!(numbers[2], on_its_line(360.0, 225.0));

        // The middle one points at its own line, from clear of it.
        let (dot_x, dot_y) = numbers[1].points_at.expect("a pointer");
        assert_eq!(dot_x, 330.0);
        assert!((200.0..=250.0).contains(&dot_y));
        let reach = (numbers[1].x - dot_x).hypot(numbers[1].y - dot_y);
        assert!(reach >= 40.0, "the pointer is hidden under its number");
        assert!(reach < 100.0, "the number is {reach:.1} from its line");

        for other in [&numbers[0], &numbers[2]] {
            let apart = (numbers[1].x - other.x).hypot(numbers[1].y - other.y);
            assert!(apart > 40.0);
            // Neither is the spot it points at under another number.
            assert!((dot_x - other.x).hypot(dot_y - other.y) > 20.0);
        }
    }

    #[test]
    fn no_two_cut_numbers_touch_and_each_is_on_its_own_line() {
        let jobs = [
            include_str!("../examples/cabinet.txt").to_string(),
            include_str!("../examples/cabinet.txt").to_string() + "\ntrim, 10",
            include_str!("../examples/bookcase.txt").to_string(),
            include_str!("../examples/utility-room.txt").to_string(),
            include_str!("../examples/utility-room.txt").to_string() + "\ntrim, 10",
            // Parts too small for a number each: some must stand beside.
            "sheet, 1200, 600\npart, Block, 80, 50, 40\npart, Wedge, 60, 30, 20".to_string(),
        ];
        let mut with_a_pointer = 0;
        for (job_number, job) in jobs.iter().enumerate() {
            let layout = best_layout(&input::parse(job).unwrap());
            for (sheet_number, sheet) in layout.sheets.iter().enumerate() {
                let svg = drawing(sheet, 111.0);
                let numbers = numbers_drawn(&svg);
                assert_eq!(numbers.len(), sheet.cuts.len());
                let place = format!("job {job_number}, sheet {}", sheet_number + 1);

                let mut off_their_lines = 0;
                for (index, &(x, y, radius)) in numbers.iter().enumerate() {
                    for (other, &(other_x, other_y, _)) in
                        numbers.iter().enumerate().skip(index + 1)
                    {
                        let apart = (x - other_x).hypot(y - other_y);
                        assert!(
                            apart > 2.0 * radius,
                            "{place}: the numbers of cuts {} and {} overlap",
                            index + 1,
                            other + 1
                        );
                    }
                    let (start, end, _) = cut_line(&sheet.cuts[index]);
                    let on_its_line = (start.0 - 0.1..=end.0 + 0.1).contains(&x)
                        && (start.1 - 0.1..=end.1 + 0.1).contains(&y);
                    if !on_its_line {
                        off_their_lines += 1;
                    }
                }

                // A number is off its line only if it has a pointer to it,
                // and the examples have room for every number on its line.
                let pointers = svg.matches("<g class=\"pointer\">").count();
                assert_eq!(off_their_lines, pointers, "{place}");
                if job_number < 5 {
                    assert_eq!(pointers, 0, "{place}");
                }
                with_a_pointer += pointers;
            }
        }
        assert!(with_a_pointer > 0, "the small parts should need pointers");
    }

    #[test]
    fn pointers_and_cut_lines_are_drawn_under_the_numbers() {
        let job =
            input::parse("sheet, 1200, 600\npart, Block, 80, 50, 40\npart, Wedge, 60, 30, 20")
                .unwrap();
        let svg = drawing(&best_layout(&job).sheets[0], 111.0);
        let last_line = svg.rfind("<line class=\"cut\"").unwrap();
        let last_pointer = svg.rfind("<g class=\"pointer\">").unwrap();
        let first_number = svg.find("<g class=\"number\">").unwrap();
        assert!(last_line < first_number);
        assert!(last_pointer < first_number);
    }

    #[test]
    fn a_narrow_strip_gets_its_name_and_size_on_one_line() {
        let strip = Rect {
            x: 0,
            y: 0,
            w: 564,
            h: 100,
        };
        let one_line = label("part-label", &strip, "Top rail", "564 × 100", 35.0);
        assert_eq!(one_line.svg.matches("<tspan").count(), 1);
        assert!(one_line.svg.contains(">Top rail (564 × 100)</tspan>"));
        assert_eq!(one_line.text_height, 35.0);

        let panel = Rect {
            x: 0,
            y: 0,
            w: 720,
            h: 560,
        };
        let stacked = label("part-label", &panel, "Side", "720 × 560", 35.0);
        assert_eq!(stacked.svg.matches("<tspan").count(), 2);
        assert_eq!(stacked.text_height, 35.0);
    }

    #[test]
    fn only_offcuts_with_room_for_readable_writing_are_labelled() {
        // The part leaves a 497 × 300 offcut beside it and a 1000 × 17 sliver
        // below, where the rip runs the whole length of the sheet.
        let job = input::parse("sheet, 1000, 320\npart, Top, 500, 300").unwrap();
        let svg = drawing(&best_layout(&job).sheets[0], 145.0);

        assert_eq!(svg.matches("class=\"offcut\"").count(), 2);
        assert_eq!(svg.matches("class=\"offcut-label\"").count(), 1);
        assert!(svg.contains(">497 × 300</tspan>"));
    }

    #[test]
    fn a_sheet_heading_gives_the_thickness() {
        let job = input::parse(include_str!("../examples/bookcase.txt")).unwrap();
        let html = page("shed", &best_layout(&job), &[]);

        assert!(html.contains("<h2>shed, sheet 1 of 2: 2440 × 1220 × 18 mm (to buy)</h2>"));
        assert!(html.contains("<h2>shed, sheet 2 of 2: 2440 × 1220 × 6 mm (to buy)</h2>"));
    }

    #[test]
    fn sheets_to_buy_are_marked() {
        let job = input::parse(
            "sheet, 1000, 500, buy\nsheet, 600, 300\npart, Top, 900, 400\npart, Rail, 550, 250",
        )
        .unwrap();
        let html = page("shed", &best_layout(&job), &[]);

        assert_eq!(html.matches("<h2>").count(), 2);
        assert!(html.contains(": 1000 × 500 mm (to buy)</h2>"));
        assert!(html.contains(": 600 × 300 mm</h2>"));
    }

    #[test]
    fn page_shows_every_sheet_part_and_cut() {
        let job = input::parse(
            "sheet, 1000, 500\npart, Top & <bottom>, 400, 300, 2\npart, Rail, 400, 100",
        )
        .unwrap();
        let layout = best_layout(&job);
        let html = page(
            "Tom & Jo's <shed>",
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
        assert!(html.contains("<title>Cutting layout: Tom &amp; Jo's &lt;shed&gt;</title>"));
        assert!(html.contains("<h1>Cutting layout: Tom &amp; Jo's &lt;shed&gt;</h1>"));
        assert!(html.contains("<h2>Tom &amp; Jo's &lt;shed&gt;, sheet 1 of 1: 1000 × 500 mm</h2>"));
        assert!(html.contains("<p>A summary line.</p>"));
        assert!(html.contains("<p class=\"warning\">NOT CUT: 1 × Thing.</p>"));
        assert!(html.contains(
            "<p>Parts: 1 × Rail (400 × 100), 2 × Top &amp; &lt;bottom&gt; (400 × 300)</p>"
        ));
        // The awkward name is escaped inside the drawing as well.
        assert!(!html.contains("<bottom>"));
    }
}
