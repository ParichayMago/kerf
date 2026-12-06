//! Reads the job file: the blade width, the sheets on hand and the parts wanted.
//!
//! The file is plain text with one item per line and commas between fields:
//!
//! ```text
//! kerf,  3
//! sheet, 2440, 1220, buy
//! sheet, 1200, 600,  2
//! part,  Side, 720, 560, 2, grain
//! ```

/// The blade width used when the file has no `kerf` line.
const DEFAULT_KERF: u32 = 3;

/// Limits that keep a typing slip (an extra zero or two) from producing a
/// nonsense job, and keep the arithmetic well inside what a `u32` can hold.
const MAX_KERF: u32 = 50;
const MAX_SIZE: u32 = 100_000;
const MAX_COUNT: u32 = 10_000;

/// One kind of sheet to cut the parts from. All sizes are whole millimetres.
pub struct SheetSpec {
    /// The side that runs along the grain.
    pub length: u32,
    pub width: u32,
    pub supply: Supply,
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
}

/// Everything the job file says.
pub struct Job {
    pub kerf: u32,
    pub sheets: Vec<SheetSpec>,
    pub parts: Vec<PartSpec>,
}

/// Turns the text of a job file into a `Job`, or explains what is wrong.
pub fn parse(text: &str) -> Result<Job, String> {
    let mut job = Job {
        kerf: DEFAULT_KERF,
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
    Ok(job)
}

/// Reads one line and adds what it describes to the job.
fn parse_line(line: &str, job: &mut Job) -> Result<(), String> {
    // Keep only the text before a `#`, then split it at the commas.
    let line = line.split('#').next().unwrap_or("");
    let fields: Vec<&str> = line.split(',').map(str::trim).collect();

    // A slice pattern lets us name the fields and check how many there are
    // in one step. `rest @ ..` collects whatever fields are left over.
    match fields.as_slice() {
        [""] => {} // a blank line or a comment

        ["kerf", width] => job.kerf = number(width, "the kerf", 0, MAX_KERF)?,

        ["sheet", length, width, rest @ ..] => job.sheets.push(SheetSpec {
            length: number(length, "the length", 1, MAX_SIZE)?,
            width: number(width, "the width", 1, MAX_SIZE)?,
            supply: match rest {
                ["buy"] => Supply::Buy,
                _ => Supply::InStock(count(rest)?),
            },
        }),

        ["part", name, length, width, rest @ ..] => {
            if name.is_empty() {
                return Err("the part needs a name".to_string());
            }
            // A final `grain` field is optional; take it off if it is there.
            let (keep_grain, rest) = match rest {
                [before @ .., "grain"] => (true, before),
                _ => (false, rest),
            };
            job.parts.push(PartSpec {
                name: name.to_string(),
                length: number(length, "the length", 1, MAX_SIZE)?,
                width: number(width, "the width", 1, MAX_SIZE)?,
                count: count(rest)?,
                keep_grain,
            });
        }

        ["kerf", ..] => return Err("write the kerf like `kerf, 3`".to_string()),
        ["sheet", ..] => {
            return Err(
                "write a sheet like `sheet, 2440, 1220, 2` or `sheet, 2440, 1220, buy`".to_string(),
            );
        }
        ["part", ..] => return Err("write a part like `part, Shelf, 560, 400, 2`".to_string()),
        [other, ..] => {
            return Err(format!(
                "expected `kerf`, `sheet` or `part` before the first comma, but found `{other}`"
            ));
        }
        [] => {} // cannot happen: splitting text always gives at least one field
    }
    Ok(())
}

/// Reads the optional "how many" field. Leaving it out means one.
fn count(fields: &[&str]) -> Result<u32, String> {
    match fields {
        [] => Ok(1),
        [text] => number(text, "the count", 1, MAX_COUNT),
        _ => Err("there are too many fields on this line".to_string()),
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
    fn kerf_is_three_unless_the_file_says_otherwise() {
        let job = parse("sheet, 2440, 1220\npart, Shelf, 560, 400").unwrap();
        assert_eq!(job.kerf, 3);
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
                "part, Shelf, 560, 400, 2, 3",
                "line 3: there are too many fields on this line",
            ),
            (
                "part, Shelf, 560, 400, grain, 2",
                "line 3: there are too many fields on this line",
            ),
            ("part, , 560, 400", "line 3: the part needs a name"),
            (
                "sheet 2440 1220",
                "line 3: expected `kerf`, `sheet` or `part` before the first comma, but found `sheet 2440 1220`",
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
