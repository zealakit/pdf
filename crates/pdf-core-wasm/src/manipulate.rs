use std::collections::{BTreeMap, BTreeSet, VecDeque};

use pdf_common::error::{PdfDomain, PdfWasmError};
use serde::Deserialize;
use serde_json::json;

use crate::decrypt::require_permission;
use crate::parser::{PdfDict, PdfObjId, PdfObject};
use crate::store::PdfDocContext;

#[derive(Debug, Clone, Deserialize)]
#[serde(untagged)]
pub enum PageRangeSpec {
    Single(usize),
    Range { from: usize, to: usize },
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SplitOpts {
    pub ranges: Vec<PageRangeSpec>,
    pub preserve_outline: Option<bool>,
    pub strip_dangerous_actions: Option<bool>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MergeOpts {
    pub form_conflict_policy: Option<String>,
    pub bookmark_titles: Option<Vec<String>>,
    pub strip_dangerous_actions: Option<bool>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReorderOpts {
    pub order: Vec<usize>,
    pub strip_dangerous_actions: Option<bool>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RotateEntry {
    pub page_index: usize,
    pub degrees: i32,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RotateOpts {
    pub rotations: Vec<RotateEntry>,
    pub strip_dangerous_actions: Option<bool>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InsertBlankOpts {
    pub after_page_index: Option<usize>,
    pub count: Option<usize>,
    pub width_pt: Option<f64>,
    pub height_pt: Option<f64>,
    pub strip_dangerous_actions: Option<bool>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DeletePagesOpts {
    pub pages: Vec<usize>,
    pub strip_dangerous_actions: Option<bool>,
}

const DANGEROUS_KEYS: &[&str] = &[
    "JS",
    "JavaScript",
    "AA",
    "OpenAction",
    "Launch",
    "SubmitForm",
    "ImportData",
    "GoToR",
    "RichMedia",
];

const DANGEROUS_ACTION_SUBTYPES: &[&str] = &[
    "JavaScript",
    "Launch",
    "SubmitForm",
    "ImportData",
    "GoToR",
    "RichMedia",
];

fn sanitize_object(obj: &mut PdfObject) {
    match obj {
        PdfObject::Array(arr) => {
            for item in arr {
                sanitize_object(item);
            }
        }
        PdfObject::Dict(dict) | PdfObject::Stream { dict, .. } => {
            for &k in DANGEROUS_KEYS {
                dict.remove(k);
            }
            if let Some(a_obj) = dict.get("A") {
                if let Some(adict) = a_obj.as_dict() {
                    if let Some(s) = adict.get("S").and_then(PdfObject::as_name) {
                        if DANGEROUS_ACTION_SUBTYPES.contains(&s) {
                            dict.remove("A");
                        }
                    }
                }
            }
            if let Some(PdfObject::Dict(names)) = dict.get_mut("Names") {
                names.remove("JavaScript");
            }
            for val in dict.values_mut() {
                sanitize_object(val);
            }
        }
        _ => {}
    }
}

pub fn strip_dangerous_actions(objects: &mut BTreeMap<PdfObjId, PdfObject>, trailer: &PdfDict) {
    let mut dangerous_action_ids: BTreeSet<PdfObjId> = BTreeSet::new();
    for (&id, obj) in objects.iter() {
        if let Some(d) = obj.as_dict() {
            if let Some(s) = d.get("S").and_then(PdfObject::as_name) {
                if DANGEROUS_ACTION_SUBTYPES.contains(&s) {
                    dangerous_action_ids.insert(id);
                }
            }
            if d.contains_key("JS") || d.contains_key("JavaScript") {
                dangerous_action_ids.insert(id);
            }
        }
    }

    for id in &dangerous_action_ids {
        objects.remove(id);
    }

    for obj in objects.values_mut() {
        sanitize_object(obj);
        if let Some(dict) = match obj {
            PdfObject::Dict(d) | PdfObject::Stream { dict: d, .. } => Some(d),
            _ => None,
        } {
            if let Some(PdfObject::Ref(o, g)) = dict.get("A") {
                if dangerous_action_ids.contains(&(*o, *g)) {
                    dict.remove("A");
                }
            }
            if let Some(PdfObject::Ref(o, g)) = dict.get("OpenAction") {
                if dangerous_action_ids.contains(&(*o, *g)) {
                    dict.remove("OpenAction");
                }
            }
        }
    }

    if let Some(PdfObject::Ref(ro, rg)) = trailer.get("Root") {
        if let Some(PdfObject::Dict(cat)) = objects.get_mut(&(*ro, *rg)) {
            cat.remove("OpenAction");
            cat.remove("AA");
        }
    }
}

fn write_escaped_pdf_name(name: &str, out: &mut Vec<u8>) {
    out.push(b'/');
    for &b in name.as_bytes() {
        let needs_escape = b <= 0x20
            || b >= 0x7F
            || matches!(
                b,
                b'#' | b'(' | b')' | b'<' | b'>' | b'[' | b']' | b'{' | b'}' | b'/' | b'%'
            );
        if needs_escape {
            out.extend_from_slice(format!("#{b:02X}").as_bytes());
        } else {
            out.push(b);
        }
    }
}

pub fn format_pdf_obj(obj: &PdfObject, out: &mut Vec<u8>) {
    match obj {
        PdfObject::Null => out.extend_from_slice(b"null"),
        PdfObject::Bool(b) => out.extend_from_slice(if *b { b"true" } else { b"false" }),
        PdfObject::Int(i) => out.extend_from_slice(i.to_string().as_bytes()),
        PdfObject::Real(r) => {
            let s = format!("{r:.4}");
            let trimmed = s.trim_end_matches('0').trim_end_matches('.');
            out.extend_from_slice(if trimmed.is_empty() { b"0" } else { trimmed.as_bytes() });
        }
        PdfObject::Name(n) => {
            write_escaped_pdf_name(n, out);
        }
        PdfObject::Str(bytes) => {
            out.push(b'<');
            for b in bytes {
                out.extend_from_slice(format!("{b:02X}").as_bytes());
            }
            out.push(b'>');
        }
        PdfObject::Array(arr) => {
            out.push(b'[');
            for (idx, item) in arr.iter().enumerate() {
                if idx > 0 {
                    out.push(b' ');
                }
                format_pdf_obj(item, out);
            }
            out.push(b']');
        }
        PdfObject::Dict(dict) => {
            out.extend_from_slice(b"<< ");
            for (k, v) in dict {
                write_escaped_pdf_name(k, out);
                out.push(b' ');
                format_pdf_obj(v, out);
                out.push(b' ');
            }
            out.extend_from_slice(b">>");
        }
        PdfObject::Stream { dict, data } => {
            let mut d = dict.clone();
            d.insert("Length".to_string(), PdfObject::Int(data.len() as i64));
            format_pdf_obj(&PdfObject::Dict(d), out);
            out.extend_from_slice(b"\nstream\n");
            out.extend_from_slice(data);
            out.extend_from_slice(b"\nendstream");
        }
        PdfObject::Ref(o, g) => {
            out.extend_from_slice(format!("{o} {g} R").as_bytes());
        }
    }
}

pub fn serialize_pdf(objects: &BTreeMap<PdfObjId, PdfObject>, trailer: &PdfDict) -> Vec<u8> {
    serialize_pdf_inner(objects, trailer, false)
}

pub fn serialize_pdf_preserving_encrypt(
    objects: &BTreeMap<PdfObjId, PdfObject>,
    trailer: &PdfDict,
) -> Vec<u8> {
    serialize_pdf_inner(objects, trailer, true)
}

fn serialize_pdf_inner(
    objects: &BTreeMap<PdfObjId, PdfObject>,
    trailer: &PdfDict,
    keep_encrypt: bool,
) -> Vec<u8> {
    let mut out = Vec::new();
    out.extend_from_slice(b"%PDF-1.7\n%\xE2\xE3\xCF\xD3\n");

    let max_id = objects.keys().map(|(o, _)| *o).max().unwrap_or(0);
    let mut offsets: BTreeMap<u32, usize> = BTreeMap::new();
    for (&(obj_num, gen_num), obj) in objects {
        offsets.insert(obj_num, out.len());
        out.extend_from_slice(format!("{obj_num} {gen_num} obj\n").as_bytes());
        format_pdf_obj(obj, &mut out);
        out.extend_from_slice(b"\nendobj\n");
    }

    let xref_offset = out.len();
    out.extend_from_slice(format!("xref\n0 {}\n0000000000 65535 f \n", max_id + 1).as_bytes());
    for i in 1..=max_id {
        if let Some(off) = offsets.get(&i) {
            out.extend_from_slice(format!("{off:010} 00000 n \n").as_bytes());
        } else {
            out.extend_from_slice(b"0000000000 65535 f \n");
        }
    }

    let mut t = trailer.clone();
    t.insert("Size".to_string(), PdfObject::Int((max_id + 1) as i64));
    t.remove("Prev");
    if !keep_encrypt {
        t.remove("Encrypt");
    }
    t.remove("XRefStm");

    out.extend_from_slice(b"trailer\n");
    format_pdf_obj(&PdfObject::Dict(t), &mut out);
    out.extend_from_slice(format!("\nstartxref\n{xref_offset}\n%%EOF\n").as_bytes());
    out
}

fn collect_refs(obj: &PdfObject, skip_parent: bool, out: &mut Vec<PdfObjId>) {
    match obj {
        PdfObject::Ref(o, g) => out.push((*o, *g)),
        PdfObject::Array(arr) => {
            for item in arr {
                collect_refs(item, false, out);
            }
        }
        PdfObject::Dict(dict) | PdfObject::Stream { dict, .. } => {
            for (k, v) in dict {
                if skip_parent && k == "Parent" {
                    continue;
                }
                collect_refs(v, false, out);
            }
        }
        _ => {}
    }
}

/// Remove all objects not reachable from trailer `/Root` or `/Info`.
pub fn gc_unreachable_objects(objects: &mut BTreeMap<PdfObjId, PdfObject>, trailer: &PdfDict) {
    let mut visited: BTreeSet<PdfObjId> = BTreeSet::new();
    let mut queue: VecDeque<PdfObjId> = VecDeque::new();
    for key in ["Root", "Info"] {
        if let Some(id) = trailer.get(key).and_then(PdfObject::as_ref) {
            if visited.insert(id) {
                queue.push_back(id);
            }
        }
    }
    if visited.is_empty() {
        return;
    }
    while let Some(id) = queue.pop_front() {
        if let Some(obj) = objects.get(&id) {
            let mut refs = Vec::new();
            collect_refs(obj, false, &mut refs);
            for r in refs {
                if visited.insert(r) {
                    queue.push_back(r);
                }
            }
        }
    }
    objects.retain(|id, _| visited.contains(id));
}

fn rewrite_refs_in_obj(obj: &mut PdfObject, map: &BTreeMap<PdfObjId, PdfObjId>) {
    match obj {
        PdfObject::Ref(o, g) => {
            if let Some(&(no, ng)) = map.get(&(*o, *g)) {
                *o = no;
                *g = ng;
            }
        }
        PdfObject::Array(arr) => {
            for item in arr {
                rewrite_refs_in_obj(item, map);
            }
        }
        PdfObject::Dict(dict) | PdfObject::Stream { dict, .. } => {
            for val in dict.values_mut() {
                rewrite_refs_in_obj(val, map);
            }
        }
        _ => {}
    }
}

fn expand_split_ranges(ranges: &[PageRangeSpec], page_count: usize) -> Result<Vec<usize>, PdfWasmError> {
    if ranges.is_empty() {
        return Err(PdfWasmError::page_out_of_range(0, page_count));
    }
    let mut indices = Vec::new();
    for spec in ranges {
        match spec {
            PageRangeSpec::Single(p) => {
                if *p >= page_count {
                    return Err(PdfWasmError::page_out_of_range(*p, page_count));
                }
                indices.push(*p);
            }
            PageRangeSpec::Range { from, to } => {
                if *from >= page_count || *to >= page_count || from > to {
                    return Err(PdfWasmError::page_out_of_range((*to).max(*from), page_count));
                }
                for p in *from..=*to {
                    indices.push(p);
                }
            }
        }
    }
    Ok(indices)
}

pub fn split_pdf(ctx: &PdfDocContext, opts: &SplitOpts) -> Result<Vec<u8>, PdfWasmError> {
    require_permission(&ctx.security, |p| p.can_assemble, "splitPdf")?;
    let model = &ctx.document;
    let selected = expand_split_ranges(&opts.ranges, model.pages.len())?;

    // Reachability BFS strictly from selected pages + catalog (excluding unselected pages & Parent back-edges)
    let mut visited: BTreeSet<PdfObjId> = BTreeSet::new();
    let mut queue: VecDeque<PdfObjId> = VecDeque::new();
    for &pidx in &selected {
        let pid = model.pages[pidx].obj_id;
        if visited.insert(pid) {
            queue.push_back(pid);
        }
    }

    while let Some(id) = queue.pop_front() {
        if let Some(obj) = model.get_obj(id) {
            let mut refs = Vec::new();
            collect_refs(obj, true, &mut refs);
            for r in refs {
                if visited.insert(r) {
                    queue.push_back(r);
                }
            }
        }
    }

    // Map reachable objects to fresh IDs starting at 3 (1 = Catalog, 2 = Pages)
    let mut id_map: BTreeMap<PdfObjId, PdfObjId> = BTreeMap::new();
    for (next_id, &old_id) in (3u32..).zip(visited.iter()) {
        id_map.insert(old_id, (next_id, 0));
    }

    let mut new_objects: BTreeMap<PdfObjId, PdfObject> = BTreeMap::new();
    let mut kids = Vec::with_capacity(selected.len());
    for &pidx in &selected {
        let old_pid = model.pages[pidx].obj_id;
        let new_pid = id_map[&old_pid];
        kids.push(PdfObject::Ref(new_pid.0, new_pid.1));
    }

    for &old_id in &visited {
        if let Some(obj) = model.get_obj(old_id) {
            let mut cloned = obj.clone();
            rewrite_refs_in_obj(&mut cloned, &id_map);
            if selected.iter().any(|&idx| model.pages[idx].obj_id == old_id) {
                if let PdfObject::Dict(ref mut d) = cloned {
                    d.insert("Parent".to_string(), PdfObject::Ref(2, 0));
                }
            }
            new_objects.insert(id_map[&old_id], cloned);
        }
    }

    let mut pages_dict = BTreeMap::new();
    pages_dict.insert("Type".to_string(), PdfObject::Name("Pages".to_string()));
    pages_dict.insert("Kids".to_string(), PdfObject::Array(kids));
    pages_dict.insert("Count".to_string(), PdfObject::Int(selected.len() as i64));
    new_objects.insert((2, 0), PdfObject::Dict(pages_dict));

    let mut cat_dict = BTreeMap::new();
    cat_dict.insert("Type".to_string(), PdfObject::Name("Catalog".to_string()));
    cat_dict.insert("Pages".to_string(), PdfObject::Ref(2, 0));
    new_objects.insert((1, 0), PdfObject::Dict(cat_dict));

    let mut trailer = BTreeMap::new();
    trailer.insert("Root".to_string(), PdfObject::Ref(1, 0));

    if opts.strip_dangerous_actions.unwrap_or(true) {
        strip_dangerous_actions(&mut new_objects, &trailer);
    }

    Ok(serialize_pdf(&new_objects, &trailer))
}

pub fn merge_pdfs(contexts: &[&PdfDocContext], opts: &MergeOpts) -> Result<Vec<u8>, PdfWasmError> {
    if contexts.is_empty() {
        return Err(PdfWasmError::new(
            "PDF1006_INVALID_TOOL_ARGS",
            PdfDomain::Manipulate,
            true,
            "mergePdfs requires at least one document.",
            json!({}),
        ));
    }
    for ctx in contexts {
        require_permission(&ctx.security, |p| p.can_assemble, "mergePdfs")?;
    }

    let policy = opts.form_conflict_policy.as_deref().unwrap_or("rename");
    let mut new_objects: BTreeMap<PdfObjId, PdfObject> = BTreeMap::new();
    let mut next_id = 3u32;
    let mut all_page_refs: Vec<PdfObject> = Vec::new();
    let mut merged_fields: Vec<PdfObject> = Vec::new();
    let mut outline_roots: Vec<(String, PdfObjId)> = Vec::new();

    for (doc_idx, ctx) in contexts.iter().enumerate() {
        let model = &ctx.document;
        let mut id_map: BTreeMap<PdfObjId, PdfObjId> = BTreeMap::new();
        for &old_id in model.objects.keys() {
            id_map.insert(old_id, (next_id, 0));
            next_id += 1;
        }

        // Collect AcroForm field IDs for this doc
        let mut doc_fields: Vec<PdfObjId> = Vec::new();
        if let Some(root_dict) = model.trailer.get("Root").and_then(|o| model.resolve_dict(o)) {
            if let Some(acro) = root_dict.get("AcroForm").and_then(|o| model.resolve_dict(o)) {
                if let Some(fields) = acro.get("Fields").and_then(|o| model.resolve(o).as_array()) {
                    for f in fields {
                        if let Some(fid) = f.as_ref() {
                            doc_fields.push(fid);
                        }
                    }
                }
            }
        }

        for (&old_id, obj) in &model.objects {
            let mut cloned = obj.clone();
            rewrite_refs_in_obj(&mut cloned, &id_map);

            if doc_fields.contains(&old_id) && policy == "rename" {
                if let PdfObject::Dict(ref mut d) = cloned {
                    if let Some(PdfObject::Str(t_bytes)) = d.get("T").cloned() {
                        let orig = String::from_utf8_lossy(&t_bytes);
                        let renamed = format!("doc{doc_idx}__{orig}");
                        d.insert("T".to_string(), PdfObject::Str(renamed.into_bytes()));
                    }
                }
            }

            new_objects.insert(id_map[&old_id], cloned);
        }

        for p in &model.pages {
            let new_pid = id_map[&p.obj_id];
            if let Some(PdfObject::Dict(ref mut pd)) = new_objects.get_mut(&new_pid) {
                pd.insert("Parent".to_string(), PdfObject::Ref(2, 0));
                if policy == "flatten" {
                    pd.remove("Annots");
                }
            }
            all_page_refs.push(PdfObject::Ref(new_pid.0, new_pid.1));
        }

        if policy != "flatten" {
            for fid in doc_fields {
                let nfid = id_map[&fid];
                merged_fields.push(PdfObject::Ref(nfid.0, nfid.1));
            }
        }

        if let Some(ref titles) = opts.bookmark_titles {
            if let Some(title) = titles.get(doc_idx) {
                if let Some(first_page) = model.pages.first() {
                    let target = id_map[&first_page.obj_id];
                    outline_roots.push((title.clone(), target));
                }
            }
        }
    }

    let mut pages_dict = BTreeMap::new();
    pages_dict.insert("Type".to_string(), PdfObject::Name("Pages".to_string()));
    pages_dict.insert("Count".to_string(), PdfObject::Int(all_page_refs.len() as i64));
    pages_dict.insert("Kids".to_string(), PdfObject::Array(all_page_refs));
    new_objects.insert((2, 0), PdfObject::Dict(pages_dict));

    let mut cat_dict = BTreeMap::new();
    cat_dict.insert("Type".to_string(), PdfObject::Name("Catalog".to_string()));
    cat_dict.insert("Pages".to_string(), PdfObject::Ref(2, 0));

    if !merged_fields.is_empty() {
        let acro_id = (next_id, 0);
        next_id += 1;
        let mut acro_dict = BTreeMap::new();
        acro_dict.insert("Fields".to_string(), PdfObject::Array(merged_fields));
        new_objects.insert(acro_id, PdfObject::Dict(acro_dict));
        cat_dict.insert("AcroForm".to_string(), PdfObject::Ref(acro_id.0, acro_id.1));
    }

    if !outline_roots.is_empty() {
        let outlines_id = (next_id, 0);
        next_id += 1;
        let first_item_id = next_id;
        let count = outline_roots.len() as u32;
        for (i, (title, page_id)) in outline_roots.into_iter().enumerate() {
            let item_id = (first_item_id + i as u32, 0);
            let mut item = BTreeMap::new();
            item.insert("Title".to_string(), PdfObject::Str(title.into_bytes()));
            item.insert("Parent".to_string(), PdfObject::Ref(outlines_id.0, 0));
            item.insert(
                "Dest".to_string(),
                PdfObject::Array(vec![
                    PdfObject::Ref(page_id.0, page_id.1),
                    PdfObject::Name("Fit".to_string()),
                ]),
            );
            if i + 1 < count as usize {
                item.insert("Next".to_string(), PdfObject::Ref(item_id.0 + 1, 0));
            }
            if i > 0 {
                item.insert("Prev".to_string(), PdfObject::Ref(item_id.0 - 1, 0));
            }
            new_objects.insert(item_id, PdfObject::Dict(item));
        }
        let mut outlines_dict = BTreeMap::new();
        outlines_dict.insert("Type".to_string(), PdfObject::Name("Outlines".to_string()));
        outlines_dict.insert("First".to_string(), PdfObject::Ref(first_item_id, 0));
        outlines_dict.insert("Last".to_string(), PdfObject::Ref(first_item_id + count - 1, 0));
        outlines_dict.insert("Count".to_string(), PdfObject::Int(i64::from(count)));
        new_objects.insert(outlines_id, PdfObject::Dict(outlines_dict));
        cat_dict.insert("Outlines".to_string(), PdfObject::Ref(outlines_id.0, 0));
    }

    new_objects.insert((1, 0), PdfObject::Dict(cat_dict));
    let mut trailer = BTreeMap::new();
    trailer.insert("Root".to_string(), PdfObject::Ref(1, 0));

    if opts.strip_dangerous_actions.unwrap_or(true) {
        strip_dangerous_actions(&mut new_objects, &trailer);
    }

    Ok(serialize_pdf(&new_objects, &trailer))
}

fn clone_document_for_mutation(ctx: &PdfDocContext) -> (BTreeMap<PdfObjId, PdfObject>, PdfDict, PdfObjId) {
    let model = &ctx.document;
    let objects = model.objects.clone();
    let trailer = model.trailer.clone();
    let root_id = trailer
        .get("Root")
        .and_then(PdfObject::as_ref)
        .unwrap_or((1, 0));
    let pages_id = objects
        .get(&root_id)
        .and_then(PdfObject::as_dict)
        .and_then(|d| d.get("Pages"))
        .and_then(PdfObject::as_ref)
        .unwrap_or((2, 0));
    (objects, trailer, pages_id)
}

pub fn reorder_pages(ctx: &PdfDocContext, opts: &ReorderOpts) -> Result<Vec<u8>, PdfWasmError> {
    require_permission(&ctx.security, |p| p.can_assemble, "reorderPages")?;
    let page_count = ctx.document.pages.len();
    for &idx in &opts.order {
        if idx >= page_count {
            return Err(PdfWasmError::page_out_of_range(idx, page_count));
        }
    }
    let (mut objects, trailer, pages_id) = clone_document_for_mutation(ctx);
    let kids: Vec<PdfObject> = opts
        .order
        .iter()
        .map(|&idx| {
            let pid = ctx.document.pages[idx].obj_id;
            PdfObject::Ref(pid.0, pid.1)
        })
        .collect();
    if let Some(PdfObject::Dict(ref mut pd)) = objects.get_mut(&pages_id) {
        pd.insert("Kids".to_string(), PdfObject::Array(kids));
        pd.insert("Count".to_string(), PdfObject::Int(opts.order.len() as i64));
    }
    if opts.strip_dangerous_actions.unwrap_or(true) {
        strip_dangerous_actions(&mut objects, &trailer);
    }
    Ok(serialize_pdf(&objects, &trailer))
}

pub fn rotate_pages(ctx: &PdfDocContext, opts: &RotateOpts) -> Result<Vec<u8>, PdfWasmError> {
    require_permission(&ctx.security, |p| p.can_assemble, "rotatePages")?;
    let page_count = ctx.document.pages.len();
    for entry in &opts.rotations {
        if entry.page_index >= page_count {
            return Err(PdfWasmError::page_out_of_range(entry.page_index, page_count));
        }
    }
    let (mut objects, trailer, _) = clone_document_for_mutation(ctx);
    for entry in &opts.rotations {
        let page = &ctx.document.pages[entry.page_index];
        let next_rot = (i32::from(page.rotation) + entry.degrees).rem_euclid(360);
        if let Some(PdfObject::Dict(ref mut pd)) = objects.get_mut(&page.obj_id) {
            pd.insert("Rotate".to_string(), PdfObject::Int(i64::from(next_rot)));
        }
    }
    if opts.strip_dangerous_actions.unwrap_or(true) {
        strip_dangerous_actions(&mut objects, &trailer);
    }
    Ok(serialize_pdf(&objects, &trailer))
}

pub fn insert_blank_pages(
    ctx: &PdfDocContext,
    opts: &InsertBlankOpts,
) -> Result<Vec<u8>, PdfWasmError> {
    require_permission(&ctx.security, |p| p.can_assemble, "insertBlankPages")?;
    let page_count = ctx.document.pages.len();
    let after = opts.after_page_index.unwrap_or(page_count.saturating_sub(1));
    if page_count > 0 && after >= page_count {
        return Err(PdfWasmError::page_out_of_range(after, page_count));
    }
    let insert_count = opts.count.unwrap_or(1).max(1);
    let w = opts.width_pt.unwrap_or(612.0);
    let h = opts.height_pt.unwrap_or(792.0);

    let (mut objects, trailer, pages_id) = clone_document_for_mutation(ctx);
    let base_id = objects.keys().map(|(o, _)| *o).max().unwrap_or(2) + 1;
    let mut kids: Vec<PdfObject> = ctx
        .document
        .pages
        .iter()
        .map(|p| PdfObject::Ref(p.obj_id.0, p.obj_id.1))
        .collect();

    let insert_pos = if kids.is_empty() { 0 } else { (after + 1).min(kids.len()) };
    for (next_id, i) in (base_id..).zip(0..insert_count) {
        let blank_id = (next_id, 0);
        let mut pdict = BTreeMap::new();
        pdict.insert("Type".to_string(), PdfObject::Name("Page".to_string()));
        pdict.insert("Parent".to_string(), PdfObject::Ref(pages_id.0, pages_id.1));
        pdict.insert(
            "MediaBox".to_string(),
            PdfObject::Array(vec![
                PdfObject::Int(0),
                PdfObject::Int(0),
                PdfObject::Real(w),
                PdfObject::Real(h),
            ]),
        );
        objects.insert(blank_id, PdfObject::Dict(pdict));
        kids.insert(insert_pos + i, PdfObject::Ref(blank_id.0, 0));
    }
    if let Some(PdfObject::Dict(ref mut pd)) = objects.get_mut(&pages_id) {
        pd.insert("Kids".to_string(), PdfObject::Array(kids.clone()));
        pd.insert("Count".to_string(), PdfObject::Int(kids.len() as i64));
    }
    if opts.strip_dangerous_actions.unwrap_or(true) {
        strip_dangerous_actions(&mut objects, &trailer);
    }
    Ok(serialize_pdf(&objects, &trailer))
}

pub fn delete_pages(ctx: &PdfDocContext, opts: &DeletePagesOpts) -> Result<Vec<u8>, PdfWasmError> {
    require_permission(&ctx.security, |p| p.can_assemble, "deletePages")?;
    let page_count = ctx.document.pages.len();
    for &idx in &opts.pages {
        if idx >= page_count {
            return Err(PdfWasmError::page_out_of_range(idx, page_count));
        }
    }
    let del_set: BTreeSet<usize> = opts.pages.iter().copied().collect();
    let keep_ranges: Vec<PageRangeSpec> = (0..page_count)
        .filter(|idx| !del_set.contains(idx))
        .map(PageRangeSpec::Single)
        .collect();
    split_pdf(
        ctx,
        &SplitOpts {
            ranges: keep_ranges,
            preserve_outline: Some(false),
            strip_dangerous_actions: opts.strip_dangerous_actions,
        },
    )
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SetMetadataOpts {
    pub title: Option<String>,
    pub author: Option<String>,
    pub subject: Option<String>,
    pub keywords: Option<String>,
    pub creator: Option<String>,
    pub producer: Option<String>,
    pub creation_date: Option<String>,
    pub mod_date: Option<String>,
    pub trapped: Option<String>,
    pub language: Option<String>,
    pub incremental: Option<bool>,
}

fn encode_pdf_text_string(s: &str) -> Vec<u8> {
    if s.is_ascii() {
        s.as_bytes().to_vec()
    } else {
        let mut out = vec![0xFE, 0xFF];
        for u in s.encode_utf16() {
            out.extend_from_slice(&u.to_be_bytes());
        }
        out
    }
}

pub fn set_metadata(ctx: &PdfDocContext, opts: &SetMetadataOpts) -> Result<Vec<u8>, PdfWasmError> {
    require_permission(&ctx.security, |p| p.can_modify, "setMetadata")?;
    let incremental = opts.incremental.unwrap_or(false);
    if incremental && ctx.document.repaired {
        return Err(PdfWasmError::new(
            "PDF4006_INCREMENTAL_SAVE_UNSUPPORTED",
            PdfDomain::Manipulate,
            true,
            "Incremental save is unsupported on repaired xref tables.",
            json!({ "reason": "repaired-xref" }),
        ));
    }
    let mut objects = ctx.document.objects.clone();
    let mut trailer = ctx.document.trailer.clone();
    let mut next_id = objects.keys().map(|(o, _)| *o).max().unwrap_or(1) + 1;
    let mut modified_ids: BTreeSet<PdfObjId> = BTreeSet::new();

    let info_id = if let Some(id) = trailer.get("Info").and_then(PdfObject::as_ref) {
        id
    } else {
        let new_id = (next_id, 0);
        next_id += 1;
        objects.insert(new_id, PdfObject::Dict(BTreeMap::new()));
        trailer.insert("Info".to_string(), PdfObject::Ref(new_id.0, 0));
        new_id
    };

    if let Some(PdfObject::Dict(ref mut info)) = objects.get_mut(&info_id) {
        let mut set_str = |k: &str, v: &Option<String>| {
            if let Some(val) = v {
                info.insert(k.to_string(), PdfObject::Str(encode_pdf_text_string(val)));
            }
        };
        set_str("Title", &opts.title);
        set_str("Author", &opts.author);
        set_str("Subject", &opts.subject);
        set_str("Keywords", &opts.keywords);
        set_str("Creator", &opts.creator);
        set_str("Producer", &opts.producer);
        set_str("CreationDate", &opts.creation_date);
        set_str("ModDate", &opts.mod_date);
        if let Some(ref trapped) = opts.trapped {
            let norm = match trapped.as_str() {
                "True" | "true" => "True",
                "False" | "false" => "False",
                _ => "Unknown",
            };
            info.insert("Trapped".to_string(), PdfObject::Name(norm.to_string()));
        }
        modified_ids.insert(info_id);
    }

    if let Some(ref lang) = opts.language {
        if let Some(root_id) = trailer.get("Root").and_then(PdfObject::as_ref) {
            if let Some(PdfObject::Dict(ref mut root)) = objects.get_mut(&root_id) {
                root.insert("Lang".to_string(), PdfObject::Str(encode_pdf_text_string(lang)));
                modified_ids.insert(root_id);
            }
        }
    }

    if incremental {
        let mut mod_map = BTreeMap::new();
        for id in modified_ids {
            if let Some(obj) = objects.get(&id) {
                mod_map.insert(id, obj.clone());
            }
        }
        return Ok(crate::incremental::write_incremental_update(
            &ctx.raw_bytes,
            ctx.document.startxref_offset.unwrap_or(0),
            ctx.document.xref_format,
            &mod_map,
            &trailer,
            next_id,
        ));
    }

    Ok(serialize_pdf(&objects, &trailer))
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EmbedPagePlacement {
    pub source_page_index: usize,
    pub target_page_index: usize,
    pub x_pt: Option<f64>,
    pub y_pt: Option<f64>,
    pub scale: Option<f64>,
    pub rotation: Option<u16>,
    pub opacity: Option<f64>,
    pub layer: Option<String>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EmbedPdfPagesOpts {
    pub placements: Vec<EmbedPagePlacement>,
    pub incremental: Option<bool>,
}

pub fn embed_pdf_pages(
    target_ctx: &PdfDocContext,
    source_ctx: &PdfDocContext,
    opts: &EmbedPdfPagesOpts,
) -> Result<Vec<u8>, PdfWasmError> {
    require_permission(&target_ctx.security, |p| p.can_modify, "embedPdfPages")?;
    let incremental = opts.incremental.unwrap_or(false);
    if incremental && target_ctx.document.repaired {
        return Err(PdfWasmError::new(
            "PDF4006_INCREMENTAL_SAVE_UNSUPPORTED",
            PdfDomain::Manipulate,
            true,
            "Incremental save is unsupported on repaired xref tables.",
            json!({ "reason": "repaired-xref" }),
        ));
    }
    let mut objects = target_ctx.document.objects.clone();
    let trailer = target_ctx.document.trailer.clone();
    let mut next_id = objects.keys().map(|(o, _)| *o).max().unwrap_or(1) + 1;
    let mut total_decompressed = 0usize;
    let mut modified_ids: BTreeSet<PdfObjId> = BTreeSet::new();
    let mut cached_forms: BTreeMap<usize, PdfObjId> = BTreeMap::new();

    for (idx, p) in opts.placements.iter().enumerate() {
        let src_page = source_ctx
            .document
            .pages
            .get(p.source_page_index)
            .ok_or_else(|| {
                PdfWasmError::page_out_of_range(
                    p.source_page_index,
                    source_ctx.document.pages.len(),
                )
            })?;
        let dst_page = target_ctx
            .document
            .pages
            .get(p.target_page_index)
            .ok_or_else(|| {
                PdfWasmError::page_out_of_range(
                    p.target_page_index,
                    target_ctx.document.pages.len(),
                )
            })?;

        let form_id = if let Some(&existing_form_id) = cached_forms.get(&p.source_page_index) {
            existing_form_id
        } else {
            let mut combined_src = Vec::new();
            for (cid, sdict, raw) in &src_page.contents {
                let dec = crate::parser::decode_stream_bounded(
                    sdict,
                    raw,
                    *cid,
                    &source_ctx.security,
                    false,
                    &source_ctx.document.limits,
                    &mut total_decompressed,
                )?;
                combined_src.extend_from_slice(&dec);
                combined_src.push(b'\n');
            }

            let mut src_res_copied = BTreeMap::new();
            if let Some(src_res) = source_ctx
                .document
                .get_obj(src_page.obj_id)
                .and_then(|o| source_ctx.document.resolve_dict(o))
                .and_then(|d| d.get("Resources"))
                .and_then(|r| source_ctx.document.resolve_dict(r))
            {
                let mut remap = BTreeMap::new();
                let mut needed = BTreeSet::new();
                for val in src_res.values() {
                    collect_object_refs(val, &source_ctx.document.objects, &mut needed, 0);
                }
                for old_id in needed {
                    let new_id = (next_id, 0);
                    next_id += 1;
                    remap.insert(old_id, new_id);
                }
                for (old_id, new_id) in &remap {
                    if let Some(obj) = source_ctx.document.objects.get(old_id) {
                        let mut cloned = obj.clone();
                        remap_object_refs(&mut cloned, &remap, 0);
                        objects.insert(*new_id, cloned);
                        modified_ids.insert(*new_id);
                    }
                }
                for (k, v) in src_res {
                    let mut cloned = v.clone();
                    remap_object_refs(&mut cloned, &remap, 0);
                    src_res_copied.insert(k.clone(), cloned);
                }
            }

            let new_form_id = (next_id, 0);
            next_id += 1;
            let mut form_dict = BTreeMap::new();
            form_dict.insert("Type".to_string(), PdfObject::Name("XObject".to_string()));
            form_dict.insert("Subtype".to_string(), PdfObject::Name("Form".to_string()));
            form_dict.insert(
                "BBox".to_string(),
                PdfObject::Array(vec![
                    PdfObject::Real(src_page.crop_box.x),
                    PdfObject::Real(src_page.crop_box.y),
                    PdfObject::Real(src_page.crop_box.x + src_page.crop_box.width),
                    PdfObject::Real(src_page.crop_box.y + src_page.crop_box.height),
                ]),
            );
            if !src_res_copied.is_empty() {
                form_dict.insert("Resources".to_string(), PdfObject::Dict(src_res_copied));
            }
            objects.insert(
                new_form_id,
                PdfObject::Stream {
                    dict: form_dict,
                    data: combined_src,
                },
            );
            modified_ids.insert(new_form_id);
            cached_forms.insert(p.source_page_index, new_form_id);
            new_form_id
        };

        let xname = format!("EmPg{idx}");
        let sc = p.scale.filter(|v| v.is_finite()).unwrap_or(1.0);
        let x = p.x_pt.filter(|v| v.is_finite()).unwrap_or(0.0);
        let y = p.y_pt.filter(|v| v.is_finite()).unwrap_or(0.0);
        let rad = f64::from(p.rotation.unwrap_or(0)).to_radians();
        let cos_r = rad.cos();
        let sin_r = rad.sin();
        let a = sc * cos_r;
        let b = sc * sin_r;
        let c = -sc * sin_r;
        let d = sc * cos_r;

        let mut gs_name: Option<String> = None;
        let mut gs_id_opt: Option<PdfObjId> = None;
        if let Some(op) = p.opacity.filter(|v| v.is_finite() && *v < 0.999) {
            let gid = (next_id, 0);
            next_id += 1;
            let mut gdict = BTreeMap::new();
            gdict.insert("Type".to_string(), PdfObject::Name("ExtGState".to_string()));
            gdict.insert("ca".to_string(), PdfObject::Real(op.clamp(0.0, 1.0)));
            gdict.insert("CA".to_string(), PdfObject::Real(op.clamp(0.0, 1.0)));
            objects.insert(gid, PdfObject::Dict(gdict));
            modified_ids.insert(gid);
            gs_name = Some(format!("EmGS{idx}"));
            gs_id_opt = Some(gid);
        }

        let gs_op = gs_name
            .as_ref()
            .map(|n| format!("/{n} gs\n"))
            .unwrap_or_default();
        let draw_stream = format!(
            "q\n{gs_op}{a:.4} {b:.4} {c:.4} {d:.4} {x:.2} {y:.2} cm\n/{xname} Do\nQ\n"
        );
        let wrap_id = (next_id, 0);
        next_id += 1;
        objects.insert(
            wrap_id,
            PdfObject::Stream {
                dict: BTreeMap::new(),
                data: draw_stream.into_bytes(),
            },
        );
        modified_ids.insert(wrap_id);

        let mut res = objects
            .get(&dst_page.obj_id)
            .and_then(PdfObject::as_dict)
            .and_then(|pd| pd.get("Resources"))
            .and_then(|r| match r {
                PdfObject::Dict(d) => Some(d.clone()),
                PdfObject::Ref(o, g) => objects.get(&(*o, *g)).and_then(PdfObject::as_dict).cloned(),
                _ => None,
            })
            .unwrap_or_default();
        let mut xobjs = res
            .get("XObject")
            .and_then(|x| match x {
                PdfObject::Dict(d) => Some(d.clone()),
                PdfObject::Ref(o, g) => objects.get(&(*o, *g)).and_then(PdfObject::as_dict).cloned(),
                _ => None,
            })
            .unwrap_or_default();
        xobjs.insert(xname, PdfObject::Ref(form_id.0, 0));
        res.insert("XObject".to_string(), PdfObject::Dict(xobjs));
        if let (Some(gn), Some(gid)) = (gs_name, gs_id_opt) {
            let mut gss = res
                .get("ExtGState")
                .and_then(|g| match g {
                    PdfObject::Dict(d) => Some(d.clone()),
                    PdfObject::Ref(o, gg) => objects.get(&(*o, *gg)).and_then(PdfObject::as_dict).cloned(),
                    _ => None,
                })
                .unwrap_or_default();
            gss.insert(gn, PdfObject::Ref(gid.0, 0));
            res.insert("ExtGState".to_string(), PdfObject::Dict(gss));
        }

        if let Some(PdfObject::Dict(ref mut pdict)) = objects.get_mut(&dst_page.obj_id) {
            let mut contents = match pdict.get("Contents").cloned() {
                Some(PdfObject::Array(a)) => a,
                Some(other) => vec![other],
                None => Vec::new(),
            };
            if p.layer.as_deref() == Some("background") {
                contents.insert(0, PdfObject::Ref(wrap_id.0, 0));
            } else {
                contents.push(PdfObject::Ref(wrap_id.0, 0));
            }
            pdict.insert("Contents".to_string(), PdfObject::Array(contents));
            pdict.insert("Resources".to_string(), PdfObject::Dict(res));
            modified_ids.insert(dst_page.obj_id);
        }
    }

    if incremental {
        let mut mod_map = BTreeMap::new();
        for id in modified_ids {
            if let Some(obj) = objects.get(&id) {
                mod_map.insert(id, obj.clone());
            }
        }
        return Ok(crate::incremental::write_incremental_update(
            &target_ctx.raw_bytes,
            target_ctx.document.startxref_offset.unwrap_or(0),
            target_ctx.document.xref_format,
            &mod_map,
            &trailer,
            next_id,
        ));
    }

    strip_dangerous_actions(&mut objects, &trailer);
    Ok(serialize_pdf(&objects, &trailer))
}

fn collect_object_refs(
    obj: &PdfObject,
    all: &BTreeMap<PdfObjId, PdfObject>,
    visited: &mut BTreeSet<PdfObjId>,
    depth: usize,
) {
    if depth > 128 {
        return;
    }
    match obj {
        PdfObject::Ref(o, g) => {
            let id = (*o, *g);
            if visited.insert(id) {
                if let Some(inner) = all.get(&id) {
                    collect_object_refs(inner, all, visited, depth + 1);
                }
            }
        }
        PdfObject::Array(arr) => {
            for item in arr {
                collect_object_refs(item, all, visited, depth + 1);
            }
        }
        PdfObject::Dict(d) | PdfObject::Stream { dict: d, .. } => {
            for (k, v) in d {
                if k == "Parent" {
                    continue;
                }
                collect_object_refs(v, all, visited, depth + 1);
            }
        }
        _ => {}
    }
}

fn remap_object_refs(obj: &mut PdfObject, remap: &BTreeMap<PdfObjId, PdfObjId>, depth: usize) {
    if depth > 128 {
        return;
    }
    match obj {
        PdfObject::Ref(o, g) => {
            if let Some(&(no, ng)) = remap.get(&(*o, *g)) {
                *o = no;
                *g = ng;
            }
        }
        PdfObject::Array(arr) => {
            for item in arr {
                remap_object_refs(item, remap, depth + 1);
            }
        }
        PdfObject::Dict(d) | PdfObject::Stream { dict: d, .. } => {
            for v in d.values_mut() {
                remap_object_refs(v, remap, depth + 1);
            }
        }
        _ => {}
    }
}
