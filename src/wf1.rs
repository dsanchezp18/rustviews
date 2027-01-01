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
pub fn open(path: &Path, data_only: bool) -> Result<Imported,String> {
    let file=std::fs::File::open(path).map_err(|e|format!("cannot read WF1: {e}"))?;
    let mut b=Vec::new();
    file.take((MAX_BYTES+1) as u64).read_to_end(&mut b).map_err(|e|format!("cannot read WF1: {e}"))?;
    parse_with_options(&b,data_only)
}
#[cfg(test)]
fn parse(b: &[u8]) -> Result<Imported,String> {parse_with_options(b,false)}
fn parse_with_options(b: &[u8],data_only:bool) -> Result<Imported,String> {
    if b.len()>MAX_BYTES {return Err("WF1 exceeds 128 MiB import limit".into());}
    if b.starts_with(b"EViews File V01") {
        return Err("newer EViews WF1 (V01) is not yet supported; export CSV or supply a legacy MicroTSP workfile".into());
    }
    // Real MicroTSP exports may populate the two bytes after the NUL.
    if !b.starts_with(b"New MicroTSP Workfile\0") {
        return Err("not a recognized legacy EViews WF1 file".into());
    }
    let n=u32at(b,140)?;
    let count=u32at(b,114)?.checked_sub(1).ok_or("invalid WF1 object count")?;
    if n==0 || n>MAX_OBSERVATIONS || count==0 || count>4096 || n.checked_mul(count).is_none_or(|x|x>MAX_CELLS) {
        return Err("WF1 observation/object count exceeds import limits".into());
    }
    let freq=u16at(b,124)?;
    let start=u32at(b,128)?;
    // Cottrell's corrected location for quarterly/monthly first period.
    let sub=if freq==1 {1} else {u16at(b,132)?};
    let labels=date_labels(freq,start,sub,n)?;
    let base=offset(b,80)?.checked_add(26).ok_or("WF1 directory offset overflow")?;
    let end=base.checked_add(70*count).ok_or("WF1 directory overflow")?;
    if base<144 || end>b.len() {return Err("invalid WF1 directory bounds".into());}
    let mut seen=HashSet::new();
    let mut spans=Vec::new();
    let mut columns=Vec::new();
    let mut skipped=Vec::new();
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
        if data<end || record_len!=required || payload_len!=n*8 || data_end>b.len() || u32at(b,data)?!=n {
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
    if columns.is_empty() {return Err("WF1 has no numeric series".into());}
    if !skipped.is_empty(){eprintln!("WF1 non-series objects not imported: {}",skipped.join(", "));}
    Ok(Imported{labels,columns})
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
