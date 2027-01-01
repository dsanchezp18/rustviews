# rustviews

Prototype: a Rust interpreter for econometrics programs, aiming to run EViews `.prg` files. The first stage expands replacement variables, `for` loops, `if` blocks, `include` and subroutines and prints the commands a program would run. `run` also loads a CSV file, creates series (lags, `log`, `d`, `dlog`) restricts the sample with `smpl` (date ranges and `if` conditions), estimates least squares (`ls`, with standard errors) and prints the results as CSV.

```
cargo run -- expand examples/loops.prg
cargo run -- run examples/series.prg
cargo run -- run examples/synthetic.prg     # create an undated workfile without a CSV
cargo run -- tidy examples/verbs.prg        # .prg to tidyverse R
Rscript r/to_prg.R script.R                # tidyverse R to .prg
cargo run -- ui examples   # interface at http://127.0.0.1:8731
cargo test
```

The native interpreter supports `wfcreate u N` for creating an undated workfile (up to 1,000,000 rows) and `@trend` for a zero-based observation index. Dated workfile creation, panel workfiles and base-date trend arguments are not yet supported.

`macros/tidy.prg` holds subroutines in the style of dplyr verbs. Both translators cover a small subset and stop on anything else; neither has been tested with EViews.

## Build and run

Install a current stable Rust toolchain with Cargo. From the repository root, run `cargo test --locked` and `cargo build --release --locked`. The executable is `target/release/rustviews` (`rustviews.exe` on Windows).

The GitHub Actions build tests the CLI examples on Linux, macOS and Windows and uploads a release executable for each successful build. These binaries are prototype builds, not a guarantee of EViews compatibility.

## Not affiliated

Independent project, written from scratch. Not affiliated with or endorsed by the owners of EViews. EViews is a trademark of its owner, mentioned only to describe compatibility. No EViews code, documentation or files are included.

## License

MIT, see `LICENSE`.

## Econometrics quick start

Run the complete synthetic-data example with `cargo run --locked --release -- run examples/econometrics.prg`.
Open the local browser interface with `cargo run --locked --release -- ui examples` and paste the same program into the editor. The CLI prints reports followed by the workfile's series. The browser UI renders them as tables.

| Task | Supported example |
|---|---|
| Heteroskedasticity-robust OLS | `equation ols.ls(cov=white) y c x` |
| TSLS (classical / White HC1) | `equation iv.tsls y c x @ z1 z2` / `equation iv.tsls(cov=white) y c x @ z1 z2` |
| ADF | `macro.uroot(adf,exog=const,lagmethod=sic,maxlag=4)` |
| KPSS | `macro.uroot(kpss,exog=const,band=auto)` |
| ARIMA CSS | `arima macro 1 0 1 constant forecast=6` |
| ARIMA Gaussian likelihood | `arima macro 1 0 0 method=ml forecast=6` |
| Seasonal ARIMA CSS | `arima macro 0 0 0 seasonal=0,1,0,4 forecast=6` |
| VAR | `var v.ls 1 2 macro activity` |
| VAR forecast, IRF, FEVD | `v.forecast 6`, `v.irf 4`, `v.fevd 6` |
| Granger exclusion tests | `v.granger` |
| Bootstrap IRF intervals | `v.irfboot 4 100 42` (horizon, replications, seed) |

These are RustViews-supported commands, not a claim of exact EViews syntax or numeric parity.
TSLS treats regressors listed among instruments as included exogenous variables; the constant is included automatically only when specified in the structural equation. White covariance supports HC1 (default) and HC0 (`nodf`). First-stage F tests are classical individual exclusion tests; Sargan is reported only for classical overidentified fits. They are not robust weak-identification or Hansen J tests.
KPSS defaults to Hobijn automatic Bartlett lag selection; `band=N` includes lags 0 through N-1.
ARIMA uses constrained fixed orders p,q=0..3, d=0..2; seasonal CSS supports P,Q=0..2, D=0..1, periods 2..24. CSS forecasts condition on estimated residuals. Gaussian likelihood is exact for the stationary differenced nonseasonal process conditional on initial levels, not diffuse full-level likelihood. Prediction intervals exclude parameter uncertainty. The optimizers can fail explicitly; automatic order selection and coefficient covariance are not implemented.
VAR Cholesky identification depends on series order. FEVD outputs shares, not percentages. Granger tests are equation-wise classical F exclusion tests. Bootstrap bands are pointwise residual-bootstrap percentiles with fixed initial conditions (not simultaneous or bias-corrected). The bootstrap requires contiguous complete samples and bounded model size. See tests for independent numerical references.

RustViews remains a prototype: panel models, proprietary workfiles, arbitrary EViews commands, and direct EViews parity are not supported. Unsupported options stop execution rather than returning invented results.
