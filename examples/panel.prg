' Numeric unit and period identifiers; synthetic data.
wfopen panel.csv
panel pooled(cluster) y c x z @ id time
panel fe(cluster) y x z @ id
panel fe(bothcluster) y x z @ id time
panel re y c x z @ id time
pagestruct @date(time) id
series lag_x = x(-1)
equation twfe.ls(cx=f,per=f,cov=cxcluster) y c x z
