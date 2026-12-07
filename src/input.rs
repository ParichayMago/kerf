//! Reads the job file: the blade width, the trim taken off new sheets, the
//! sheets on hand and the parts wanted.
//!
//! The file is plain text with one item per line and commas between fields:
//!
//! ```text
//! kerf,  3
//! trim,  10
//! sheet, 2440, 1220, buy, 18mm
//! sheet, 2440, 1220, 1,   18mm, trim
//! sheet, 1200, 600,  2,   18mm
//! sheet, 2440, 1220, buy, 6mm
//! part,  Side, 720, 560, 2, 18mm, grain
//! part,  Back, 720, 600, 6mm
//! ```
//!
//! The first fields of a line are fixed. The ones after the width are all
//! optional and can come in any order: a count, a thickness, `buy`, `trim` or
//! `grain`. Capitals do not matter in the fixed words (`Sheet`, `BUY`, `18MM`).

/// The blade width used when the file has no `kerf` line.
const DEFAULT_KERF: u32 = 3;

/// Limits that keep a typing slip (an extra zero or two) from producing a
/// nonsense job, and keep the arithmetic well inside what a `u32` can hold.
const MAX_KERF: u32 = 50;
const MAX_TRIM: u32 = 500;
const MAX_SIZE: u32 = 100_000;
const MAX_COUNT: u32 = 10_000;
const MAX_THICKNESS: f64 = 1000.0;

/// One kind of sheet to cut the parts from. All sizes are whole millimetres.
pub struct SheetSpec {
    /// The side that runs along the grain.
    pub length: u32,
    pub width: u32,
    pub supply: Supply,
    /// How thick the sheet is, or `None` when the line does not say.
    pub thickness: Option<f64>,
    /// True when the line says `trim`: a sheet you have that still has its
    /// factory edges. A sheet to buy is trimmed whether it says so or not.
    pub says_trim: bool,
}

/// How many sheets of one kind there are.
#[derive(Debug, PartialEq)]
pub enum Supply {
    /// You already have this many.
    InStock(u32),
    /// You will buy however many the job turns out to need.
    Buy,
}

/// One kind of part you need.
pub struct PartSpec {
    pub name: String,
    pub length: u32,
    pub width: u32,
    pub count: u32,
    /// When true, the part's length must run along the sheet's length.
    pub keep_grain: bool,
    /// How thick the part is, or `None` when the line does not say. A part
    /// is only cut from sheets that say the same.
    pub thickness: Option<f64>,
}

/// Everything the job file says.
pub struct Job {
    pub kerf: u32,
    /// How far in from the factory edge a new sheet is trimmed before
    /// anything is cut from it, or `None` when the file has no `trim` line.
    pub trim: Option<u32>,
    pub sheets: Vec<SheetSpec>,
    pub parts: Vec<PartSpec>,
}

impl Job {
    /// How much comes off one long edge and one end of this sheet before
    /// anything else is cut: the trim for a new sheet, nothing for a sheet
    /// that is used as it is.
    pub fn trim_of(&self, sheet: &SheetSpec) -> u32 {
        let new = sheet.supply == Supply::Buy || sheet.says_trim;
        if new { self.trim.unwrap_or(0) } else { 0 }
    }

    /// The length and width left for parts on this sheet. A new sheet has a
    /// factory edge all round and no part may come within the trim of any of
    /// them: one long edge and one end are trimmed off first, and a band as
    /// wide as the trim is left unused along the other two.
    pub fn room_on(&self, sheet: &SheetSpec) -> (u32, u32) {
        let trim = self.trim_of(sheet);
        // `saturating_sub` stops at zero instead of going negative.
        (
            sheet.length.saturating_sub(2 * trim),
            sheet.width.saturating_sub(2 * trim),
        )
    }
}

/// Turns the text of a job file into a `Job`, or explains what is wrong.
pub fn parse(text: &str) -> Result<Job, String> {
    let mut job = Job {
        kerf: DEFAULT_KERF,
        trim: None,
        sheets: Vec::new(),
        parts: Vec::new(),
    };

    for (index, line) in text.lines().enumerate() {
        // `?` returns early with the error, after we add the line number to it.
        parse_line(line, &mut job).map_err(|problem| format!("line {}: {problem}", index + 1))?;
    }

    if job.sheets.is_empty() {
        return Err("there are no sheets; add a line like `sheet, 2440, 1220`".to_string());
    }
    if job.parts.is_empty() {
        return Err("there are no parts; add a line like `part, Shelf, 560, 400`".to_string());
    }

    // The `trim` line may come after the sheets it applies to, so these two
    // checks have to wait until the whole file has been read.
    if job.trim.is_none() && job.sheets.iter().any(|sheet| sheet.says_trim) {
        return Err(
            "a sheet says `trim`, but no line says how much to trim; add one like `trim, 10`"
                .to_string(),
        );
    }
    for sheet in &job.sheets {
        if let (0, _) | (_, 0) = job.room_on(sheet) {
            return Err(format!(
                "keeping {} clear of every edge leaves nothing of the {} × {} sheet",
                job.trim_of(sheet),
                sheet.length,
                sheet.width
            ));
        }
    }
    Ok(job)
}

/// Reads one line and adds what it describes to the job.
fn parse_line(line: &str, job: &mut Job) -> Result<(), String> {
    // Keep only the text before a `#`, then split it at the commas.
    let line = line.split('#').next().unwrap_or("");
    let fields: Vec<&str> = line.split(',').map(str::trim).collect();

    // The first field says what kind of line this is. Capitals do not matter
    // in it, so compare a lower-case copy. Splitting text always gives at
    // least one field, so `fields[0]` is always there.
    let kind = fields[0].to_lowercase();

    // A slice pattern lets us name the remaining fields and check how many
    // there are in one step. `options @ ..` collects whatever is left over.
    match (kind.as_str(), &fields[1..]) {
        ("", []) => {} // a blank line or a comment

        ("kerf", [width]) => job.kerf = number(width, "the kerf", 0, MAX_KERF)?,

        ("trim", [amount]) => job.trim = Some(number(amount, "the trim", 0, MAX_TRIM)?),

        ("sheet", [length, width, options @ ..]) => {
            let options = read_options(options)?;
            if options.grain {
                return Err("only a part can say `grain`".to_string());
            }
            let supply = match (options.buy, options.count) {
                (true, None) => Supply::Buy,
                (true, Some(_)) => {
                    return Err("give either how many you have or `buy`, not both".to_string());
                }
                (false, count) => Supply::InStock(count.unwrap_or(1)),
            };
            job.sheets.push(SheetSpec {
                length: number(length, "the length", 1, MAX_SIZE)?,
                width: number(width, "the width", 1, MAX_SIZE)?,
                supply,
                thickness: options.thickness,
                says_trim: options.trim,
            });
        }

        ("part", [name, length, width, options @ ..]) => {
            if name.is_empty() {
                return Err("the part needs a name".to_string());
            }
            // With the name left out, the length would be taken for the name
            // and every later field for the one before it. A real name is
            // never just a number, so that is how to tell.
            if name
                .chars()
                .all(|letter| letter.is_ascii_digit() || letter == '.')
            {
                return Err(format!(
                    "the part's name is missing: `{name}` is a number; write a part like `part, Shelf, 560, 400, 2`"
                ));
            }
            let options = read_options(options)?;
            if options.buy {
                return Err("only a sheet can say `buy`".to_string());
            }
            if options.trim {
                return Err("only a sheet can say `trim`".to_string());
            }
            job.parts.push(PartSpec {
                name: name.to_string(),
                length: number(length, "the length", 1, MAX_SIZE)?,
                width: number(width, "the width", 1, MAX_SIZE)?,
                count: options.count.unwrap_or(1),
                keep_grain: options.grain,
                thickness: options.thickness,
            });
        }

        ("kerf", _) => return Err("write the kerf like `kerf, 3`".to_string()),
        ("trim", _) => return Err("write the trim like `trim, 10`".to_string()),
        ("sheet", _) => {
            return Err(
                "write a sheet like `sheet, 2440, 1220, 2` or `sheet, 2440, 1220, buy`".to_string(),
            );
        }
        ("part", _) => return Err("write a part like `part, Shelf, 560, 400, 2`".to_string()),
        _ => {
            return Err(format!(
                "expected `kerf`, `trim`, `sheet` or `part` before the first comma, but found `{}`",
                fields[0]
            ));
        }
    }
    Ok(())
}

/// The optional fields at the end of a sheet or part line.
#[derive(Default)]
struct Options {
    count: Option<u32>,
    thickness: Option<f64>,
    buy: bool,
    trim: bool,
    grain: bool,
}

/// Works out what each optional field is from the way it is written:
/// `buy`, `trim` and `grain` are words, a thickness ends in `mm`, and anything
/// else has to be a count. Capitals do not matter in the words or in `mm`.
fn read_options(fields: &[&str]) -> Result<Options, String> {
    // `Options::default()` starts with no count, no thickness and every word off.
    let mut options = Options::default();

    for field in fields {
        let lower_case = field.to_lowercase();
        if lower_case == "buy" {
            options.buy = true;
        } else if lower_case == "trim" {
            options.trim = true;
        } else if lower_case == "grain" {
            options.grain = true;
        } else if let Some(millimetres) = lower_case.strip_suffix("mm") {
            if options.thickness.is_some() {
                return Err("the thickness is given twice".to_string());
            }
            options.thickness = Some(thickness(millimetres.trim(), field)?);
        } else {
            if let Some(count) = options.count {
                return Err(format!(
                    "the count is given twice, as `{count}` and `{field}`; a thickness needs `mm` after it, like `6mm`"
                ));
            }
            options.count = Some(number(field, "the count", 1, MAX_COUNT)?);
        }
    }
    Ok(options)
}

/// Reads a thickness from the number in front of the `mm`. Unlike the other
/// sizes it may have a decimal point, because it is only ever compared,
/// never added up. `field` is the whole field as typed, for the error message.
fn thickness(number: &str, field: &str) -> Result<f64, String> {
    match number.parse::<f64>() {
        Ok(value) if value > 0.0 && value <= MAX_THICKNESS => Ok(value),
        _ => Err(format!(
            "the thickness must be a number of millimetres, like `6mm` or `5.5mm`, but found `{field}`"
        )),
    }
}

/// Reads a whole number and checks that it lies between `min` and `max`.
fn number(text: &str, what: &str, min: u32, max: u32) -> Result<u32, String> {
    match text.parse::<u32>() {
        Ok(value) if value >= min && value <= max => Ok(value),
        Ok(_) => Err(format!(
            "{what} must be between {min} and {max}, but found `{text}`"
        )),
        Err(_) => Err(format!("{what} must be a whole number, but found `{text}`")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_kerf_sheets_and_parts() {
        let job = parse(
            "# a comment\n\
             kerf, 4\n\
             sheet, 2440, 1220, 2\n\
             sheet, 1200, 600   # an offcut\n\
             sheet, 1220, 610, buy\n\
             \n\
             part, Side panel, 720, 560, 2, grain\n\
             part, Shelf, 560, 400, 3\n\
             part, Rail, 560, 100, grain\n\
             part, Back, 700, 560\n",
        )
        .unwrap();

        assert_eq!(job.kerf, 4);

        let sheets: Vec<_> = job
            .sheets
            .iter()
            .map(|s| (s.length, s.width, &s.supply))
            .collect();
        assert_eq!(
            sheets,
            [
                (2440, 1220, &Supply::InStock(2)),
                (1200, 600, &Supply::InStock(1)),
                (1220, 610, &Supply::Buy),
            ]
        );

        let parts: Vec<_> = job
            .parts
            .iter()
            .map(|p| (p.name.as_str(), p.length, p.width, p.count, p.keep_grain))
            .collect();
        assert_eq!(
            parts,
            [
                ("Side panel", 720, 560, 2, true),
                ("Shelf", 560, 400, 3, false),
                ("Rail", 560, 100, 1, true),
                ("Back", 700, 560, 1, false),
            ]
        );
    }

    #[test]
    fn reads_thicknesses_and_takes_the_optional_fields_in_any_order() {
        let job = parse(
            "sheet, 2440, 1220, buy, 18mm\n\
             sheet, 2440, 1220, 5.5 mm, 2\n\
             sheet, 1200, 600\n\
             part, Side, 720, 560, 2, 18mm, grain\n\
             part, Back, 720, 600, grain, 5.5mm, 3\n\
             part, Shelf, 560, 400, grain, 2\n",
        )
        .unwrap();

        let sheets: Vec<_> = job
            .sheets
            .iter()
            .map(|s| (&s.supply, s.thickness))
            .collect();
        assert_eq!(
            sheets,
            [
                (&Supply::Buy, Some(18.0)),
                (&Supply::InStock(2), Some(5.5)),
                (&Supply::InStock(1), None),
            ]
        );

        let parts: Vec<_> = job
            .parts
            .iter()
            .map(|p| (p.name.as_str(), p.count, p.keep_grain, p.thickness))
            .collect();
        assert_eq!(
            parts,
            [
                ("Side", 2, true, Some(18.0)),
                ("Back", 3, true, Some(5.5)),
                ("Shelf", 2, true, None),
            ]
        );
    }

    #[test]
    fn a_name_may_contain_numbers_as_long_as_it_is_not_only_a_number() {
        let job = parse("sheet, 2440, 1220\npart, Shelf 2, 560, 400\npart, 2nd shelf, 560, 400\npart, No. 3, 560, 400")
            .unwrap();
        let names: Vec<&str> = job.parts.iter().map(|part| part.name.as_str()).collect();
        assert_eq!(names, ["Shelf 2", "2nd shelf", "No. 3"]);
    }

    #[test]
    fn capitals_do_not_matter_in_the_fixed_words() {
        let job = parse(
            "KERF, 4\n\
             Sheet, 2440, 1220, Buy, 18MM\n\
             SHEET, 1200, 600, 6 Mm\n\
             Part, Side Panel, 720, 560, GRAIN, 18mm\n\
             part, back, 700, 500, 6mM\n",
        )
        .unwrap();

        assert_eq!(job.kerf, 4);
        assert_eq!(job.sheets[0].supply, Supply::Buy);
        assert_eq!(job.sheets[0].thickness, Some(18.0));
        assert_eq!(job.sheets[1].thickness, Some(6.0));
        assert!(job.parts[0].keep_grain);
        assert_eq!(job.parts[1].thickness, Some(6.0));

        // Names are kept exactly as typed.
        assert_eq!(job.parts[0].name, "Side Panel");
        assert_eq!(job.parts[1].name, "back");
    }

    #[test]
    fn a_mistyped_word_is_quoted_as_it_was_typed() {
        assert_eq!(
            error_for("Shet, 2440, 1220"),
            "line 1: expected `kerf`, `trim`, `sheet` or `part` before the first comma, but found `Shet`"
        );
        assert_eq!(
            error_for("sheet, 2440, 1220, Thin MM"),
            "line 1: the thickness must be a number of millimetres, like `6mm` or `5.5mm`, but found `Thin MM`"
        );
    }

    #[test]
    fn kerf_is_three_unless_the_file_says_otherwise() {
        let job = parse("sheet, 2440, 1220\npart, Shelf, 560, 400").unwrap();
        assert_eq!(job.kerf, 3);
    }

    #[test]
    fn the_trim_goes_to_sheets_to_buy_and_sheets_that_say_trim() {
        // The `trim` line comes last to show that its place does not matter.
        let job = parse(
            "sheet, 2440, 1220, buy\n\
             sheet, 2440, 1220, 2, Trim\n\
             sheet, 1200, 600\n\
             part, Shelf, 560, 400\n\
             TRIM, 10\n",
        )
        .unwrap();

        assert_eq!(job.trim, Some(10));
        let trims: Vec<u32> = job.sheets.iter().map(|sheet| job.trim_of(sheet)).collect();
        assert_eq!(trims, [10, 10, 0]);
    }

    #[test]
    fn nothing_is_trimmed_unless_the_file_says_how_much() {
        let job = parse("sheet, 2440, 1220, buy\npart, Shelf, 560, 400").unwrap();
        assert_eq!(job.trim, None);
        assert_eq!(job.trim_of(&job.sheets[0]), 0);
    }

    #[test]
    fn a_trim_that_cannot_be_carried_out_is_refused() {
        assert_eq!(
            error_for("sheet, 2440, 1220, trim\npart, Shelf, 560, 400"),
            "a sheet says `trim`, but no line says how much to trim; add one like `trim, 10`"
        );
        assert_eq!(
            error_for("trim, 150\nsheet, 1200, 300, buy\npart, Shelf, 560, 200"),
            "keeping 150 clear of every edge leaves nothing of the 1200 × 300 sheet"
        );
        // The same small sheet is fine when it is not one that gets trimmed.
        assert!(parse("trim, 150\nsheet, 1200, 300\npart, Shelf, 560, 200").is_ok());
    }

    #[test]
    fn a_trimmed_sheet_has_room_for_parts_only_clear_of_all_four_edges() {
        let job =
            parse("trim, 10\nsheet, 2440, 1220, buy\nsheet, 1200, 600\npart, Shelf, 560, 400")
                .unwrap();
        assert_eq!(job.room_on(&job.sheets[0]), (2420, 1200));
        assert_eq!(job.room_on(&job.sheets[1]), (1200, 600));
    }

    /// Returns the error message for a job file that should be rejected.
    fn error_for(text: &str) -> String {
        match parse(text) {
            Ok(_) => panic!("this should not have been accepted: {text}"),
            Err(message) => message,
        }
    }

    #[test]
    fn mistakes_are_reported_with_their_line_number() {
        let two_good_lines = "sheet, 2440, 1220\npart, Shelf, 560, 400\n";

        for (bad_line, expected) in [
            (
                "part, Shelf, 56o, 400",
                "line 3: the length must be a whole number, but found `56o`",
            ),
            (
                "part, Shelf, 560, 0",
                "line 3: the width must be between 1 and 100000, but found `0`",
            ),
            (
                "kerf, 3.2",
                "line 3: the kerf must be a whole number, but found `3.2`",
            ),
            (
                "sheet, 2440",
                "line 3: write a sheet like `sheet, 2440, 1220, 2` or `sheet, 2440, 1220, buy`",
            ),
            (
                "sheet, 2440, 1220, lots",
                "line 3: the count must be a whole number, but found `lots`",
            ),
            (
                "part, Shelf, 560",
                "line 3: write a part like `part, Shelf, 560, 400, 2`",
            ),
            (
                "part, Back, 560, 400, 2, 6",
                "line 3: the count is given twice, as `2` and `6`; a thickness needs `mm` after it, like `6mm`",
            ),
            (
                "part, Back, 560, 400, 6mm, 9mm",
                "line 3: the thickness is given twice",
            ),
            (
                "part, Back, 560, 400, thinmm",
                "line 3: the thickness must be a number of millimetres, like `6mm` or `5.5mm`, but found `thinmm`",
            ),
            (
                "sheet, 2440, 1220, 0mm",
                "line 3: the thickness must be a number of millimetres, like `6mm` or `5.5mm`, but found `0mm`",
            ),
            (
                "part, Shelf, 560, 400, buy",
                "line 3: only a sheet can say `buy`",
            ),
            (
                "sheet, 2440, 1220, grain",
                "line 3: only a part can say `grain`",
            ),
            (
                "sheet, 2440, 1220, 2, buy",
                "line 3: give either how many you have or `buy`, not both",
            ),
            ("part, , 560, 400", "line 3: the part needs a name"),
            (
                "part, 720, 560, 2",
                "line 3: the part's name is missing: `720` is a number; write a part like `part, Shelf, 560, 400, 2`",
            ),
            (
                "part, 720, 560, 18mm, grain",
                "line 3: the part's name is missing: `720` is a number; write a part like `part, Shelf, 560, 400, 2`",
            ),
            (
                "part, 720.5, 560, 2",
                "line 3: the part's name is missing: `720.5` is a number; write a part like `part, Shelf, 560, 400, 2`",
            ),
            (
                "sheet 2440 1220",
                "line 3: expected `kerf`, `trim`, `sheet` or `part` before the first comma, but found `sheet 2440 1220`",
            ),
            ("trim, 10, 20", "line 3: write the trim like `trim, 10`"),
            (
                "trim, 9.5",
                "line 3: the trim must be a whole number, but found `9.5`",
            ),
            (
                "part, Shelf, 560, 400, trim",
                "line 3: only a sheet can say `trim`",
            ),
        ] {
            assert_eq!(error_for(&format!("{two_good_lines}{bad_line}")), expected);
        }
    }

    #[test]
    fn a_job_needs_sheets_and_parts() {
        assert!(error_for("part, Shelf, 560, 400").contains("no sheets"));
        assert!(error_for("sheet, 2440, 1220").contains("no parts"));
    }
}
