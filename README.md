# kerf

Works out how to cut plywood sheets into the parts you need, wasting as little
as it can, and draws a cutting diagram for each sheet. The width of the saw
blade (the kerf) is counted for every cut.

## Using it

Write the job in a text file (see [examples/cabinet.txt](examples/cabinet.txt)
and [examples/utility-room.txt](examples/utility-room.txt)):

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
sideways. If the pages come out upright, choose Landscape in the print dialog.

## The job file

- Every size is in whole millimetres. If your blade is 3.2 mm, write `kerf, 4`.
- Leave out the `kerf` line and 3 mm is used.
- "How many" is optional and means 1 when left out.
- Write `buy` as a sheet's "how many" when you have not bought it yet. The
  program then works out how many of that sheet the job needs and tells you.
  Sheets you already have are used first whenever that means buying less.
- Length is the direction of the grain, for sheets and parts alike. Parts may
  be turned sideways to save material unless the line ends in `grain`.
- Anything after a `#` is ignored.

## Reading the diagrams

- Each part shows its name and size.
- Red lines are saw cuts. Every cut runs straight across a piece from edge to
  edge, so make them in the numbered order: each one cuts a piece that the
  earlier cuts have already freed.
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
