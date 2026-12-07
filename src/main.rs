//! kerf: works out how to cut plywood sheets into the parts you need.
//!
//! Run it with the name of a job file:
//!
//! ```text
//! cargo run -- examples/cabinet.txt
//! ```
//!
//! It writes the cutting diagrams to `examples/cabinet.html`, which opens in
//! any web browser. The work is split over three files:
//!
//! - `input.rs` reads the job file,
//! - `layout.rs` decides where each part goes,
//! - `draw.rs` turns the result into a page of drawings.

mod draw;
mod input;
mod layout;

use std::fs;
use std::path::{Path, PathBuf};

use input::{Job, SheetSpec, Supply};
use layout::{Layout, Piece, SheetLayout, tally};

fn main() {
    if let Err(message) = run() {
        eprintln!("kerf: {message}");
        std::process::exit(1);
    }
}

fn run() -> Result<(), String> {
    // The first argument is the program's own name, so skip it.
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (job_path, page_path) = match args.as_slice() {
        [job] => (
            PathBuf::from(job),
            PathBuf::from(job).with_extension("html"),
        ),
        [job, page] => (PathBuf::from(job), PathBuf::from(page)),
        _ => {
            return Err(
                "give the job file to read, like this: kerf cabinet.txt [layout.html]".to_string(),
            );
        }
    };
    if page_path == job_path {
        return Err(format!(
            "the layout would overwrite {}; give a second file name for it",
            job_path.display()
        ));
    }

    let text = fs::read_to_string(&job_path)
        .map_err(|error| format!("cannot read {}: {error}", job_path.display()))?;
    let job =
        input::parse(&text).map_err(|problem| format!("{}, {problem}", job_path.display()))?;

    let layout = layout::best_layout(&job);
    let summary = summarise(&job, &layout);

    let page = draw::page(&job_name(&job_path), &layout, &summary);
    fs::write(&page_path, page)
        .map_err(|error| format!("cannot write {}: {error}", page_path.display()))?;

    for line in &summary {
        println!("{line}");
    }
    println!("The cutting diagrams are in {}", page_path.display());
    Ok(())
}

/// The name that goes on the printed pages: the job file's name without its
/// folder or its ending, so `plans/garage.txt` is called `garage`.
fn job_name(job_path: &Path) -> String {
    match job_path.file_stem() {
        Some(name) => name.to_string_lossy().into_owned(),
        None => "job".to_string(),
    }
}

/// Describes the result in a few lines, for the terminal and the top of the page.
fn summarise(job: &Job, layout: &Layout) -> Vec<String> {
    let mut lines = Vec::new();

    // What to buy, when the job file asks for that to be worked out.
    if job.sheets.iter().any(|sheet| sheet.supply == Supply::Buy) {
        let bought = layout.sheets.iter().filter(|sheet| sheet.bought);
        let to_buy: Vec<String> = tally(bought.map(SheetLayout::label))
            .into_iter()
            .map(|(count, size)| format!("{count} of {size}"))
            .collect();
        if to_buy.is_empty() {
            lines.push("Sheets to buy: none.".to_string());
        } else {
            lines.push(format!("Sheets to buy: {}.", to_buy.join(", ")));
        }
    }

    // How many of the sheets you already have get cut.
    let mut sheets_in_stock = 0;
    for sheet in &job.sheets {
        if let Supply::InStock(count) = sheet.supply {
            sheets_in_stock += count;
        }
    }
    if sheets_in_stock > 0 {
        let used = layout.sheets.iter().filter(|sheet| !sheet.bought).count();
        lines.push(format!(
            "Sheets used from the ones you have: {used} of {sheets_in_stock}."
        ));
    }

    let sheet_area = layout.sheet_area();
    let placed_area = layout.placed_area();
    if sheet_area > 0 {
        lines.push(format!(
            "The parts take up {:.2} m² of the {:.2} m² in those sheets ({}%).",
            square_metres(placed_area),
            square_metres(sheet_area),
            placed_area * 100 / sheet_area,
        ));
    }
    if let Some((sheet, offcut)) = layout.largest_offcut() {
        lines.push(format!(
            "The largest offcut is {} × {} mm, on sheet {}.",
            offcut.w,
            offcut.h,
            sheet + 1
        ));
    }

    // Say which pieces were left out, and why.
    let left_out = layout
        .unplaced
        .iter()
        .map(|piece| format!("{}, {}", piece.label(), reason_not_cut(job, piece)));
    for (count, piece_and_reason) in tally(left_out) {
        lines.push(format!("NOT CUT: {count} × {piece_and_reason}."));
    }
    lines
}

/// Explains why a piece found no place.
fn reason_not_cut(job: &Job, piece: &Piece) -> String {
    // What to call the sheets this piece could have been cut from.
    let thicknesses_in_use = job.sheets.iter().any(|sheet| sheet.thickness.is_some());
    let sheets = match piece.thickness {
        Some(thickness) => format!("{thickness} mm sheets"),
        None if thicknesses_in_use => "sheets without a thickness".to_string(),
        None => "sheets".to_string(),
    };

    let right_thickness: Vec<&SheetSpec> = job
        .sheets
        .iter()
        .filter(|sheet| sheet.thickness == piece.thickness)
        .collect();
    let fits_one_untrimmed = right_thickness
        .iter()
        .any(|sheet| piece.fits_sheet(sheet.length, sheet.width));
    let fits_one = right_thickness.iter().any(|sheet| {
        let (length, width) = job.room_on(sheet);
        piece.fits_sheet(length, width)
    });

    if right_thickness.is_empty() {
        format!("the job lists no {sheets}")
    } else if !fits_one_untrimmed {
        format!("too big for your {sheets}")
    } else if !fits_one {
        format!("too big for your {sheets} without using their factory edges")
    } else {
        format!("no room left on your {sheets}")
    }
}

fn square_metres(square_millimetres: u64) -> f64 {
    square_millimetres as f64 / 1_000_000.0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_job_is_named_after_its_file() {
        assert_eq!(
            job_name(Path::new("plans/utility-room.txt")),
            "utility-room"
        );
        assert_eq!(job_name(Path::new("garage")), "garage");
    }

    fn summary_for(job_text: &str) -> Vec<String> {
        let job = input::parse(job_text).unwrap();
        summarise(&job, &layout::best_layout(&job))
    }

    #[test]
    fn says_how_many_sheets_to_buy() {
        let summary = summary_for("sheet, 2440, 1220, buy\npart, Panel, 1200, 1200, 5");
        assert_eq!(
            summary,
            [
                "Sheets to buy: 3 of 2440 × 1220 mm.",
                "The parts take up 7.20 m² of the 8.93 m² in those sheets (80%).",
                "The largest offcut is 1237 × 1200 mm, on sheet 3.",
            ]
        );
    }

    #[test]
    fn counts_bought_sheets_and_your_own_separately() {
        let summary = summary_for(
            "sheet, 2440, 1220, buy\nsheet, 1220, 1220, 2\npart, Panel, 1200, 1200, 4\npart, Giant, 3000, 400",
        );
        assert_eq!(summary[0], "Sheets to buy: 1 of 2440 × 1220 mm.");
        assert_eq!(summary[1], "Sheets used from the ones you have: 2 of 2.");
        assert_eq!(
            summary.last().unwrap(),
            "NOT CUT: 1 × Giant (3000 × 400), too big for your sheets."
        );
    }

    #[test]
    fn gives_a_number_to_buy_for_each_thickness() {
        let summary = summary_for(include_str!("../examples/bookcase.txt"));
        assert_eq!(
            summary[0],
            "Sheets to buy: 1 of 2440 × 1220 × 18 mm, 1 of 2440 × 1220 × 6 mm."
        );
    }

    #[test]
    fn says_why_each_part_was_not_cut() {
        let summary = summary_for(
            "sheet, 1000, 500, 18mm\n\
             sheet, 1000, 500\n\
             part, Shelf, 600, 400, 2, 18mm\n\
             part, Giant, 3000, 400, 18mm\n\
             part, Back, 600, 400, 6mm\n\
             part, Plinth, 2000, 100",
        );
        let not_cut: Vec<&String> = summary
            .iter()
            .filter(|line| line.starts_with("NOT CUT"))
            .collect();
        assert_eq!(
            not_cut,
            [
                "NOT CUT: 1 × Back (600 × 400), the job lists no 6 mm sheets.",
                "NOT CUT: 1 × Giant (3000 × 400), too big for your 18 mm sheets.",
                "NOT CUT: 1 × Plinth (2000 × 100), too big for your sheets without a thickness.",
                "NOT CUT: 1 × Shelf (600 × 400), no room left on your 18 mm sheets.",
            ]
        );
    }

    #[test]
    fn says_when_a_part_only_fits_a_sheet_by_using_its_factory_edges() {
        // 2425 fits between the trimming cut and the far end of the sheet,
        // but only by running into the last 10 mm before the factory edge.
        let summary = summary_for("trim, 10\nsheet, 2440, 1220, buy\npart, Long, 2425, 300");
        assert_eq!(
            summary.last().unwrap(),
            "NOT CUT: 1 × Long (2425 × 300), too big for your sheets without using their factory edges."
        );
    }

    #[test]
    fn without_a_buy_line_nothing_is_said_about_buying() {
        let summary =
            summary_for("sheet, 1200, 600\nsheet, 2440, 1220, 2\npart, Shelf, 500, 300, 2");
        assert_eq!(summary[0], "Sheets used from the ones you have: 1 of 3.");
        assert!(!summary.iter().any(|line| line.contains("buy")));
    }

    #[test]
    fn says_when_nothing_needs_buying() {
        let summary =
            summary_for("sheet, 2440, 1220, buy\nsheet, 1200, 600\npart, Shelf, 500, 300, 2");
        assert_eq!(summary[0], "Sheets to buy: none.");
        assert_eq!(summary[1], "Sheets used from the ones you have: 1 of 1.");
    }
}
