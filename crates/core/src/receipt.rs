//! Thermal receipt rendering as raw ESC/POS bytes (58 mm = 32 columns,
//! 80 mm = 42 or 48 columns). Text is ASCII; Urdu receipts need bitmap
//! rendering with text shaping, planned separately.

use crate::Paisa;
use crate::sync::BillData;

const ESC: u8 = 0x1B;
const GS: u8 = 0x1D;

#[derive(Debug, Clone)]
pub struct ReceiptInput<'a> {
    pub header: &'a str,
    pub footer: &'a str,
    /// Characters per line (32, 42 or 48).
    pub width: usize,
    pub bill: &'a BillData,
    pub customer_name: Option<&'a str>,
    /// Local date and time as text, e.g. "2027-01-15 15:04".
    pub printed_at: &'a str,
    /// True for every print after the first.
    pub duplicate: bool,
}

/// Plain-text money for receipts: "1,234.50" (no currency prefix).
fn amount(paisa: Paisa) -> String {
    let full = paisa.to_string();
    full.replacen("Rs ", "", 1)
}

fn ascii(text: &str) -> String {
    text.chars()
        .map(|c| {
            if c.is_ascii() && !c.is_ascii_control() {
                c
            } else {
                '?'
            }
        })
        .collect()
}

fn wrap(text: &str, width: usize) -> Vec<String> {
    let mut lines = Vec::new();
    for raw in text.lines() {
        let mut line = String::new();
        for word in ascii(raw).split_whitespace() {
            let word: String = word.chars().take(width).collect();
            if !line.is_empty() && line.len() + 1 + word.len() > width {
                lines.push(std::mem::take(&mut line));
            }
            if !line.is_empty() {
                line.push(' ');
            }
            line.push_str(&word);
        }
        lines.push(line);
    }
    lines
}

fn center(text: &str, width: usize) -> String {
    let pad = width.saturating_sub(text.len()) / 2;
    format!("{}{}", " ".repeat(pad), text)
}

/// Left text and right-aligned value on one line (left side truncated).
fn two_columns(left: &str, right: &str, width: usize) -> String {
    let room = width.saturating_sub(right.len() + 1);
    let left: String = ascii(left).chars().take(room).collect();
    let gap = width.saturating_sub(left.len() + right.len());
    format!("{left}{}{right}", " ".repeat(gap))
}

/// Receipt as plain text lines (also used for on-screen preview).
pub fn receipt_lines(input: &ReceiptInput<'_>) -> crate::CoreResult<Vec<String>> {
    let w = input.width.clamp(24, 64);
    let rule = "-".repeat(w);
    let mut out = Vec::new();
    if input.duplicate {
        out.push(center("*** DUPLICATE ***", w));
    }
    for line in wrap(input.header, w) {
        out.push(center(&line, w));
    }
    out.push(rule.clone());
    out.push(two_columns(
        &format!("Bill {}", ascii(&input.bill.number)),
        input.printed_at,
        w,
    ));
    if let Some(name) = input.customer_name {
        out.push(
            format!("Customer: {}", ascii(name))
                .chars()
                .take(w)
                .collect(),
        );
    }
    out.push(rule.clone());
    for line in &input.bill.lines {
        out.extend(wrap(&line.description, w));
        let qty = format!(
            "  {} {} x {}",
            line.quantity,
            ascii(&line.unit),
            amount(Paisa::new(line.unit_price))
        );
        out.push(two_columns(&qty, &amount(line.amount()?), w));
    }
    out.push(rule.clone());
    let sale = input.bill.to_sale()?;
    let net = sale.net()?;
    out.push(two_columns("Total", &amount(sale.gross), w));
    if sale.discount.is_positive() {
        out.push(two_columns(
            "Discount",
            &format!("-{}", amount(sale.discount)),
            w,
        ));
        out.push(two_columns("Net", &amount(net), w));
    }
    out.push(two_columns("Paid", &amount(sale.paid_now), w));
    let due = net.checked_sub(sale.paid_now)?;
    if due.is_positive() {
        out.push(two_columns("On account", &amount(due), w));
    }
    out.push(rule);
    for line in wrap(input.footer, w) {
        out.push(center(&line, w));
    }
    Ok(out)
}

/// ESC/POS bytes: initialise, print lines, feed and cut.
pub fn render_escpos(input: &ReceiptInput<'_>) -> crate::CoreResult<Vec<u8>> {
    let mut bytes = vec![ESC, b'@']; // initialise
    for line in receipt_lines(input)? {
        bytes.extend_from_slice(line.as_bytes());
        bytes.push(b'\n');
    }
    bytes.extend_from_slice(&[ESC, b'd', 4]); // feed 4 lines
    bytes.extend_from_slice(&[GS, b'V', 66, 0]); // partial cut
    Ok(bytes)
}

#[cfg(test)]
mod tests {
    use uuid::Uuid;

    use super::*;
    use crate::sync::BillLine;

    fn bill(paid: i64, discount: i64) -> BillData {
        BillData {
            bill_id: Uuid::nil(),
            number: "D01-000042".into(),
            customer_id: Some(Uuid::nil()),
            lines: vec![
                BillLine {
                    product_id: None,
                    description: "Door hinge stainless steel heavy duty".into(),
                    quantity: 2,
                    unit: "dz".into(),
                    unit_factor: 12,
                    unit_price: 150_000,
                },
                BillLine {
                    product_id: None,
                    description: "Screws".into(),
                    quantity: 1,
                    unit: "box".into(),
                    unit_factor: 100,
                    unit_price: 25_050,
                },
            ],
            discount,
            paid_now: paid,
            ..BillData::default()
        }
    }

    fn input(b: &BillData, width: usize, duplicate: bool) -> ReceiptInput<'_> {
        ReceiptInput {
            header: "Ali Hardware\nSaddar Road, Karachi",
            footer: "Thank you!",
            width,
            bill: b,
            customer_name: Some("Raza"),
            printed_at: "2027-01-15 15:04",
            duplicate,
        }
    }

    #[test]
    fn lines_fit_the_paper_and_totals_are_exact() {
        let b = bill(200_000, 5_050);
        for width in [32, 42, 48] {
            let lines = receipt_lines(&input(&b, width, false)).unwrap();
            assert!(
                lines.iter().all(|l| l.len() <= width),
                "width {width}: {lines:#?}"
            );
            let text = lines.join("\n");
            assert!(text.contains("3,250.50"), "{text}"); // 3,000.00 + 250.50
            assert!(text.contains("-50.50"));
            assert!(text.contains("3,200.00")); // net
            assert!(text.contains("1,200.00")); // on account
            assert!(!text.contains("DUPLICATE"));
        }
    }

    #[test]
    fn reprints_are_marked_and_bytes_are_framed() {
        let b = bill(325_050, 0);
        let lines = receipt_lines(&input(&b, 48, true)).unwrap();
        assert!(lines[0].contains("DUPLICATE"));
        assert!(!lines.join("\n").contains("On account"));
        let bytes = render_escpos(&input(&b, 48, true)).unwrap();
        assert_eq!(&bytes[..2], &[ESC, b'@']);
        assert_eq!(&bytes[bytes.len() - 4..], &[GS, b'V', 66, 0]);
    }

    #[test]
    fn non_ascii_is_replaced_not_garbled() {
        let mut b = bill(0, 0);
        b.lines[0].description = "قفل lock".into();
        let lines = receipt_lines(&input(&b, 32, false)).unwrap();
        assert!(lines.iter().all(|l| l.is_ascii()));
    }
}
