# RustViews: functional parity roadmap

**The open-source alternative to EViews, built in Rust.**

Status snapshot: 2027-01-01. This is a development plan, not a claim of full EViews compatibility. The official product remains free of charge. Prioritize independently implemented behavior and correctness, not reproduction of proprietary source, assets or interface design.

## What is already present

- CLI and an original local browser interface; static expansion of replacement variables, loops, conditions, includes and subroutines; subset of series arithmetic, sample restrictions and tidyverse translation.
- Numeric CSV, traditional WF1 (including selected numeric and text-ID panel layouts), experimental WF2 JSON/gzip reading and numeric writing. WF2 writer is self-round-trip tested; native EViews read-back is unverified. No general WF1 writer or modern compressed WF1 support.
- Partial classical/robust OLS, IV/TSLS, GMM, dynamic panel, fixed/random effects, ARIMA, ADF/KPSS, and VAR forecasts/IRF/FEVD.
- Named OLS persistence and static forecast/residual methods are proposed in #31; not yet merged or verified when this plan was written.
- The current two-stage architecture expands the entire script before executing data operations. This prevents general control flow depending on data or fitted results. Fixing it is more important than adding an isolated estimator.

## Prioritized PR queue

| Phase | Deliverables (one reviewable PR each where possible) | Exit criteria |
|---|---|---|
| P0: compatibility baseline | Machine-readable command and object inventory; script scanner with source location and unsupported status; corpus runner and error categorization | Per-script and per-command results are reproducible; report parse/run/numeric pass separately |
| P0: equation/runtime | Named OLS residual and static forecast outputs (#31); coefficient/statistic accessors, scalars, vectors/matrices; structured source IR and runtime variables, while/for/if/subroutines; dynamic equation forecasts | A program can fit, inspect results, branch and use forecast outputs without external orchestration |
| P1: workfiles/data | Validate genuine permitted WF2 files; page registry, pagecreate/pageselect, labels/frequencies, samples/groups, alpha/date series and panel metadata; atomic export; Excel, Stata, merge/reshape and frequency changes; legacy WF1 modes where documented | Compare all cells, IDs, dates, missing masks and metadata against independent inputs; reject unsupported objects or explicitly report data-only loss |
| P1: diagnostics | Coefficient covariance/SE/p/CI, adjusted R², SSR, AIC/BIC/DW; Wald, BP/White, BG, RESET, JB, stability and residual diagnostics | Established reference test statistics, degrees of freedom and tails match within published tolerances |
| P2: time series | EG and Johansen cointegration, VECM, ARDL/ECM/bounds, ARIMAX and exact/seasonal likelihood, forecast intervals, ARCH/GARCH | Compare coefficients, likelihood conventions, deterministic terms, roots and forecast horizons against independent examples |
| P2: additional econometrics | Logit/probit and count GLM, limited dependent variable methods, panel IV, robust weak-IV tests, system GMM, SUR/2SLS/3SLS | Explicit identification and covariance conventions; valid inference on calibrated fixtures |
| P2: model simulation | Model objects/identities, deterministic recursive and simultaneous linear solves, scenario overrides and stochastic forecast/simulation | Solve known analytical systems, detect singular/nonconvergent cases, reproduce seeded scenarios |
| P3: research workbench | Original data explorer, editor/console, equation output, charts/tables/spool, project persistence, report export and platform packaging | End-to-end research examples and user testing on Linux/macOS/Windows |

Work in priority order but maintain separate PRs when changes are independent. Avoid advertising the next phase as delivered until acceptance checks pass.

## Validation gates

1. **Regression safety:** all existing tests and smoke examples pass on Linux, macOS and Windows. Unsupported commands are explicit failure, never silent omission.
2. **Coverage inventory:** label each command/option/format as implemented and independently verified, implemented but unverified, partial, or unsupported. Publish denominators. Track corpus-level compatibility separately from command counts.
3. **Scientific benchmarks:** NIST certified statistical reference datasets; independent R/Python calculations with versions, method conventions, inputs, reference outputs and tolerance. Include near-singular, large/small-scale, missing, unbalanced-panel and irregular-calendar cases. Store permissively licensed or synthetic fixtures only.
4. **Workfile fidelity:** preserve exact missing masks, row ordering, labels, page/series metadata within supported schema. Round-trip generated inputs; compare independent source data. Genuine EViews-generated files may be supplied by users or obtained lawfully with permission; do not ship unlicensed datasets. State clearly if EViews read-back is not tested.
5. **Runtime parity:** corpus originally sampled 181 unique public PRG files; use a manifest of source URLs and licensing, not copies of unlicensed scripts. Track executed/full pass vs unsupported vs numeric mismatch. Corpus is not representative of every EViews workflow. Independently designed examples cover important code paths.
6. **Release gating:** publish a compatibility matrix and reproducible results; build and test official artifacts, verify licenses and corresponding source, and retain accessible bug reporting. Do not claim complete parity without evidence for a defined version and scope.

## Research sources

- [EViews command reference](https://www.eviews.com/help/content/commandcmd-Command_Reference.html)
- [Equation object reference](https://www.eviews.com/help/content/equationcmd-Equation.html) and [static forecasts](https://www.eviews.com/help/content/equationcmd-fit.html)
- [EViews 12 WF2 announcement](https://www.eviews.com/EViews12/ev12general_n.html) explains that WF2 uses JSON and can be handled by external applications.
- [Frequency conversion](https://help.eviews.com/content/Basedata-Frequency_Conversion.html)
- [Cointegration](https://help.eviews.com/content/coint-Cointegration_Testing.html) and [VEC models](https://help.eviews.com/content/vecm-Estimating_VEC_Models_in_EViews.html)
- [System estimation](https://eviews.com/help/content/system-System_Estimation_Methods.html)
- [Model objects](https://help.eviews.com/content/models-Models.html) and [solving models](https://help.eviews.com/content/models-Solving_the_Model.html)
- [NIST certified statistical reference data](https://www.itl.nist.gov/div898/strd/general/howto.html)

## Independence and release policy

Keep third-party license notices, public citations, provenance and tests separate from implementation. Do not use EViews executables, proprietary source or unlicensed assets as code dependencies. EViews is a registered trademark of its owner; use it descriptively for compatibility and avoid implying endorsement. Keep the GUI visually distinct. The official project commits to free releases; license obligations and permitted third-party redistribution remain governed by the actual license.
