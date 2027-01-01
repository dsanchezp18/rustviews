' Synthetic independent-observation IV and dynamic panel examples.
wfopen gmm.csv
gmm(steps=1) y c x1 x2 @ z1 z2 z3
equation eq.gmm y c x1 x2 @ z1 z2 z3
ivtest 1.4,-0.7 y c x1 x2 @ z1 z2 z3
ivrank y c x1 x2 @ z1 z2 z3
wfopen dynamic_panel.csv
dpd y x @ id time lags=2:4 steps=1
dpd y x @ id time lags=2:4 steps=2
