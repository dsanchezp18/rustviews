//! Strict import of the legacy little-endian MicroTSP workfile directory.
//! Layout reference: Allin Cottrell, EViews workfile format (2005/2011),
//! https://users.wfu.edu/cottrell/eviews_format/
//! Newer encodings, unknown objects and inconsistent layouts are rejected.
use std::collections::HashSet;
use std::io::Read;
use std::path::Path;

const MAX_BYTES: usize = 128 * 1024 * 1024;
const MAX_OBSERVATIONS: usize = 1_000_000;
const MAX_CELLS: usize = 10_000_000;

pub struct Imported {
    pub labels: Vec<String>,
    pub columns: Vec<(String, Vec<f64>)>,
    pub panel: Option<(String,String,crate::arithmetic::PanelIndex)>,
    pub alpha: Vec<(String,Vec<String>)>,
}
fn bytes<const N: usize>(input: &[u8], offset: usize) -> Result<[u8; N], String> {
    input.get(offset..offset.checked_add(N).ok_or("WF1 offset overflow")?)
        .ok_or_else(|| "truncated WF1 record".to_string())?
        .try_into().map_err(|_| "truncated WF1 record".to_string())
}
fn u16at(b: &[u8], p: usize) -> Result<usize, String> {
    Ok(u16::from_le_bytes(bytes(b,p)?) as usize)
}
fn u32at(b: &[u8], p: usize) -> Result<usize, String> {
    Ok(u32::from_le_bytes(bytes(b,p)?) as usize)
}
fn offset(b: &[u8], p: usize) -> Result<usize, String> {
    usize::try_from(u64::from_le_bytes(bytes(b,p)?)).map_err(|_| "WF1 offset overflow".into())
}
fn date_labels(freq: usize, start: usize, subperiod: usize, n: usize) -> Result<Vec<String>,String> {
    if freq == 1 && start == 1 { return Ok((1..=n).map(|i| i.to_string()).collect()); }
    if !matches!(freq,1|4|12) || !(1000..=9999).contains(&start) {
        return Err("unsupported WF1 observation frequency or start; only undated (start 1) and annual/quarterly/monthly are supported".into());
    }
    let sub = if freq == 1 {1} else {subperiod};
    if !(1..=freq).contains(&sub) { return Err("invalid WF1 starting subperiod".into()); }
    let first = start*freq+sub-1;
    let last = first+n-1;
    if last/freq > 9999 { return Err("WF1 date range overflows supported years".into()); }
    Ok((first..=last).map(|i| {
        let year=i/freq;
        match freq {1=>format!("{year:04}"),4=>format!("{year:04}q{}",i%freq+1),_=>format!("{year:04}m{}",i%freq+1)}
    }).collect())
}
pub fn open(path: &Path, data_only: bool, page: Option<usize>, undated: bool, restore_panel:bool, keep_alpha:bool) -> Result<Imported,String> {
    let file=std::fs::File::open(path).map_err(|e|format!("cannot read WF1: {e}"))?;
    let mut b=Vec::new();
    file.take((MAX_BYTES+1) as u64).read_to_end(&mut b).map_err(|e|format!("cannot read WF1: {e}"))?;
    parse_page_with_panel(&b,data_only,page,undated,restore_panel,keep_alpha)
}
#[cfg(test)]
fn parse(b: &[u8]) -> Result<Imported,String> {parse_with_options(b,false)}
#[cfg(test)]
fn parse_with_options(b: &[u8],data_only:bool) -> Result<Imported,String> {parse_page(b,data_only,None,false)}
const SIGNATURE: &[u8] = b"New MicroTSP Workfile\0";

// Workfiles with extended headers link to subsequent pages at offset 144.
// Both directory and data pointers are absolute file offsets, including
// later pages. Old 144-byte headers have no next-page field.
fn page_offsets(b: &[u8]) -> Result<Vec<usize>,String> {
    let mut pages=vec![0];
    loop {
        let page=*pages.last().unwrap();
        if !b.get(page..).is_some_and(|tail|tail.starts_with(SIGNATURE)) {
            return Err("invalid WF1 page signature".into());
        }
        let header_end=offset(b,page+80)?;
        let header_len=header_end.checked_sub(page).ok_or("invalid WF1 page header offset")?;
        if header_len<144 || header_end>b.len() {return Err("invalid WF1 page header bounds".into());}
        if header_len<148 {break;}
        let next=u32at(b,page+144)?;
        if next==0 {break;}
        if next<=header_end || next>=b.len() || pages.len()>=4096 {
            return Err("invalid WF1 next-page offset or too many pages".into());
        }
        pages.push(next);
    }
    Ok(pages)
}
#[cfg(test)]
fn parse_page(b: &[u8],data_only:bool,selection:Option<usize>,undated:bool) -> Result<Imported,String> {
    parse_page_with_panel(b,data_only,selection,undated,false,false)
}
fn parse_page_with_panel(b: &[u8],data_only:bool,selection:Option<usize>,undated:bool,restore_panel:bool, keep_alpha:bool) -> Result<Imported,String> {
    if b.len()>MAX_BYTES {return Err("WF1 exceeds 128 MiB import limit".into());}
    if b.starts_with(b"EViews File V01") {
        return Err("newer EViews WF1 (V01) is not yet supported; export CSV or supply a legacy MicroTSP workfile".into());
    }
    // Real MicroTSP exports may populate the two bytes after the NUL.
    if !b.starts_with(SIGNATURE) {
        return Err("not a recognized legacy EViews WF1 file".into());
    }
    let pages=page_offsets(b)?;
    let index=match selection {
        Some(n) if n>0 && n<=pages.len()=>n-1,
        Some(_)=>return Err(format!("WF1 page does not exist ({} pages)",pages.len())),
        None if pages.len()>1 && !data_only=>return Err(format!("WF1 contains {} pages; specify wfopen(page=N) or wfopen(dataonly,page=N)",pages.len())),
        None=>0,
    };
    if pages.len()>1 {eprintln!("WF1 importing page {} of {}; other pages are not restored",index+1,pages.len());}
    let page=pages[index];
    let page_end=pages.get(index+1).copied().unwrap_or(b.len());
    let n=u32at(b,page+140)?;
    let count=u32at(b,page+114)?.checked_sub(1).ok_or("invalid WF1 object count")?;
    if n==0 || n>MAX_OBSERVATIONS || count==0 || count>4096 || n.checked_mul(count).is_none_or(|x|x>MAX_CELLS) {
        return Err("WF1 observation/object count exceeds import limits".into());
    }
    let freq=u16at(b,page+124)?;
    let start=u32at(b,page+128)?;
    // Cottrell's corrected location for quarterly/monthly first period.
    let sub=if freq==1 {1} else {u16at(b,page+132)?};
    let mut labels=if undated||restore_panel {(1..=n).map(|i|i.to_string()).collect()} else {date_labels(freq,start,sub,n)?};
    let base=offset(b,page+80)?.checked_add(26).ok_or("WF1 directory offset overflow")?;
    let end=base.checked_add(70*count).ok_or("WF1 directory overflow")?;
    if base<page+144 || end>page_end {return Err("invalid WF1 directory bounds".into());}
    let mut seen=HashSet::new();
    let mut spans=Vec::new();
    let mut columns=Vec::new();
    let mut skipped=Vec::new();
    let mut alpha=Vec::new();
    for i in 0..count {
        let p=base+70*i;
        let raw=bytes::<32>(b,p+22)?;
        let split=raw.iter().position(|v|*v==0).unwrap_or(raw.len());
        // Treat the fixed-width directory name as a C string: actual files
        // sometimes store flags in the unused bytes after its terminator.
        let name=std::str::from_utf8(&raw[..split]).map_err(|_|"invalid WF1 series name")?.to_ascii_lowercase();
        if name.is_empty() || !name.as_bytes()[0].is_ascii_alphabetic() || !name.bytes().all(|c|c.is_ascii_alphanumeric()||c==b'_') || !seen.insert(name.clone()) {
            return Err(format!("invalid or duplicate WF1 object name: {name}"));
        }
        let kind=u16at(b,p+62)?;
        if kind==43 && name=="c" {continue;} // coefficient vector is not a series
        if keep_alpha && kind==15 && name!="c" {
            // Real fixed-width alpha records use type 15, mode 66 and a
            // 16-bit field width following the observation-count header.
            let mode=u16at(b,p+4)?;
            if mode!=66{return Err(format!("unsupported WF1 alpha storage mode for {name}"));}
            let record_len=u32at(b,p+6)?;let payload_len=u32at(b,p+10)?;
            let data=u32at(b,p+14)?;
            let data_end=data.checked_add(record_len).ok_or("WF1 alpha offset overflow")?;
            if data<end||record_len<22||data_end>page_end||u32at(b,data)?!=n{return Err(format!("invalid WF1 alpha record: {name}"));}
            let width=u16at(b,data+20)?;
            if width==0||n.checked_mul(width)!=Some(payload_len)||payload_len.checked_add(22)!=Some(record_len){
                return Err(format!("inconsistent WF1 alpha record: {name}"));
            }
            if spans.iter().any(|&(l,r)|data<r&&l<data_end){return Err("overlapping WF1 series records".into());}
            spans.push((data,data_end));
            let mut values=Vec::with_capacity(n);
            for raw in b[data+22..data_end].chunks_exact(width){
                let stop=raw.iter().position(|&v|v==0).unwrap_or(width);
                if raw[stop..].iter().any(|&v|v!=0){return Err(format!("unsupported WF1 alpha padding: {name}"));}
                let text=std::str::from_utf8(&raw[..stop]).map_err(|_|format!("unsupported WF1 alpha encoding: {name}"))?;
                // The CLI's CSV reader supports single-line quoted fields.
                if text.chars().any(char::is_control){return Err(format!("unsupported control character in WF1 alpha series: {name}"));}
                values.push(text.to_string());
            }
            alpha.push((name,values));continue;
        }

        if kind!=44 || name=="c" {
            // Explicit data-only import leaves unrelated objects untouched. Their
            // pointers are not interpreted as numeric payloads.
            if data_only && name!="c" {skipped.push(format!("{name} (type {kind})"));continue;}
            return Err(format!("unsupported WF1 object {name} (type {kind}); use wfopen(dataonly) to import numeric series only"));
        }
        if u16at(b,p+4)?!=11{return Err(format!("unsupported WF1 numeric storage mode for {name}"));}
        let record_len=u32at(b,p+6)?;
        let payload_len=u32at(b,p+10)?;
        // The record stores the data pointer in its low four bytes.
        // The following four bytes can contain a separate pointer (e.g. PIM
        // in Yale's 2026 Fair model); treating the pair as u64 is incorrect.
        let data=u32at(b,p+14)?;
        let required=22+n*8;
        let data_end=data.checked_add(record_len).ok_or("WF1 data offset overflow")?;
        if data<end || record_len!=required || payload_len!=n*8 || data_end>page_end || u32at(b,data)?!=n {
            return Err(format!("inconsistent or unsupported WF1 series record: {name}"));
        }
        if spans.iter().any(|&(l,r)|data<r&&l<data_end) {return Err("overlapping WF1 series records".into());}
        spans.push((data,data_end));
        let mut values=Vec::with_capacity(n);
        for j in 0..n {
            let v=f64::from_le_bytes(bytes(b,data+22+j*8)?);
            // Traditional WF1 uses the exact 1e-37 sentinel.
            if v==1e-37 {values.push(f64::NAN);}
            else if !v.is_finite() {return Err(format!("invalid numeric payload in WF1 series {name}"));}
            else {values.push(v);}
        }
        columns.push((name,values));
    }
    if columns.is_empty()&&alpha.is_empty() {return Err("WF1 has no supported series".into());}
    // EViews' generated CROSSID and DATEID identify a conventional panel.
    // Never pretend that repeated periods are one long time series.
    let mut panel=None;
    if seen.contains("crossid") && seen.contains("dateid") {
        if !data_only {return Err("WF1 panel identifiers detected; use wfopen(dataonly,undated,page=N) to extract rows".into());}
        labels=(1..=n).map(|i|i.to_string()).collect();
        if restore_panel {
            if seen.contains("rv_period")||n.checked_mul(columns.len()+alpha.len()+1).is_none_or(|v|v>MAX_CELLS){return Err("WF1 panel generated rv_period conflicts with an existing object or exceeds cell limit".into());}
            let ids=&columns.iter().find(|(name,_)|name=="crossid").ok_or("WF1 panel CROSSID is not numeric")?.1;
            let dates=&columns.iter().find(|(name,_)|name=="dateid").ok_or("WF1 panel DATEID is not numeric")?.1;
            let times=dates.iter().map(|&d|crate::periods::eviews_period(d,freq)).collect::<Result<Vec<_>,_>>()?;
            let index=crate::arithmetic::PanelIndex::new(ids,&times)?;
            columns.push(("rv_period".into(),times));
            panel=Some(("crossid".into(),"rv_period".into(),index));
            eprintln!("WF1 numeric panel restored from CROSSID and DATEID; rv_period contains integer period indices");
        } else {eprintln!("WF1 panel identifiers detected; using row labels instead of synthetic consecutive dates");}

    }
    if restore_panel&&panel.is_none(){return Err("WF1 panel restoration requires numeric CROSSID and DATEID".into());}
    if data_only&&!restore_panel {eprintln!("WF1 data-only import: saved sample and panel structure are not restored; date labels may not describe panel observations; use undated to extract row labels");}
    if !skipped.is_empty(){eprintln!("WF1 non-series objects not imported: {}",skipped.join(", "));}
    if restore_panel{eprintln!("WF1 saved sample and other object metadata are not restored");}
    Ok(Imported{labels,columns,panel,alpha})
}

#[cfg(test)]
mod tests {
    use super::*;
    // Independently construct a minimal directory with numeric payloads. The
    // real-file validation uses the public hexView sample, not this fixture.
    fn fixture(freq:u16,year:u32,sub:u16)->Vec<u8>{
        let base=170;
        let data=base+2*70;
        let record=22+8*4;
        let mut b=vec![0;data+2*record];
        b[..24].copy_from_slice(b"New MicroTSP Workfile\0\0\0");
        b[80..88].copy_from_slice(&144u64.to_le_bytes());
        b[114..118].copy_from_slice(&3u32.to_le_bytes());
        b[124..126].copy_from_slice(&freq.to_le_bytes());
        b[128..132].copy_from_slice(&year.to_le_bytes());
        b[132..134].copy_from_slice(&sub.to_le_bytes());
        b[140..144].copy_from_slice(&4u32.to_le_bytes());
        for (i,(name,values)) in [(b"X".as_slice(),[1.0,2.0,1e-37,4.0]),(b"Y".as_slice(),[3.0,5.0,7.0,9.0])].into_iter().enumerate(){
            let p=base+70*i;let d=data+record*i;
            b[p+4..p+6].copy_from_slice(&11u16.to_le_bytes());
            b[p+6..p+10].copy_from_slice(&(record as u32).to_le_bytes());
            b[p+10..p+14].copy_from_slice(&32u32.to_le_bytes());
            b[p+14..p+22].copy_from_slice(&(d as u64).to_le_bytes());
            b[p+22..p+22+name.len()].copy_from_slice(name);
            b[p+62..p+64].copy_from_slice(&44u16.to_le_bytes());
            b[d..d+4].copy_from_slice(&4u32.to_le_bytes());
            b[d+4..d+8].copy_from_slice(&1u32.to_le_bytes());
            b[d+16..d+20].copy_from_slice(&4u32.to_le_bytes());
            for (j,v) in values.into_iter().enumerate(){
                b[d+22+8*j..d+30+8*j].copy_from_slice(&f64::to_le_bytes(v));
            }
        }
        b
    }
    #[test]
    fn fixed_width_alpha_import_and_string_panel_lags(){
        let mut b=fixture(1,1,1);
        b[174..176].copy_from_slice(&66u16.to_le_bytes());
        b[232..234].copy_from_slice(&15u16.to_le_bytes());
        b[330..332].copy_from_slice(&8u16.to_le_bytes());
        for (i,value) in [b"A,B".as_slice(),b"A,B",b"C\"D",b"C\"D"].iter().enumerate(){
            b[332+8*i..340+8*i].fill(0);
            b[332+8*i..332+8*i+value.len()].copy_from_slice(value);
        }
        for (i,value) in [1.0_f64,2.,1.,2.].into_iter().enumerate(){
            b[386+8*i..394+8*i].copy_from_slice(&value.to_le_bytes());
        }
        let f=parse_page_with_panel(&b,true,None,true,false,true).unwrap();
        assert_eq!(f.alpha[0].1,["A,B","A,B","C\"D","C\"D"]);
        let folder=std::env::temp_dir().join(format!("rustviews-alpha-{}",std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(folder.join("alpha.wf1"),&b).unwrap();
        let run=|commands:&[&str]|crate::execute(&commands.iter().map(|s|s.to_string()).collect::<Vec<_>>(),folder.to_str().unwrap());
        let out=run(&["wfopen(dataonly,alpha,undated) alpha.wf1","pagestruct @date(y) x","series lag=y(-1)"]).unwrap();
        assert_eq!(out,"y,x,rv_unit,lag\n1,\"A,B\",1,NA\n2,\"A,B\",1,1\n1,\"C\"\"D\",2,NA\n2,\"C\"\"D\",2,1\n");
        assert!(run(&["wfopen(dataonly,alpha) alpha.wf1","series x=0"]).is_err());
        std::fs::remove_dir_all(folder).unwrap();
        b[339]=1; // nonzero after NUL
        assert!(parse_page_with_panel(&b,true,None,true,false,true).is_err());
    }
    #[test]
    fn restores_panel_from_numeric_ids_and_calendar_dates(){
        let mut b=fixture(4,1950,1);
        b[192..224].fill(0);b[192..199].copy_from_slice(b"CROSSID");
        b[262..294].fill(0);b[262..268].copy_from_slice(b"DATEID");
        let ids=[1.0_f64,1.,1.,2.];let dates=[711857.0_f64,711947.,712130.,711857.];
        for (i,v) in ids.into_iter().enumerate(){b[332+i*8..340+i*8].copy_from_slice(&v.to_le_bytes());}
        for (i,v) in dates.into_iter().enumerate(){b[386+i*8..394+i*8].copy_from_slice(&v.to_le_bytes());}
        let f=parse_page_with_panel(&b,true,None,false,true,false).unwrap();
        let (id,time,index)=f.panel.unwrap();assert_eq!((id.as_str(),time.as_str()),("crossid","rv_period"));
        let series=f.columns.into_iter().collect();
        let lags=crate::arithmetic::evaluate_series("rv_period(-1)",&series,4,Some(&index)).unwrap();
        assert!(lags[0].is_nan()&&lags[2].is_nan()&&lags[3].is_nan());
        assert_eq!(lags[1],7800.);
        // Duplicate unit-period key must fail before any workspace is changed.
        b[386+8..394+8].copy_from_slice(&711857.0_f64.to_le_bytes());
        assert!(parse_page_with_panel(&b,true,None,false,true,false).is_err());
    }
    #[test]
    fn decodes_numeric_series_and_missing_values(){
        let f=parse(&fixture(1,1,0)).unwrap();
        assert_eq!(f.labels,["1","2","3","4"]);
        assert_eq!(f.columns[0].0,"x");
        assert!(f.columns[0].1[2].is_nan());
        assert_eq!(f.columns[1].1,[3.,5.,7.,9.]);
    }
    #[test]
    fn accepts_real_world_nonzero_header_and_name_padding(){
        let mut b=fixture(1,1997,1);
        b[22..24].copy_from_slice(&[0xf7,0x01]);
        // CPU-style directory name with trailing flag after the terminator.
        b[222]=1;
        let f=parse(&b).unwrap();
        assert_eq!(f.labels[0],"1997");
        assert_eq!(f.columns[0].0,"x");
        assert_eq!(f.columns[0].1[0],1.0);
        // Terminator itself must still be present in the file signature.
        b[21]=b'!';
        assert!(parse(&b).is_err());
    }
    #[test]
    fn permits_separate_pointer_after_series_data_pointer(){
        let mut b=fixture(4,2024,3);
        b[188..192].copy_from_slice(&300u32.to_le_bytes());
        let f=parse(&b).unwrap();
        assert_eq!(f.columns[0].1[0],1.0);
        // The actual low 32-bit pointer remains bounds-checked.
        b[184..188].copy_from_slice(&u32::MAX.to_le_bytes());
        assert!(parse(&b).is_err());
    }
    #[test]
    fn selects_linked_pages_using_absolute_offsets(){
        fn extended_page(origin:usize,next:usize,year:u32)->Vec<u8>{
            let mut b=fixture(1,year,1);
            b.splice(144..144,[0;8]); // extended header and next-page pointer
            b[80..88].copy_from_slice(&((origin+152) as u64).to_le_bytes());
            b[144..148].copy_from_slice(&(next as u32).to_le_bytes());
            for j in 0..2 {
                let pos=178+70*j+14;
                let old=u32at(&b,pos).unwrap();
                b[pos..pos+4].copy_from_slice(&((origin+old+8) as u32).to_le_bytes());
            }
            b
        }
        let next=extended_page(0,0,2000).len();
        let mut b=extended_page(0,next,2000);
        b.extend(extended_page(next,0,2020));
        assert!(parse(&b).err().unwrap().contains("pages"));
        assert_eq!(parse_page(&b,true,None,false).unwrap().labels[0],"2000");
        assert_eq!(parse_page(&b,false,Some(2),false).unwrap().labels[0],"2020");
        assert_eq!(parse_page(&b,true,Some(2),true).unwrap().labels[0],"1");
        assert!(parse_page(&b,false,Some(3),false).is_err());
        let mut cross=b.clone();
        cross[192..196].copy_from_slice(&((next+318) as u32).to_le_bytes());
        assert!(parse_page(&cross,true,Some(1),false).is_err());
        b[144..148].copy_from_slice(&7u32.to_le_bytes());
        assert!(parse_page(&b,true,Some(2),false).is_err());
    }
    #[test]
    fn dated_labels_roll_over(){
        assert_eq!(parse(&fixture(4,2024,3)).unwrap().labels,["2024q3","2024q4","2025q1","2025q2"]);
        assert_eq!(parse(&fixture(12,2024,11)).unwrap().labels,["2024m11","2024m12","2025m1","2025m2"]);
        assert_eq!(parse(&fixture(1,1999,0)).unwrap().labels,["1999","2000","2001","2002"]);
        assert!(parse(&fixture(4,2024,0)).is_err());
        assert!(parse(&fixture(52,2024,1)).is_err());
    }
    #[test]
    fn rejects_truncation_and_invalid_records(){
        let original=fixture(1,1,0);
        for size in 0..original.len(){assert!(parse(&original[..size]).is_err());}
        for (p,value) in [(184,255),(232,7),(246,0),(250,0),(254,0),(310,0),(140,255)] {
            let mut b=original.clone();b[p]=value;
            assert!(parse(&b).is_err(),"{p}");
        }
        let mut duplicate=original.clone();duplicate[262]=b'X';
        assert!(parse(&duplicate).is_err());
        let mut modern=original.clone();modern[..15].copy_from_slice(b"EViews File V01");
        assert!(parse(&modern).err().unwrap().contains("V01"));
    }
    #[test]
    fn wfopen_preserves_date_samples_and_executes_regression(){
        let folder=std::env::temp_dir().join(format!("rustviews-wf1-{}",std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let path=folder.join("sample.wf1");
        std::fs::write(&path,fixture(4,2024,3)).unwrap();
        let result=crate::execute(&["wfopen sample.wf1".into(),"smpl 2024q4 2025q1".into(),"series selected=y".into(),"smpl @all".into(),"equation e.ls y c x".into()],folder.to_str().unwrap());
        std::fs::remove_dir_all(folder).unwrap();
        let output=result.unwrap();
        assert!(output.contains("observations: 3"));
        assert!(output.ends_with("x,y,selected\n1,3,NA\n2,5,5\nNA,7,7\n4,9,NA\n"));
    }
    #[test]
    fn explicit_dataonly_skips_objects_but_not_corrupt_numeric_series(){
        let mut b=fixture(1,1,0);
        b[302..304].copy_from_slice(&3u16.to_le_bytes());
        assert!(parse(&b).is_err());
        let result=parse_with_options(&b,true).unwrap();
        assert_eq!(result.columns.len(),1);
        assert_eq!(result.columns[0].0,"x");
        let mut invalid=fixture(1,1,0);
        invalid[174..176].copy_from_slice(&60u16.to_le_bytes());
        assert!(parse_with_options(&invalid,true).err().unwrap().contains("storage mode"));
        let folder=std::env::temp_dir().join(format!("rustviews-wf1-dataonly-{}",std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(folder.join("objects.wf1"),b).unwrap();
        let output=crate::execute(&["wfopen(dataonly) objects.wf1".into()],folder.to_str().unwrap()).unwrap();
        std::fs::remove_dir_all(folder).unwrap();
        assert_eq!(output,"x\n1\n2\nNA\n4\n");
    }
}
