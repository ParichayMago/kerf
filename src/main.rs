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
use std::path::PathBuf;

use input::{Job, Supply};
use layout::{Layout, Piece, tally};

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

    let page = draw::page(&layout, &summary);
    fs::write(&page_path, page)
        .map_err(|error| format!("cannot write {}: {error}", page_path.display()))?;

    for line in &summary {
        println!("{line}");
    }
    println!("The cutting diagrams are in {}", page_path.display());
    Ok(())
}

/// Describes the result in a few lines, for the terminal and the top of the page.
fn summarise(job: &Job, layout: &Layout) -> Vec<String> {
    let mut lines = Vec::new();

    // What to buy, when the job file asks for that to be worked out.
    if job.sheets.iter().any(|sheet| sheet.supply == Supply::Buy) {
        let bought = layout.sheets.iter().filter(|sheet| sheet.bought);
        let to_buy: Vec<String> =
            tally(bought.map(|sheet| format!("{} × {} mm", sheet.length, sheet.width)))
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
    if let Some(offcut) = layout.largest_offcut() {
        lines.push(format!(
            "The largest offcut is {} × {} mm.",
            offcut.w, offcut.h
        ));
    }

    // Say which pieces were left out, and why.
    let (too_big, no_room): (Vec<&Piece>, Vec<&Piece>) =
        layout.unplaced.iter().partition(|piece| {
            !job.sheets
                .iter()
                .any(|sheet| piece.fits_sheet(sheet.length, sheet.width))
        });
    for (pieces, reason) in [
        (too_big, "too big for any of your sheets"),
        (no_room, "no room left on your sheets"),
    ] {
        for (count, label) in tally(pieces.into_iter().map(Piece::label)) {
            lines.push(format!("NOT CUT: {count} × {label}, {reason}."));
        }
    }
    lines
}

fn square_metres(square_millimetres: u64) -> f64 {
    square_millimetres as f64 / 1_000_000.0
}

#[cfg(test)]
mod tests {
    use super::*;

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
                "The largest offcut is 1237 × 1220 mm.",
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
            "NOT CUT: 1 × Giant (3000 × 400), too big for any of your sheets."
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
