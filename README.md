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

The native interpreter supports `wfcreate u N` for creating an undated workfile (up to 1,000,000 rows) and `@trend` for a zero-based observation index. Dated workfiles support annual, quarterly, and monthly frequencies (for example, `wfcreate q 2024q1 2025q4`). Base-date trend arguments and other frequencies are not yet supported. A numeric-ID panel structure is supported as described below.

`macros/tidy.prg` holds subroutines in the style of dplyr verbs. Both translators cover a small subset and stop on anything else; neither has been tested with EViews.

## Build and run

Install a current stable Rust toolchain with Cargo. From the repository root, run `cargo test --locked` and `cargo build --release --locked`. The executable is `target/release/rustviews` (`rustviews.exe` on Windows).

The GitHub Actions build tests the CLI examples on Linux, macOS and Windows and uploads a release executable for each successful build. These binaries are prototype builds, not a guarantee of EViews compatibility.

## Not affiliated

Independent project, written from scratch. Not affiliated with or endorsed by the owners of EViews. EViews is a trademark of its owner, mentioned only to describe compatibility. No EViews code, documentation or files are included.

## License

MIT, see `LICENSE`.

## Reusing a named OLS equation

`equation eq1.ls y c x` (or `eq1.ls y c x`) retains a fitted OLS equation in memory.
`eq1.makeresids r` creates residuals for the exact complete-case estimation sample, using a stored snapshot even if the sample or data later change.
`eq1.fit p` or `eq1.fit(f=na) p` creates a static forecast using the fitted coefficients and current regressors; rows outside the active sample or with missing regressors remain NA. Both outputs require a new series name.
Refitting the named equation replaces the previous fit; loading a new workfile clears fitted objects.
The current subset does not implement dynamic equation forecasts, coefficient accessors, prediction intervals, named panel/IV equation methods, or persistence of fitted equations in workfiles. Limits: 64 stored OLS equations and 10 million stored residual cells.

## Econometrics quick start

Run the complete synthetic-data example with `cargo run --locked --release -- run examples/econometrics.prg`.
Open the local browser interface with `cargo run --locked --release -- ui examples` and paste the same program into the editor. The CLI prints reports followed by the workfile's series. The browser UI renders them as tables.

| Task | Supported example |
|---|---|
| Heteroskedasticity-robust OLS | `equation ols.ls(cov=white) y c x` |
| TSLS (classical / White HC1) | `equation iv.tsls y c x @ z1 z2` / `equation iv.tsls(cov=white) y c x @ z1 z2` |
| Linear GMM | `equation iv.gmm y c x1 x2 @ z1 z2 z3` |
| Joint robust Anderson-Rubin | `ivtest 1.4,-0.7 y c x1 x2 @ z1 z2 z3` |
| Two-endogenous robust rank test | `ivrank y c x1 x2 @ z1 z2 z3` |
| Dynamic panel difference GMM | `dpd y x @ id time lags=2:4 steps=2` |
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
TSLS treats regressors listed among instruments as included exogenous variables; the constant is included automatically only when specified in the structural equation. White covariance supports HC1 (default) and HC0 (`nodf`). First-stage diagnostics include classical and HC1 robust exclusion F tests. Single-endogenous models also report the HC0 Montiel Olea-Pflueger effective F statistic (without weak-IV critical values). Sargan is reported only for classical overidentified fits. `ivtest BETA y c x @ z1 z2` performs a heteroskedasticity-robust Anderson-Rubin chi-square test for hypothesized coefficients on the endogenous regressors, even without fitting TSLS. Supply comma-separated null values in endogenous-regressor order for joint tests. This test is asymptotic under valid instruments and independent observations. `ivrank` minimizes a heteroskedasticity-robust reduced-form Wald criterion over directions for exactly two endogenous regressors, with a chi-square reference under the regular rank-one null. It is not a Kleibergen-Paap statistic or a weak-instrument strength test; validity at rank zero is not established. Robust weak-instrument critical values are not implemented.
KPSS defaults to Hobijn automatic Bartlett lag selection; `band=N` includes lags 0 through N-1.
ARIMA uses constrained fixed orders p,q=0..3, d=0..2; seasonal CSS and Gaussian likelihood support P,Q=0..2, D=0..1, periods 2..24. Gaussian likelihood is limited to 24 ARMA states and 2,000 observations. CSS forecasts condition on estimated residuals. Gaussian likelihood is exact for the stationary differenced process conditional on initial levels and seasonal history, not diffuse full-level likelihood. Prediction intervals exclude parameter uncertainty. The optimizers can fail explicitly; automatic order selection and coefficient covariance are not implemented.
VAR Cholesky identification depends on series order. FEVD outputs shares, not percentages. Granger tests are equation-wise classical F exclusion tests. Bootstrap bands are pointwise residual-bootstrap percentiles with fixed initial conditions (not simultaneous or bias-corrected). The bootstrap requires contiguous complete samples and bounded model size. See tests for independent numerical references.

RustViews remains a prototype: most proprietary workfile variants, arbitrary EViews commands, and direct EViews parity are not supported. Unsupported options stop execution rather than returning invented results.


## Panel econometrics

Run `cargo run --locked --release -- run examples/panel.prg`. Data may be unbalanced for pooled OLS and fixed effects, with finite numeric unit and time identifiers. Duplicate complete unit-time cells are rejected. Use only named regressor series in the panel estimator; generate any lags after declaring the panel structure.

- `panel pooled(cluster) y c x z @ id time` fits pooled OLS with unit-cluster CR1 errors.
- `panel fe y x z @ id` fits unit fixed effects (omit the absorbed constant).
- `panel fe(bothcluster) y x z @ id time` fits two-way fixed effects with two-way clustered covariance.
- `panel re y c x z @ id time` fits balanced Swamy-Arora random-effects GLS; it needs a rectangular sample and identified within/between regressions.
- Use `(cluster)`, `(periodcluster)`, or `(bothcluster)` for CR1 covariance. Period clustering requires time; two-way inclusion-exclusion uses component-specific corrections and reports negative variances as errors. Inference uses the relevant cluster count minus one (minimum count for two-way). Small-cluster corrections beyond CR1 are not included.
- `pagestruct @date(time) id` defines a panel with integer period indices and keeps input row order. Lags, leads, and differences do not cross units or skip missing periods. ID/time cannot be changed without reloading. Time-series estimators and panel TSLS currently reject structured panels.
- After structuring, `equation twfe.ls(cx=f,per=f,cov=cxcluster) y c x z` supports the documented EViews-style fixed-effect syntax, with the intercept absorbed rather than displayed. Supported covariance aliases are `cov=cxcluster` (unit), `cov=percluster` (period), and `cov=bothcluster` (two-way) within the implemented estimator options. See [EViews panel LS options](https://eviews.com/help/content/equationcmd-ls.html). Direct EViews numerical parity remains unverified.

Weak-IV reference: Montiel Olea and Pflueger (2013), [A Robust Test for Weak Instruments](https://doi.org/10.1080/00401706.2013.806694). The effective F statistic does not by itself establish instrument validity or strong identification.

## GMM and dynamic panels

Run `cargo run --locked --release -- run examples/gmm.prg` for synthetic examples.

- `gmm(steps=1) y c x1 x2 @ z1 z2 z3` uses the 2SLS weight, and `gmm` or `equation eq.gmm` defaults to two-step heteroskedasticity-robust linear GMM. Both report asymptotic sandwich standard errors; two-step overidentified models report Hansen J. The cross-sectional estimator assumes independent observations and does not allow structured panels.
- `dpd y x @ id time lags=2:4 steps=2` fits a collapsed Arellano-Bond-style first-difference model with one lag of the dependent variable and strictly exogenous controls. The dependent variable's level lags instrument its lagged difference; controls instrument themselves in differences. No intercept is used. Specify integer periods and unique numeric unit-time cells. Unbalanced panels are allowed; first differences need consecutive periods, and individually unavailable level-lag instruments are zero-filled. Only the current observation must belong to the estimation sample; lag history can precede it.
- One-step difference GMM uses the first-difference error covariance under homoskedastic, serially independent level errors; two-step uses the unit-cluster moment covariance. Both use asymptotic unit-cluster standard errors. Two-step overidentified models report Hansen J. The residual AR(1)/AR(2) moment tests use a cluster delta method including coefficient estimation influence, not exact Stata m-test parity.
- GMM requires identified full-rank designs, positive-definite weighting matrices and more independent observations or unit clusters than instruments; at most 64 instruments are supported. DPD lag limits are 2 through 10. No Windmeijer finite-sample correction, system GMM, time effects, or predetermined/endogenous controls are implemented. Numerical references in the regression tests use independent NumPy/SciPy calculations.


## Legacy EViews workfile import

`wfopen "path/to/data.wf1"` (or `import`) reads legacy, little-endian **New MicroTSP Workfile** files containing raw double-precision numeric series. No EViews installation is needed. Numeric series names are normalized to lowercase, the reserved coefficient vector `C` is not imported, and `RESID` is retained as a series. The exact legacy missing-value sentinel (1e-37) is mapped to NA. Undated files starting at observation 1 and annual, quarterly and monthly labels are supported; the estimation sample initially includes all observations.

Example program:

```
wfopen "data4-1.wf1"
equation eq.ls price c sqft baths bedrms
```

Validated against the real [hexView example workfile](https://github.com/cran/hexView/blob/master/inst/files/data4-1.wf1) and the independent [gretl reference dataset](https://github.com/gretl-project/gretl/blob/master/share/data/ramanathan/data4-1.gdt): all 56 data values and 14 missing residuals matched; the four regression coefficients matched NumPy least squares. Repeat the external comparison with `python tests/reference/check_legacy_wf1.py data4-1.wf1 data4-1.gdt` after building the release executable. The bundled Rust unit tests generate synthetic binary inputs to test calendar rollover, date samples, regression and malformed or truncated input, without redistributing the external data.

The implementation follows the published [legacy layout investigation by Allin Cottrell](https://users.wfu.edu/cottrell/eviews_format/). **Not** a general WF1 reader: EViews File V01, compressed numeric records, nonnumeric objects, saved samples, arbitrary panel structure, simultaneous multi-page workspaces, equations, labels and other metadata are not imported. Unsupported object types or inconsistent records fail explicitly by default. Use `wfopen(dataonly) input.wf1` to explicitly skip non-series objects and report their names/types; invalid or compressed numeric records are still rejected. The input limit is 128 MiB, 1 million observations, 4096 directory records and 10 million observation-record cells. WF1 writing is not implemented. For V01 or other unsupported files, export CSV and recreate the dates or panel structure explicitly. See experimental WF2 support below. The tidyverse translator still supports CSV only.


## Experimental WF2 JSON workfile import

EViews 12 introduced WF2, a JSON format optionally gzip-compressed. See [EViews documentation](https://www.eviews.com/help/content/wnew12-General_EViews_Interface.html). RustViews can read numeric series from the documented layout used by the public [MathWorks WF2 reader](https://github.com/mathworks/MATLAB-Reader-for-EViews-Workfile), with plain and gzip JSON supported through serde_json and flate2. It can read a single page using `wfopen input.wf2` or select a named page using `wfopen(page=macro) input.wf2` (case-insensitive name). Multi-page files must specify a page. The selected page replaces the current workfile; this is not a multi-page workspace implementation.

Supported frequency values are U (undated starting at 1), A, Q and M with aligned ISO start dates (annual may also be an integer year). Numeric and finite numeric-string values, JSON null and NA/NaN strings are supported. Unknown frequencies and invalid or nonnumeric series data fail. Other objects, including coefficient vectors, equations, graphs and samples, are skipped with a stderr diagnostic. Panel structures, saved sample settings, equation restoration, and alpha series are not implemented. Experimental numeric-only WF2 writing is described below. Input is limited to 128 MiB of decoded JSON, 1 million observations and 10 million observation-object cells.

Try the generated example with `cargo run --locked --release -- run examples/workfiles.prg`. **WF2 is experimental:** tests use generated JSON/GZIP fixtures based on the published reader; no EViews-generated WF2 sample has yet been validated. Do not use the importer for production without comparing against exported source series.

A second real WF1 interoperability check used EviewsR's [EVIEWS_IMPORT.wf1](https://github.com/sagirumati/EviewsR/blob/master/inst/examples/EVIEWS_IMPORT.wf1) against [eviews_import.csv](https://github.com/sagirumati/EviewsR/blob/master/inst/examples/eviews_import.csv): 200/200 numeric values matched exactly (X was renamed AB in the workfile), and a two-month sample selected February and March 1990 correctly.

**Experimental WF2 export:** `wfsave(type=wf2) results.wf2` writes a single plain JSON page; `wfsave(type=wf2,gzip) results.wf2` writes the same format gzip-compressed. Both export all observations and numeric series (including missing values), independently of the active sample. They preserve regular undated, annual, quarterly and monthly labels; panel or alpha data and irregular labels are rejected. Saved samples, groups, model results and other metadata are not serialized. Existing files are never overwritten. This is a round-trip format for the supported RustViews reader, not verified EViews-native output; opening the generated files in EViews has not been tested.

## Workfile objects and export

- `sample positive @all if x > 0` creates a named sample specification; `smpl positive` evaluates it using current series values. Creating a sample leaves the active sample unchanged.
- `group macro x y` defines a group of existing numeric series; `macro.stats` and `macro.cor` use the current sample and common complete observations.
- `copy x x_copy` copies the entire numeric series, not only the active sample. New object names cannot overwrite existing objects.
- `wfsave(type=csv) results.csv` exports the full workfile (not just the current sample) with a first observation-label column and NA for missing values. It does not overwrite an existing file. CSV cannot preserve group definitions, named samples, fitted models or panel metadata. Reopening an undated/annual CSV may expose the numeric label column as a numeric series.

These commands are a subset of EViews-style semantics; unsupported objects and options remain explicit errors. The R translator does not implement these new workfile operations.


### WF1 projects with fitted models

`wfopen(dataonly) project.wf1` is a data-extraction operation: the original file is untouched and skipped objects are reported, not restored. Validated against [EviewsR EXEC_COMMANDS.wf1](https://github.com/sagirumati/EviewsR/blob/master/inst/examples/EXEC_COMMANDS.wf1), a real 276-observation monthly file containing an equation, table and two graphs. The X, Y and saved RESID series load; re-estimated OLS residuals match the saved residuals to floating-point precision. The four non-series objects on the first page are explicitly skipped. A separate later page exists; it is not restored by default.

### Additional independently checked WF1 datasets

The directory reader recognizes the NUL-terminated MicroTSP signature and object names; some genuine files contain nonzero metadata in the unused bytes after these terminators. Numeric storage mode, object identity, payload size and pointer bounds remain validated. Tested using these public workfiles (not redistributed):

| Local fixture name | Source | Result |
|---|---|---|
| `rba-nairu.wf1` | [RBA replication project workfile](https://github.com/RBA-ER-Replication/NAIRU_under_anchored_expectations_2025/blob/main/ReplicationCode/NAIRU_model_Output.wf1) | 244 quarterly observations, 1,464 source cells exactly matched including 10 NA values, against [input CSV](https://github.com/RBA-ER-Replication/NAIRU_under_anchored_expectations_2025/blob/main/Data/NAIRU_data.csv) (save as `rba-nairu-reference.csv`); input has 254 rows, only overlapping periods compared. |
| `green-innovation.wf1` | [Fractional-frequency Fourier replication project](https://github.com/nonlinear-lab/Fractional-Frequency-Fourier-Part1-EViews/tree/EViews-codes), workfile `green_innovation(1).wf1` | 26 annual observations, five source series (130 cells) matched [input XLSX](https://github.com/nonlinear-lab/Fractional-Frequency-Fourier-Part1-EViews/blob/EViews-codes/0.%20data%20green%20innovation%20and%20uncertainty.xlsx) (save as `green-innovation-reference.xlsx`) to floating-point precision. |
| `coffee.wf1`, `drkdr.wf1` | [Voteview assignment ninth](https://new.legacy.voteview.com/POLS6482_9_2001.htm) | 53 and 336 observations respectively imported; expected labels and series checked, no external numerical reference compared. |

Re-run the tests after downloading the files into a single folder with the indicated names: `python tests/reference/check_wf1_public_examples.py target/release/rustviews /path/to/fixtures`. On Windows use the `.exe` binary. Requires only the Python standard library. These are still traditional WF1 files rather than compressed V01 or WF2, and do not establish compatibility with those variants.

### Yale Fair macroeconomic model archive

The legacy data record pointer is read as a 32-bit offset, independently of the
following four bytes, which may contain a separate pointer. This fixes import
of the PIM series in Yale's October 2026 model. Payload bounds, row counts,
storage modes and overlap checks remain in place. The [current model](https://fairmodel.econ.yale.edu/eviews/eviews.htm)
and [historical archive](https://fairmodel.econ.yale.edu/eviews/pastevs.htm)
provide six tested traditional WF1 samples:

| Archive filename | Extracted local fixture | Observations | Numeric series |
|---|---|---:|---:|
| FMEV961.ZIP | fair-fmev961.wf1 | 204 | 418 |
| FMEV041.ZIP | fair-fmev041.wf1 | 224 | 580 |
| FMEV081.ZIP | fair-fmev081.wf1 | 236 | 583 |
| FMEV121.ZIP | fair-fmev121.wf1 | 284 | 640 |
| FMEV161.ZIP | fair-fmev161.wf1 | 284 | 640 |
| usev262.zip | fair-us-2026.wf1 | 312 | 293 |

Run `python tests/reference/check_wf1_fair_model.py target/release/rustviews /path/to/fixtures`
after extracting each WF1 and renaming it as above. This checks exact file
hashes, dimensions, quarterly date labels and PIM regression spot values.
The 2026 workfile extends to 2029q4 and includes forecasts, not only historical
observations. Non-series objects are skipped with explicit diagnostics;
these checks do not establish model/equation reproduction or independent
numerical parity. No source dataset is redistributed.

### Selecting a page in legacy WF1 workfiles

Use `wfopen(page=2) file.wf1` to import the second page as a new workspace
or `wfopen(dataonly,page=2) file.wf1` to skip unsupported objects. Page
numbers are one-based and refer to the physical page order in the file.
This is a RustViews extension, not a claim about EViews' exact command syntax.
A strict `wfopen` rejects a multi-page file without explicit page selection;
for backward compatibility `wfopen(dataonly)` extracts the first page and
reports the page count. Page chains and all selected record offsets are
bounds-checked, including cross-page pointers.

Use `wfopen(dataonly,undated,page=3) file.wf1` for raw row extraction without
generating date labels. Conventional CROSSID/DATEID panels are detected and
receive row-number labels in data-only mode. Other panel structures may not
be detected; use undated extraction and recreate the panel explicitly.
Saved samples, page names, and arbitrary panel metadata are not restored. Alpha columns are skipped by default; see opt-in import below. Explicit numeric panel reconstruction is described below.

Tested against the four EViews [workfile tutorial](https://www.eviews.com/Learning/workfiles.html)
files from the Workfiles.zip archive. The files have 1, 3, 4 and 7 pages,
respectively; every page's numeric series can be extracted. Run
`python tests/reference/check_wf1_tutorial_pages.py target/release/rustviews /path/to/extracted/archive`
to reproduce the page dimension, date/row-label, and selection checks.
No external numeric reference is used in these checks, and the source files
are not redistributed.


### Restore conventional numeric panels from WF1

Use `wfopen(dataonly,panel,page=3) file.wf1` for pages with numeric
CROSSID and DATEID series and an annual, quarterly, or monthly frequency.
DATEID is interpreted as an [EViews date number](https://help.eviews.com/content/dataapp-Dates.html),
a zero-based Gregorian calendar day starting at 0001-01-01. RustViews
keeps the original DATEID, adds `rv_period` as a consecutive calendar
period index, and structures the panel automatically. Existing
`rv_period` objects, misaligned or missing dates, duplicate unit-period
keys, and unsupported frequencies are explicit errors. Lags and differences
preserve gaps and cannot cross units. Observation labels remain raw row
numbers, not misleading consecutive dates.

The official Results_a.wf1 tutorial panel (page 3, 100 cross-sections,
252 quarters per cross-section) has been checked with all 25,200 IDs and
calendar periods and 75,600 lag/lead/difference values against Python's
Gregorian calendar. Run the tutorial-page reference script above to
reproduce. This option reconstructs numeric panel keys only; it does not
restore arbitrary alpha IDs automatically, saved samples, or fitted equations.


### Fixed-width alpha series and explicit text-ID panels

Use `wfopen(dataonly,alpha,undated) file.wf1` to retain traditional
fixed-width alpha records (object type 15, storage mode 66), in addition to
numeric series. The opt-in option preserves UTF-8/ASCII text in CSV output,
including commas and quotes. Imported alpha series are read-only; string
expressions and other encodings are not implemented. Empty alpha values
are preserved as empty strings. Unsupported layouts and invalid padding
are rejected rather than guessed.

To structure a panel with a text identifier, use
`pagestruct @date(time) country` if time is already an integer period
index. If time contains EViews calendar-day numbers, specify the frequency
explicitly, e.g. `pagestruct @date(year,a) country` (annual; also q or m).
RustViews retains the original columns and generates `rv_unit` (numeric
codes in first-appearance order) and, for date conversion, `rv_period`.
Collisions, empty IDs and duplicate unit-period pairs are errors. The
existing panel estimator and lag engine use these generated indices.

Validated with the official Data_c.wf1 country panel (36 rows) and
Results_b.wf1 US states (50 rows), matching all 344 selected source cells
against Panel.xls and Cross_Section.xls, including converted YEAR dates.
Country-panel lags and fixed-effects coefficient and standard error also
match independent calculations. With Python xlrd installed, run
`python tests/reference/check_wf1_alpha_panel.py target/release/rustviews /path/to/extracted/archive`.
This does not restore arbitrary saved alpha object metadata, panel
configuration, or fitted equations.
