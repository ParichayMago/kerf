//! Works out where each part goes on the sheets.
//!
//! A saw cuts in a straight line from one edge of a piece to the opposite
//! edge; it cannot stop halfway or turn a corner. A sheet is also too big to
//! cut across comfortably, so it is sawn up in this order:
//!
//! 1. Rip it into strips. A rip is a cut along the sheet, and every one of
//!    these runs the sheet's whole length.
//! 2. Cross-cut each strip into pieces.
//! 3. Finish the pieces. One that is wider than its part is cut down to
//!    width, and what comes off may hold smaller parts.
//!
//! The layout is built the way it will be cut:
//!
//! 1. Every sheet starts as one free rectangle. A new sheet is trimmed first:
//!    one cut along its top edge and one across its left end take off the
//!    factory edges, and the free rectangle is what lies inside those cuts.
//! 2. A part goes into the top-left corner of a free rectangle.
//! 3. Two straight cuts release the part. What remains is two smaller free
//!    rectangles, one to the right of the part and one below it. Each starts
//!    one blade width (the kerf) away from the part, because the blade turns
//!    that strip into sawdust.
//! 4. Repeat with the next part.
//!
//! Which of the two cuts is made first depends on the free rectangle. See
//! `Stage`: a rectangle that still has the sheet's full length is ripped, the
//! rest of a strip is cross-cut, and only a piece already cut from a strip
//! can be cut either way.
//!
//! There are many reasonable ways to choose the order of the parts, which
//! free rectangle to use and which way to cut such a piece. No single
//! choice is best for every job, so `best_layout` works in two steps:
//!
//! - First it tries every combination of a few tidy rules, called
//!   strategies, and keeps the layout that needs the fewest sheets bought
//!   and wastes least.
//! - Then it improves on that by trial and error: thousands of small random
//!   changes to the order of the parts and the way they are cut free, each
//!   one kept only if the layout gets no worse. See `improve`.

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
    /// How thick the piece is, or `None` when the job file does not say.
    pub thickness: Option<f64>,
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
    /// Where the cut comes in the sawing of its sheet: cuts are made in the
    /// order these sort in.
    turn: Turn,
}

/// A cut's place in the sawing of its sheet. The order the fields are
/// written in is the order they are compared in: first the phase, then the
/// strip, then the place along the strip.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct Turn {
    phase: Phase,
    /// How far down the sheet the cut's strip starts, so that strips are
    /// worked through from the top. For a rip, how far down the rip is.
    strip_top: u32,
    /// How far along its strip the cut is, or, for a finishing cut, how far
    /// along the piece it finishes starts.
    along: u32,
}

/// The phases of sawing up a sheet, in the order they are done.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Phase {
    /// Taking the factory edges off.
    Trim,
    /// Ripping the sheet into strips.
    Rip,
    /// Cross-cutting the strips into pieces.
    CrossCut,
    /// Cutting those pieces down to the parts.
    Finish,
}

/// What a free rectangle is. This decides how a part is cut out of it.
#[derive(Clone, Copy, Debug)]
enum Stage {
    /// It still has the sheet's full length. A part put here starts a new
    /// strip as wide as itself, so the rip comes first. The rest of the strip
    /// is to the right of the part and the rest of the sheet below it.
    Sheet,
    /// It is the rest of a strip: as wide as the strip, and reaching to its
    /// end. A part put here is cross-cut off first. The rest of the strip is
    /// to the right of the part, and below the part is what is left of the
    /// piece just cut off.
    Strip,
    /// It is part of a piece that has been cross-cut from a strip. A piece
    /// like that is small enough to cut either way, so the plan's cut rule
    /// decides. The two numbers say which piece: how far down the sheet its
    /// strip starts and how far along the strip the piece starts.
    Piece { strip_top: u32, start: u32 },
}

/// How one sheet gets cut up.
#[derive(Clone, Debug)]
pub struct SheetLayout {
    pub length: u32,
    pub width: u32,
    /// How thick the sheet is, or `None` when the job file does not say.
    pub thickness: Option<f64>,
    /// True for a sheet that has to be bought, false for one you have.
    pub bought: bool,
    /// How far in from the top edge and from the left end the sheet is
    /// trimmed before anything else is cut, or 0 when it is used as it is.
    pub trim: u32,
    pub placed: Vec<Placed>,
    /// The saw cuts, in the order to make them: the two trimming cuts on a
    /// sheet that is trimmed, then every rip, then the cross-cuts strip by
    /// strip, then the cuts that finish the pieces.
    pub cuts: Vec<Cut>,
    /// The free rectangles. While the layout is being built this is the space
    /// still available; afterwards it is the offcuts you get to keep.
    pub offcuts: Vec<Rect>,
    /// What each free rectangle is, in the same order as `offcuts`.
    stages: Vec<Stage>,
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

    /// The area of the pieces on whichever sheet has the least on it.
    fn emptiest_sheet(&self) -> u64 {
        self.sheets
            .iter()
            .map(|sheet| {
                sheet
                    .placed
                    .iter()
                    .map(|placed| placed.piece.area())
                    .sum::<u64>()
            })
            .min()
            .unwrap_or(0)
    }

    /// The biggest single offcut, if there is one, together with the
    /// position in `sheets` of the sheet it is on.
    pub fn largest_offcut(&self) -> Option<(usize, Rect)> {
        let mut largest: Option<(usize, Rect)> = None;
        for (index, sheet) in self.sheets.iter().enumerate() {
            for offcut in &sheet.offcuts {
                let bigger = match largest {
                    Some((_, largest_so_far)) => offcut.area() > largest_so_far.area(),
                    None => true,
                };
                if bigger {
                    largest = Some((index, *offcut));
                }
            }
        }
        largest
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
        // Then: put as little as possible on the emptiest sheet. That leaves
        // the most untouched sheet for another day, and a sheet with next to
        // nothing on it is close to not being needed at all.
        if self.emptiest_sheet() != other.emptiest_sheet() {
            return self.emptiest_sheet() < other.emptiest_sheet();
        }
        // Then: one big offcut is more useful than several small ones.
        let largest = |layout: &Layout| {
            layout
                .largest_offcut()
                .map_or(0, |(_, offcut)| offcut.area())
        };
        largest(self) > largest(other)
    }
}

/// Counts repeated labels and lists them in alphabetical order:
/// `["Side", "Shelf", "Side"]` becomes `[(1, "Shelf"), (2, "Side")]`.
pub fn tally(labels: impl Iterator<Item = String>) -> Vec<(usize, String)> {
    let mut counts: Vec<(usize, String)> = Vec::new();
    for label in labels {
        match counts.iter_mut().find(|(_, seen)| *seen == label) {
            Some((count, _)) => *count += 1,
            None => counts.push((1, label)),
        }
    }
    counts.sort_by(|a, b| a.1.cmp(&b.1));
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

/// Which of the two cuts to make first when a part is cut out of a piece
/// that has already been cross-cut from a strip. Before that there is no
/// choice: see `Stage`. The first cut runs right across the free rectangle,
/// so it decides which of the two leftovers gets the corner diagonally
/// opposite the part.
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

const CUT_RULES: [CutRule; 4] = [
    CutRule::DownFirst,
    CutRule::AlongFirst,
    CutRule::FavourBigGap,
    CutRule::FavourSmallGap,
];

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
    thickness: Option<f64>,
    bought: bool,
    /// How much is trimmed off one long edge and one end before anything
    /// else is cut. Always less than the length and the width.
    trim: u32,
}

impl StockSheet {
    fn area(&self) -> u64 {
        self.length as u64 * self.width as u64
    }

    /// Whether a piece could go on this sheet once it has been trimmed.
    fn has_room_for(&self, piece: &Piece) -> bool {
        piece.fits_sheet(self.length - self.trim, self.width - self.trim)
    }
}

/// A place a piece could go: which sheet, which free rectangle on it, and
/// whether the piece is turned.
struct Spot {
    sheet: usize,
    offcut: usize,
    turned: bool,
}

/// Finds the best layout it can for a job.
pub fn best_layout(job: &Job) -> Layout {
    // The thicknesses the parts come in, in the order they first appear.
    // Parts that give no thickness count as one more kind.
    let mut thicknesses: Vec<Option<f64>> = Vec::new();
    for part in &job.parts {
        if !thicknesses.contains(&part.thickness) {
            thicknesses.push(part.thickness);
        }
    }

    // A part can only be cut from a sheet of its own thickness, so each
    // thickness is a separate puzzle. Solve them one by one and put the
    // answers together.
    let mut whole = Layout {
        sheets: Vec::new(),
        unplaced: Vec::new(),
    };
    for thickness in thicknesses {
        let layout = best_layout_for_thickness(job, thickness);
        whole.sheets.extend(layout.sheets);
        whole.unplaced.extend(layout.unplaced);
    }
    whole
}

/// Lays out the parts of one thickness on the sheets of that thickness.
fn best_layout_for_thickness(job: &Job, thickness: Option<f64>) -> Layout {
    // Write out every single piece and every single sheet.
    let mut pieces = Vec::new();
    for part in &job.parts {
        if part.thickness != thickness {
            continue;
        }
        for _ in 0..part.count {
            pieces.push(Piece {
                name: part.name.clone(),
                length: part.length,
                width: part.width,
                can_turn: !part.keep_grain,
                thickness,
            });
        }
    }
    let mut stock = Vec::new();
    for sheet in &job.sheets {
        if sheet.thickness != thickness {
            continue;
        }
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
                thickness,
                bought,
                trim: job.trim_of(sheet),
            });
        }
    }

    // Step one: try every strategy and keep the best.
    let (plan, layout) = best_strategy(&pieces, &stock, job.kerf);

    // Step two: improve on that by trial and error.
    improve(plan, layout, job.kerf)
}

/// Tries every strategy. Returns the best layout together with the plan that
/// produced it, so that `improve` can carry on from there.
fn best_strategy(pieces: &[Piece], stock: &[StockSheet], kerf: u32) -> (Plan, Layout) {
    let mut best: Option<(Plan, Layout)> = None;
    for strategy in all_strategies() {
        let plan = Plan::new(pieces, stock, strategy);
        let layout = pack(&plan, kerf);
        let improved = match &best {
            Some((_, best_so_far)) => layout.is_better_than(best_so_far),
            None => true,
        };
        if improved {
            best = Some((plan, layout));
        }
    }
    best.expect("there is at least one strategy")
}

/// How many changes `improve` tries on a job of ordinary size.
const IMPROVEMENT_TRIES: usize = 50_000;

/// Laying out a job once takes time that grows with the square of the number
/// of pieces. Jobs with more than about 140 pieces get fewer tries, so that
/// tries × pieces × pieces stays under this limit and the wait under a few
/// seconds.
const IMPROVEMENT_WORK: usize = 1_000_000_000;

/// Improves a layout by trial and error.
///
/// The strategies are tidy: they place the pieces in a fixed order, such as
/// largest first, and cut every piece free the same way. The best layout is
/// rarely that tidy. Often a whole sheet could be saved if only two pieces
/// went in the other way round, or one piece were cut free differently.
///
/// So this makes one small change to the plan, chosen at random: it either
/// swaps two pieces in the order or gives one piece a different cut rule.
/// Then it lays everything out again. If the result is worse, the change is
/// undone; otherwise it stays and the next change builds on it. Changes that
/// make no difference stay too, because several of them together can open
/// the way to a real improvement.
fn improve(mut plan: Plan, mut best: Layout, kerf: u32) -> Layout {
    let mut random = Random::new();
    let pieces = plan.steps.len();
    let tries = IMPROVEMENT_TRIES.min(IMPROVEMENT_WORK / (pieces * pieces));

    for _ in 0..tries {
        let first = random.below(plan.steps.len());
        let second = random.below(plan.steps.len());
        let swapping = random.below(2) == 0;
        let old_rule = plan.steps[first].cut_rule;

        if swapping {
            plan.steps.swap(first, second);
        } else {
            plan.steps[first].cut_rule = CUT_RULES[random.below(CUT_RULES.len())];
        }

        let layout = pack(&plan, kerf);
        if best.is_better_than(&layout) {
            // Worse than before: undo the change.
            if swapping {
                plan.steps.swap(first, second);
            } else {
                plan.steps[first].cut_rule = old_rule;
            }
        } else {
            best = layout;
        }
    }
    best
}

/// A small random number generator of a kind called "xorshift": each number
/// is made by scrambling the bits of the one before. It starts from the same
/// number every time, so the same job always gives the same layout.
struct Random {
    state: u64,
}

impl Random {
    fn new() -> Random {
        Random {
            state: 0x9E37_79B9_7F4A_7C15,
        }
    }

    /// A number from 0 up to, but not including, `limit`.
    fn below(&mut self, limit: usize) -> usize {
        self.state ^= self.state << 13;
        self.state ^= self.state >> 7;
        self.state ^= self.state << 17;
        // The high bits are the best scrambled, so use those.
        (self.state >> 32) as usize % limit
    }
}

fn all_strategies() -> Vec<Strategy> {
    use {FitRule::*, PieceOrder::*, SheetOrder::*};

    let mut strategies = Vec::new();
    for piece_order in [LargestArea, LongestSide, WidestShortSide, LongestOutline] {
        for fit_rule in [Area, SmallGap, LargeGap] {
            for cut_rule in CUT_RULES {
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

/// Everything `pack` needs to know to build one layout.
#[derive(Clone, Debug)]
struct Plan {
    /// The pieces, in the order they will be placed.
    steps: Vec<Step>,
    /// The sheets, in the order they will be started.
    stock: Vec<StockSheet>,
    fit_rule: FitRule,
}

/// One step of a plan: a piece to place, and which cut to make first when
/// cutting it free.
#[derive(Clone, Debug)]
struct Step {
    piece: Piece,
    cut_rule: CutRule,
}

impl Plan {
    /// Puts the pieces and the sheets in the order a strategy asks for.
    fn new(pieces: &[Piece], stock: &[StockSheet], strategy: Strategy) -> Plan {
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

        // A strategy uses the same cut rule for every piece.
        let mut steps = Vec::new();
        for piece in pieces {
            steps.push(Step {
                piece,
                cut_rule: strategy.cut_rule,
            });
        }
        Plan {
            steps,
            stock,
            fit_rule: strategy.fit_rule,
        }
    }
}

/// Builds one layout by following a plan: takes the pieces in the plan's
/// order and gives each the snuggest place that is free.
fn pack(plan: &Plan, kerf: u32) -> Layout {
    // The sheets not started yet. This is a copy because sheets are taken
    // off it as they are started, and the plan must stay as it is.
    let mut stock = plan.stock.clone();

    let mut layout = Layout {
        sheets: Vec::new(),
        unplaced: Vec::new(),
    };

    for step in &plan.steps {
        let piece = &step.piece;
        let mut spot = find_best_spot(&layout.sheets, piece, plan.fit_rule);

        // No room on the sheets already started: start the next sheet that is
        // big enough, if there is one, and look again.
        if spot.is_none() {
            let big_enough = stock.iter().position(|sheet| sheet.has_room_for(piece));
            if let Some(index) = big_enough {
                layout
                    .sheets
                    .push(SheetLayout::new(stock.remove(index), kerf));
                spot = find_best_spot(&layout.sheets, piece, plan.fit_rule);
            }
        }

        match spot {
            Some(spot) => layout.sheets[spot.sheet].place(
                piece.clone(),
                spot.offcut,
                spot.turned,
                kerf,
                step.cut_rule,
            ),
            None => layout.unplaced.push(piece.clone()),
        }
    }

    // The cuts were noted down as the parts were placed. Put them in the
    // order they are made at the saw. Cuts with the same turn, which finish
    // the same piece, keep the order they were noted in.
    for sheet in &mut layout.sheets {
        sheet.cuts.sort_by_key(|cut| cut.turn);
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
    /// The sheet's size as it is written in lists, for example
    /// `2440 × 1220 mm`, or `2440 × 1220 × 18 mm` when the thickness is known.
    pub fn label(&self) -> String {
        match self.thickness {
            Some(thickness) => format!("{} × {} × {thickness} mm", self.length, self.width),
            None => format!("{} × {} mm", self.length, self.width),
        }
    }

    /// A fresh sheet: nothing placed, and everything inside the trimmed
    /// edges is free. A sheet that is not trimmed is free all over.
    ///
    /// Trimming is two cuts, made before any other. The first runs the whole
    /// length of the sheet along its top edge, the second across what is
    /// left of its left end:
    ///
    /// ```text
    ///   +--------------------+
    ///   +-+------------------+     Both cuts are `trim` in from the edge,
    ///   | |                  |     measured to the side of the blade that
    ///   | |       free       |     faces the free rectangle. The blade's
    ///   | |                  |     width comes out of the strip that is
    ///   +-+------------------+     thrown away.
    /// ```
    fn new(sheet: StockSheet, kerf: u32) -> SheetLayout {
        let trim = sheet.trim;
        // A trim narrower than the blade is turned into sawdust altogether.
        let blade = kerf.min(trim);

        let mut cuts = Vec::new();
        if trim > 0 {
            // `along` is used here only to keep the two cuts in this order.
            let turn = |along| Turn {
                phase: Phase::Trim,
                strip_top: 0,
                along,
            };
            cuts.push(Cut {
                strip: Rect {
                    x: 0,
                    y: trim - blade,
                    w: sheet.length,
                    h: blade,
                },
                runs_down: false,
                turn: turn(0),
            });
            cuts.push(Cut {
                strip: Rect {
                    x: trim - blade,
                    y: trim,
                    w: blade,
                    h: sheet.width - trim,
                },
                runs_down: true,
                turn: turn(1),
            });
        }

        SheetLayout {
            length: sheet.length,
            width: sheet.width,
            thickness: sheet.thickness,
            bought: sheet.bought,
            trim,
            placed: Vec::new(),
            cuts,
            offcuts: vec![Rect {
                x: trim,
                y: trim,
                w: sheet.length - trim,
                h: sheet.width - trim,
            }],
            stages: vec![Stage::Sheet],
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
    ///
    /// `rule` chooses between the two only in a piece that has already been
    /// cross-cut from a strip. See `Stage` for the others.
    fn place(&mut self, piece: Piece, offcut_index: usize, turned: bool, kerf: u32, rule: CutRule) {
        let free = self.offcuts.remove(offcut_index);
        let stage = self.stages.remove(offcut_index);
        let (w, h) = piece.size(turned);

        // How much room is left beside the piece, before any cutting.
        let gap_right = free.w - w;
        let gap_below = free.h - h;

        let down_first = match stage {
            Stage::Sheet => false,
            Stage::Strip => true,
            Stage::Piece { .. } => match rule {
                CutRule::DownFirst => true,
                CutRule::AlongFirst => false,
                CutRule::FavourBigGap => gap_right > gap_below,
                CutRule::FavourSmallGap => gap_right <= gap_below,
            },
        };

        // When each of the two cuts gets made, and what each leftover is.
        let cross_cut = Turn {
            phase: Phase::CrossCut,
            strip_top: free.y,
            along: free.x + w,
        };
        let (down_turn, along_turn, right_stage, below_stage) = match stage {
            Stage::Sheet => {
                let rip = Turn {
                    phase: Phase::Rip,
                    strip_top: free.y + h,
                    along: 0,
                };
                (cross_cut, rip, Stage::Strip, Stage::Sheet)
            }
            Stage::Strip => {
                // The cut below the part is the first to finish the piece
                // that the cross-cut frees.
                let finish = Turn {
                    phase: Phase::Finish,
                    strip_top: free.y,
                    along: free.x,
                };
                let piece_cut_off = Stage::Piece {
                    strip_top: free.y,
                    start: free.x,
                };
                (cross_cut, finish, Stage::Strip, piece_cut_off)
            }
            Stage::Piece { strip_top, start } => {
                let finish = Turn {
                    phase: Phase::Finish,
                    strip_top,
                    along: start,
                };
                (finish, finish, stage, stage)
            }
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
            turn: down_turn,
        };
        let along_cut = Cut {
            strip: Rect {
                x: free.x,
                y: free.y + h,
                w: along_cut_length,
                h: kerf.min(gap_below),
            },
            runs_down: false,
            turn: along_turn,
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
        for (leftover, stage) in [(right, right_stage), (below, below_stage)] {
            if leftover.w > 0 && leftover.h > 0 {
                self.offcuts.push(leftover);
                self.stages.push(stage);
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
    /// Pieces of no size are left out: a cut that only shaves an edge leaves
    /// nothing on that side of the blade.
    fn saw_up(sheet: &SheetLayout, kerf: u32) -> Vec<Rect> {
        let mut pieces = vec![Rect {
            x: 0,
            y: 0,
            w: sheet.length,
            h: sheet.width,
        }];

        // Whether a blade that removes `blade` millimetres from `start` on
        // lands inside a piece that begins at `piece_start` and is
        // `piece_size` wide. It may shave the piece's near edge, but only if
        // it removes something: a cut that changes nothing is a mistake.
        let lands_on = |start: u32, blade: u32, piece_start: u32, piece_size: u32| {
            let shaves_near_edge = start == piece_start && blade > 0;
            (start > piece_start || shaves_near_edge) && start + blade <= piece_start + piece_size
        };

        for (number, cut) in sheet.cuts.iter().enumerate() {
            let strip = cut.strip;
            let crossed = pieces.iter().position(|piece| {
                if cut.runs_down {
                    strip.y == piece.y
                        && strip.h == piece.h
                        && lands_on(strip.x, strip.w, piece.x, piece.w)
                } else {
                    strip.x == piece.x
                        && strip.w == piece.w
                        && lands_on(strip.y, strip.h, piece.y, piece.h)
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
            if near.area() > 0 && far.area() > 0 {
                assert_eq!(
                    blade,
                    kerf,
                    "cut {} leaves wood on both sides, so it must be a full kerf wide",
                    number + 1
                );
            }
            for side in [near, far] {
                if side.area() > 0 {
                    pieces.push(side);
                }
            }
        }
        pieces
    }

    /// Checks that a sheet is sawn in the order the top of this file sets out:
    /// trimming, then every rip, then the cross-cuts of the strips, then the
    /// rest. It looks only at where the cuts are, the way you would on the
    /// drawing.
    fn check_order_of_cuts(sheet: &SheetLayout) {
        let trimming_cuts = if sheet.trim > 0 { 2 } else { 0 };
        let cuts = &sheet.cuts[trimming_cuts..];

        // A rip runs the whole length of what is left after trimming.
        let full_length = sheet.length - sheet.trim;
        let is_rip = |cut: &Cut| !cut.runs_down && cut.strip.w == full_length;
        let rips = cuts.iter().take_while(|cut| is_rip(cut)).count();
        let (rips, rest) = cuts.split_at(rips);
        assert!(
            !rest.iter().any(is_rip),
            "a rip comes after another kind of cut: {cuts:?}"
        );

        // The rips divide the sheet into strips. Work out where each strip
        // starts and ends across the sheet.
        let mut strips = Vec::new();
        let mut top = sheet.trim;
        for rip in rips {
            assert!(rip.strip.y >= top, "the rips are not in order: {cuts:?}");
            strips.push((top, rip.strip.y));
            top = rip.strip.y + rip.strip.h;
        }
        strips.push((top, sheet.width));

        // A cross-cut goes right across its strip. Every one of those comes
        // before the cuts that do not, and they work down the sheet strip by
        // strip and along each strip from its start.
        let is_cross_cut =
            |cut: &Cut| cut.runs_down && strips.contains(&(cut.strip.y, cut.strip.y + cut.strip.h));
        let cross_cuts = rest.iter().take_while(|cut| is_cross_cut(cut)).count();
        let (cross_cuts, finishing) = rest.split_at(cross_cuts);
        assert!(
            !finishing.iter().any(is_cross_cut),
            "a strip is cross-cut after a piece is finished: {cuts:?}"
        );
        let places: Vec<(u32, u32)> = cross_cuts
            .iter()
            .map(|cut| (cut.strip.y, cut.strip.x))
            .collect();
        assert!(
            places.is_sorted(),
            "the cross-cuts jump about between strips: {cuts:?}"
        );

        // No finishing cut may be a long one in disguise: each is made on a
        // piece that the cross-cuts have already freed, so it lies between
        // two neighbouring cross-cuts, or a cross-cut and an end of the strip.
        for cut in finishing {
            let (strip_top, strip_bottom) = *strips
                .iter()
                .find(|(top, bottom)| cut.strip.y >= *top && cut.strip.y + cut.strip.h <= *bottom)
                .unwrap_or_else(|| panic!("{cut:?} does not lie in one strip: {cuts:?}"));
            let crosses_a_cross_cut = cross_cuts.iter().any(|cross_cut| {
                cross_cut.strip.y == strip_top
                    && cut.strip.x < cross_cut.strip.x
                    && cut.strip.x + cut.strip.w > cross_cut.strip.x + cross_cut.strip.w
            });
            assert!(
                !crosses_a_cross_cut,
                "{cut:?} reaches over a cross-cut in the strip from {strip_top} to {strip_bottom}"
            );
        }
    }

    /// Checks that sawing a layout really gives every part at its exact size,
    /// that nothing is counted twice, that no piece went missing, and that
    /// nothing is laid out on the edges a sheet has trimmed off.
    fn check(layout: &Layout, kerf: u32, pieces_wanted: usize) {
        let mut pieces_found = layout.unplaced.len();

        for sheet in &layout.sheets {
            let mut sawn = saw_up(sheet, kerf);
            check_order_of_cuts(sheet);
            pieces_found += sheet.placed.len();

            for placed in &sheet.placed {
                assert_eq!(
                    placed.piece.thickness, sheet.thickness,
                    "{placed:?} is on a sheet of the wrong thickness"
                );
                let (w, h) = (placed.rect.w, placed.rect.h);
                let (length, width) = (placed.piece.length, placed.piece.width);
                assert!(
                    (w, h) == (length, width)
                        || (placed.piece.can_turn && (w, h) == (width, length)),
                    "{placed:?} is the wrong size or was turned against the grain"
                );
            }
            let parts_and_offcuts: Vec<Rect> = sheet
                .placed
                .iter()
                .map(|placed| placed.rect)
                .chain(sheet.offcuts.iter().copied())
                .collect();
            let trim = sheet.trim;
            for rect in &parts_and_offcuts {
                assert!(
                    rect.x >= trim && rect.y >= trim,
                    "{rect:?} reaches into the {trim} mm trimmed off the top and the left"
                );
            }

            // Trimming gives two strips of waste, each narrower than the
            // trim by the width of the blade: one the whole length of the
            // sheet, the other down what is left of the end.
            let waste = trim - kerf.min(trim);
            let trimmings = [
                Rect {
                    x: 0,
                    y: 0,
                    w: sheet.length,
                    h: waste,
                },
                Rect {
                    x: 0,
                    y: trim,
                    w: waste,
                    h: sheet.width - trim,
                },
            ];

            // Each part, each offcut and each trimming must be one of the
            // sawn pieces, and there must be no sawn pieces besides those.
            let expected = parts_and_offcuts
                .into_iter()
                .chain(trimmings.into_iter().filter(|strip| strip.area() > 0));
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
    fn a_sheet_is_ripped_before_it_is_cut_across() {
        // Even for one part, the first cut runs the whole length of the
        // sheet. Cutting across first would leave a wider offcut, but it
        // means cross-cutting a full sheet.
        let layout = layout_for("sheet, 1000, 320\npart, Top, 500, 300");
        let sheet = &layout.sheets[0];

        assert_eq!(sheet.cuts.len(), 2);
        assert!(!sheet.cuts[0].runs_down);
        assert_eq!(
            sheet.cuts[0].strip,
            Rect {
                x: 0,
                y: 300,
                w: 1000,
                h: 3
            }
        );
        assert!(sheet.cuts[1].runs_down);
        assert_eq!(
            sheet.cuts[1].strip,
            Rect {
                x: 500,
                y: 0,
                w: 3,
                h: 300
            }
        );
        check(&layout, 3, 1);
    }

    #[test]
    fn every_rip_comes_before_the_first_cross_cut() {
        // Three strips: two Sides, then a Top and a Bottom, then four Rails.
        let layout = layout_for(
            "sheet, 1500, 1000\npart, Side, 700, 400, 2, grain\n\
             part, Top, 600, 300, 2, grain\npart, Rail, 350, 100, 4, grain",
        );
        assert!(layout.unplaced.is_empty());
        let cuts = &layout.sheets[0].cuts;

        let first_cross_cut = cuts.iter().position(|cut| cut.runs_down).unwrap();
        assert!(first_cross_cut >= 2, "there are at least three strips");
        for (number, cut) in cuts.iter().enumerate() {
            let full_length = cut.strip.w == 1500;
            assert_eq!(
                number < first_cross_cut,
                full_length,
                "cut {} of {cuts:?}",
                number + 1
            );
        }
        check(&layout, 3, 8);
    }

    #[test]
    fn a_part_narrower_than_its_strip_is_cross_cut_off_then_cut_to_width() {
        // The Side sets the strip's width. The Rail goes in the rest of the
        // strip: across first, the full width of the strip, then along.
        let layout = layout_for(
            "sheet, 1200, 400\npart, Side, 700, 400, grain\npart, Rail, 350, 100, grain",
        );
        assert!(layout.unplaced.is_empty());
        let cuts: Vec<(Rect, bool)> = layout.sheets[0]
            .cuts
            .iter()
            .map(|cut| (cut.strip, cut.runs_down))
            .collect();
        let across = |x, h| Rect { x, y: 0, w: 3, h };
        assert_eq!(
            cuts,
            [
                (across(700, 400), true),
                (across(1053, 400), true),
                (
                    Rect {
                        x: 703,
                        y: 100,
                        w: 350,
                        h: 3
                    },
                    false
                ),
            ]
        );
        check(&layout, 3, 2);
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

    #[test]
    fn a_new_sheet_is_laid_out_inside_its_two_trimming_cuts() {
        let layout = layout_for("trim, 10\nsheet, 1000, 500, buy\npart, Top, 600, 300");
        let sheet = &layout.sheets[0];

        assert_eq!(
            sheet.placed[0].rect,
            Rect {
                x: 10,
                y: 10,
                w: 600,
                h: 300
            }
        );
        // The first cut runs the whole length, the second across what is
        // left of the end. The blade's 3 mm lie just outside the 10 mm mark.
        assert_eq!(
            sheet.cuts[0].strip,
            Rect {
                x: 0,
                y: 7,
                w: 1000,
                h: 3
            }
        );
        assert!(!sheet.cuts[0].runs_down);
        assert_eq!(
            sheet.cuts[1].strip,
            Rect {
                x: 7,
                y: 10,
                w: 3,
                h: 490
            }
        );
        assert!(sheet.cuts[1].runs_down);
        check(&layout, 3, 1);
    }

    #[test]
    fn the_trim_is_counted_when_fitting_parts() {
        // Two 600 mm parts, one 3 mm cut and 10 mm of trim need 1213 mm.
        let fits = layout_for("trim, 10\nsheet, 1213, 510, trim\npart, Shelf, 600, 500, 2");
        assert!(fits.unplaced.is_empty());
        check(&fits, 3, 2);

        let one_short = layout_for("trim, 10\nsheet, 1212, 510, trim\npart, Shelf, 600, 500, 2");
        assert_eq!(one_short.unplaced.len(), 1);
        check(&one_short, 3, 2);
    }

    #[test]
    fn a_sheet_is_not_started_for_a_part_that_only_fits_it_untrimmed() {
        let layout = layout_for("trim, 10\nsheet, 2440, 1220, buy\npart, Long, 2440, 300");
        assert!(layout.sheets.is_empty());
        assert_eq!(layout.unplaced.len(), 1);
    }

    #[test]
    fn only_new_sheets_are_trimmed() {
        // The sheet you have does not say `trim`, so it is used edge to edge.
        let layout = layout_for("trim, 10\nsheet, 800, 400\npart, Top, 800, 400");
        assert!(layout.unplaced.is_empty());
        assert_eq!(layout.sheets[0].trim, 0);
        assert!(layout.sheets[0].cuts.is_empty());

        // Of two sheets you have, the offcut is used as it is and the one
        // that says `trim` loses its edges.
        let layout = layout_for(
            "trim, 10\nsheet, 1200, 600\nsheet, 2440, 1220, trim\n\
             part, Panel, 1200, 600\npart, Side, 2000, 700",
        );
        assert!(layout.unplaced.is_empty());
        let mut trims: Vec<(u32, u32)> = layout
            .sheets
            .iter()
            .map(|sheet| (sheet.length, sheet.trim))
            .collect();
        trims.sort();
        assert_eq!(trims, [(1200, 0), (2440, 10)]);
        check(&layout, 3, 2);
    }

    #[test]
    fn a_trim_thinner_than_the_blade_is_all_sawdust() {
        let layout = layout_for("kerf, 3\ntrim, 2\nsheet, 1000, 500, buy\npart, Top, 600, 300");
        let sheet = &layout.sheets[0];
        assert_eq!(
            sheet.cuts[0].strip,
            Rect {
                x: 0,
                y: 0,
                w: 1000,
                h: 2
            }
        );
        assert_eq!((sheet.placed[0].rect.x, sheet.placed[0].rect.y), (2, 2));
        check(&layout, 3, 1);
    }

    #[test]
    fn the_bookcase_is_laid_out_inside_a_10_mm_trim() {
        let job = input::parse(include_str!("../examples/bookcase.txt")).unwrap();
        let layout = best_layout(&job);

        assert_eq!(layout.sheets.len(), 2);
        for sheet in &layout.sheets {
            assert_eq!(sheet.trim, 10);
            for placed in &sheet.placed {
                assert!(placed.rect.x >= 10 && placed.rect.y >= 10, "{placed:?}");
            }
        }
        check(&layout, job.kerf, 10);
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

    /// Lists, for each sheet a layout cuts, its thickness and the names of
    /// the parts on it in alphabetical order.
    fn parts_by_sheet(layout: &Layout) -> Vec<(Option<f64>, Vec<&str>)> {
        let mut sheets = Vec::new();
        for sheet in &layout.sheets {
            let mut names: Vec<&str> = sheet
                .placed
                .iter()
                .map(|placed| placed.piece.name.as_str())
                .collect();
            names.sort();
            sheets.push((sheet.thickness, names));
        }
        sheets
    }

    #[test]
    fn a_thin_back_gets_a_sheet_of_its_own_thickness() {
        let job = input::parse(include_str!("../examples/bookcase.txt")).unwrap();
        let layout = best_layout(&job);

        assert!(layout.unplaced.is_empty());
        assert_eq!(
            parts_by_sheet(&layout),
            [
                (
                    Some(18.0),
                    vec![
                        "Bottom", "Kick", "Shelf", "Shelf", "Shelf", "Shelf", "Side", "Side", "Top"
                    ]
                ),
                (Some(6.0), vec!["Back"]),
            ]
        );
        assert!(layout.sheets.iter().all(|sheet| sheet.bought));
        check(&layout, job.kerf, 10);
    }

    #[test]
    fn parts_and_sheets_without_a_thickness_only_go_with_each_other() {
        let layout = layout_for(
            "sheet, 2440, 1220, buy, 18mm\nsheet, 600, 400\n\
             part, Shelf, 500, 300\npart, Side, 500, 300, 18mm",
        );
        assert!(layout.unplaced.is_empty());
        assert_eq!(
            parts_by_sheet(&layout),
            [(None, vec!["Shelf"]), (Some(18.0), vec!["Side"])]
        );
        assert_eq!(sheets_cut(&layout), [(600, 400, false), (2440, 1220, true)]);
    }

    #[test]
    fn a_part_with_no_sheet_of_its_thickness_is_left_out() {
        let layout = layout_for(
            "sheet, 2440, 1220, buy, 18mm\npart, Back, 700, 500, 6mm\npart, Shelf, 500, 300, 18mm",
        );
        assert_eq!(layout.unplaced.len(), 1);
        assert_eq!(layout.unplaced[0].name, "Back");
        assert_eq!(parts_by_sheet(&layout), [(Some(18.0), vec!["Shelf"])]);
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
        let mut unplaced: Vec<&str> = layout
            .unplaced
            .iter()
            .map(|piece| piece.name.as_str())
            .collect();
        unplaced.sort();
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

    #[test]
    fn the_utility_room_job_fits_on_four_sheets() {
        // The strategies on their own need a fifth sheet for two shelves.
        // Trial and error finds room for them on the other four.
        let job = input::parse(include_str!("../examples/utility-room.txt")).unwrap();
        let layout = best_layout(&job);
        assert!(layout.unplaced.is_empty());
        assert_eq!(sheets_cut(&layout), [(2440, 1220, true); 4]);
        check(&layout, job.kerf, 40);
    }

    #[test]
    fn the_same_job_always_gives_the_same_layout() {
        let job = input::parse(include_str!("../examples/utility-room.txt")).unwrap();
        let first = format!("{:?}", best_layout(&job));
        let second = format!("{:?}", best_layout(&job));
        assert_eq!(first, second);
    }

    /// Makes up jobs from a simple number generator, so the tests below cover
    /// many odd shapes yet run the same way every time. Returns the pieces,
    /// the sheets and the kerf of each job.
    fn made_up_jobs(count: usize) -> Vec<(Vec<Piece>, Vec<StockSheet>, u32)> {
        let mut seed: u32 = 12345;
        let mut random = |below: u32| {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (seed >> 16) % below
        };

        let mut jobs = Vec::new();
        for _ in 0..count {
            let kerf = random(6);
            let sheet = |length, width, bought, trim| StockSheet {
                length,
                width,
                thickness: None,
                bought,
                trim,
            };
            // The bought sheet gets a trim, sometimes none and sometimes one
            // thinner than the blade.
            let stock = vec![
                sheet(2440, 1220, false, 0),
                sheet(2440, 1220, true, random(25)),
                sheet(1200 + random(400), 500 + random(300), false, 0),
            ];
            let pieces: Vec<Piece> = (0..5 + random(30))
                .map(|number| Piece {
                    name: format!("piece {number}"),
                    length: 50 + random(1300),
                    width: 50 + random(700),
                    can_turn: random(2) == 0,
                    thickness: None,
                })
                .collect();
            jobs.push((pieces, stock, kerf));
        }
        jobs
    }

    /// Every strategy, not only the winning one, must give a layout that can
    /// really be sawn.
    #[test]
    fn every_strategy_gives_a_layout_that_can_be_sawn() {
        for (pieces, stock, kerf) in made_up_jobs(40) {
            for strategy in all_strategies() {
                let layout = pack(&Plan::new(&pieces, &stock, strategy), kerf);
                check(&layout, kerf, pieces.len());
            }
        }
    }

    #[test]
    fn trial_and_error_never_makes_a_layout_worse_and_it_can_still_be_sawn() {
        for (pieces, stock, kerf) in made_up_jobs(10) {
            let (plan, before) = best_strategy(&pieces, &stock, kerf);
            let after = improve(plan, before.clone(), kerf);

            assert!(!before.is_better_than(&after));
            check(&after, kerf, pieces.len());
        }
    }
}
