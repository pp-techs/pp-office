#![deny(missing_docs)]

/// Default column width in pixels, as in Google Sheets
pub(crate) const DEFAULT_COLUMN_WIDTH: f64 = 100.0;

/// Default row height in pixels, as in Google Sheets
pub(crate) const DEFAULT_ROW_HEIGHT: f64 = 21.0;

/// A column width of Excel value `w` will result in `w * COLUMN_WIDTH_FACTOR` pixels.
/// Excel's widths count digits of its default font, 7 pixels each at 100%.
pub const COLUMN_WIDTH_FACTOR: f64 = 7.0;

/// A row height of Excel value `h` (points) will result in `h * ROW_HEIGHT_FACTOR` pixels:
/// 96 pixels to 72 points, as Excel and Google Sheets draw at 100%.
pub const ROW_HEIGHT_FACTOR: f64 = 4.0 / 3.0;

/// Default window height in pixels
pub(crate) const DEFAULT_WINDOW_HEIGHT: i64 = 600;

/// Default window width in pixels
pub(crate) const DEFAULT_WINDOW_WIDTH: i64 = 800;

/// Maximum number of columns
pub(crate) const LAST_COLUMN: i32 = 16_384;

/// Maximum number of rows
pub(crate) const LAST_ROW: i32 = 1_048_576;

/// Excel uses 15 significant digits of precision for all numeric calculations.
pub(crate) const EXCEL_PRECISION: usize = 15;

/// 693_594 is computed as:
/// NaiveDate::from_ymd(1900, 1, 1).num_days_from_ce() - 2
/// The 2 days offset is because of Excel 1900 bug
pub(crate) const EXCEL_DATE_BASE: i32 = 693_594;

/// We do not support dates before 1899-12-31.
pub(crate) const MINIMUM_DATE_SERIAL_NUMBER: i32 = 1;

/// Excel can handle dates until the year 9999-12-31
/// 2958465 is the number of days from 1900-01-01 to 9999-12-31
pub(crate) const MAXIMUM_DATE_SERIAL_NUMBER: i32 = 2_958_465;

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn test_constants() {
        // Excel's own default row, 15 points, is 20 pixels.
        assert_eq!(ROW_HEIGHT_FACTOR * 15.0, 20.0);
        assert_eq!(COLUMN_WIDTH_FACTOR * 8.0, 56.0);
    }
}
