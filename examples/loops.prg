' regress the log of each series on its first lags
%vars = "gdp cpi"
!lags = 2
for %x {%vars}
  for !p = 1 to !lags
    equation eq_{%x}{!p}.ls log({%x}) c log({%x}(-!p))
  next
next
