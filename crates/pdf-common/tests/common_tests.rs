use pdf_common::{
    css_px_to_pdf_pt, pdf_pt_to_css_px, BoundedWriter, ObjGraphGuard, PdfPoint, PdfRectPt,
};

#[test]
fn bounded_writer_rejects_stream_and_total_bomb_ec_pdf_16() {
    let mut total = 0usize;
    let mut writer = BoundedWriter::new(16, 24, &mut total);
    writer.push_bytes(b"1234567890").unwrap();
    let err = writer.push_bytes(b"1234567890").expect_err("must exceed stream limit");
    assert_eq!(err.code, "PDF1007_DECOMPRESSION_BOMB");
}

#[test]
fn obj_graph_guard_rejects_cycle_and_depth_ec_pdf_06() {
    let mut guard = ObjGraphGuard::new(4);
    guard.enter(1, 0, 0).unwrap();
    guard.enter(2, 0, 1).unwrap();
    let err_cycle = guard.enter(1, 0, 2).expect_err("cycle must fail");
    assert_eq!(err_cycle.code, "PDF2007_CIRCULAR_REFERENCE");
    let err_depth = guard.enter(9, 0, 5).expect_err("depth > 4 must fail");
    assert_eq!(err_depth.code, "PDF2007_CIRCULAR_REFERENCE");
}

#[test]
fn affine_roundtrips_within_epsilon_across_all_rotations_ec_pdf_19() {
    let crop = PdfRectPt {
        x: 36.0,
        y: 72.0,
        width: 540.0,
        height: 648.0,
    };
    let pt = PdfPoint { x: 180.5, y: 412.25 };
    for rot in [0u16, 90, 180, 270] {
        let px = pdf_pt_to_css_px(pt, crop, rot, 1.5);
        let back = css_px_to_pdf_pt(px, crop, rot, 1.5);
        assert!((back.x - pt.x).abs() < 1e-6);
        assert!((back.y - pt.y).abs() < 1e-6);
    }
}

#[test]
fn shrink_last_output_releases_buffers_above_threshold_perf_wasm_01() {
    use pdf_common::wasm_abi::{last_output_capacities, shrink_last_output, write_ok};

    let big = vec![0xABu8; 5 * 1024 * 1024];
    write_ok(big, b"{}".to_vec());
    let (out_cap_before, _) = last_output_capacities();
    assert!(out_cap_before >= 5 * 1024 * 1024);

    shrink_last_output(4 * 1024 * 1024);
    let (out_cap_after, meta_cap_after) = last_output_capacities();
    assert_eq!(out_cap_after, 0);
    assert!(meta_cap_after <= 4 * 1024 * 1024);
}
