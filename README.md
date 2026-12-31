# rustviews

Prototype: a Rust interpreter for econometrics programs, aiming to run EViews `.prg` files. The first stage expands replacement variables, `for` loops, `if` blocks, `include` and subroutines and prints the commands a program would run. `run` also loads a CSV file, creates series (lags, `log`, `d`, `dlog`) restricts the sample with `smpl` (date ranges and `if` conditions), estimates least squares (`ls`, with standard errors) and prints the results as CSV.

```
cargo run -- expand examples/loops.prg
cargo run -- run examples/series.prg
cargo test
```

## Not affiliated

Independent project, written from scratch. Not affiliated with or endorsed by the owners of EViews. EViews is a trademark of its owner, mentioned only to describe compatibility. No EViews code, documentation or files are included.

## License

MIT, see `LICENSE`.
