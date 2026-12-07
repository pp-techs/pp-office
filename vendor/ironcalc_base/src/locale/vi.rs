//! pp-office addition: Vietnamese (CLDR `vi`), which `locales.bin` does not
//! have. Date formats are written as Excel format codes, as in `locales.bin`.

use super::*;

fn strings(list: &[&str]) -> Vec<String> {
    list.iter().map(|s| s.to_string()).collect()
}

pub(super) fn vi() -> Locale {
    let months: Vec<String> = (1..=12).map(|m| format!("tháng {m}")).collect();
    let months_short: Vec<String> = (1..=12).map(|m| format!("thg {m}")).collect();
    let months_letter: Vec<String> = (1..=12).map(|m| m.to_string()).collect();
    Locale {
        dates: Dates {
            day_names: strings(&[
                "Chủ Nhật",
                "Thứ Hai",
                "Thứ Ba",
                "Thứ Tư",
                "Thứ Năm",
                "Thứ Sáu",
                "Thứ Bảy",
            ]),
            day_names_short: strings(&["CN", "Th 2", "Th 3", "Th 4", "Th 5", "Th 6", "Th 7"]),
            months,
            months_short,
            months_letter,
            date_formats: DateFormats {
                full: "dddd, d mmmm, yyyy".to_string(),
                long: "d mmmm, yyyy".to_string(),
                medium: "d mmm, yyyy".to_string(),
                short: "dd/mm/yyyy".to_string(),
            },
            time_formats: DateFormats {
                full: "HH:mm:ss zzzz".to_string(),
                long: "HH:mm:ss z".to_string(),
                medium: "HH:mm:ss".to_string(),
                short: "HH:mm".to_string(),
            },
            date_time_formats: DateFormats {
                full: "{0} {1}".to_string(),
                long: "{0} {1}".to_string(),
                medium: "{0}, {1}".to_string(),
                short: "{0}, {1}".to_string(),
            },
        },
        numbers: NumbersProperties {
            symbols: NumbersSymbols {
                decimal: ",".to_string(),
                group: ".".to_string(),
                list: ";".to_string(),
                percent_sign: "%".to_string(),
                plus_sign: "+".to_string(),
                minus_sign: "-".to_string(),
                approximately_sign: "~".to_string(),
                exponential: "E".to_string(),
                superscripting_exponent: "×".to_string(),
                per_mille: "‰".to_string(),
                infinity: "∞".to_string(),
                nan: "NaN".to_string(),
                time_separator: ":".to_string(),
            },
            decimal_formats: DecimalFormats {
                standard: "#,##0.###".to_string(),
            },
            currency_formats: CurrencyFormats {
                standard: "#,##0.00\u{a0}¤".to_string(),
                standard_alpha_next_to_number: None,
                standard_no_currency: "#,##0.00".to_string(),
                accounting: "#,##0.00\u{a0}¤".to_string(),
                accounting_alpha_next_to_number: None,
                accounting_no_currency: "#,##0.00".to_string(),
            },
        },
        currency: Currency {
            iso: "VND".to_string(),
            symbol: "₫".to_string(),
        },
    }
}
