use std::collections::BTreeMap;

use crate::manipulate::format_pdf_obj;
use crate::parser::{PdfDict, PdfObjId, PdfObject, XrefFormat};

pub fn write_incremental_update(
    orig_bytes: &[u8],
    orig_startxref: usize,
    xref_format: XrefFormat,
    modified_objects: &BTreeMap<PdfObjId, PdfObject>,
    orig_trailer: &PdfDict,
    max_obj_id: u32,
) -> Vec<u8> {
    let mut out = orig_bytes.to_vec();
    if !out.ends_with(b"\n") {
        out.push(b'\n');
    }

    let mut offsets: BTreeMap<u32, (u16, usize)> = BTreeMap::new();
    for (&(obj_num, gen_num), obj) in modified_objects {
        offsets.insert(obj_num, (gen_num, out.len()));
        out.extend_from_slice(format!("{obj_num} {gen_num} obj\n").as_bytes());
        format_pdf_obj(obj, &mut out);
        out.extend_from_slice(b"\nendobj\n");
    }

    let highest_id = offsets
        .keys()
        .copied()
        .max()
        .unwrap_or(0)
        .max(max_obj_id);

    match xref_format {
        XrefFormat::Stream => {
            let xref_obj_num = highest_id + 1;
            let xref_offset = out.len();
            let size = xref_obj_num + 1;

            let mut index_arr: Vec<PdfObject> = Vec::new();
            let mut stream_data: Vec<u8> = Vec::new();

            for (&obj_num, &(gen_num, off)) in &offsets {
                index_arr.push(PdfObject::Int(i64::from(obj_num)));
                index_arr.push(PdfObject::Int(1));
                stream_data.push(1);
                stream_data.extend_from_slice(&(off as u32).to_be_bytes());
                stream_data.extend_from_slice(&gen_num.to_be_bytes());
            }
            index_arr.push(PdfObject::Int(i64::from(xref_obj_num)));
            index_arr.push(PdfObject::Int(1));
            stream_data.push(1);
            stream_data.extend_from_slice(&(xref_offset as u32).to_be_bytes());
            stream_data.extend_from_slice(&0u16.to_be_bytes());

            let mut xdict = BTreeMap::new();
            xdict.insert("Type".to_string(), PdfObject::Name("XRef".to_string()));
            xdict.insert("Size".to_string(), PdfObject::Int(i64::from(size)));
            xdict.insert("Prev".to_string(), PdfObject::Int(orig_startxref as i64));
            xdict.insert(
                "W".to_string(),
                PdfObject::Array(vec![
                    PdfObject::Int(1),
                    PdfObject::Int(4),
                    PdfObject::Int(2),
                ]),
            );
            xdict.insert("Index".to_string(), PdfObject::Array(index_arr));
            if let Some(root) = orig_trailer.get("Root") {
                xdict.insert("Root".to_string(), root.clone());
            }
            if let Some(info) = orig_trailer.get("Info") {
                xdict.insert("Info".to_string(), info.clone());
            }

            out.extend_from_slice(format!("{xref_obj_num} 0 obj\n").as_bytes());
            format_pdf_obj(
                &PdfObject::Stream {
                    dict: xdict,
                    data: stream_data,
                },
                &mut out,
            );
            out.extend_from_slice(b"\nendobj\n");
            out.extend_from_slice(format!("startxref\n{xref_offset}\n%%EOF\n").as_bytes());
        }
        XrefFormat::Table | XrefFormat::None => {
            let xref_offset = out.len();
            out.extend_from_slice(b"xref\n");
            if offsets.is_empty() {
                out.extend_from_slice(b"0 1\n0000000000 65535 f \n");
            } else {
                for (&obj_num, &(gen_num, off)) in &offsets {
                    out.extend_from_slice(format!("{obj_num} 1\n").as_bytes());
                    out.extend_from_slice(format!("{off:010} {gen_num:05} n \n").as_bytes());
                }
            }
            let mut t = orig_trailer.clone();
            t.insert("Size".to_string(), PdfObject::Int(i64::from(highest_id + 1)));
            t.insert("Prev".to_string(), PdfObject::Int(orig_startxref as i64));
            out.extend_from_slice(b"trailer\n");
            format_pdf_obj(&PdfObject::Dict(t), &mut out);
            out.extend_from_slice(format!("\nstartxref\n{xref_offset}\n%%EOF\n").as_bytes());
        }
    }

    out
}
