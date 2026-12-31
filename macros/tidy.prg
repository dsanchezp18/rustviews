' Verbs in the style of dplyr, for EViews programs:  include tidy
' Arguments are text, because EViews has no pipe operator.
' Tested only with rustviews, not with EViews.

subroutine tidy_mutate(string %name, string %value)
  series {%name} = {%value}
endsub

' keeps every row: it changes the sample, so lags still see earlier data
subroutine tidy_filter(string %condition)
  smpl @all if {%condition}
endsub

subroutine tidy_unfilter
  smpl @all
endsub

subroutine tidy_lm(string %name, string %dependent, string %regressors)
  equation {%name}.ls {%dependent} c {%regressors}
endsub
