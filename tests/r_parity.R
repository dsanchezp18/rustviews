# End-to-end parity for the supported numeric subset (no EViews installation).
# Run after cargo build --locked: Rscript tests/r_parity.R target/debug/rustviews
main <- function() {
  binary <- normalizePath(commandArgs(trailingOnly = TRUE)[1], mustWork = TRUE)
  original <- getwd()
  directory <- tempfile("rustviews-r-")
  dir.create(directory)
  on.exit({ setwd(original); unlink(directory, recursive = TRUE) })
  setwd(directory)

  invoke <- function(mode, program, output) {
    status <- system2(binary, c(mode, program), stdout = output)
    stopifnot(identical(status, 0L))
  }
  translate <- function(program) {
    invoke("tidy", program, "translated.R")
    env <- new.env(parent = globalenv())
    sys.source("translated.R", envir = env)
    env
  }

  # Numeric mask, existing imported column, new column, chained power and
  # sample reset. The native engine must keep original values outside smpl.
  write.csv(data.frame(x = c(0, 2, 3, 0, NA, 5, 6),
                       y = c(10, 20, 30, 40, 50, 60, 70)),
            "data.csv", row.names = FALSE, na = "NA")
  writeLines(c("wfopen data.csv", "smpl @all if x", "series y = y + 1",
               "series new = x^2^3", "smpl @all"), "sample.prg")
  invoke("run", "sample.prg", "native.csv")
  native <- read.csv("native.csv", na.strings = "NA")
  translated <- translate("sample.prg")$data
  stopifnot(identical(names(native), names(translated)),
            isTRUE(all.equal(as.data.frame(translated), native,
                             tolerance = 1e-10, check.attributes = FALSE)))

  # Independent OLS fit from base R, including a row with missing x.
  write.csv(data.frame(x = c(1, 2, 4, 5, 7, 8, 12, NA),
                       z = c(2, -1, 3, 0, 4, 8, 5, 1),
                       y = c(4, 3, 9, 7, 15, 12, 20, 2)),
            "data.csv", row.names = FALSE, na = "NA")
  writeLines(c("wfopen data.csv", "equation fit.ls y c x z"), "model.prg")
  invoke("run", "model.prg", "native.txt")
  lines <- readLines("native.txt")
  stopifnot(identical(lines[2], "observations: 7"))
  coefficients <- read.csv(text = paste(lines[3:6], collapse = "\n"))
  model <- translate("model.prg")$fit
  fit <- summary(model)
  stopifnot(nobs(model) == 7,
            isTRUE(all.equal(coefficients$coefficient, unname(fit$coefficients[,1]), tolerance = 1e-10)),
            isTRUE(all.equal(coefficients$std_error, unname(fit$coefficients[,2]), tolerance = 1e-10)),
            isTRUE(all.equal(as.numeric(strsplit(lines[7], ",")[[1]][2]), fit$r.squared, tolerance = 1e-10)))
  message("Native RustViews and R parity checks passed")
}
main()
