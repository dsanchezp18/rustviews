//! Experimental numeric-series import for EViews' JSON/GZIP WF2 format.
//! The layout is based on the public WF2 field descriptions in the
//! BSD-licensed MathWorks MATLAB workfile reader (wfread.m).
//! No undocumented fallbacks: unknown dates and series types are errors.
use crate::wf1::Imported;
use flate2::read::MultiGzDecoder;
use serde_json::Value;
use std::{collections::HashSet, fs::File, io::{BufReader, Read}, path::Path};

const MAX_BYTES: usize = 128*1024*1024;
const MAX_CELLS: usize = 10_000_000;
fn string<'a>(v: &'a Value, key: &str) -> Result<&'a str,String> {
    v.get(key).and_then(Value::as_str).ok_or_else(||format!("missing or invalid WF2 {key}"))
}
fn labels(page: &Value, n: usize) -> Result<Vec<String>,String> {
    let f=page.get("frequency").ok_or("missing WF2 frequency")?;
    let code=string(f,"value")?.to_ascii_uppercase();
    if code=="U" {
        // Undated workfiles use sequential labels. Reject a nonstandard start.
        if let Some(s)=f.get("start") {
            if s.as_u64()!=Some(1) && s.as_str()!=Some("1") && !s.is_null() {
                return Err("unsupported WF2 undated start".into());
            }
        }
        return Ok((1..=n).map(|i|i.to_string()).collect());
    }
    let freq=match code.as_str(){"A"=>1,"Q"=>4,"M"=>12,_=>return Err(format!("unsupported WF2 frequency: {code}"))};
    let start=f.get("start").ok_or("missing WF2 start date")?;
    let (year,month)=if let Some(s)=start.as_str(){
        let (first,_)=crate::periods::days(s).ok_or("invalid WF2 start date")?;
        if s.len()!=10||first%100!=1{return Err("WF2 dated start must be an ISO first-of-month date".into());}
        ((first/10000) as usize,((first/100)%100) as usize)
    }else if freq==1{
        (usize::try_from(start.as_u64().ok_or("invalid WF2 annual start")?).map_err(|_|"invalid WF2 annual start")?,1)
    }else{return Err("WF2 dated start requires full ISO date".into());};
    if !(1000..=9999).contains(&year)|| (freq==1&&month!=1) || (freq==4&&(month-1)%3!=0) {
        return Err("WF2 date is not aligned with the declared frequency".into());
    }
    let first=year*freq+(month-1)*freq/12;let last=first+n-1;
    if last/freq>9999{return Err("WF2 date range exceeds supported years".into());}
    Ok((first..=last).map(|i| {
        let y=i/freq;let p=i%freq+1;
        match freq {1=>format!("{y:04}"),4=>format!("{y:04}q{p}"),_=>format!("{y:04}m{p}")}
    }).collect())
}
fn read_bounded<R: Read>(reader:R)->Result<Vec<u8>,String>{
    let mut b=Vec::new();reader.take((MAX_BYTES+1) as u64).read_to_end(&mut b).map_err(|e|format!("cannot decode WF2: {e}"))?;
    if b.len()>MAX_BYTES{return Err("WF2 exceeds 128 MiB decoded size limit".into());}Ok(b)
}
pub fn open(path:&Path, page_name:Option<&str>)->Result<Imported,String>{
    use std::io::BufRead;
    let mut input=BufReader::new(File::open(path).map_err(|e|format!("cannot read WF2: {e}"))?);
    let gz=input.fill_buf().map_err(|e|e.to_string())?.starts_with(&[0x1f,0x8b]);
    let b=if gz{read_bounded(MultiGzDecoder::new(input))?}else{read_bounded(input)?};
    parse(&b,page_name)
}
fn parse(b:&[u8],page_name:Option<&str>)->Result<Imported,String>{
    let root:Value=serde_json::from_slice(b.strip_prefix(&[0xef,0xbb,0xbf]).unwrap_or(b)).map_err(|e|format!("invalid WF2 JSON: {e}"))?;
    let pages=root.get("_pages").and_then(Value::as_array).ok_or("WF2 is missing _pages")?;
    let page=if let Some(name)=page_name{
        let mut matched=pages.iter().filter(|p|p.get("_name").and_then(Value::as_str).is_some_and(|n|n.eq_ignore_ascii_case(name)));
        let one=matched.next().ok_or("WF2 page not found")?;
        if matched.next().is_some(){return Err("ambiguous WF2 page name".into());}one
    }else if pages.len()==1{&pages[0]}else{return Err("WF2 requires one page or explicit wfopen(page=NAME)".into());};
    let n=page.get("range").and_then(Value::as_u64).and_then(|v|usize::try_from(v).ok()).filter(|v|(1..=1_000_000).contains(v)).ok_or("invalid WF2 page range")?;
    let labels=labels(page,n)?;
    let objects=page.get("_objects").and_then(Value::as_array).ok_or("missing WF2 _objects")?;
    if objects.len()>4096||n.checked_mul(objects.len()).is_none_or(|n|n>MAX_CELLS){return Err("WF2 object/cell limit exceeded".into());}
    let mut seen=HashSet::new();let mut columns=Vec::new();let mut skipped=Vec::new();
    for object in objects {
        let name=string(object,"_name")?.to_ascii_lowercase();
        let typ=object.get("_type").and_then(Value::as_str).unwrap_or("").to_ascii_lowercase();
        let base=object.get("_basetype").and_then(Value::as_str).unwrap_or("").to_ascii_lowercase();
        if name=="c" || name.starts_with('@') {skipped.push(name);continue;}
        if base!="series" && typ!="series_double"{
            skipped.push(name);continue;
        }
        for key in ["seriesType","seriestype","series_type"]{
            if let Some(v)=object.get(key){if !v.as_str().is_some_and(|s|s.eq_ignore_ascii_case("numeric")){
                return Err(format!("unsupported WF2 nonnumeric series {name}"));
            }}
        }
        if name.is_empty()||!name.as_bytes()[0].is_ascii_alphabetic()||!name.bytes().all(|b|b.is_ascii_alphanumeric()||b==b'_')||!seen.insert(name.clone()){
            return Err(format!("invalid or duplicate WF2 numeric series name: {name}"));
        }
        let data=object.get("data").and_then(Value::as_array).ok_or_else(||format!("missing WF2 data for {name}"))?;
        if data.len()!=n{return Err(format!("WF2 series length mismatch for {name}"));}
        let values=data.iter().map(|v|{
            if v.is_null()||v.as_str().is_some_and(|s|s.eq_ignore_ascii_case("NA")||s.eq_ignore_ascii_case("NaN")) {return Ok(f64::NAN);}
            let num=v.as_f64().or_else(||v.as_str()?.parse().ok()).filter(|x|x.is_finite()).ok_or_else(||format!("invalid WF2 numeric value in {name}"))?;
            Ok(num)
        }).collect::<Result<Vec<f64>,String>>()?;
        columns.push((name,values));
    }
    if columns.is_empty(){return Err("WF2 page contains no supported numeric series".into());}
    if !skipped.is_empty(){eprintln!("WF2 non-series objects not imported: {}",skipped.join(", "));}
    Ok(Imported{labels,columns,panel:None,alpha:Vec::new()})
}
#[cfg(test)]
mod tests{
    use super::*;
    const JSON:&str=r#"{"_pages":[{"_name":"Macro","range":4,"frequency":{"value":"Q","start":"2024-07-01"},"_objects":[{"_name":"C","_basetype":"coef"},{"_name":"GDP","_basetype":"series","seriesType":"numeric","data":[1,2,null,"NA"]},{"_name":"X","_type":"series_double","data":[1.5,2.5,3.5,4.5]}]}]}"#;
    #[test]
    fn numeric_series_and_dates(){
        let f=parse(JSON.as_bytes(),None).unwrap();assert_eq!(f.labels,["2024q3","2024q4","2025q1","2025q2"]);assert_eq!(f.columns.len(),2);assert!(f.columns[0].1[2].is_nan()&&f.columns[0].1[3].is_nan());assert_eq!(f.columns[1].1,[1.5,2.5,3.5,4.5]);
        assert!(parse(JSON.as_bytes(),Some("macro")).is_ok());assert!(parse(JSON.as_bytes(),Some("no")).is_err());
    }
    #[test]
    fn rejects_bad_fields(){
        for altered in [JSON.replace("\"range\":4","\"range\":5"),JSON.replace("2024-07-01","2024-08-01"),JSON.replace("\"GDP\"","\"X\""),JSON.replace("null","\"unparseable\""),JSON.replace("\"numeric\"","\"alpha\"")]{assert!(parse(altered.as_bytes(),None).is_err());}
    }
    #[test]
    fn gzip_and_named_page_workfile(){
        use std::io::Write;
        let mut root:Value=serde_json::from_str(JSON).unwrap();
        let page=root["_pages"][0].clone();let mut second=page.clone();second["_name"]=Value::String("Other".into());root["_pages"]=Value::Array(vec![page,second]);
        let json=serde_json::to_vec(&root).unwrap();assert!(parse(&json,None).is_err());
        let dir=std::env::temp_dir().join(format!("rustviews-wf2-{}",std::process::id()));std::fs::create_dir_all(&dir).unwrap();let path=dir.join("test.wf2");
        let mut gzip=flate2::write::GzEncoder::new(File::create(&path).unwrap(),flate2::Compression::default());gzip.write_all(&json).unwrap();gzip.finish().unwrap();
        let out=crate::execute(&["wfopen(page=Macro) test.wf2".into(),"smpl 2024q4 2025q1".into(),"series chosen=x".into(),"smpl @all".into()],dir.to_str().unwrap());
        std::fs::remove_dir_all(dir).unwrap();assert_eq!(out.unwrap(),"gdp,x,chosen\n1,1.5,NA\n2,2.5,2.5\nNA,3.5,3.5\nNA,4.5,NA\n");
    }
}
