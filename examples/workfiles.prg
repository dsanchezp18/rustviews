' Generated WF2 JSON fixture; not an EViews-exported file.
wfopen(page=macro) workfile.wf2
group macro gdp investment
sample estimation @all if investment>20
smpl estimation
macro.stats
macro.cor
equation eq.ls gdp c investment
smpl @all
copy gdp original_gdp
