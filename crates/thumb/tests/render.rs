//! `THUMB_OUT=/some/dir cargo test -p pp-office-thumb` also writes the
//! pictures there, to look at.

use image::{Rgb, RgbImage};
use pp_office_core::{Doc, Op};
use pp_office_text::model::{Block, PageSetup};
use pp_office_text::{markdown, TextDoc};
use serde_json::json;

fn open(name: &str, png: &[u8]) -> RgbImage {
    if let Ok(dir) = std::env::var("THUMB_OUT") {
        std::fs::write(format!("{dir}/{name}.png"), png).unwrap();
    }
    assert!(png.starts_with(b"\x89PNG\r\n\x1a\n"));
    image::load_from_memory(png).unwrap().into_rgb8()
}

fn page(name: &str, blocks: &[Block], setup: &PageSetup) -> RgbImage {
    open(name, &pp_office_thumb::text_document(blocks, setup, &|_| None).unwrap())
}

fn sheet(name: &str, ops: serde_json::Value) -> RgbImage {
    let mut doc = Doc::new("t").unwrap();
    let ops: Vec<Op> = serde_json::from_value(ops).unwrap();
    doc.apply(&ops).unwrap();
    open(name, &pp_office_thumb::workbook(&doc).unwrap())
}

/// Pixels darker than the paper in a region.
fn ink(img: &RgbImage, x: std::ops::Range<u32>, y: std::ops::Range<u32>) -> usize {
    y.flat_map(|y| x.clone().map(move |x| (x, y))).filter(|(x, y)| img.get_pixel(*x, *y).0.iter().map(|v| *v as u32).sum::<u32>() < 600).count()
}

const REPORT: &str = "# Báo cáo tuần 49\n\nĐội **Nội dung** đã hoàn thành _phần lớn_ kế hoạch đề ra, gồm các hạng mục dưới đây. Những việc còn lại sẽ được chuyển sang tuần sau để tiếp tục theo dõi và xử lý.\n\n## Kết quả chính\n\n- Ra mắt trang đích mới, tỉ lệ chuyển đổi tăng 12%\n- Hoàn tất hợp đồng với hai đối tác\n    - Đã ký phụ lục\n- [Xem chi tiết](https://example.com)\n\n## Số liệu\n\n| Kênh | Chi phí | Khách mới |\n| --- | --- | --- |\n| Quảng cáo | 12.500.000 | 340 |\n| Email | 1.200.000 | 95 |\n\n> Ưu tiên tuần tới: ổn định hệ thống.\n\n```\ncargo test --workspace\n```\n\n1. Rà soát ngân sách\n2. Gửi báo cáo cho khách hàng\n";

#[test]
fn a_text_document_is_its_first_page_upright() {
    let img = page("report", &markdown::parse(REPORT), &PageSetup::default());
    assert_eq!(img.dimensions(), (453, 640));
    // Text inside the margins, nothing in them.
    assert!(ink(&img, 50..400, 50..300) > 1500);
    assert_eq!(ink(&img, 0..453, 0..45), 0);
    assert_eq!(ink(&img, 0..45, 0..640), 0);
}

#[test]
fn paper_decides_the_shape_and_colour() {
    let setup = PageSetup { width: 297.0, height: 210.0, color: Some("#202040".into()), ..PageSetup::default() };
    let img = page("landscape", &markdown::parse("hello"), &setup);
    assert_eq!(img.dimensions(), (640, 453));
    assert_eq!(*img.get_pixel(2, 2), Rgb([0x20, 0x20, 0x40]));
}

#[test]
fn only_what_fits_on_the_first_page_is_drawn() {
    let long = "Một đoạn văn rất dài. ".repeat(4000);
    let blocks = markdown::parse(&format!("{long}\n\n{long}"));
    let img = page("long", &blocks, &PageSetup::default());
    assert!(ink(&img, 50..400, 500..580) > 500);
    // The bottom margin stays empty.
    assert_eq!(ink(&img, 0..453, 595..640), 0);
}

#[test]
fn what_follows_a_page_break_is_left_out() {
    let blocks = vec![Block::PageBreak, markdown::parse("# Trang hai").remove(0)];
    assert_eq!(ink(&page("break", &blocks, &PageSetup::default()), 0..453, 0..640), 0);
}

#[test]
fn an_empty_document_is_a_blank_page() {
    let img = page("empty", &TextDoc::from_markdown("").blocks(), &PageSetup::default());
    assert_eq!(ink(&img, 0..453, 0..640), 0);
}

#[test]
fn pictures_are_drawn_and_unreadable_ones_do_not_stop_the_rest() {
    let mut red = std::io::Cursor::new(Vec::new());
    RgbImage::from_pixel(40, 20, Rgb([220, 20, 20])).write_to(&mut red, image::ImageFormat::Png).unwrap();
    let mut blocks = vec![Block::Image { src: "red".into(), alt: None, title: None, width: Some(600), height: None }];
    blocks.push(Block::image("missing", None));
    blocks.push(Block::image("broken", None));
    let load = |src: &str| match src {
        "red" => Some(red.get_ref().clone()),
        "broken" => Some(b"\x89PNG\r\n\x1a\nnot really".to_vec()),
        _ => None,
    };
    let img = open("pictures", &pp_office_thumb::text_document(&blocks, &PageSetup::default(), &load).unwrap());
    assert_eq!(*img.get_pixel(150, 100), Rgb([220, 20, 20]));
}

#[test]
fn a_large_picture_keeps_its_place_on_the_page() {
    let mut blue = std::io::Cursor::new(Vec::new());
    RgbImage::from_pixel(3000, 1500, Rgb([20, 20, 220])).write_to(&mut blue, image::ImageFormat::Png).unwrap();
    let load = |_: &str| Some(blue.get_ref().clone());
    let img = open("large-picture", &pp_office_thumb::text_document(&[Block::image("blue", None)], &PageSetup::default(), &load).unwrap());
    // As wide as the text, half as tall as it is wide.
    assert_eq!(*img.get_pixel(375, 100), Rgb([20, 20, 220]));
    assert_eq!(*img.get_pixel(225, 275), Rgb([255, 255, 255]));
}

#[test]
fn absurd_documents_are_still_drawn() {
    let word = "a".repeat(200_000);
    let quotes = format!("{}sâu", "> ".repeat(60));
    let table = format!("|{}\n|{}\n", "x|".repeat(200), "-|".repeat(200));
    let blocks = markdown::parse(&format!("{word}\n\n{quotes}\n\n{table}"));
    page("absurd", &blocks, &PageSetup::default());
    page("tiny-paper", &blocks, &PageSetup { width: 50.0, height: 1999.0, left: 900.0, top: 900.0, ..PageSetup::default() });
}

#[test]
fn a_workbook_is_the_start_of_its_first_visible_sheet() {
    let header = ["Tên chiến dịch", "Kênh", "Ngân sách", "Trạng thái", "Ghi chú"];
    let rows = [["Tết Nguyên Đán", "Facebook", "125000000", "Đang chạy", "Ưu tiên cao, cần theo dõi hằng ngày"], ["Khai trương", "Google", "48000000", "Hoàn thành", ""], ["Mùa hè", "TikTok", "9000000000000000", "Chờ duyệt", ""]];
    let mut cells: Vec<(i32, i32, String)> = header.iter().enumerate().map(|(c, v)| (1, c as i32 + 1, v.to_string())).collect();
    for (r, row) in rows.iter().enumerate() {
        cells.extend(row.iter().enumerate().filter(|(_, v)| !v.is_empty()).map(|(c, v)| (r as i32 + 2, c as i32 + 1, v.to_string())));
    }
    let img = sheet(
        "campaigns",
        json!([
            {"t": "input", "sheet": 1, "cells": cells},
            {"t": "style", "sheet": 1, "rect": {"r1": 1, "c1": 1, "r2": 1, "c2": 5}, "path": "fill.color", "value": "#188038"},
            {"t": "style", "sheet": 1, "rect": {"r1": 1, "c1": 1, "r2": 1, "c2": 5}, "path": "font.color", "value": "#ffffff"},
            {"t": "style", "sheet": 1, "rect": {"r1": 1, "c1": 1, "r2": 1, "c2": 5}, "path": "font.b", "value": "true"},
            {"t": "border", "sheet": 1, "rect": {"r1": 1, "c1": 1, "r2": 4, "c2": 5}, "kind": "All"},
            {"t": "merge", "sheet": 1, "rect": {"r1": 6, "c1": 1, "r2": 7, "c2": 3}, "mode": "all"},
            {"t": "input", "sheet": 1, "cells": [[6, 1, "Tổng kết quý IV"]]},
            {"t": "style", "sheet": 1, "rect": {"r1": 6, "c1": 1, "r2": 6, "c2": 1}, "path": "font.size", "value": "18"},
            {"t": "style", "sheet": 1, "rect": {"r1": 6, "c1": 1, "r2": 6, "c2": 1}, "path": "alignment.horizontal", "value": "center"},
        ]),
    );
    assert_eq!(img.dimensions(), (640, 360));
    // The header row is filled green.
    assert_eq!(*img.get_pixel(100, 4), Rgb([0x18, 0x80, 0x38]));
}

#[test]
fn content_away_from_the_corner_is_brought_into_view() {
    let img = sheet(
        "far",
        json!([
            {"t": "input", "sheet": 1, "cells": [[40, 8, "x"]]},
            {"t": "style", "sheet": 1, "rect": {"r1": 40, "c1": 8, "r2": 40, "c2": 8}, "path": "fill.color", "value": "#ff0000"},
        ]),
    );
    // The cell is at the top left, past a small margin.
    assert_eq!(*img.get_pixel(30, 25), Rgb([255, 0, 0]));
}

#[test]
fn a_picture_on_a_sheet_is_drawn_over_the_cells() {
    // One red pixel, stretched over the box the picture is given.
    let src = "data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR4nGP4z8DwHwAFAAH/iZk9HQAAAABJRU5ErkJggg==";
    let img = sheet("logo", json!([{"t": "extra", "sheet": 1, "kind": "image", "id": "logo", "value": {"anchor": {"r": 1, "c": 1}, "dx": 0, "dy": 0, "w": 200, "h": 100, "src": src}}]));
    assert_eq!(*img.get_pixel(100, 50), Rgb([255, 0, 0]));
}

#[test]
fn a_hidden_first_sheet_is_passed_over() {
    let red = json!({"t": "style", "sheet": 2, "rect": {"r1": 1, "c1": 1, "r2": 1, "c2": 1}, "path": "fill.color", "value": "#ff0000"});
    let img = sheet("hidden", json!([{"t": "addSheet", "name": "Hai"}, red, {"t": "hideSheet", "sheet": 1, "hidden": true}]));
    assert_eq!(*img.get_pixel(20, 4), Rgb([255, 0, 0]));
}

#[test]
fn hidden_and_huge_rows_and_columns_are_still_drawn() {
    sheet(
        "odd-sizes",
        json!([
            {"t": "hideRows", "sheet": 1, "from": 1, "to": 5000, "hidden": true},
            {"t": "colWidth", "sheet": 1, "from": 1, "to": 1, "width": 3000.0},
            {"t": "merge", "sheet": 1, "rect": {"r1": 5001, "c1": 1, "r2": 5010, "c2": 200}, "mode": "all"},
            {"t": "input", "sheet": 1, "cells": [[1, 1, "ẩn"]]},
        ]),
    );
}
