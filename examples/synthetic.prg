' deterministic synthetic data, without external files
wfcreate u 10
series t = @trend
series y = 2 + 3*t + t^2/10
series dy = d(y)
equation trend_model.ls y c t
