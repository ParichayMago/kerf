//! Works out where each part goes on the sheets.
//!
//! A saw cuts in a straight line from one edge of a piece to the opposite
//! edge; it cannot stop halfway or turn a corner. So the layout is built the
//! way you would cut it:
//!
//! 1. Every sheet starts as one free rectangle.
//! 2. A part goes into the top-left corner of a free rectangle.
//! 3. Two straight cuts release the part. What remains is two smaller free
//!    rectangles, one to the right of the part and one below it. Each starts
//!    one blade width (the kerf) away from the part, because the blade turns
//!    that strip into sawdust.
//! 4. Repeat with the next part.
//!
//! There are many reasonable ways to choose the order of the parts, which
//! free rectangle to use and which of the two cuts to make first. No single
//! choice is best for every job, so `best_layout` tries every combination
//! and keeps the layout that needs the fewest sheets bought and wastes least.

use crate::input::{Job, Supply};

/// A rectangle on a sheet, in millimetres. `x` runs along the sheet's length
/// and `y` across its width, both measured from the top-left corner.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rect {
    pub x: u32,
    pub y: u32,
    pub w: u32,
    pub h: u32,
}

impl Rect {
    pub fn area(&self) -> u64 {
        self.w as u64 * self.h as u64
    }
}

/// One single piece of wood to cut. A part with a count of 4 becomes 4 pieces.
#[derive(Clone, Debug)]
pub struct Piece {
    pub name: String,
    pub length: u32,
    pub width: u32,
    pub can_turn: bool,
}

impl Piece {
    pub fn area(&self) -> u64 {
        self.length as u64 * self.width as u64
    }

    /// The space the piece takes along the sheet (`w`) and across it (`h`).
    /// A turned piece lies with its length across the sheet.
    fn size(&self, turned: bool) -> (u32, u32) {
        if turned {
            (self.width, self.length)
        } else {
            (self.length, self.width)
        }
    }

    /// The piece as it is named in lists, for example `Side (720 × 560)`.
    pub fn label(&self) -> String {
        format!("{} ({} × {})", self.name, self.length, self.width)
    }

    /// Whether the piece could go on an empty sheet of this size at all.
    pub fn fits_sheet(&self, length: u32, width: u32) -> bool {
        let fits_straight = self.length <= length && self.width <= width;
        let fits_turned = self.can_turn && self.width <= length && self.length <= width;
        fits_straight || fits_turned
    }
}

/// A piece together with the place it was given on a sheet.
#[derive(Clone, Debug)]
pub struct Placed {
    pub piece: Piece,
    pub rect: Rect,
}

/// One saw cut.
#[derive(Clone, Copy, Debug)]
pub struct Cut {
    /// The strip of wood the blade removes.
    pub strip: Rect,
    /// True when the cut runs across the sheet's width (down the drawing),
    /// false when it runs along the sheet's length.
    pub runs_down: bool,
}

/// How one sheet gets cut up.
#[derive(Clone, Debug)]
pub struct SheetLayout {
    pub length: u32,
    pub width: u32,
    /// True for a sheet that has to be bought, false for one you have.
    pub bought: bool,
    pub placed: Vec<Placed>,
    /// The saw cuts, in the order to make them.
    pub cuts: Vec<Cut>,
    /// The free rectangles. While the layout is being built this is the space
    /// still available; afterwards it is the offcuts you get to keep.
    pub offcuts: Vec<Rect>,
}

/// The finished answer: the sheets to cut, and any pieces that did not fit.
#[derive(Clone, Debug)]
pub struct Layout {
    pub sheets: Vec<SheetLayout>,
    pub unplaced: Vec<Piece>,
}

impl Layout {
    /// The total area of the sheets that get cut into.
    pub fn sheet_area(&self) -> u64 {
        self.sheets
            .iter()
            .map(|sheet| sheet.length as u64 * sheet.width as u64)
            .sum()
    }

    /// The total area of the sheets that have to be bought.
    fn bought_area(&self) -> u64 {
        self.sheets
            .iter()
            .filter(|sheet| sheet.bought)
            .map(|sheet| sheet.length as u64 * sheet.width as u64)
            .sum()
    }

    /// The total area of the pieces that found a place.
    pub fn placed_area(&self) -> u64 {
        self.sheets
            .iter()
            .flat_map(|sheet| &sheet.placed)
            .map(|placed| placed.piece.area())
            .sum()
    }

    fn unplaced_area(&self) -> u64 {
        self.unplaced.iter().map(Piece::area).sum()
    }

    /// The biggest single offcut on any sheet, if there is one.
    pub fn largest_offcut(&self) -> Option<Rect> {
        self.sheets
            .iter()
            .flat_map(|sheet| &sheet.offcuts)
            .copied()
            .max_by_key(Rect::area)
    }

    /// Decides which of two layouts to keep.
    fn is_better_than(&self, other: &Layout) -> bool {
        // Most important: leave out as little as possible.
        if self.unplaced_area() != other.unplaced_area() {
            return self.unplaced_area() < other.unplaced_area();
        }
        // Then: buy as little as possible.
        if self.bought_area() != other.bought_area() {
            return self.bought_area() < other.bought_area();
        }
        // Then: cut into as little sheet material as possible.
        if self.sheet_area() != other.sheet_area() {
            return self.sheet_area() < other.sheet_area();
        }
        // Then: one big offcut is more useful than several small ones.
        let largest = |layout: &Layout| layout.largest_offcut().map_or(0, |offcut| offcut.area());
        largest(self) > largest(other)
    }
}

/// Counts repeated labels, keeping them in the order they first appear:
/// `["Side", "Shelf", "Side"]` becomes `[(2, "Side"), (1, "Shelf")]`.
pub fn tally(labels: impl Iterator<Item = String>) -> Vec<(usize, String)> {
    let mut counts: Vec<(usize, String)> = Vec::new();
    for label in labels {
        match counts.iter_mut().find(|(_, seen)| *seen == label) {
            Some((count, _)) => *count += 1,
            None => counts.push((1, label)),
        }
    }
    counts
}

/// Which pieces to place first. Big, awkward pieces go first while there is
/// still room; the rules differ in what counts as "big".
#[derive(Clone, Copy, Debug)]
enum PieceOrder {
    LargestArea,
    LongestSide,
    WidestShortSide,
    LongestOutline,
}

/// Which free rectangle to put a piece in. Each rule prefers a snug fit; they
/// differ in how snugness is measured.
#[derive(Clone, Copy, Debug)]
enum FitRule {
    /// Least area left over.
    Area,
    /// The smaller of the two gaps (right and below) is as small as possible.
    SmallGap,
    /// The larger of the two gaps is as small as possible.
    LargeGap,
}

/// Which of the two cuts to make first. The first cut runs right across the
/// free rectangle, so it decides which of the two leftovers gets the corner
/// diagonally opposite the part.
#[derive(Clone, Copy, Debug)]
enum CutRule {
    /// Always cut down the sheet first (the cut runs across the width).
    DownFirst,
    /// Always cut along the sheet first (the cut runs along the length).
    AlongFirst,
    /// Give the corner to whichever leftover is on the side with more room.
    FavourBigGap,
    /// Give the corner to whichever leftover is on the side with less room.
    FavourSmallGap,
}

/// Which sheet to start on when a new one is needed.
#[derive(Clone, Copy, Debug)]
enum SheetOrder {
    LargestFirst,
    SmallestFirst,
}

/// One combination of the choices above.
#[derive(Clone, Copy, Debug)]
struct Strategy {
    piece_order: PieceOrder,
    fit_rule: FitRule,
    cut_rule: CutRule,
    sheet_order: SheetOrder,
    /// Whether to use up the sheets you have before starting on bought ones,
    /// whatever their sizes. Usually that saves money, but not when a job
    /// would fit on one bought sheet and this rule cuts into a spare as well.
    own_sheets_first: bool,
}

/// One sheet that is available to cut.
#[derive(Clone, Copy, Debug)]
struct StockSheet {
    length: u32,
    width: u32,
    bought: bool,
}

impl StockSheet {
    fn area(&self) -> u64 {
        self.length as u64 * self.width as u64
    }
}

/// A place a piece could go: which sheet, which free rectangle on it, and
/// whether the piece is turned.
struct Spot {
    sheet: usize,
    offcut: usize,
    turned: bool,
}

/// Tries every strategy and returns the best layout found.
pub fn best_layout(job: &Job) -> Layout {
    // Write out every single piece and every single sheet.
    let mut pieces = Vec::new();
    for part in &job.parts {
        for _ in 0..part.count {
            pieces.push(Piece {
                name: part.name.clone(),
                length: part.length,
                width: part.width,
                can_turn: !part.keep_grain,
            });
        }
    }
    let mut stock = Vec::new();
    for sheet in &job.sheets {
        let (count, bought) = match sheet.supply {
            Supply::InStock(count) => (count as usize, false),
            // One sheet per piece is the most a job could ever need, so
            // offering that many is the same as offering an endless supply.
            Supply::Buy => (pieces.len(), true),
        };
        for _ in 0..count {
            stock.push(StockSheet {
                length: sheet.length,
                width: sheet.width,
                bought,
            });
        }
    }

    let mut best: Option<Layout> = None;
    for strategy in all_strategies() {
        let layout = pack(&pieces, &stock, job.kerf, strategy);
        let improved = match &best {
            Some(best_so_far) => layout.is_better_than(best_so_far),
            None => true,
        };
        if improved {
            best = Some(layout);
        }
    }
    best.expect("there is at least one strategy")
}

fn all_strategies() -> Vec<Strategy> {
    use {CutRule::*, FitRule::*, PieceOrder::*, SheetOrder::*};

    let mut strategies = Vec::new();
    for piece_order in [LargestArea, LongestSide, WidestShortSide, LongestOutline] {
        for fit_rule in [Area, SmallGap, LargeGap] {
            for cut_rule in [DownFirst, AlongFirst, FavourBigGap, FavourSmallGap] {
                for sheet_order in [LargestFirst, SmallestFirst] {
                    for own_sheets_first in [true, false] {
                        strategies.push(Strategy {
                            piece_order,
                            fit_rule,
                            cut_rule,
                            sheet_order,
                            own_sheets_first,
                        });
                    }
                }
            }
        }
    }
    strategies
}

/// Builds one layout by following one strategy.
fn pack(pieces: &[Piece], stock: &[StockSheet], kerf: u32, strategy: Strategy) -> Layout {
    // Sort copies, so the caller's lists stay as they were for the next strategy.
    // Comparing b with a (instead of a with b) sorts biggest first.
    let mut pieces = pieces.to_vec();
    pieces.sort_by(|a, b| {
        let size = |piece: &Piece| -> u64 {
            match strategy.piece_order {
                PieceOrder::LargestArea => piece.area(),
                PieceOrder::LongestSide => piece.length.max(piece.width) as u64,
                PieceOrder::WidestShortSide => piece.length.min(piece.width) as u64,
                PieceOrder::LongestOutline => piece.length as u64 + piece.width as u64,
            }
        };
        size(b).cmp(&size(a))
    });

    let mut stock = stock.to_vec();
    stock.sort_by(|a, b| {
        let by_size = match strategy.sheet_order {
            SheetOrder::LargestFirst => b.area().cmp(&a.area()),
            SheetOrder::SmallestFirst => a.area().cmp(&b.area()),
        };
        // `false` sorts before `true`, so this puts your own sheets first.
        let own_first = a.bought.cmp(&b.bought);
        // `then` uses the second comparison only to settle ties in the first.
        if strategy.own_sheets_first {
            own_first.then(by_size)
        } else {
            by_size.then(own_first)
        }
    });

    let mut layout = Layout {
        sheets: Vec::new(),
        unplaced: Vec::new(),
    };

    for piece in pieces {
        let mut spot = find_best_spot(&layout.sheets, &piece, strategy.fit_rule);

        // No room on the sheets already started: start the next sheet that is
        // big enough, if there is one, and look again.
        if spot.is_none() {
            let big_enough = stock
                .iter()
                .position(|sheet| piece.fits_sheet(sheet.length, sheet.width));
            if let Some(index) = big_enough {
                layout.sheets.push(SheetLayout::new(stock.remove(index)));
                spot = find_best_spot(&layout.sheets, &piece, strategy.fit_rule);
            }
        }

        match spot {
            Some(spot) => layout.sheets[spot.sheet].place(
                piece,
                spot.offcut,
                spot.turned,
                kerf,
                strategy.cut_rule,
            ),
            None => layout.unplaced.push(piece),
        }
    }
    layout
}

/// Looks through every free rectangle on every started sheet for the one
/// that fits the piece most snugly.
fn find_best_spot(sheets: &[SheetLayout], piece: &Piece, rule: FitRule) -> Option<Spot> {
    let mut best_spot = None;
    let mut least_spare = u64::MAX;

    for (sheet_index, sheet) in sheets.iter().enumerate() {
        for (offcut_index, offcut) in sheet.offcuts.iter().enumerate() {
            for turned in [false, true] {
                if turned && !piece.can_turn {
                    continue;
                }
                let (w, h) = piece.size(turned);
                if w > offcut.w || h > offcut.h {
                    continue; // does not fit this way round
                }

                let gap_right = (offcut.w - w) as u64;
                let gap_below = (offcut.h - h) as u64;
                let spare = match rule {
                    FitRule::Area => offcut.area() - piece.area(),
                    FitRule::SmallGap => gap_right.min(gap_below),
                    FitRule::LargeGap => gap_right.max(gap_below),
                };
                if spare < least_spare {
                    least_spare = spare;
                    best_spot = Some(Spot {
                        sheet: sheet_index,
                        offcut: offcut_index,
                        turned,
                    });
                }
            }
        }
    }
    best_spot
}

impl SheetLayout {
    /// A fresh sheet: nothing placed, and the whole sheet is free.
    fn new(sheet: StockSheet) -> SheetLayout {
        SheetLayout {
            length: sheet.length,
            width: sheet.width,
            bought: sheet.bought,
            placed: Vec::new(),
            cuts: Vec::new(),
            offcuts: vec![Rect {
                x: 0,
                y: 0,
                w: sheet.length,
                h: sheet.width,
            }],
        }
    }

    /// Puts a piece in the top-left corner of one of the free rectangles and
    /// replaces that rectangle with what is left of it after the two cuts.
    ///
    /// With the cut down the sheet made first, the result looks like this:
    ///
    /// ```text
    ///   +-------+-+---------+
    ///   | piece | |         |
    ///   +-------+ |  right  |      The narrow strips are the two saw
    ///   +-------+ |         |      cuts, each one kerf wide.
    ///   | below | |         |
    ///   +-------+-+---------+
    /// ```
    ///
    /// With the cut along the sheet made first, `below` runs the full length
    /// and `right` is only as tall as the piece.
    fn place(&mut self, piece: Piece, offcut_index: usize, turned: bool, kerf: u32, rule: CutRule) {
        let free = self.offcuts.remove(offcut_index);
        let (w, h) = piece.size(turned);

        // How much room is left beside the piece, before any cutting.
        let gap_right = free.w - w;
        let gap_below = free.h - h;

        let down_first = match rule {
            CutRule::DownFirst => true,
            CutRule::AlongFirst => false,
            CutRule::FavourBigGap => gap_right > gap_below,
            CutRule::FavourSmallGap => gap_right <= gap_below,
        };

        // The first cut runs right across the free rectangle; the second only
        // has to cross the strip that holds the piece.
        let (down_cut_length, along_cut_length) =
            if down_first { (free.h, w) } else { (h, free.w) };

        // The blade removes a strip one kerf wide beside the piece. If the gap
        // is narrower than the blade, the cut just trims the gap away.
        let down_cut = Cut {
            strip: Rect {
                x: free.x + w,
                y: free.y,
                w: kerf.min(gap_right),
                h: down_cut_length,
            },
            runs_down: true,
        };
        let along_cut = Cut {
            strip: Rect {
                x: free.x,
                y: free.y + h,
                w: along_cut_length,
                h: kerf.min(gap_below),
            },
            runs_down: false,
        };

        // A gap of zero means the piece already reaches that edge: no cut.
        let mut cuts = Vec::new();
        if gap_right > 0 {
            cuts.push(down_cut);
        }
        if gap_below > 0 {
            cuts.push(along_cut);
        }
        if !down_first {
            cuts.reverse();
        }
        self.cuts.extend(cuts);

        // What is left starts on the far side of each cut. `saturating_sub`
        // stops at zero instead of going negative when the gap is thinner
        // than the blade.
        let right = Rect {
            x: free.x + w + kerf,
            y: free.y,
            w: gap_right.saturating_sub(kerf),
            h: down_cut_length,
        };
        let below = Rect {
            x: free.x,
            y: free.y + h + kerf,
            w: along_cut_length,
            h: gap_below.saturating_sub(kerf),
        };
        for leftover in [right, below] {
            if leftover.w > 0 && leftover.h > 0 {
                self.offcuts.push(leftover);
            }
        }

        self.placed.push(Placed {
            piece,
            rect: Rect {
                x: free.x,
                y: free.y,
                w,
                h,
            },
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::input;

    fn layout_for(job_text: &str) -> Layout {
        best_layout(&input::parse(job_text).unwrap())
    }

    /// Makes the cuts on a sheet one after another, the way you would at the
    /// saw, and returns the pieces of wood you end up holding. Panics if a
    /// cut could not be made: every cut must cross one piece from edge to edge.
    fn saw_up(sheet: &SheetLayout, kerf: u32) -> Vec<Rect> {
        let mut pieces = vec![Rect {
            x: 0,
            y: 0,
            w: sheet.length,
            h: sheet.width,
        }];

        for (number, cut) in sheet.cuts.iter().enumerate() {
            let strip = cut.strip;
            let crossed = pieces.iter().position(|piece| {
                if cut.runs_down {
                    strip.y == piece.y
                        && strip.h == piece.h
                        && strip.x > piece.x
                        && strip.x + strip.w <= piece.x + piece.w
                } else {
                    strip.x == piece.x
                        && strip.w == piece.w
                        && strip.y > piece.y
                        && strip.y + strip.h <= piece.y + piece.h
                }
            });
            let Some(index) = crossed else {
                panic!(
                    "cut {} ({cut:?}) does not cross any piece edge to edge: {pieces:?}",
                    number + 1
                );
            };
            let piece = pieces.remove(index);

            // The piece falls into a near part and a far part, with the blade's strip gone.
            let (near, far, blade) = if cut.runs_down {
                let far_x = strip.x + strip.w;
                (
                    Rect {
                        w: strip.x - piece.x,
                        ..piece
                    },
                    Rect {
                        x: far_x,
                        w: piece.x + piece.w - far_x,
                        ..piece
                    },
                    strip.w,
                )
            } else {
                let far_y = strip.y + strip.h;
                (
                    Rect {
                        h: strip.y - piece.y,
                        ..piece
                    },
                    Rect {
                        y: far_y,
                        h: piece.y + piece.h - far_y,
                        ..piece
                    },
                    strip.h,
                )
            };
            pieces.push(near);
            if far.area() > 0 {
                assert_eq!(
                    blade,
                    kerf,
                    "cut {} leaves wood on both sides, so it must be a full kerf wide",
                    number + 1
                );
                pieces.push(far);
            }
        }
        pieces
    }

    /// Checks that sawing a layout really gives every part at its exact size,
    /// that nothing is counted twice, and that no piece went missing.
    fn check(layout: &Layout, kerf: u32, pieces_wanted: usize) {
        let mut pieces_found = layout.unplaced.len();

        for sheet in &layout.sheets {
            let mut sawn = saw_up(sheet, kerf);
            pieces_found += sheet.placed.len();

            for placed in &sheet.placed {
                let (w, h) = (placed.rect.w, placed.rect.h);
                let (length, width) = (placed.piece.length, placed.piece.width);
                assert!(
                    (w, h) == (length, width)
                        || (placed.piece.can_turn && (w, h) == (width, length)),
                    "{placed:?} is the wrong size or was turned against the grain"
                );
            }
            // Each part and each offcut must be one of the sawn pieces, and
            // there must be no sawn pieces besides those.
            let expected = sheet
                .placed
                .iter()
                .map(|placed| placed.rect)
                .chain(sheet.offcuts.iter().copied());
            for rect in expected {
                let Some(index) = sawn.iter().position(|piece| *piece == rect) else {
                    panic!("{rect:?} does not come off the saw: {sawn:?}");
                };
                sawn.remove(index);
            }
            assert!(sawn.is_empty(), "pieces nobody asked for: {sawn:?}");
        }
        assert_eq!(pieces_found, pieces_wanted);
    }

    #[test]
    fn the_kerf_is_counted_between_parts() {
        // Two 600 mm parts and one 3 mm cut need 1203 mm.
        let fits = layout_for("sheet, 1203, 500\npart, Shelf, 600, 500, 2");
        assert!(fits.unplaced.is_empty());
        assert_eq!(fits.sheets.len(), 1);
        check(&fits, 3, 2);

        let one_short = layout_for("sheet, 1202, 500\npart, Shelf, 600, 500, 2");
        assert_eq!(one_short.unplaced.len(), 1);
        check(&one_short, 3, 2);

        let thin_blade = layout_for("kerf, 2\nsheet, 1202, 500\npart, Shelf, 600, 500, 2");
        assert!(thin_blade.unplaced.is_empty());
        check(&thin_blade, 2, 2);
    }

    #[test]
    fn a_part_the_size_of_the_sheet_needs_no_cuts() {
        let layout = layout_for("sheet, 800, 400\npart, Top, 800, 400");
        assert!(layout.unplaced.is_empty());
        assert!(layout.sheets[0].cuts.is_empty());
        assert!(layout.sheets[0].offcuts.is_empty());
    }

    #[test]
    fn a_gap_thinner_than_the_blade_is_trimmed_off() {
        let layout = layout_for("sheet, 802, 400\npart, Top, 800, 400");
        let sheet = &layout.sheets[0];
        assert_eq!(sheet.cuts.len(), 1);
        assert_eq!(
            sheet.cuts[0].strip,
            Rect {
                x: 800,
                y: 0,
                w: 2,
                h: 400
            }
        );
        assert!(sheet.offcuts.is_empty());
        check(&layout, 3, 1);
    }

    #[test]
    fn grain_stops_a_part_being_turned() {
        let turned = layout_for("sheet, 300, 500\npart, Door, 500, 300");
        assert_eq!(
            turned.sheets[0].placed[0].rect,
            Rect {
                x: 0,
                y: 0,
                w: 300,
                h: 500
            }
        );

        let kept = layout_for("sheet, 300, 500\npart, Door, 500, 300, grain");
        assert!(kept.sheets.is_empty());
        assert_eq!(kept.unplaced.len(), 1);
    }

    /// Lists the sheets a layout cuts as (length, width, bought), sorted so
    /// the order the sheets were started in does not matter.
    fn sheets_cut(layout: &Layout) -> Vec<(u32, u32, bool)> {
        let mut sheets: Vec<_> = layout
            .sheets
            .iter()
            .map(|sheet| (sheet.length, sheet.width, sheet.bought))
            .collect();
        sheets.sort();
        sheets
    }

    #[test]
    fn buy_works_out_how_many_sheets_are_needed() {
        // Two 1200 mm squares fit on a sheet, so five of them need three sheets.
        let layout = layout_for("sheet, 2440, 1220, buy\npart, Panel, 1200, 1200, 5");
        assert!(layout.unplaced.is_empty());
        assert_eq!(sheets_cut(&layout), [(2440, 1220, true); 3]);
        check(&layout, 3, 5);
    }

    #[test]
    fn sheets_you_have_are_used_before_buying_more() {
        let same_size =
            layout_for("sheet, 2440, 1220, 1\nsheet, 2440, 1220, buy\npart, Panel, 1200, 1200, 5");
        assert_eq!(
            sheets_cut(&same_size),
            [(2440, 1220, false), (2440, 1220, true), (2440, 1220, true)]
        );

        // The sheet in the garage is used first even though it is neither
        // the largest nor the smallest on offer.
        let middle_size = layout_for(
            "sheet, 3000, 1220, buy\nsheet, 2440, 1220, 1\nsheet, 1220, 1220, buy\n\
             part, Panel, 1200, 1200, 3",
        );
        assert_eq!(
            sheets_cut(&middle_size),
            [(1220, 1220, true), (2440, 1220, false)]
        );
    }

    #[test]
    fn nothing_is_bought_when_the_sheets_you_have_are_enough() {
        let layout =
            layout_for("sheet, 2440, 1220, buy\nsheet, 1200, 600\npart, Shelf, 500, 300, 2");
        assert_eq!(sheets_cut(&layout), [(1200, 600, false)]);
    }

    #[test]
    fn a_spare_sheet_is_left_alone_when_using_it_would_not_save_buying_one() {
        // The big panel forces a bought sheet, which then has room for the shelf too.
        let layout = layout_for(
            "sheet, 2440, 1220, buy\nsheet, 1200, 600\npart, Panel, 2000, 1000\npart, Shelf, 500, 150",
        );
        assert!(layout.unplaced.is_empty());
        assert_eq!(sheets_cut(&layout), [(2440, 1220, true)]);
    }

    #[test]
    fn a_part_too_big_for_the_sheets_on_sale_is_still_reported() {
        let layout =
            layout_for("sheet, 2440, 1220, buy\npart, Giant, 3000, 400\npart, Shelf, 600, 400");
        assert_eq!(layout.unplaced.len(), 1);
        assert_eq!(layout.unplaced[0].name, "Giant");
        assert_eq!(sheets_cut(&layout), [(2440, 1220, true)]);
    }

    #[test]
    fn the_smallest_sheet_that_does_the_job_is_used() {
        let layout = layout_for("sheet, 2440, 1220\nsheet, 1200, 600\npart, Shelf, 500, 300, 2");
        assert_eq!(layout.sheets.len(), 1);
        assert_eq!(
            (layout.sheets[0].length, layout.sheets[0].width),
            (1200, 600)
        );
    }

    #[test]
    fn parts_that_do_not_fit_are_reported_and_the_rest_still_placed() {
        let layout =
            layout_for("sheet, 1000, 500\npart, Giant, 3000, 400\npart, Shelf, 600, 400, 2");
        let unplaced: Vec<&str> = layout
            .unplaced
            .iter()
            .map(|piece| piece.name.as_str())
            .collect();
        assert_eq!(unplaced, ["Giant", "Shelf"]);
        assert_eq!(layout.sheets[0].placed.len(), 1);
        check(&layout, 3, 3);
    }

    #[test]
    fn the_example_job_fits_on_two_full_sheets() {
        let job = input::parse(include_str!("../examples/cabinet.txt")).unwrap();
        let layout = best_layout(&job);
        assert!(layout.unplaced.is_empty());
        assert_eq!(layout.sheets.len(), 2);
        check(&layout, job.kerf, 22);
    }

    /// Every strategy, not only the winning one, must give a layout that can
    /// really be sawn. The jobs are made up from a simple number generator so
    /// the test covers many odd shapes yet runs the same way every time.
    #[test]
    fn every_strategy_gives_a_layout_that_can_be_sawn() {
        let mut seed: u32 = 12345;
        let mut random = |below: u32| {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (seed >> 16) % below
        };

        for _ in 0..40 {
            let kerf = random(6);
            let sheet = |length, width, bought| StockSheet {
                length,
                width,
                bought,
            };
            let stock = [
                sheet(2440, 1220, false),
                sheet(2440, 1220, true),
                sheet(1200 + random(400), 500 + random(300), false),
            ];
            let pieces: Vec<Piece> = (0..5 + random(30))
                .map(|number| Piece {
                    name: format!("piece {number}"),
                    length: 50 + random(1300),
                    width: 50 + random(700),
                    can_turn: random(2) == 0,
                })
                .collect();

            for strategy in all_strategies() {
                let layout = pack(&pieces, &stock, kerf, strategy);
                check(&layout, kerf, pieces.len());
            }
        }
    }
}
