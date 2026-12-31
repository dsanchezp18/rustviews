' growth rates and a lag from a CSV file
wfopen data.csv
for %x gdp cpi
  series g_{%x} = 100 * dlog({%x})
next
series real = gdp / cpi(-1)
equation growth.ls g_gdp c g_cpi
