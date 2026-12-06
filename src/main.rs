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

use input::Job;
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

    let sheets_in_stock: u32 = job.sheets.iter().map(|sheet| sheet.count).sum();
    let sheet_area = layout.sheet_area();
    let placed_area = layout.placed_area();
    if sheet_area > 0 {
        lines.push(format!(
            "Sheets used: {} of {}. The parts take up {:.2} m² of their {:.2} m² ({}%).",
            layout.sheets.len(),
            sheets_in_stock,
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
