# rustviews

Prototype: a Rust interpreter for econometrics programs, aiming to run EViews `.prg` files. The first stage expands replacement variables, `for` loops, `if` blocks, `include` and subroutines and prints the commands a program would run. `run` also loads a CSV file, creates series (lags, `log`, `d`, `dlog`) restricts the sample with `smpl` (date ranges and `if` conditions), estimates least squares (`ls`, with standard errors) and prints the results as CSV.

```
cargo run -- expand examples/loops.prg
cargo run -- run examples/series.prg
cargo run -- tidy examples/verbs.prg        # .prg to tidyverse R
Rscript r/to_prg.R script.R                # tidyverse R to .prg
cargo run -- ui examples   # interface at http://127.0.0.1:8731
cargo test
```

`macros/tidy.prg` holds subroutines in the style of dplyr verbs. Both translators cover a small subset and stop on anything else; neither has been tested with EViews.

## Not affiliated

Independent project, written from scratch. Not affiliated with or endorsed by the owners of EViews. EViews is a trademark of its owner, mentioned only to describe compatibility. No EViews code, documentation or files are included.

## License

MIT, see `LICENSE`.
