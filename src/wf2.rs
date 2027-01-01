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

/// Export a single, regular numeric page in the subset understood by this
/// reader. This is an independent data interchange implementation, not a
/// claim that EViews can restore all metadata or open the generated files.
pub fn save(path:&Path,obs:&[String],names:&[String],series:&crate::arithmetic::Series,gzip:bool)->Result<(),String>{
    use std::io::Write;
    use serde_json::json;
    let n=obs.len();
    if n==0 || n>1_000_000 || names.is_empty() || names.len()>4096 ||
        n.checked_mul(names.len()).is_none_or(|v|v>MAX_CELLS){
        return Err("invalid WF2 export size".into());
    }

    let frequency=if obs.iter().enumerate().all(|(i,l)|l==&(i+1).to_string()){
        json!({"value":"U","start":1})
    }else{
        let first=&obs[0];
        let code=match first.as_bytes().get(4){
            None if first.len()==4=>"A",
            Some(b'q')=>"Q",
            Some(b'm')=>"M",
            _=>return Err("WF2 export requires regular annual, quarterly, monthly or sequential undated labels".into()),
        };
        let (start,_)=crate::periods::days(first).ok_or("invalid WF2 export start date")?;
        let iso=format!("{:04}-{:02}-{:02}",start/10000,(start/100)%100,start%100);
        json!({"value":code,"start":iso})
    };
    // Verify the reader will recover every observation label exactly.
    if labels(&json!({"frequency":&frequency}),n)?.as_slice()!=obs {
        return Err("WF2 export cannot preserve irregular or unsupported observation labels".into());
    }
    let mut seen=HashSet::new();
    let mut bytes=Vec::new();
    bytes.extend_from_slice(b"{\"_pages\":[{\"_name\":\"Workfile\",\"range\":");
    bytes.extend_from_slice(n.to_string().as_bytes());
    bytes.extend_from_slice(b",\"frequency\":");
    serde_json::to_writer(&mut bytes,&frequency).map_err(|e|e.to_string())?;
    bytes.extend_from_slice(b",\"_objects\":[");
    for (i,name) in names.iter().enumerate(){
        if name=="c" || name.is_empty() || !name.as_bytes()[0].is_ascii_alphabetic() ||
            !name.bytes().all(|b|b.is_ascii_alphanumeric()||b==b'_') ||
            !seen.insert(name.to_ascii_lowercase()){
            return Err(format!("unsupported or duplicate WF2 export series: {name}"));
        }
        let values=series.get(name).ok_or("missing WF2 export series")?;
        if values.len()!=n || values.iter().any(|v|v.is_infinite()){
            return Err(format!("invalid WF2 export values for {name}"));
        }
        if i>0{bytes.push(b',');}
        // serde_json represents NaN as null; the reader restores missing values.
        serde_json::to_writer(&mut bytes,&json!({"_name":name,"_basetype":"series","seriesType":"numeric","data":values}))
            .map_err(|e|format!("cannot encode WF2: {e}"))?;
        if bytes.len()>MAX_BYTES{return Err("WF2 export exceeds decoded size limit".into());}
    }
    bytes.extend_from_slice(b"]}]}");
    if bytes.len()>MAX_BYTES{return Err("WF2 export exceeds decoded size limit".into());}

    let mut output=std::fs::OpenOptions::new().write(true).create_new(true).open(path)
        .map_err(|e|format!("cannot create WF2 (existing files are not overwritten): {e}"))?;
    let result=if gzip{
        let mut writer=flate2::write::GzEncoder::new(output,flate2::Compression::default());
        writer.write_all(&bytes).and_then(|_|writer.finish()).and_then(|mut file|file.flush())
    }else{
        output.write_all(&bytes).and_then(|_|output.flush())
    };
    if let Err(e)=result{
        let _=std::fs::remove_file(path);
        return Err(format!("WF2 write failed: {e}"));
    }
    Ok(())
}

#[cfg(test)]
mod tests{
    use super::*;

    #[test]
    fn export_roundtrip_preserves_numeric_data_and_calendar(){
        let dir=std::env::temp_dir().join(format!("rustviews-wf2-export-{}",std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let result=(||->Result<(),String>{
            for (i,create) in ["wfcreate u 4","wfcreate a 2024 2027","wfcreate q 2024q3 2025q2","wfcreate m 2024m11 2025m2"].iter().enumerate(){
                for (j,option) in ["wfsave(type=wf2)","wfsave(type=wf2,gzip)"].iter().enumerate(){
                    let name=format!("roundtrip-{i}-{j}.wf2");
                    let save=format!("{option} {name}");
                    let commands=vec![(*create).to_string(),"series x=@trend".into(),"series missing".into(),save.clone()];
                    let before=crate::execute(&commands,dir.to_str().unwrap())?;
                    let reopened=crate::execute(&[format!("wfopen {name}")],dir.to_str().unwrap())?;
                    assert_eq!(before,reopened);
                    let imported=open(&dir.join(&name),Some("Workfile"))?;
                    let expected=match i{
                        0=>vec!["1","2","3","4"],
                        1=>vec!["2024","2025","2026","2027"],
                        2=>vec!["2024q3","2024q4","2025q1","2025q2"],
                        _=>vec!["2024m11","2024m12","2025m1","2025m2"],
                    };
                    assert_eq!(imported.labels,expected);
                    assert!(imported.columns[1].1.iter().all(|v|v.is_nan()));
                    assert_eq!(std::fs::read(dir.join(&name)).unwrap().starts_with(&[0x1f,0x8b]),j==1);
                    assert!(crate::execute(&commands,dir.to_str().unwrap()).is_err());
                }
            }
            let mut series=crate::arithmetic::Series::new();
            series.insert("x".into(),vec![1.0,2.0]);
            let path=dir.join("irregular.wf2");
            assert!(save(&path,&["2024q1".into(),"2024q3".into()],&["x".into()],&series,false).is_err());
            assert!(!path.exists());
            series.insert("x".into(),vec![f64::INFINITY,2.0]);
            assert!(save(&path,&["1".into(),"2".into()],&["x".into()],&series,false).is_err());
            assert!(!path.exists());
            Ok(())
        })();
        std::fs::remove_dir_all(dir).unwrap();
        result.unwrap();
    }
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
