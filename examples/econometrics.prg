' Reproducible synthetic data, no proprietary software needed.
wfopen econometrics.csv
stats y x macro activity
equation ols.ls(cov=white) y c x
equation iv.tsls y c x @ z1 z2
equation robustiv.tsls(cov=white) y c x @ z1 z2
ivtest 1.5 y c x @ z1 z2
macro.uroot(adf,exog=const,lagmethod=sic,maxlag=4)
macro.uroot(kpss,exog=const,band=auto)
arima macro 1 0 0 method=ml forecast=6
arima macro 0 0 0 seasonal=0,1,0,4 forecast=6
arima macro 0 0 0 seasonal=0,1,0,4 method=ml forecast=6
var v.ls 1 2 macro activity
v.forecast 6
v.irf 4
v.fevd 6
v.granger
v.irfboot 4 100 42
