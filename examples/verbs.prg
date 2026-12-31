include ../macros/tidy
wfopen data.csv
call tidy_mutate("g_gdp", "100 * dlog(gdp)")
call tidy_mutate("g_cpi", "100 * dlog(cpi)")
call tidy_lm("growth", "g_gdp", "g_cpi")
