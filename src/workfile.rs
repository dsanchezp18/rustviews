//! The data side of a program: CSV files, series and equations.

use std::{collections::HashSet, fs, path::Path};

use crate::{
    arithmetic::{self, Series},
    periods, regression, strings,
};

// Retain fitted OLS objects, independently of subsequent changes to data or
// sample. Residuals are a snapshot; static forecasts use the current regressors.
struct OlsEquation {
    regressors: Vec<String>,
    coefficients: Vec<f64>,
    residuals: Vec<f64>,
}

#[derive(Default)]
struct Workfile {
    names: Vec<String>,
    series: Series,
    alpha: std::collections::HashMap<String,Vec<String>>,
    length: usize,
    // observation labels that `smpl` refers to, and the current sample
    labels: Vec<String>,
    sample: Vec<bool>,
    report: String,
    var_models: std::collections::HashMap<String, crate::var_model::Model>,
    ols_equations: std::collections::HashMap<String, OlsEquation>,
    panel: Option<(String,String,arithmetic::PanelIndex)>,
    named_samples: std::collections::HashMap<String,String>,
    groups: std::collections::HashMap<String,Vec<String>>,
}

/// Execute expanded commands and return the equation results, then every series
/// as CSV.
pub fn execute(commands: &[String], folder: &str) -> Result<String, String> {
    let mut workfile = Workfile::default();
    for command in commands {
        workfile
            .command(command, folder)
            .map_err(|error| format!("{error} in command: {command}"))?;
    }
    let csv = workfile.to_csv();
    Ok(workfile.report + &csv)
}

impl Workfile {
    fn command(&mut self, command: &str, folder: &str) -> Result<(), String> {
        let (keyword, rest) = command.split_once(char::is_whitespace).unwrap_or((command, ""));
        let rest = rest.trim();
        let lower = keyword.to_ascii_lowercase();

        if lower=="tsls"||lower.starts_with("tsls(") {return self.two_stage_least_squares("untitled",rest,iv_covariance(&lower)?,None,None);}
        if let Some((name,method))=lower.split_once('.') {if method=="tsls"||method.starts_with("tsls("){return self.two_stage_least_squares(name,rest,iv_covariance(method)?,None,None);}}
        // Options have no embedded whitespace in this subset.
        if lower.starts_with("ls(") {
            return self.dispatch_ls("",rest,&lower);
        }
        if let Some((name, method)) = lower.split_once('.') {
            if method.starts_with("ls(") {
                return self.dispatch_ls(name,rest,method);
            }
        }
        if let Some((name,"irfboot"))=lower.split_once('.'){
            let args:Vec<&str>=rest.split_whitespace().collect();let [horizon,reps,seed]=args.as_slice() else{return Err("expected VAR.irfboot horizon repetitions seed".into());};
            let horizon=horizon.parse::<usize>().map_err(|_|"invalid bootstrap horizon")?;let reps=reps.parse::<usize>().map_err(|_|"invalid bootstrap replications")?;let seed=seed.parse::<u64>().map_err(|_|"invalid bootstrap seed")?;
            let model=self.var_models.get(name).ok_or_else(||format!("unknown VAR model: {name}"))?;
            self.report.push_str(&model.irf_bootstrap(name,horizon,reps,seed)?);return Ok(());
        }
        if let Some((name, method @ ("forecast" | "irf" | "fevd" | "granger"))) = lower.split_once('.') {
            let horizon=if method=="granger"{if !rest.is_empty(){return Err("VAR Granger takes no arguments".into());}0}else{rest.parse::<usize>().ok().filter(|n|(1..=100).contains(n)).ok_or("forecast/IRF/FEVD horizon must be an integer from 1 to 100")?};
            let model = self.var_models.get(name).ok_or_else(||format!("unknown VAR model: {name}"))?;
            let report = match method{"forecast"=>model.forecast(name,horizon)?,"irf"=>model.irf(name,horizon)?,"fevd"=>model.fevd(name,horizon)?,_=>model.granger(name)?};
            self.report.push_str(&report);
            return Ok(());
        }
        if let Some((name,method @ ("makeresids" | "fit" | "fit(f=na)")))=lower.split_once('.') {
            return self.ols_output(name,method,rest);
        }
        // `eq.ls y c x`, where eq names the equation
        if let Some((name, "ls")) = lower.split_once('.') {
            return self.least_squares(name, rest);
        }
        if let Some((name, method @ ("stats" | "cor"))) = lower.split_once('.') {
            if !rest.is_empty() { return Err("stats/cor takes no arguments".into()); }
            let terms=self.groups.get(name).map(|v|v.join(" ")).unwrap_or_else(||name.to_string());
            return self.describe(&terms, method=="cor");
        }
        if let Some((name, method)) = lower.split_once('.') {
            if method.starts_with("uroot(") {
                if !rest.is_empty() { return Err("series.uroot takes no trailing arguments".into()); }
                return self.unit_root(name, method);
            }
        }
        if lower.starts_with("uroot(") { return self.unit_root(rest, &lower); }
        match lower.as_str() {
            "ivrank"=>self.two_stage_least_squares("untitled",rest,regression::Covariance::Ordinary,Some(Vec::new()),None),
            "ivtest"=>{let (null,terms)=rest.split_once(char::is_whitespace).ok_or("expected ivtest BETA y exogenous endogenous @ instruments")?;let null=null.split(',').map(|v|v.parse::<f64>().map_err(|_|"invalid IV null coefficient")).collect::<Result<Vec<_>,_>>()?;self.two_stage_least_squares("untitled",terms,regression::Covariance::Ordinary,Some(null),None)},
            "gmm"=>self.two_stage_least_squares("untitled",rest,regression::Covariance::Ordinary,None,Some(2)),
            "gmm(steps=1)"=>self.two_stage_least_squares("untitled",rest,regression::Covariance::Ordinary,None,Some(1)),
            "gmm(steps=2)"=>self.two_stage_least_squares("untitled",rest,regression::Covariance::Ordinary,None,Some(2)),
            "dpd"=>self.dynamic_panel(rest),
            "ls" => self.least_squares("", rest),
            "equation" => match rest.split_once(char::is_whitespace) {
                Some((declared, terms)) => {
                    let (name, method) = declared.split_once('.').unwrap_or((declared, ""));
                    if method.eq_ignore_ascii_case("tsls") || method.to_ascii_lowercase().starts_with("tsls(") { self.two_stage_least_squares(name, terms, iv_covariance(&method.to_ascii_lowercase())?,None,None) }
                    else if matches!(method.to_ascii_lowercase().as_str(),"gmm"|"gmm(steps=1)"|"gmm(steps=2)"){self.two_stage_least_squares(name,terms,regression::Covariance::Ordinary,None,Some(if method.eq_ignore_ascii_case("gmm(steps=1)"){1}else{2}))}
                    else { self.dispatch_ls(name,terms,&method.to_ascii_lowercase()) }
                }
                // a declaration without an estimate has nothing to do yet
                None if !rest.contains('.') => Ok(()),
                None => Err("equation needs a dependent variable".into()),
            },
            "pagestruct"=>self.structure_panel(rest),
            "wfcreate" => {
                let words:Vec<&str>=rest.split_whitespace().collect();
                let labels=match words.as_slice(){
                    [frequency,count] if frequency.eq_ignore_ascii_case("u")=>{
                        let n:usize=count.parse().ok().filter(|n|(1..=1_000_000).contains(n)).ok_or("workfile size must be an integer from 1 to 1000000")?;
                        (1..=n).map(|n|n.to_string()).collect()
                    }
                    [frequency,first,last]=>periods::range(frequency,first,last)?,
                    _=>return Err("expected wfcreate u N or wfcreate a|q|m FIRST LAST".into()),
                };
                let length=labels.len();
                *self = Workfile {
                    length,
                    labels,
                    sample: vec![true; length],
                    report: std::mem::take(&mut self.report),
                    ..Workfile::default()
                };
                Ok(())
            }
            kw if matches!(kw, "wfopen" | "import") || kw.starts_with("wfopen(") => {
                let mut page=None;
                let mut data_only=false;
                let mut undated=false;
                let mut restore_panel=false;
                let mut keep_alpha=false;
                if let Some(options)=kw.strip_prefix("wfopen(") {
                    let options=options.strip_suffix(')').ok_or("invalid wfopen options")?;
                    for option in options.split(',') {
                        if option=="dataonly"&&!data_only {data_only=true;}
                        else if option=="undated"&&!undated {undated=true;}
                        else if option=="panel"&&!restore_panel {restore_panel=true;}
                        else if option=="alpha"&&!keep_alpha {keep_alpha=true;}
                        else if let Some(value)=option.strip_prefix("page=") {
                            if page.is_some()||value.is_empty(){return Err("invalid workfile page selection".into());}
                            page=Some(value);
                        } else {return Err("invalid or duplicate wfopen option".into());}
                    }
                }
                let file = rest.trim_matches('"');
                let path = Path::new(folder).join(file.replace('\\', "/"));
                let lower=file.to_ascii_lowercase();
                if keep_alpha&&(!data_only||!lower.ends_with(".wf1")){return Err("alpha requires WF1 dataonly import".into());}
                if restore_panel&&(!data_only||undated||!lower.ends_with(".wf1")){return Err("panel requires WF1 dataonly import without undated".into());}
                if undated && !(data_only&&lower.ends_with(".wf1")){return Err("undated requires WF1 dataonly import".into());}
                if data_only&&!lower.ends_with(".wf1"){return Err("dataonly currently requires WF1".into());}
                if page.is_some()&&!lower.ends_with(".wf1")&&!lower.ends_with(".wf2"){return Err("page selection requires WF1 or WF2".into());}
                let imported=if lower.ends_with(".wf1"){
                    let index=page.map(|v|v.parse::<usize>().ok().filter(|n|*n>0).ok_or("WF1 page must be a positive integer")).transpose()?;
                    Some(crate::wf1::open(&path,data_only,index,undated,restore_panel,keep_alpha)?)
                } else if lower.ends_with(".wf2"){Some(crate::wf2::open(&path,page)?)}
                    else{None};
                if let Some(imported)=imported{
                    let length=imported.labels.len();
                    *self=Workfile{length,labels:imported.labels,sample:vec![true;length],panel:imported.panel,report:std::mem::take(&mut self.report),..Workfile::default()};
                    for (name,values) in imported.columns{self.set(&name,values);}
                    for (name,values) in imported.alpha{self.names.push(name.clone());self.alpha.insert(name,values);}
                    return Ok(());
                }
                if !lower.ends_with(".csv") {
                    return Err("supported imports are CSV, legacy numeric WF1 and experimental WF2".into());
                }
                let text = fs::read_to_string(path).map_err(|_| format!("cannot read {file}"))?;
                self.load(&text)
            }
            "series" | "genr" => {
                if self.length == 0 {
                    return Err("no data has been loaded".into());
                }
                let (name, mut values) = match rest.split_once('=') {
                    Some((name, expression)) => (
                        name.trim(),
                        arithmetic::evaluate_series(expression, &self.series, self.length,self.panel.as_ref().map(|p|&p.2))?,
                    ),
                    None => (rest, vec![f64::NAN; self.length]),
                };
                if name.is_empty() || !name.chars().all(|c| c.is_alphanumeric() || c == '_') {
                    return Err("unsupported series name".into());
                }
                if self.alpha.contains_key(&name.to_ascii_lowercase()){return Err("imported alpha series are read-only".into());}
                if self.groups.contains_key(&name.to_ascii_lowercase())||self.named_samples.contains_key(&name.to_ascii_lowercase())||self.ols_equations.contains_key(&name.to_ascii_lowercase()){return Err("series name conflicts with a workfile object".into());}
                if self.panel.as_ref().is_some_and(|(id,time,_)|name.eq_ignore_ascii_case(id)||name.eq_ignore_ascii_case(time)){return Err("cannot modify structured panel identifiers; reload the workfile first".into());}
                // outside the sample a series keeps what it had
                let previous = self.series.get(&name.to_ascii_lowercase());
                for (t, value) in values.iter_mut().enumerate() {
                    if !self.sample[t] {
                        *value = previous.map_or(f64::NAN, |old| old[t]);
                    }
                }
                self.set(name, values);
                Ok(())
            }
            "smpl" => {
                let specification=self.named_samples.get(&rest.to_ascii_lowercase()).cloned().unwrap_or_else(||rest.into());
                self.set_sample(&specification)
            },
            "sample" => {
                let (name,spec)=rest.split_once(char::is_whitespace).ok_or("expected sample NAME RANGE [if CONDITION]")?;
                let name=name.to_ascii_lowercase();
                self.check_object_name(&name)?;
                let previous=self.sample.clone();
                let result=self.set_sample(spec.trim());
                self.sample=previous;
                result?;
                if self.named_samples.len()>=256{return Err("named sample limit exceeded".into());}
                self.named_samples.insert(name,spec.trim().into());Ok(())
            },
            "group" => {
                let words:Vec<String>=rest.split_whitespace().map(str::to_ascii_lowercase).collect();
                let (name,members)=words.split_first().ok_or("expected group NAME SERIES...")?;
                self.check_object_name(name)?;
                if members.is_empty()||members.iter().any(|m|!self.series.contains_key(m))||members.iter().collect::<HashSet<_>>().len()!=members.len(){
                    return Err("group requires distinct existing numeric series".into());
                }
                if self.groups.len()>=256{return Err("group limit exceeded".into());}
                self.groups.insert(name.clone(),members.to_vec());Ok(())
            },
            "copy" => {
                let words:Vec<String>=rest.split_whitespace().map(str::to_ascii_lowercase).collect();
                let [source,target]=words.as_slice() else{return Err("expected copy SOURCE TARGET".into());};
                self.check_object_name(target)?;
                let values=self.series.get(source).ok_or("unknown numeric series to copy")?.clone();
                self.set(target,values);Ok(())
            },
            "wfsave(type=csv)" => self.save_csv(rest,folder),
            "wfsave(type=wf2)" => self.save_wf2(rest,folder,false),
            "wfsave(type=wf2,gzip)" => self.save_wf2(rest,folder,true),
            "var" => self.vector_autoregression(rest),
            "panel" => self.panel_regression(rest),
            "arima" => self.arima(rest),
            "stats" => self.describe(rest, false),
            "cor" => self.describe(rest, true),
            _ => Err("command not supported yet".into()),
        }
    }

    fn check_object_name(&self,name:&str)->Result<(),String>{
        if self.length==0{return Err("no data has been loaded".into());}
        if name.is_empty()||!name.as_bytes()[0].is_ascii_alphabetic()||!name.bytes().all(|c|c.is_ascii_alphanumeric()||c==b'_')||name=="c"{
            return Err("invalid workfile object name".into());
        }
        if self.alpha.contains_key(name)||self.series.contains_key(name)||self.groups.contains_key(name)||self.named_samples.contains_key(name)||self.var_models.contains_key(name)||self.ols_equations.contains_key(name){
            return Err(format!("workfile object already exists: {name}"));
        }
        Ok(())
    }

    // Export all observations and numeric series, with an explicit observation
    // label column. Never overwrite files, and only write a .csv destination.
    fn save_csv(&self,rest:&str,folder:&str)->Result<(),String>{
        use std::io::{BufWriter,Write};
        if self.length==0||self.names.is_empty(){return Err("no numeric data to save".into());}
        let file=rest.trim_matches('"');
        if !file.to_ascii_lowercase().ends_with(".csv"){return Err("wfsave(type=csv) requires a .csv path".into());}
        let path=Path::new(folder).join(file.replace('\\',"/"));
        let mut label_name="obs".to_string();
        while self.series.contains_key(&label_name)||self.alpha.contains_key(&label_name){label_name.push('_');}
        let out=fs::OpenOptions::new().write(true).create_new(true).open(path).map_err(|e|format!("cannot create CSV (existing files are not overwritten): {e}"))?;
        let mut out=BufWriter::new(out);
        let result=(||->std::io::Result<()>{
            writeln!(out,"{},{}",label_name,self.names.join(","))?;
            for t in 0..self.length{
                let escaped=self.labels[t].replace('"',"\"\"");
                write!(out,"\"{}\"",escaped)?;
                for name in &self.names{
                    write!(out,",{}",self.csv_value(name,t))?;
                }
                writeln!(out)?;
            }
            out.flush()
        })();
        result.map_err(|e|format!("CSV write failed: {e}"))
    }


    // Export only numeric data in the supported WF2 JSON subset. Reject
    // structures that cannot be written without losing observation identity.
    fn save_wf2(&self,rest:&str,folder:&str,gzip:bool)->Result<(),String>{
        if self.panel.is_some() || !self.alpha.is_empty(){
            return Err("WF2 export does not support panel structure or alpha series; use CSV".into());
        }
        let file=rest.trim_matches('"');
        if !file.to_ascii_lowercase().ends_with(".wf2"){
            return Err("WF2 export requires a .wf2 path".into());
        }
        let path=Path::new(folder).join(file.replace('\\',"/"));
        crate::wf2::save(&path,&self.labels,&self.names,&self.series,gzip)
    }

    fn structure_panel(&mut self,specification:&str)->Result<(),String>{
        let words:Vec<String>=specification.split_whitespace().map(str::to_ascii_lowercase).collect();
        let [date,id]=words.as_slice() else{return Err("supported panel structure: pagestruct @date(time[,a|q|m]) id".into());};
        let date=date.strip_prefix("@date(").and_then(|v|v.strip_suffix(')')).ok_or("supported panel structure: pagestruct @date(time[,a|q|m]) id")?;
        let (time,frequency)=match date.split_once(','){
            Some((time,code))=>(time,Some(match code{"a"=>1,"q"=>4,"m"=>12,_=>return Err("unsupported EViews date frequency in pagestruct".into())})),
            None=>(date,None),
        };
        let mut time_name=time.to_string();
        let raw_times=self.series.get(time).ok_or("unknown numeric panel time")?;
        let mut generated_times=None;
        if let Some(freq)=frequency{
            self.check_object_name("rv_period")?;
            generated_times=Some(raw_times.iter().map(|&d|crate::periods::eviews_period(d,freq)).collect::<Result<Vec<_>,_>>()?);
            time_name="rv_period".into();
        }
        let times=generated_times.as_ref().unwrap_or(raw_times);
        let mut id_name=id.clone();
        let mut generated_ids=None;
        if let Some(ids)=self.alpha.get(id){
            self.check_object_name("rv_unit")?;
            let mut codes=std::collections::HashMap::new();
            let mut numeric=Vec::with_capacity(ids.len());
            for value in ids{
                if value.trim().is_empty(){return Err("empty alpha panel ID".into());}
                let next=codes.len()+1;
                numeric.push(*codes.entry(value).or_insert(next) as f64);
            }
            generated_ids=Some(numeric);
            id_name="rv_unit".into();
        }
        let ids=generated_ids.as_ref().or_else(||self.series.get(id)).ok_or("unknown panel ID")?;
        let index=arithmetic::PanelIndex::new(ids,times)?;
        if let Some(ids)=generated_ids{self.set("rv_unit",ids);}
        if let Some(times)=generated_times{self.set("rv_period",times);}
        self.panel=Some((id_name,time_name,index));
        self.var_models.clear();self.ols_equations.clear();Ok(())
    }

    fn dispatch_ls(&mut self,name:&str,specification:&str,method:&str)->Result<(),String>{
        if let Some((id,time,_))=&self.panel{
            let (mut mode,mut two,mut cluster)=("pooled",false,"");
            if method!="ls"{
                let opts=method.strip_prefix("ls(").and_then(|s|s.strip_suffix(')')).ok_or("unsupported panel LS method")?;
                let mut has_cx=false;
                for opt in opts.split(','){match opt{
                    "cx=f" if !has_cx=>{mode="fe";has_cx=true;},
                    "cx=r" if !has_cx=>{mode="re";has_cx=true;},
                    "per=f" if !two=>two=true,
                    "cov=cxcluster"|"cov=perwhite" if cluster.is_empty()=>cluster="(cluster)",
                    "cov=percluster"|"cov=cxwhite" if cluster.is_empty()=>cluster="(periodcluster)",
                    "cov=bothcluster" if cluster.is_empty()=>cluster="(bothcluster)",
                    _=>return Err(format!("unsupported panel LS option: {opt}")),
                }}
            }
            if two&&mode!="fe"{return Err("per=f currently requires cx=f".into());}
            if mode=="fe"&&!two&&matches!(cluster,"(periodcluster)"|"(bothcluster)"){return Err("period or two-way clustering with unit-only fixed effects is not implemented via this alias".into());}
            let mut terms=specification.split_whitespace().map(String::from).collect::<Vec<_>>();
            if mode=="fe"{terms.retain(|term|!term.eq_ignore_ascii_case("c"));}
            let command=format!("{mode}{} {} @ {id}{}",cluster,terms.join(" "),if two||mode=="re"||mode=="pooled"{format!(" {time}")}else{String::new()});
            return self.panel_regression(&command);
        }
        self.least_squares_cov(name,specification,regression::Covariance::parse(method)?)
    }

    fn dynamic_panel(&mut self,specification:&str)->Result<(),String>{
        let words:Vec<String>=specification.split_whitespace().map(str::to_ascii_lowercase).collect();
        let at=words.iter().position(|v|v=="@").ok_or("expected dpd y [strictly-exogenous x...] @ id time [lags=2:4] [steps=1|2]")?;
        if at==0||words.len()<at+3{return Err("DPD requires y and numeric id/time series".into());}
        let (mut lo,mut hi,mut steps)=(2,4,2);let (mut lag_set,mut steps_set)=(false,false);
        for option in &words[at+3..]{
            if let Some(range)=option.strip_prefix("lags=").filter(|_|!lag_set){let (a,b)=range.split_once(':').ok_or("expected lags=MIN:MAX")?;lo=a.parse().map_err(|_|"invalid minimum lag")?;hi=b.parse().map_err(|_|"invalid maximum lag")?;lag_set=true;}
            else if let Some(value)=option.strip_prefix("steps=").filter(|_|!steps_set){steps=value.parse().map_err(|_|"invalid GMM step count")?;steps_set=true;}
            else{return Err(format!("unsupported DPD option: {option}"));}
        }
        let col=|name:&str|self.series.get(name).ok_or_else(||format!("unknown DPD series: {name}"));
        let y=col(&words[0])?;let controls:Vec<Vec<f64>>=words[1..at].iter().map(|v|col(v).cloned()).collect::<Result<_,_>>()?;
        let id=col(&words[at+1])?;let time=col(&words[at+2])?;
        self.report.push_str(&crate::dpd::estimate(y,&controls,&words[..at],id,time,&self.sample,lo,hi,steps)?);Ok(())
    }

    fn panel_regression(&mut self,specification:&str)->Result<(),String>{
        let words:Vec<String>=specification.split_whitespace().map(str::to_ascii_lowercase).collect();
        let at=words.iter().position(|v|v=="@").ok_or("expected panel fe|pooled|re[(cluster)] y x... @ id [time]")?;
        if at<3||!(1..=2).contains(&(words.len()-at-1)){return Err("expected panel estimator y x... @ id [time]".into());}
        let raw=&words[0];let (method,cluster)=if let Some(v)=raw.strip_suffix("(cluster)"){(v,crate::panel::Cluster::Unit)}else if let Some(v)=raw.strip_suffix("(periodcluster)"){(v,crate::panel::Cluster::Period)}else if let Some(v)=raw.strip_suffix("(bothcluster)"){(v,crate::panel::Cluster::Both)}else{(raw.as_str(),crate::panel::Cluster::None)};
        if !matches!(method,"fe"|"pooled"|"re"){return Err("panel estimator must be fe, pooled or re".into());}
        let terms=&words[2..at];let col=|term:&str|->Result<Vec<f64>,String>{
            if term=="c"{return Ok(vec![1.0;self.length]);}
            if !term.chars().all(|v|v.is_alphanumeric()||v=='_'){return Err("panel regressors must be named series (row-wise lag expressions are not panel-safe)".into());}
            self.series.get(term).cloned().ok_or_else(||format!("unknown panel series: {term}"))
        };
        let y=col(&words[1])?;let x:Vec<Vec<f64>>=terms.iter().map(|t|col(t)).collect::<Result<_,_>>()?;
        if words[at+1..].iter().any(|t|t=="c"){return Err("panel identifiers must be numeric series".into());}
        let id=col(&words[at+1])?;let time=words.get(at+2).map(|v|col(v)).transpose()?;
        let rows:Vec<usize>=(0..self.length).filter(|&i|self.sample[i]&&y[i].is_finite()&&id[i].is_finite()&&x.iter().all(|v|v[i].is_finite())&&time.as_ref().is_none_or(|v|v[i].is_finite())).collect();
        let select=|v:&Vec<f64>|rows.iter().map(|&i|v[i]).collect::<Vec<_>>();
        let x:Vec<Vec<f64>>=x.iter().map(select).collect();let time=time.as_ref().map(select);
        self.report.push_str(&crate::panel::estimate(method,cluster,terms,&select(&y),&x,&select(&id),time.as_deref())?);
        Ok(())
    }

    fn arima(&mut self, specification:&str)->Result<(),String>{
        if self.panel.is_some(){return Err("this estimator does not yet support structured panels".into());}
        if self.length==0{return Err("no data has been loaded".into());}
        let words:Vec<&str>=specification.split_whitespace().collect();
        let [name,p,d,q,options @ ..]=words.as_slice() else {return Err("expected arima SERIES p d q [constant|noconst] [method=css|method=ml] [seasonal=P,D,Q,S] [forecast=N]".into());};
        let parse=|v:&str|v.parse::<usize>().map_err(|_|"ARIMA orders must be nonnegative integers".to_string());
        let (p,d,q)=(parse(p)?,parse(d)?,parse(q)?);
        let mut constant=d==0;let mut forecast=0;let mut specified=false;let mut method=None;let mut seasonal=None;
        for option in options {match option.to_ascii_lowercase().as_str(){"constant" if !specified=>{constant=true;specified=true;},"noconst" if !specified=>{constant=false;specified=true;},"method=css" if method.is_none()=>method=Some(false),"method=ml" if method.is_none()=>method=Some(true),v if v.starts_with("seasonal=")&&seasonal.is_none()=>{let v=v[9..].split(',').map(parse).collect::<Result<Vec<_>,_>>()?;let [p,d,q,s]=v.as_slice() else{return Err("seasonal ARIMA requires P,D,Q,S".into());};seasonal=Some((*p,*d,*q,*s));},v if v.starts_with("forecast=")&&forecast==0=>{forecast=parse(&v[9..])?;if !(1..=100).contains(&forecast){return Err("forecast horizon must be 1 to 100".into());}},_=>return Err(format!("unsupported ARIMA option: {option}"))}}
        if !specified&&seasonal.is_some_and(|(_,d,_,_)|d>0){constant=false;}
        let name=name.to_ascii_lowercase();let series=self.series.get(&name).ok_or_else(||format!("unknown series: {name}"))?;
        let rows:Vec<usize>=(0..self.length).filter(|&i|self.sample[i]&&series[i].is_finite()).collect();if rows.windows(2).any(|w|w[1]!=w[0]+1){return Err("ARIMA requires contiguous complete observations".into());}
        let values:Vec<f64>=rows.iter().map(|&i|series[i]).collect();
        self.report.push_str(&crate::arima::estimate(&name,&values,p,d,q,constant,forecast,method.unwrap_or(false),seasonal)?);Ok(())
    }

    fn vector_autoregression(&mut self, specification: &str) -> Result<(), String> {
        if self.panel.is_some(){return Err("this estimator does not yet support structured panels".into());}
        let (declared, terms) = specification.split_once(char::is_whitespace).ok_or("expected var name.ls start end series...")?;
        let (name, method) = declared.split_once('.').ok_or("expected var name.ls")?;
        if self.ols_equations.contains_key(&name.to_ascii_lowercase()){return Err("VAR name conflicts with an OLS equation".into());}
        let constant = match method.to_ascii_lowercase().as_str() {
            "ls" => true,
            "ls(noconst)" => false,
            _ => return Err("command not supported yet: VAR method".into()),
        };
        if self.length == 0 { return Err("no data has been loaded".into()); }
        let terms: Vec<&str> = terms.split_whitespace().collect();
        let [start, end, names @ ..] = terms.as_slice() else { return Err("VAR needs lag bounds and series".into()); };
        let start = start.parse::<usize>().map_err(|_| "VAR lag start must be an integer")?;
        let end = end.parse::<usize>().map_err(|_| "VAR lag end must be an integer")?;
        let names: Vec<String> = names.iter().map(|n| n.to_ascii_lowercase()).collect();
        let columns: Vec<&Vec<f64>> = names.iter().map(|n| self.series.get(n).ok_or_else(|| format!("unknown VAR series: {n}"))).collect::<Result<_,_>>()?;
        let (report, model) = crate::var_model::estimate(name, &names, &columns, &self.sample, start, end, constant)?;
        self.report.push_str(&report);
        self.var_models.insert(name.to_ascii_lowercase(), model);
        Ok(())
    }

    fn unit_root(&mut self, name: &str, method: &str) -> Result<(), String> {
        if self.panel.is_some(){return Err("this estimator does not yet support structured panels".into());}
        if self.length == 0 { return Err("no data has been loaded".into()); }
        let name = name.trim().to_ascii_lowercase();
        let values = self.series.get(&name).ok_or_else(|| format!("unknown series: {name}"))?;
        let report = if method.strip_prefix("uroot(").is_some_and(|s|s.split([',',')']).any(|o|o=="kpss")) {
            crate::unitroot::kpss(&name,values,&self.sample,method)?
        } else {
            let options = crate::unitroot::AdfOptions::parse(method)?;
            crate::unitroot::adf(&name, values, &self.sample, options)?
        };
        self.report.push_str(&report);
        Ok(())
    }

    fn describe(&mut self, specification: &str, correlation: bool) -> Result<(), String> {
        if self.length == 0 { return Err("no data has been loaded".into()); }
        let names: Vec<String> = specification.split_whitespace().map(str::to_ascii_lowercase).collect();
        if names.is_empty() { return Err("specify at least one series".into()); }
        if names.iter().any(|name| !name.chars().all(|c| c.is_alphanumeric() || c == '_')) {
            return Err("only named series are supported".into());
        }
        let columns: Vec<&Vec<f64>> = names.iter().map(|name| self.series.get(name)
            .ok_or_else(|| format!("unknown series: {name}"))).collect::<Result<_, _>>()?;
        let rows: Vec<usize> = (0..self.length).filter(|&t| self.sample[t] && columns.iter().all(|c| c[t].is_finite())).collect();
        if rows.is_empty() { return Err("no complete observations".into()); }
        let complete: Vec<Vec<f64>> = columns.iter().map(|c| rows.iter().map(|&t| c[t]).collect()).collect();
        let report = if correlation { crate::statistics::correlation(&names, &complete) } else { crate::statistics::describe(&names, &complete) };
        self.report.push_str(&report);
        Ok(())
    }

    /// `smpl @all`, one or more `start end` pairs such as `2001q1 @last`, and an
    /// optional `if` condition after them.
    fn set_sample(&mut self, specification: &str) -> Result<(), String> {
        if self.length == 0 {
            return Err("no data has been loaded".into());
        }
        let lower = specification.to_ascii_lowercase();
        let (ranges, condition) = match lower.split_once("if ") {
            Some((ranges, _)) if ranges.is_empty() || ranges.ends_with(char::is_whitespace) => {
                (&specification[..ranges.len()], Some(&specification[ranges.len() + 3..]))
            }
            _ => (specification, None),
        };
        let words: Vec<&str> = ranges.split_whitespace().collect();

        let mut sample = if matches!(words.as_slice(), [all] if all.eq_ignore_ascii_case("@all")) {
            vec![true; self.length]
        } else if words.is_empty() {
            // which range EViews assumes here has not been checked
            return Err("put a range such as @all before 'if'".into());
        } else if words.len() % 2 != 0 {
            return Err("smpl needs start and end pairs".into());
        } else {
            let mut sample = vec![false; self.length];
            for pair in words.chunks(2) {
                self.add_range(&mut sample, pair[0], pair[1])?;
            }
            sample
        };

        if let Some(condition) = condition {
            let holds = arithmetic::evaluate_series(condition, &self.series, self.length,self.panel.as_ref().map(|p|&p.2))?;
            for (included, value) in sample.iter_mut().zip(holds) {
                *included &= value.is_finite() && value != 0.0;
            }
        }
        self.sample = sample;
        Ok(())
    }

    /// Include the observations from `start` to `end`. Dates are compared as
    /// dates, so `2001 2002` covers every quarter of both years.
    fn add_range(&self, sample: &mut [bool], start: &str, end: &str) -> Result<(), String> {
        let dates: Option<Vec<u32>> = self
            .labels
            .iter()
            .map(|label| periods::days(label).map(|(first, _)| first))
            .collect();
        let exact = |word: &str| match word.to_ascii_lowercase().as_str() {
            "@first" => Some(0),
            "@last" => Some(self.length - 1),
            wanted => self.labels.iter().position(|l| l.eq_ignore_ascii_case(wanted)),
        };
        let unknown = |word: &str| format!("unknown observation: {word}");

        match dates {
            Some(dates) => {
                let bound = |word: &str, is_end: bool| match exact(word) {
                    Some(at) if word.starts_with('@') => Ok(dates[at]),
                    _ => periods::days(word)
                        .map(|(first, last)| if is_end { last } else { first })
                        .ok_or_else(|| unknown(word)),
                };
                let (from, to) = (bound(start, false)?, bound(end, true)?);
                let mut any = false;
                for (included, date) in sample.iter_mut().zip(dates) {
                    if (from..=to).contains(&date) {
                        *included = true;
                        any = true;
                    }
                }
                if !any {
                    return Err(format!("no observations between {start} and {end}"));
                }
            }
            None => {
                let from = exact(start).ok_or_else(|| unknown(start))?;
                let to = exact(end).ok_or_else(|| unknown(end))?;
                if from > to {
                    return Err("sample starts after it ends".into());
                }
                sample[from..=to].iter_mut().for_each(|included| *included = true);
            }
        }
        Ok(())
    }

    fn two_stage_least_squares(&mut self, name: &str, specification: &str, covariance: regression::Covariance, ar_null:Option<Vec<f64>>, gmm_steps:Option<usize>) -> Result<(),String> {
        // TSLS/GMM do not yet retain an equation object. Never expose a stale OLS fit after re-estimating it with another method.
        if ar_null.is_none(){self.ols_equations.remove(&name.to_ascii_lowercase());}
        if self.panel.is_some(){return Err("this estimator does not yet support structured panels".into());}
        if self.length == 0 {return Err("no data has been loaded".into());}
        let words:Vec<&str>=specification.split_whitespace().collect();
        let at=words.iter().position(|w|*w=="@").ok_or("tsls requires @ followed by instruments")?;
        let terms:Vec<String>=words[..at].iter().map(|w|w.to_ascii_lowercase()).collect();
        let [dependent,regressors @ ..]=terms.as_slice() else {return Err("tsls needs dependent and regressors".into());};
        if regressors.is_empty() {return Err("tsls needs regressors".into());}
        let mut instruments:Vec<String>=words[at+1..].iter().map(|w|w.to_ascii_lowercase()).collect();
        if instruments.is_empty(){return Err("tsls needs instruments".into());}
        if regressors.iter().any(|x|x=="c")&&!instruments.iter().any(|x|x=="c"){instruments.insert(0,"c".into());}
        let column=|term:&str, constant:bool| -> Result<Vec<f64>,String> {
            if constant && term=="c" {Ok(vec![1.0;self.length])}
            else {arithmetic::evaluate_series(term,&self.series,self.length,self.panel.as_ref().map(|p|&p.2))}
        };
        let y=column(dependent,false)?;
        let x:Vec<Vec<f64>>=regressors.iter().map(|r|column(r,true)).collect::<Result<_,_>>()?;
        let z:Vec<Vec<f64>>=instruments.iter().map(|r|column(r,true)).collect::<Result<_,_>>()?;
        let rows:Vec<usize>=(0..self.length).filter(|&t|self.sample[t]&&y[t].is_finite()&&x.iter().chain(&z).all(|c|c[t].is_finite())).collect();
        let select=|v:&Vec<f64>|rows.iter().map(|&t|v[t]).collect::<Vec<_>>();
        let y=select(&y);let x:Vec<Vec<f64>>=x.iter().map(select).collect();let z:Vec<Vec<f64>>=z.iter().map(select).collect();
        if let Some(null)=ar_null {let report=if null.is_empty(){crate::instrumental::rank_two(&x,&z,regressors,&instruments)?}else{crate::instrumental::anderson_rubin(&y,&x,&z,regressors,&instruments,&null)?};self.report.push_str(&report);return Ok(());}
        if let Some(steps)=gmm_steps{let groups:Vec<Vec<usize>>=(0..y.len()).map(|i|vec![i]).collect();self.report.push_str(&crate::gmm::report(&format!("GMM {name}"),regressors,&y,&x,&z,&groups,steps)?);return Ok(());}
        let (fit,sargan)=crate::instrumental::fit(&y,&x,&z,covariance)?;
        let mut report=format!("equation {name}: {dependent} by two-stage least squares{}\nobservations: {}\nvariable,coefficient,std_error,t_statistic\n",covariance.label(),y.len());
        for ((term,b),se) in regressors.iter().zip(&fit.coefficients).zip(&fit.std_errors){report.push_str(&format!("{term},{b},{se},{}\n",b/se));}
        report.push_str(&format!("r_squared,{}\nse_of_regression,{}\n",fit.r_squared,fit.se_regression));
        if let Some(j)=sargan {let df=z.len()-x.len();report.push_str(&format!("sargan_statistic,{j}\nsargan_df,{df}\nsargan_p_value,{}\n",crate::distributions::chi_square_tail(j,df)));}
        report.push_str(&crate::instrumental::first_stages(&x,&z,regressors,&instruments)?);
        report.push_str(&crate::instrumental::robust_first_stages(&x,&z,regressors,&instruments));
        report.push('\n');
        self.report.push_str(&report);
        Ok(())
    }

    /// `ls y c x x(-1)`: rows with any missing value are left out.
    fn least_squares(&mut self, name: &str, specification: &str) -> Result<(), String> {
        self.dispatch_ls(name,specification,"ls")
    }

    fn least_squares_cov(&mut self, name: &str, specification: &str, covariance: regression::Covariance) -> Result<(), String> {
        if self.length == 0 {
            return Err("no data has been loaded".into());
        }
        let terms: Vec<&str> = strings::split(specification, ' ')?
            .into_iter()
            .filter(|term| !term.is_empty())
            .collect();
        let [dependent, regressors @ ..] = terms.as_slice() else {
            return Err("ls needs a dependent variable".into());
        };
        if regressors.is_empty() {
            return Err("ls needs at least one regressor".into());
        }

        let mut columns = Vec::new();
        for term in &terms {
            columns.push(if term.eq_ignore_ascii_case("c") {
                vec![1.0; self.length]
            } else {
                arithmetic::evaluate_series(term, &self.series, self.length,self.panel.as_ref().map(|p|&p.2))?
            });
        }
        let complete: Vec<usize> = (0..self.length)
            .filter(|&t| self.sample[t] && columns.iter().all(|column| column[t].is_finite()))
            .collect();
        // HAC lag weights refer to consecutive rows, not compressed gaps.
        if matches!(covariance, regression::Covariance::Hac { .. }) && complete.windows(2).any(|w| w[1] != w[0]+1) {
            return Err("HAC requires a contiguous complete-case sample".into());
        }
        for column in &mut columns {
            *column = complete.iter().map(|&t| column[t]).collect();
        }
        let y = columns.remove(0);
        let fit = if matches!(covariance, regression::Covariance::Ordinary) { regression::fit(&y, &columns)? } else { regression::fit_with_covariance(&y, &columns, covariance)? };

        if !name.is_empty(){
            let key=name.to_ascii_lowercase();
            if !self.ols_equations.contains_key(&key){self.check_object_name(&key)?;}
            let stored_cells:usize=self.ols_equations.iter().filter(|(k,_)|*k!=&key).map(|(_,m)|m.residuals.len()).sum();
            if (!self.ols_equations.contains_key(&key)&&self.ols_equations.len()>=64)||
                stored_cells.checked_add(self.length).is_none_or(|v|v>10_000_000){
                return Err("stored OLS model limit exceeded".into());
            }
            let mut residuals=vec![f64::NAN;self.length];
            for (i,&row) in complete.iter().enumerate(){
                let prediction:f64=columns.iter().zip(&fit.coefficients).map(|(c,b)|c[i]*b).sum();
                let residual=y[i]-prediction;
                if !residual.is_finite(){return Err("stored OLS residual outside numeric range".into());}
                residuals[row]=residual;
            }
            self.ols_equations.insert(key,OlsEquation{
                regressors:regressors.iter().map(|term|term.to_string()).collect(),
                coefficients:fit.coefficients.clone(),
                residuals,
            });
        }
        let name = if name.is_empty() { "untitled" } else { name };
        self.report.push_str(&format!(
            "equation {name}: {dependent} by least squares{}\nobservations: {}\n\
             variable,coefficient,std_error,t_statistic\n",
            covariance.label(), y.len()
        ));
        for ((term, b), se) in regressors.iter().zip(&fit.coefficients).zip(&fit.std_errors) {
            self.report.push_str(&format!("{term},{b},{se},{}\n", b / se));
        }
        self.report.push_str(&format!(
            "r_squared,{}\nse_of_regression,{}\n\n",
            fit.r_squared, fit.se_regression
        ));
        Ok(())
    }


    fn ols_output(&mut self,name:&str,method:&str,target:&str)->Result<(),String>{
        let target=target.to_ascii_lowercase();
        self.check_object_name(&target)?;
        let model=self.ols_equations.get(name).ok_or_else(||format!("unknown stored OLS equation: {name}"))?;
        let values=if method=="makeresids"{
            model.residuals.clone()
        }else{
            let cols=model.regressors.iter().map(|term|{
                if term.eq_ignore_ascii_case("c"){Ok(vec![1.;self.length])}
                else{arithmetic::evaluate_series(term,&self.series,self.length,None)}
            }).collect::<Result<Vec<_>,String>>()?;
            let mut values=vec![f64::NAN;self.length];
            for row in 0..self.length{
                if !self.sample[row]||cols.iter().any(|c|!c[row].is_finite()){continue;}
                let v:f64=cols.iter().zip(&model.coefficients).map(|(c,b)|c[row]*b).sum();
                if !v.is_finite(){return Err("OLS static forecast outside numeric range".into());}
                values[row]=v;
            }
            values
        };
        self.set(&target,values);
        Ok(())
    }

    fn set(&mut self, name: &str, values: Vec<f64>) {
        let name = name.to_ascii_lowercase();
        // log of a negative number or division by zero is a missing value
        let values = values
            .into_iter()
            .map(|v| if v.is_finite() { v } else { f64::NAN })
            .collect();
        if self.series.insert(name.clone(), values).is_none() {
            self.names.push(name);
        }
    }

    /// A header row, then one row per observation. Columns that are not numbers,
    /// such as dates, are not loaded.
    fn load(&mut self, text: &str) -> Result<(), String> {
        let mut rows = text
            .trim_start_matches('\u{feff}')
            .lines()
            .filter(|line| !line.trim().is_empty())
            .map(fields);
        let header = rows.next().ok_or("empty CSV file")??;
        let mut names = HashSet::new();
        for name in &header {
            let name = name.trim().to_ascii_lowercase();
            if name.is_empty() {
                return Err("empty CSV column name".into());
            }
            if !names.insert(name.clone()) {
                return Err(format!("duplicate CSV column: {name}"));
            }
        }
        let rows: Vec<Vec<String>> = rows.collect::<Result<_, _>>()?;
        if rows.is_empty() {
            return Err("CSV contains no observations".into());
        }
        if rows.iter().any(|row| row.len() != header.len()) {
            return Err("CSV rows have different numbers of fields".into());
        }

        // loading data keeps the equation results already reported
        *self = Workfile {
            length: rows.len(),
            labels: labels(&rows),
            sample: vec![true; rows.len()],
            report: std::mem::take(&mut self.report),
            ..Workfile::default()
        };
        for (column, name) in header.iter().enumerate() {
            let values: Option<Vec<f64>> = rows
                .iter()
                .map(|row| match row[column].trim() {
                    cell if cell.is_empty() || cell.eq_ignore_ascii_case("NA") => Some(f64::NAN),
                    cell => cell.parse().ok(),
                })
                .collect();
            match values {
                Some(values) => {
                    let name = name.trim();
                    if !name.chars().next().is_some_and(|c| c.is_alphabetic() || c == '_')
                        || !name.chars().all(|c| c.is_alphanumeric() || c == '_')
                    {
                        return Err(format!("unsupported numeric CSV column name: {name}"));
                    }
                    self.set(name, values);
                }
                None => eprintln!("column {name} is not numeric and was not loaded"),
            }
        }
        Ok(())
    }

    fn csv_value(&self,name:&str,t:usize)->String{
        if let Some(values)=self.alpha.get(name){
            return format!("\"{}\"",values[t].replace('"',"\"\""));
        }
        match self.series[name][t] {
            value if value.is_nan() => "NA".to_string(),
            value => value.to_string(),
        }
    }
    fn to_csv(&self) -> String {
        let mut csv = self.names.join(",");
        csv.push('\n');
        for t in 0..self.length {
            let row: Vec<String> = self
                .names
                .iter()
                .map(|name| self.csv_value(name,t))
                .collect();
            csv.push_str(&row.join(","));
            csv.push('\n');
        }
        csv
    }
}

/// The first column names the observations when it holds text such as dates, or
/// consecutive integers such as years. Otherwise they are numbered from 1.
fn labels(rows: &[Vec<String>]) -> Vec<String> {
    let first: Vec<&str> = rows.iter().filter_map(|row| row.first()).map(|c| c.trim()).collect();
    let is_text = first.iter().all(|cell| cell.parse::<f64>().is_err() && *cell != "NA");
    let consecutive = first.windows(2).all(|pair| {
        matches!(
            (pair[0].parse::<i64>(), pair[1].parse::<i64>()),
            (Ok(a), Ok(b)) if a.checked_add(1) == Some(b)
        )
    });
    if first.len() == rows.len() && (is_text || consecutive) {
        first.into_iter().map(String::from).collect()
    } else {
        (1..=rows.len()).map(|number| number.to_string()).collect()
    }
}

/// Split one CSV line; quoted fields may contain commas and doubled quotes.
fn fields(line: &str) -> Result<Vec<String>, String> {
    let mut fields = vec![String::new()];
    let (mut quoted, mut closed) = (false, false);
    let mut characters = line.chars().peekable();
    while let Some(character) = characters.next() {
        match character {
            '"' if quoted && characters.peek() == Some(&'"') => {
                characters.next();
                fields.last_mut().unwrap().push('"');
            }
            '"' if quoted => {
                quoted = false;
                closed = true;
            }
            '"' if !closed && fields.last().unwrap().trim().is_empty() => {
                fields.last_mut().unwrap().clear();
                quoted = true;
            }
            '"' => return Err("unexpected quote in CSV field".into()),
            ',' if !quoted => {
                fields.push(String::new());
                closed = false;
            }
            c if closed && c.is_whitespace() => {},
            _ if closed => return Err("unexpected text after quoted CSV field".into()),
            c => fields.last_mut().unwrap().push(c),
        }
    }
    if quoted {
        return Err("unclosed quoted CSV field (multiline fields are not supported)".into());
    }
    Ok(fields)
}


fn iv_covariance(method:&str)->Result<regression::Covariance,String>{
    if method=="tsls"{return Ok(regression::Covariance::Ordinary);}
    let ls=format!("ls{}",&method[4..]);
    let cov=regression::Covariance::parse(&ls)?;
    if matches!(cov,regression::Covariance::White{..}){Ok(cov)}else{Err("TSLS supports ordinary or White covariance".into())}
}
