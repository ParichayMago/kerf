# kerf

Works out how to cut plywood sheets into the parts you need, wasting as little
as it can, and draws a cutting diagram for each sheet. The width of the saw
blade (the kerf) is counted for every cut.

## Using it

Write the job in a text file. There are three to copy from:
[examples/cabinet.txt](examples/cabinet.txt),
[examples/utility-room.txt](examples/utility-room.txt) and
[examples/bookcase.txt](examples/bookcase.txt), which uses two thicknesses and
trims the edges of new sheets.

```text
kerf, 3

# sheet, length, width, how many you have (or "buy")
sheet, 2440, 1220, buy
sheet, 1200, 600

# part, name, length, width, how many you need
part, Side,     720, 560, 4, grain
part, Shelf,    562, 540, 4
part, Top rail, 564, 100, 4
```

Then run:

```text
cargo run -- examples/cabinet.txt
```

This writes `examples/cabinet.html` next to the job file. Open it in a web
browser to see the diagrams. To choose where the page goes, give a second
file name.

Print it from the browser to take to the garage. The summary comes out on the
first page and every sheet after that fills a page of its own, turned
sideways: its drawing, with its cutting list underneath. The drawing is made
as big as the list leaves room for. Only a sheet with more than about 33
cuts has a list too long for that, and then the list runs on to the next
page. Every page is headed with the job's name, which is the name of the
job file: `utility-room.txt` prints as "utility-room, sheet 2 of 4". If the pages come out upright, choose Landscape in the print dialog.

## The job file

- Every size is in whole millimetres. If your blade is 3.2 mm, write `kerf, 4`.
- Leave out the `kerf` line and 3 mm is used.
- If you saw the factory edges off a new sheet before cutting parts from it,
  say how far in you cut: `trim, 10`. One long edge and one end are trimmed,
  and the parts are laid out inside those two cuts. The 10 mm is measured to
  the edge you keep, so the blade's width comes out of the strip you throw
  away.
- The other long edge and the far end are not trimmed, but no part is left
  with a factory edge: parts stay the same 10 mm clear of those two edges,
  and the last rip and the last cross-cut on each strip take them off. So a
  2440 × 1220 sheet leaves 2420 × 1200 to cut from.
- Every sheet to `buy` is trimmed. A sheet you already have is used right up
  to its edges, as an offcut should be, unless its line says `trim`:
  `sheet, 2440, 1220, 2, trim`. Leave out the `trim` line and nothing is
  trimmed.
- "How many" is optional and means 1 when left out.
- Sheets and parts can say how thick they are: `sheet, 2440, 1220, buy, 6mm`
  and `part, Back, 1790, 590, 6mm`. A part is only cut from sheets of its own
  thickness, and each thickness gets its own number to buy. The `mm` matters:
  a bare `6` at the end of a part line means six of them. Thicknesses may have
  a decimal point, such as `5.5mm`.
- Lines that give no thickness only go with each other, so a job in a single
  thickness does not need to mention it.
- The fields after the width (how many, thickness, `buy`, `trim`, `grain`) can
  come in any order.
- Write `buy` as a sheet's "how many" when you have not bought it yet. The
  program then works out how many of that sheet the job needs and tells you.
  Sheets you already have are used first whenever that means buying less.
- Length is the direction of the grain, for sheets and parts alike. Parts may
  be turned sideways to save material unless the line ends in `grain`.
- Anything after a `#` is ignored.
- Capitals do not matter in `kerf`, `trim`, `sheet`, `part`, `buy`, `grain` and
  `mm`.

## Reading the diagrams

- Each part shows its name and size.
- Red lines are saw cuts. Every cut runs straight across a piece from edge to
  edge, so make them in the numbered order: each one cuts a piece that the
  earlier cuts have already freed.
- A cut's number is in a circle on its line. No two numbers touch: where
  cuts meet, the number of a short cut stays put and the longer cuts carry
  theirs further along. Among parts too small for that, a number stands
  beside its cut, joined by a thin line to a dot on the cut.
- The numbers follow the way a sheet is sawn up. First come the rips, each
  along the whole length of the sheet, which leave it in strips. Then the
  strips are cross-cut. Last come the short cuts that bring those pieces down
  to size. Nothing wider than a strip is ever cut across.
- Cuts that need the same setting come one after the other, so the fence and
  the stop are set once for each size. Strips of one width lie together, the
  widest at the top of the drawing, and their rips follow each other. The
  pieces of every strip run from longest to shortest, and all the pieces of
  one length are cross-cut, from every strip that has them, before the stop
  moves to the next length. The last short cuts are grouped by size too, as
  far as the order of the work allows.
- On a sheet that gets trimmed, cuts 1 and 2 are the trimming cuts: along the
  top edge of the drawing, then across its left end. The line under the
  drawing says how far in they are. Everything else lies inside them.
- The grey band along the bottom edge and the right end of a trimmed sheet is
  the factory edge that is left on. No part reaches into it. An offcut beside
  it comes off the saw with the band still attached; the size written on the
  offcut is the clean wood without it.
- Under each drawing is the sheet's cutting list, with a line for every cut,
  numbered as on the drawing. It gives the size to set and the edge of the
  piece to measure it from. A rip is measured from the top edge of the piece,
  as the drawing shows it, and a cross-cut from its left end. The line says
  whose edge that is: `Rip: 300 from cut 3` means the edge that cut 3 left,
  and `Cross-cut: 720 from the sheet end` means the sheet's own left end. The
  wood between that edge and the blade comes out at the size given. A
  trimming cut is the exception: its size is how far in from the factory edge
  the clean edge ends up.
- Dashed rectangles are offcuts, with their sizes.
- Sheets you still have to buy are marked "(to buy)".
- Parts that could not be fitted are listed in red at the top of the page.

## How the code is laid out

- `src/main.rs` reads the command line and ties the rest together.
- `src/input.rs` reads the job file.
- `src/layout.rs` decides where each part goes. Start with the comment at the
  top of that file.
- `src/draw.rs` writes the page of diagrams.

`cargo test` runs the tests, which sit at the bottom of each file.

The layout is a good one, not a guaranteed best one: finding the true minimum
is too slow for more than a handful of parts. The program tries 192 sensible
ways of placing the parts, keeps the best, and then tries up to 50,000 small
random changes to it, keeping each one that does not make the layout worse.
The same goes for the number of sheets to buy: it is what the best layout
found needs. The same job file always gives the same layout.
