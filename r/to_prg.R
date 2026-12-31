# ============================================================
# Translate tidyverse R code into an EViews program
# Author: Daniel Sanchez
# Purpose: Read an R script that loads a CSV, creates columns with mutate(),
#          restricts rows with filter() and estimates with lm(), and write the
#          equivalent .prg commands. Anything else is an error.
# Inputs:  Path to an R script
# Outputs: Program lines on standard output
# Usage:   Rscript r/to_prg.R script.R
# ============================================================

# 0. Setup ----

binary <- c(
  "+" = "+", "-" = "-", "*" = "*", "/" = "/", "^" = "^",
  "<" = "<", ">" = ">", "<=" = "<=", ">=" = ">=",
  "==" = "=", "!=" = "<>", "&" = "and", "|" = "or", "&&" = "and", "||" = "or"
)

fail <- function(expression) {
  stop("cannot translate: ", paste(deparse(expression), collapse = " "), call. = FALSE)
}

# one R expression to one EViews series expression
to_eviews <- function(e) {
  if (is.numeric(e)) return(format(e, digits = 15))
  if (is.symbol(e)) return(tolower(as.character(e)))
  if (!is.call(e)) fail(e)

  name <- sub("^dplyr::", "", paste(deparse(e[[1]]), collapse = ""))
  args <- as.list(e)[-1]
  if (name == "(") return(paste0("(", to_eviews(args[[1]]), ")"))
  if (name == "I") return(to_eviews(args[[1]]))
  if (name == "!") return(paste0("not (", to_eviews(args[[1]]), ")"))
  if (name == "-" && length(args) == 1) return(paste0("-", to_eviews(args[[1]])))
  # x - lag(x) is d(x), and the same difference of logs is dlog(x)
  if (name == "-" && length(args) == 2) {
    bare <- function(x) if (is.call(x) && identical(x[[1]], as.name("("))) x[[2]] else x
    now <- bare(args[[1]])
    before <- bare(args[[2]])
    lagged <- is.call(before) && length(before) == 2 &&
      grepl("^(dplyr::)?lag$", paste(deparse(before[[1]]), collapse = ""))
    if (lagged && identical(bare(before[[2]]), now)) {
      is_log <- is.call(now) && identical(now[[1]], as.name("log")) && length(now) == 2
      inside <- if (is_log) now[[2]] else now
      return(paste0(if (is_log) "dlog(" else "d(", to_eviews(inside), ")"))
    }
  }
  if (name %in% names(binary) && length(args) == 2) {
    return(paste(to_eviews(args[[1]]), binary[[name]], to_eviews(args[[2]])))
  }
  if (name %in% c("log", "exp", "abs", "sqrt", "floor", "ceiling") && length(args) == 1) {
    function_name <- if (name == "ceiling") "@ceil" else if (name %in% c("log", "exp", "abs")) name else paste0("@", name)
    return(paste0(function_name, "(", to_eviews(args[[1]]), ")"))
  }
  # lags and leads exist only for a single series
  if (name %in% c("lag", "lead") && is.symbol(args[[1]]) && length(args) <= 2) {
    periods <- if (length(args) == 2) args[[2]] else 1
    sign <- if (name == "lag") "-" else ""
    return(paste0(to_eviews(args[[1]]), "(", sign, periods, ")"))
  }
  fail(e)
}

# 1. Read the script ----

path <- commandArgs(trailingOnly = TRUE)[1]
code <- parse(path, keep.source = FALSE)

# 2. Translate each statement ----

program <- character()
filtered <- FALSE

# `x |> f(y)` is already f(x, y) once parsed, so verbs are unwrapped inside out
steps <- function(e) {
  if (is.symbol(e)) return(list())
  name <- paste(deparse(e[[1]]), collapse = "")
  if (name %in% c("mutate", "filter", "rename_with")) {
    return(c(steps(e[[2]]), list(e)))
  }
  if (name %in% c("read_csv", "read.csv", "readr::read_csv")) return(list(e))
  fail(e)
}

for (statement in code) {
  assignment <- is.call(statement) && identical(statement[[1]], as.name("<-"))
  value <- if (assignment) statement[[3]] else statement
  called <- if (is.call(value)) paste(deparse(value[[1]]), collapse = "") else ""

  # printing and loading packages have no equivalent to write
  if (called %in% c("library", "summary", "print")) next

  if (called == "lm") {
    model <- match.call(lm, value)
    if (!is.null(model$weights) || !is.null(model$subset)) fail(value)
    formula <- model$formula
    right <- formula[[3]]
    terms <- list()
    while (is.call(right) && identical(right[[1]], as.name("+")) && length(right) == 3) {
      terms <- c(list(right[[3]]), terms)
      right <- right[[2]]
    }
    terms <- c(list(right), terms)
    constant <- !any(vapply(terms, identical, logical(1), 0))
    terms <- Filter(function(t) !identical(t, 0) && !identical(t, 1), terms)
    # spaces separate regressors in EViews, so each one is written without them
    words <- vapply(c(list(formula[[2]]), terms), function(t) gsub(" ", "", to_eviews(t)), "")
    label <- if (assignment) as.character(statement[[2]]) else "eq"
    program <- c(program, paste(c(
      paste0("equation ", label, ".ls"), words[1], if (constant) "c", words[-1]
    ), collapse = " "))
    next
  }

  for (step in steps(value)) {
    verb <- paste(deparse(step[[1]]), collapse = "")
    if (verb %in% c("read_csv", "read.csv", "readr::read_csv")) {
      program <- c(program, paste("wfopen", step[[2]]))
      filtered <- FALSE
    } else if (verb == "mutate") {
      columns <- as.list(step)[-(1:2)]
      for (i in seq_along(columns)) {
        series <- to_eviews(columns[[i]])
        # filter() drops rows and smpl keeps them, so later lags would differ
        if (filtered && grepl("\\(-?[0-9]+\\)", series)) fail(step)
        program <- c(program, paste("series", tolower(names(columns)[i]), "=", series))
      }
    } else if (verb == "filter") {
      conditions <- vapply(as.list(step)[-(1:2)], to_eviews, "")
      if (filtered) fail(step)
      program <- c(program, paste("smpl @all if", paste(conditions, collapse = " and ")))
      filtered <- TRUE
    } else if (!identical(step[[3]], as.name("tolower"))) {
      fail(step)
    }
  }
}

# 3. Write the program ----

writeLines(program)
