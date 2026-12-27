//! Pure-Rust OCR text formatting engine:
//! - Japanese unwanted space removal (between CJK characters & JP punctuation while preserving English spaces)
//! - Five non-destructive output modes: Standard, SingleLine, TableTsv (Excel), Markdown (GFM), CodeSerial (PCB/Serial filter)

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum FormatMode {
    #[default]
    #[serde(rename = "standard")]
    Standard,
    #[serde(rename = "single_line")]
    SingleLine,
    #[serde(rename = "table_tsv")]
    TableTsv,
    #[serde(rename = "markdown")]
    Markdown,
    #[serde(rename = "code_serial")]
    CodeSerial,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct OcrWordBox {
    pub text: String,
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

impl OcrWordBox {
    pub fn right(&self) -> f32 {
        self.x + self.width.max(0.0)
    }

    pub fn bottom(&self) -> f32 {
        self.y + self.height.max(0.0)
    }

    pub fn center_y(&self) -> f32 {
        self.y + self.height.max(0.0) * 0.5
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct OcrLineBox {
    pub text: String,
    pub words: Vec<OcrWordBox>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct OcrDocument {
    pub language: String,
    pub lines: Vec<OcrLineBox>,
    /// Original image width in pixels (0 if unknown / legacy history entry).
    #[serde(default)]
    pub image_width: u32,
    /// Original image height in pixels (0 if unknown / legacy history entry).
    #[serde(default)]
    pub image_height: u32,
}

impl OcrDocument {
    pub fn is_empty(&self) -> bool {
        self.lines
            .iter()
            .all(|l| l.text.trim().is_empty() && l.words.iter().all(|w| w.text.trim().is_empty()))
    }
}

/// Returns true if `c` is a CJK ideograph, Hiragana, Katakana, or Japanese/fullwidth punctuation.
pub fn is_cjk_or_jp_punct(c: char) -> bool {
    matches!(
        c as u32,
        0x3000..=0x303F // CJK Symbols and Punctuation (、。・「」『』【】 etc.)
        | 0x3040..=0x309F // Hiragana
        | 0x30A0..=0x30FF // Katakana
        | 0x31F0..=0x31FF // Katakana Phonetic Extensions
        | 0x3400..=0x4DBF // CJK Unified Ideographs Extension A
        | 0x4E00..=0x9FFF // CJK Unified Ideographs
        | 0xF900..=0xFAFF // CJK Compatibility Ideographs
        | 0xFF01..=0xFF60 // Fullwidth ASCII & punctuation
        | 0xFF65..=0xFF9F // Halfwidth Katakana
        | 0xFFE0..=0xFFE6 // Fullwidth symbols
    )
}

fn is_closing_ascii_punct(c: char) -> bool {
    matches!(c, ',' | '.' | '!' | '?' | ':' | ';' | ')' | ']' | '}' | '%')
}

fn is_opening_ascii_punct(c: char) -> bool {
    matches!(c, '(' | '[' | '{' | '$' | '¥')
}

/// Decides whether a single ASCII space should be inserted when joining `left` and `right`.
fn should_insert_space(left: &str, right: &str) -> bool {
    let Some(lc) = left.chars().rev().find(|c| !c.is_whitespace()) else {
        return false;
    };
    let Some(rc) = right.chars().find(|c| !c.is_whitespace()) else {
        return false;
    };

    if is_cjk_or_jp_punct(lc) || is_cjk_or_jp_punct(rc) {
        return false;
    }
    if is_closing_ascii_punct(rc) || is_opening_ascii_punct(lc) {
        return false;
    }
    true
}

/// Joins a sequence of OCR word tokens within a single line/cell, removing spurious
/// Windows OCR spaces around Japanese/CJK characters while keeping spaces between English words.
pub fn join_tokens<'a>(tokens: impl IntoIterator<Item = &'a str>) -> String {
    let mut out = String::new();
    for raw in tokens {
        let token = raw.trim();
        if token.is_empty() {
            continue;
        }
        if !out.is_empty() && should_insert_space(&out, token) {
            out.push(' ');
        }
        out.push_str(token);
    }
    out
}

/// Cleans spurious half-width spaces inside an already-joined line string (e.g. fallback when
/// word boxes are unavailable). Preserves spaces between English/Latin tokens.
pub fn clean_japanese_spaces(input: &str) -> String {
    let trimmed = input.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    join_tokens(trimmed.split_whitespace())
}

/// Formats an `OcrDocument` according to the requested `FormatMode`.
pub fn format_document(doc: &OcrDocument, mode: FormatMode) -> String {
    match mode {
        FormatMode::Standard => format_standard(doc),
        FormatMode::SingleLine => format_single_line(doc),
        FormatMode::TableTsv => format_table_tsv(doc),
        FormatMode::Markdown => format_markdown(doc),
        FormatMode::CodeSerial => format_code_serial(doc),
    }
}

/// Formats one or more OCR document segments (e.g. continuous append captures) in the given mode.
/// In `Markdown` mode, segments are separated by a blank line (`\n\n`) so consecutive GFM tables
/// or prose blocks render cleanly when pasted into Markdown documents.
pub fn format_documents(segments: &[OcrDocument], mode: FormatMode) -> String {
    let sep = if mode == FormatMode::Markdown {
        "\n\n"
    } else {
        "\n"
    };
    let mut out = String::new();
    for seg in segments {
        let part = format_document(seg, mode);
        let trimmed = part.trim_matches(['\r', '\n']);
        if trimmed.is_empty() {
            continue;
        }
        if !out.is_empty() {
            out.push_str(sep);
        }
        out.push_str(trimmed);
    }
    out
}

pub fn clean_lines(doc: &OcrDocument) -> Vec<String> {
    let mut out = Vec::with_capacity(doc.lines.len());
    for line in &doc.lines {
        let formatted = if !line.words.is_empty() {
            join_tokens(line.words.iter().map(|w| w.text.as_str()))
        } else {
            clean_japanese_spaces(&line.text)
        };
        if !formatted.is_empty() {
            out.push(formatted);
        }
    }
    out
}

pub fn format_standard(doc: &OcrDocument) -> String {
    clean_lines(doc).join("\n")
}

pub fn format_single_line(doc: &OcrDocument) -> String {
    let lines = clean_lines(doc);
    let mut out = String::new();
    for line in lines {
        if line.is_empty() {
            continue;
        }
        if !out.is_empty() && should_insert_space(&out, &line) {
            out.push(' ');
        }
        out.push_str(&line);
    }
    out
}

#[derive(Debug, Clone)]
struct CellSpan {
    text: String,
    x_min: f32,
    x_max: f32,
}

#[derive(Debug, Clone)]
struct ColumnBucket {
    x_min: f32,
    x_max: f32,
}

impl ColumnBucket {
    fn center(&self) -> f32 {
        (self.x_min + self.x_max) * 0.5
    }

    fn overlap(&self, x_min: f32, x_max: f32, pad: f32) -> f32 {
        let a0 = self.x_min - pad;
        let a1 = self.x_max + pad;
        (a1.min(x_max) - a0.max(x_min)).max(0.0)
    }
}

fn median_f32(values: &mut [f32]) -> f32 {
    if values.is_empty() {
        return 0.0;
    }
    values.sort_by(|a, b| a.total_cmp(b));
    let mid = values.len() / 2;
    if values.len() % 2 == 1 {
        values[mid]
    } else {
        (values[mid - 1] + values[mid]) * 0.5
    }
}

fn sanitize_tsv_cell(text: &str) -> String {
    text.replace(['\t', '\r', '\n'], " ").trim().to_string()
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct TableLayoutInfo {
    pub row_count: usize,
    pub col_count: usize,
    pub multi_cell_rows: usize,
    pub aligned_cols: usize,
}

impl TableLayoutInfo {
    /// Returns true when the document has a genuine multi-row x multi-column aligned table layout.
    pub fn is_table(&self) -> bool {
        self.row_count >= 2
            && self.col_count >= 2
            && self.multi_cell_rows >= 2
            && self.aligned_cols >= 2
    }
}

struct ClusteredTable {
    cell_rows: Vec<Vec<CellSpan>>,
    columns: Vec<ColumnBucket>,
    col_pad: f32,
}

fn cluster_table(doc: &OcrDocument) -> Option<ClusteredTable> {
    let mut words: Vec<&OcrWordBox> = doc
        .lines
        .iter()
        .flat_map(|l| l.words.iter())
        .filter(|w| !w.text.trim().is_empty())
        .collect();

    if words.is_empty() {
        return None;
    }

    let mut heights: Vec<f32> = words
        .iter()
        .map(|w| w.height)
        .filter(|h| h.is_finite() && *h > 1.0)
        .collect();
    let median_h = median_f32(&mut heights).max(10.0);

    // 1. Cluster words into visual rows by Y-center / vertical overlap.
    words.sort_by(|a, b| {
        a.center_y()
            .total_cmp(&b.center_y())
            .then_with(|| a.x.total_cmp(&b.x))
    });

    let row_tol = (median_h * 0.55).max(6.0);
    let mut raw_rows: Vec<Vec<&OcrWordBox>> = Vec::new();
    let mut row_avg_cy: Vec<f32> = Vec::new();

    for word in words {
        let cy = word.center_y();
        let best_row = raw_rows
            .iter()
            .enumerate()
            .filter_map(|(idx, row)| {
                let diff = (cy - row_avg_cy[idx]).abs();
                let y_overlap = row
                    .iter()
                    .map(|w| {
                        let min_h = w.height.min(word.height).max(1.0);
                        let ov = (w.bottom().min(word.bottom()) - w.y.max(word.y)).max(0.0);
                        ov / min_h
                    })
                    .fold(0.0f32, f32::max);
                if diff <= row_tol || y_overlap >= 0.45 {
                    Some((idx, diff))
                } else {
                    None
                }
            })
            .min_by(|a, b| a.1.total_cmp(&b.1));

        if let Some((idx, _)) = best_row {
            let n = raw_rows[idx].len() as f32;
            row_avg_cy[idx] = (row_avg_cy[idx] * n + cy) / (n + 1.0);
            raw_rows[idx].push(word);
        } else {
            raw_rows.push(vec![word]);
            row_avg_cy.push(cy);
        }
    }

    // Sort rows top-to-bottom.
    let mut row_order: Vec<usize> = (0..raw_rows.len()).collect();
    row_order.sort_by(|&a, &b| row_avg_cy[a].total_cmp(&row_avg_cy[b]));

    // 2. Within each row, sort words left-to-right and merge close words into cells.
    let mut cell_rows: Vec<Vec<CellSpan>> = Vec::with_capacity(row_order.len());
    for row_idx in row_order {
        let row = &mut raw_rows[row_idx];
        row.sort_by(|a, b| a.x.total_cmp(&b.x));

        let mut row_heights: Vec<f32> = row
            .iter()
            .map(|w| w.height)
            .filter(|h| h.is_finite() && *h > 1.0)
            .collect();
        let rh = if row_heights.is_empty() {
            median_h
        } else {
            median_f32(&mut row_heights).max(8.0)
        };
        let cell_gap_thresh = (rh * 1.15).max(12.0);

        let mut cells: Vec<CellSpan> = Vec::new();
        let mut current_tokens: Vec<&str> = Vec::new();
        let mut x_min = 0.0f32;
        let mut x_max = 0.0f32;

        for w in row.iter() {
            let w_right = w.right();
            if current_tokens.is_empty() {
                current_tokens.push(w.text.as_str());
                x_min = w.x;
                x_max = w_right;
            } else {
                let gap = w.x - x_max;
                if gap <= cell_gap_thresh {
                    current_tokens.push(w.text.as_str());
                    x_max = x_max.max(w_right);
                } else {
                    cells.push(CellSpan {
                        text: sanitize_tsv_cell(&join_tokens(current_tokens.iter().copied())),
                        x_min,
                        x_max,
                    });
                    current_tokens.clear();
                    current_tokens.push(w.text.as_str());
                    x_min = w.x;
                    x_max = w_right;
                }
            }
        }
        if !current_tokens.is_empty() {
            cells.push(CellSpan {
                text: sanitize_tsv_cell(&join_tokens(current_tokens.iter().copied())),
                x_min,
                x_max,
            });
        }

        if !cells.is_empty() {
            cell_rows.push(cells);
        }
    }

    if cell_rows.is_empty() {
        return None;
    }

    // 3. Build column X-buckets starting from rows with the most cells so wide spanning
    // titles never collapse distinct table columns.
    let mut build_order: Vec<usize> = (0..cell_rows.len()).collect();
    build_order.sort_by(|&a, &b| cell_rows[b].len().cmp(&cell_rows[a].len()).then(a.cmp(&b)));

    let col_pad = (median_h * 0.35).max(4.0);
    let mut columns: Vec<ColumnBucket> = Vec::new();

    for row_idx in build_order {
        let cells = &cell_rows[row_idx];
        let mut used_cols: Vec<usize> = Vec::with_capacity(cells.len());

        for cell in cells {
            let overlapping: Vec<(usize, f32)> = columns
                .iter()
                .enumerate()
                .filter_map(|(ci, col)| {
                    let ov = col.overlap(cell.x_min, cell.x_max, col_pad);
                    (ov > 0.0).then_some((ci, ov))
                })
                .collect();

            if overlapping.len() == 1 {
                let (ci, _) = overlapping[0];
                if !used_cols.contains(&ci) {
                    columns[ci].x_min = columns[ci].x_min.min(cell.x_min);
                    columns[ci].x_max = columns[ci].x_max.max(cell.x_max);
                    used_cols.push(ci);
                    continue;
                }
            } else if overlapping.len() > 1 {
                // Spanning cell (e.g. table title): don't merge existing columns.
                continue;
            }

            // No clean 1:1 overlap (or same-row collision): create a new column bucket.
            let new_idx = columns.len();
            columns.push(ColumnBucket {
                x_min: cell.x_min,
                x_max: cell.x_max,
            });
            used_cols.push(new_idx);
        }
    }

    // Sort columns left-to-right.
    columns.sort_by(|a, b| a.x_min.total_cmp(&b.x_min).then_with(|| a.center().total_cmp(&b.center())));

    Some(ClusteredTable {
        cell_rows,
        columns,
        col_pad,
    })
}

fn assign_cell_to_column(
    cell: &CellSpan,
    columns: &[ColumnBucket],
    col_pad: f32,
    next_min_col: usize,
) -> usize {
    let col_count = columns.len().max(1);
    let cell_cx = (cell.x_min + cell.x_max) * 0.5;
    let overlapping: Vec<(usize, f32)> = columns
        .iter()
        .enumerate()
        .skip(next_min_col)
        .filter_map(|(ci, col)| {
            let ov = col.overlap(cell.x_min, cell.x_max, col_pad);
            (ov > 0.0).then_some((ci, ov))
        })
        .collect();

    if overlapping.len() >= 2
        && overlapping.iter().all(|&(ci, ov)| {
            let col_w = (columns[ci].x_max - columns[ci].x_min).max(1.0);
            ov >= col_w * 0.5
        })
    {
        overlapping[0].0
    } else if let Some(&(ci, _)) = overlapping
        .iter()
        .max_by(|a, b| a.1.total_cmp(&b.1).then_with(|| b.0.cmp(&a.0)))
    {
        ci
    } else {
        columns
            .iter()
            .enumerate()
            .skip(next_min_col)
            .min_by(|(_, a), (_, b)| {
                (a.center() - cell_cx)
                    .abs()
                    .total_cmp(&(b.center() - cell_cx).abs())
            })
            .map(|(ci, _)| ci)
            .unwrap_or(col_count - 1)
    }
}

/// Analyzes whether an `OcrDocument` forms a multi-row × multi-column aligned table structure.
pub fn analyze_table_layout(doc: &OcrDocument) -> TableLayoutInfo {
    let Some(clustered) = cluster_table(doc) else {
        return TableLayoutInfo::default();
    };
    analyze_clustered_table(&clustered)
}

fn analyze_clustered_table(clustered: &ClusteredTable) -> TableLayoutInfo {
    let col_count = clustered.columns.len();
    if col_count == 0 {
        return TableLayoutInfo::default();
    }

    let mut col_row_hits = vec![0usize; col_count];
    let mut multi_cell_rows = 0usize;

    for cells in &clustered.cell_rows {
        if cells.len() >= 2 {
            multi_cell_rows += 1;
        }
        let mut row_seen = vec![false; col_count];
        let mut next_min_col = 0usize;
        for cell in cells {
            let ci =
                assign_cell_to_column(cell, &clustered.columns, clustered.col_pad, next_min_col);
            if !row_seen[ci] {
                row_seen[ci] = true;
                col_row_hits[ci] += 1;
            }
            next_min_col = (ci + 1).min(col_count - 1);
        }
    }

    let aligned_cols = col_row_hits.into_iter().filter(|&n| n >= 2).count();
    TableLayoutInfo {
        row_count: clustered.cell_rows.len(),
        col_count,
        multi_cell_rows,
        aligned_cols,
    }
}

/// Returns true when the document looks like a structured table (multiple aligned rows and columns).
pub fn detect_table_structure(doc: &OcrDocument) -> bool {
    analyze_table_layout(doc).is_table()
}

/// Reconstructs a tab-separated table (TSV) suitable for direct pasting into Excel / Sheets
/// by clustering `OcrWordBox` items into rows along Y and aligning merged cells into columns along X.
pub fn format_table_tsv(doc: &OcrDocument) -> String {
    let Some(clustered) = cluster_table(doc) else {
        return format_standard(doc);
    };
    let col_count = clustered.columns.len().max(1);

    // 4. Place each row's cells into aligned TSV slots.
    let mut output_lines: Vec<String> = Vec::with_capacity(clustered.cell_rows.len());
    for cells in &clustered.cell_rows {
        let mut slots: Vec<String> = vec![String::new(); col_count];
        let mut next_min_col = 0usize;

        for cell in cells {
            let target_col =
                assign_cell_to_column(cell, &clustered.columns, clustered.col_pad, next_min_col);

            if slots[target_col].is_empty() {
                slots[target_col] = cell.text.clone();
            } else {
                if should_insert_space(&slots[target_col], &cell.text) {
                    slots[target_col].push(' ');
                }
                slots[target_col].push_str(&cell.text);
            }
            next_min_col = (target_col + 1).min(col_count - 1);
        }

        // Trim trailing empty cells while keeping internal empty cells for column alignment.
        while slots.len() > 1 && slots.last().is_some_and(|s| s.is_empty()) {
            slots.pop();
        }
        output_lines.push(slots.join("\t"));
    }

    output_lines.join("\n")
}

fn sanitize_markdown_cell(text: &str) -> String {
    text.replace(['\t', '\r', '\n'], " ")
        .trim()
        .replace('|', r"\|")
}

fn normalize_markdown_line(line: &str) -> String {
    let trimmed = line.trim();
    for marker in ['・', '•', '●', '▪', '◦', '■'] {
        if let Some(rest) = trimmed.strip_prefix(marker) {
            let body = rest.trim_start();
            if !body.is_empty() {
                return format!("- {body}");
            }
        }
    }
    trimmed.to_string()
}

fn build_table_grid(clustered: &ClusteredTable) -> Vec<Vec<String>> {
    let col_count = clustered.columns.len().max(1);
    let mut grid: Vec<Vec<String>> = Vec::with_capacity(clustered.cell_rows.len());

    for cells in &clustered.cell_rows {
        let mut slots: Vec<String> = vec![String::new(); col_count];
        let mut next_min_col = 0usize;

        for cell in cells {
            let target_col =
                assign_cell_to_column(cell, &clustered.columns, clustered.col_pad, next_min_col);
            if slots[target_col].is_empty() {
                slots[target_col] = cell.text.clone();
            } else {
                if should_insert_space(&slots[target_col], &cell.text) {
                    slots[target_col].push(' ');
                }
                slots[target_col].push_str(&cell.text);
            }
            next_min_col = (target_col + 1).min(col_count - 1);
        }
        grid.push(slots);
    }
    grid
}

/// Formats an `OcrDocument` as GitHub Flavored Markdown (GFM):
/// - Detected multi-row × multi-column tables are emitted as GFM tables (`| A | B |`)
/// - Optional leading/trailing single-cell captions around a table are kept as clean paragraphs
/// - Non-table text is cleaned and common OCR bullet markers are normalized to `- `
pub fn format_markdown(doc: &OcrDocument) -> String {
    if doc.is_empty() {
        return String::new();
    }

    if let Some(clustered) = cluster_table(doc) {
        let layout = analyze_clustered_table(&clustered);
        if layout.is_table() {
            let grid = build_table_grid(&clustered);
            let first_multi = grid
                .iter()
                .position(|r| r.iter().filter(|c| !c.trim().is_empty()).count() >= 2);
            let last_multi = grid
                .iter()
                .rposition(|r| r.iter().filter(|c| !c.trim().is_empty()).count() >= 2);

            if let (Some(start), Some(end)) = (first_multi, last_multi)
                && end > start
            {
                let mut sections: Vec<String> = Vec::new();

                let leading: Vec<String> = grid[..start]
                    .iter()
                    .map(|row| {
                        let joined = join_tokens(
                            row.iter().map(String::as_str).filter(|c| !c.trim().is_empty()),
                        );
                        normalize_markdown_line(&joined)
                    })
                    .filter(|l| !l.is_empty())
                    .collect();
                if !leading.is_empty() {
                    sections.push(leading.join("\n"));
                }

                let table_rows = &grid[start..=end];
                let col_count = table_rows.first().map_or(0, Vec::len);
                let active_cols: Vec<usize> = (0..col_count)
                    .filter(|&ci| table_rows.iter().any(|r| !r[ci].trim().is_empty()))
                    .collect();

                if active_cols.len() >= 2 {
                    let mut md_lines: Vec<String> = Vec::with_capacity(table_rows.len() + 1);
                    for (idx, row) in table_rows.iter().enumerate() {
                        let cells: Vec<String> = active_cols
                            .iter()
                            .map(|&ci| sanitize_markdown_cell(&row[ci]))
                            .collect();
                        md_lines.push(format!("| {} |", cells.join(" | ")));
                        if idx == 0 {
                            let sep: Vec<&str> = vec!["---"; active_cols.len()];
                            md_lines.push(format!("| {} |", sep.join(" | ")));
                        }
                    }
                    sections.push(md_lines.join("\n"));
                }

                let trailing: Vec<String> = grid[(end + 1)..]
                    .iter()
                    .map(|row| {
                        let joined = join_tokens(
                            row.iter().map(String::as_str).filter(|c| !c.trim().is_empty()),
                        );
                        normalize_markdown_line(&joined)
                    })
                    .filter(|l| !l.is_empty())
                    .collect();
                if !trailing.is_empty() {
                    sections.push(trailing.join("\n"));
                }

                if !sections.is_empty() {
                    return sections.join("\n\n");
                }
            }
        }
    }

    clean_lines(doc)
        .into_iter()
        .map(|l| normalize_markdown_line(&l))
        .filter(|l| !l.is_empty())
        .collect::<Vec<_>>()
        .join("\n")
}

/// Fallback Markdown formatter when only plain/TSV text is available (no `OcrDocument`).
pub fn format_markdown_from_text(text: &str) -> String {
    let lines: Vec<&str> = text
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .collect();
    if lines.is_empty() {
        return String::new();
    }
    let tab_lines = lines.iter().filter(|l| l.contains('\t')).count();
    if tab_lines >= 2 {
        let rows: Vec<Vec<String>> = lines
            .iter()
            .map(|l| l.split('\t').map(sanitize_markdown_cell).collect())
            .collect();
        let max_cols = rows.iter().map(Vec::len).max().unwrap_or(1);
        if max_cols >= 2 {
            let mut md = Vec::with_capacity(rows.len() + 1);
            for (idx, mut row) in rows.into_iter().enumerate() {
                row.resize(max_cols, String::new());
                md.push(format!("| {} |", row.join(" | ")));
                if idx == 0 {
                    md.push(format!("| {} |", vec!["---"; max_cols].join(" | ")));
                }
            }
            return md.join("\n");
        }
    }
    lines
        .into_iter()
        .map(|l| normalize_markdown_line(&clean_japanese_spaces(l)))
        .collect::<Vec<_>>()
        .join("\n")
}

/// Formats an `OcrDocument` using the Code / Serial OCR confusion-reduction filter
/// (fullwidth ASCII normalization, separator space cleanup, and safe context-dependent
/// `O/0`, `I/l/|/1`, `S/5`, `B/8` correction that leaves normal English words intact).
pub fn format_code_serial(doc: &OcrDocument) -> String {
    filter_code_serial_text(&format_standard(doc))
}

/// Applies the Code / Serial confusion-reduction filter to arbitrary multi-line text.
pub fn filter_code_serial_text(input: &str) -> String {
    if input.trim().is_empty() {
        return String::new();
    }
    input
        .lines()
        .map(filter_code_serial_line)
        .collect::<Vec<_>>()
        .join("\n")
}

fn normalize_fullwidth_line(line: &str) -> String {
    let chars: Vec<char> = line.chars().collect();
    let mut out = String::with_capacity(line.len());

    for (i, &c) in chars.iter().enumerate() {
        match c {
            '\u{3000}' => out.push(' '),
            '\u{FF01}'..='\u{FF5E}' => {
                if let Some(ascii) = char::from_u32((c as u32) - 0xFEE0) {
                    out.push(ascii);
                } else {
                    out.push(c);
                }
            }
            // Unicode dashes / minus lookalikes -> ASCII hyphen-minus
            '\u{2010}' | '\u{2011}' | '\u{2012}' | '\u{2013}' | '\u{2014}' | '\u{2015}'
            | '\u{2212}' => out.push('-'),
            // Katakana prolonged sound mark: convert to '-' only when surrounded by ASCII code chars
            'ー' => {
                let left_ascii = chars[..i]
                    .iter()
                    .rev()
                    .find(|ch| !ch.is_whitespace())
                    .is_some_and(|ch| {
                        ch.is_ascii_alphanumeric()
                            || matches!(*ch, '\u{FF10}'..='\u{FF19}' | '\u{FF21}'..='\u{FF3A}' | '\u{FF41}'..='\u{FF5A}')
                    });
                let right_ascii = chars[(i + 1)..]
                    .iter()
                    .find(|ch| !ch.is_whitespace())
                    .is_some_and(|ch| {
                        ch.is_ascii_alphanumeric()
                            || matches!(*ch, '\u{FF10}'..='\u{FF19}' | '\u{FF21}'..='\u{FF3A}' | '\u{FF41}'..='\u{FF5A}')
                    });
                if left_ascii && right_ascii {
                    out.push('-');
                } else {
                    out.push(c);
                }
            }
            _ => out.push(c),
        }
    }
    out
}

fn is_pcb_single_prefix(c: char) -> bool {
    matches!(
        c,
        'R' | 'C' | 'L' | 'U' | 'Q' | 'D' | 'J' | 'P' | 'F' | 'K' | 'T' | 'Y' | 'X'
    )
}

fn collapse_code_spaces(line: &str) -> String {
    let cleaned = clean_japanese_spaces(line);
    let chars: Vec<char> = cleaned.chars().collect();
    let len = chars.len();
    let mut out = String::with_capacity(cleaned.len());

    let mut i = 0;
    while i < len {
        if chars[i] == ' ' {
            let prev = out.chars().next_back();
            let next = chars.get(i + 1).copied();
            let prev2 = {
                let mut it = out.chars().rev();
                let _ = it.next();
                it.next()
            };

            let drop_space = match (prev, next) {
                // `SN - 2026` / `A _ B` / `A / B` around code separators
                (Some(p), Some(n))
                    if matches!(p, '-' | '_' | '/' | ':') && n.is_ascii_alphanumeric() =>
                {
                    // Keep space after `:` when followed by a normal word or CJK; drop only when
                    // `:` is between ASCII alphanumerics (e.g. MAC `AA : BB`).
                    if p == ':' {
                        prev2.is_some_and(|c| c.is_ascii_alphanumeric())
                            && chars
                                .get(i + 2)
                                .is_some_and(|c| c.is_ascii_alphanumeric())
                    } else {
                        prev2.is_some_and(|c| c.is_ascii_alphanumeric())
                    }
                }
                (Some(p), Some(n))
                    if p.is_ascii_alphanumeric() && matches!(n, '-' | '_' | '/') =>
                {
                    chars
                        .get(i + 2)
                        .is_some_and(|c| c.is_ascii_alphanumeric() || *c == ' ')
                }
                // `3 . 3` / `100 , 000`
                (Some(p), Some(n)) if p.is_ascii_digit() && matches!(n, '.' | ',') => {
                    chars
                        .get(i + 2)
                        .is_some_and(|c| c.is_ascii_digit() || *c == ' ')
                }
                (Some(p), Some(n)) if matches!(p, '.' | ',') && n.is_ascii_digit() => {
                    prev2.is_some_and(|c| c.is_ascii_digit())
                }
                // `0x 1A0F` / `Ox 1A0F`
                (Some(p), Some(n))
                    if matches!(p, 'x' | 'X')
                        && matches!(prev2, Some('0' | 'O' | 'o'))
                        && (n.is_ascii_hexdigit() || matches!(n, 'O' | 'o' | 'I' | 'l' | '|')) =>
                {
                    true
                }
                // Single-letter PCB designator + space + digit (`R 102` -> `R102`, `C 04` -> `C04`)
                (Some(p), Some(n))
                    if is_pcb_single_prefix(p)
                        && n.is_ascii_digit()
                        && prev2.is_none_or(|c| !c.is_ascii_alphanumeric()) =>
                {
                    true
                }
                _ => false,
            };

            if !drop_space {
                out.push(' ');
            }
        } else {
            out.push(chars[i]);
        }
        i += 1;
    }

    out
}

fn is_hex_body_char(c: char) -> bool {
    c.is_ascii_hexdigit() || matches!(c, 'O' | 'o' | 'Ø' | 'ø' | 'I' | 'l' | '|' | '_')
}

fn is_code_run_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.' | ':' | '/' | ',' | '|' | 'Ø' | 'ø')
}

fn is_numeric_confusable(c: char) -> bool {
    matches!(c, 'O' | 'o' | 'Ø' | 'ø' | 'I' | 'l' | '|' | 'S' | 'B')
}

fn has_digit_after_run(chars: &[char], idx: usize, pred: fn(char) -> bool) -> bool {
    let mut j = idx + 1;
    while j < chars.len() && pred(chars[j]) {
        j += 1;
    }
    j < chars.len() && chars[j].is_ascii_digit()
}

fn count_leading_digits(slice: &[char]) -> usize {
    slice.iter().take_while(|c| c.is_ascii_digit()).count()
}

fn fix_alnum_segment(seg: &str, in_numeric_dotted_run: bool) -> String {
    let mut chars: Vec<char> = seg.chars().collect();
    let len = chars.len();
    if len == 0 {
        return String::new();
    }

    // Special case: single-char confusable inside an otherwise numeric dot-separated run (e.g. `192.168.O.l`, `v1.O`)
    if in_numeric_dotted_run && len == 1 {
        return match chars[0] {
            'O' | 'o' | 'Ø' | 'ø' => "0".to_string(),
            'I' | 'l' | '|' => "1".to_string(),
            _ => seg.to_string(),
        };
    }

    // Hex literal (`0x...`, `0X...`, `Ox...`, `ox...`, `Øx...`)
    if len >= 4
        && matches!(chars[0], '0' | 'O' | 'o' | 'Ø' | 'ø')
        && matches!(chars[1], 'x' | 'X')
        && chars[2..].iter().all(|&c| is_hex_body_char(c))
    {
        if matches!(chars[0], 'O' | 'o' | 'Ø' | 'ø') {
            chars[0] = '0';
        }
        for c in &mut chars[2..] {
            match *c {
                'O' | 'o' | 'Ø' | 'ø' => *c = '0',
                'I' | 'l' | '|' => *c = '1',
                _ => {}
            }
        }
        return chars.into_iter().collect();
    }

    let digit_count = chars.iter().filter(|c| c.is_ascii_digit()).count();
    let has_pipe = chars.contains(&'|');

    // Pure alphabetic English words (zero digits, zero '|') are NEVER altered.
    if digit_count == 0 && !has_pipe {
        return seg.to_string();
    }

    // First convert unambiguous slashed-zero OCR artifacts (`Ø`/`ø`) inside any digit-bearing token
    // (e.g. Consolas `R102` -> `RIØ2`, `C04` -> `CØ4`, `20` -> `2Ø`, `AIØ8` -> `A108`).
    for c in &mut chars {
        if matches!(*c, 'Ø' | 'ø') {
            *c = '0';
        }
    }
    let digit_count = chars.iter().filter(|c| c.is_ascii_digit()).count();

    let all_digit_or_confusable = chars
        .iter()
        .all(|&c| c.is_ascii_digit() || is_numeric_confusable(c));

    // Pure-numeric candidate (e.g. `2O26`, `O4l8`, `10O`, `l234`, `12S4`, `8B0`, `I024`).
    // Reject tokens starting with 2+ consecutive letters (e.g. `ISO9001`, `BIOS12`, `IO123`, `OS10`).
    let starts_like_number = chars[0].is_ascii_digit()
        || (len >= 2
            && chars[1].is_ascii_digit()
            && (matches!(chars[0], 'O' | 'o' | 'l' | '|')
                || (chars[0] == 'I'
                    && len >= 3
                    && chars[1..].iter().filter(|c| c.is_ascii_digit()).count() >= 2)));

    if all_digit_or_confusable && digit_count >= 1 && starts_like_number {
        let allow_sb = len >= 3 && digit_count >= 2 && digit_count * 2 >= len;
        for i in 0..len {
            let prev_is_digit = i > 0 && chars[i - 1].is_ascii_digit();
            let next_is_digit = i + 1 < len && chars[i + 1].is_ascii_digit();
            match chars[i] {
                'O' | 'o' => chars[i] = '0',
                'I' | 'l' | '|' => chars[i] = '1',
                'S' if allow_sb && (prev_is_digit || (i > 0 && next_is_digit)) => {
                    chars[i] = '5';
                }
                'B' if allow_sb && (prev_is_digit || (i > 0 && next_is_digit)) => {
                    chars[i] = '8';
                }
                _ => {}
            }
        }
        return chars.into_iter().collect();
    }

    // Mixed alphanumeric code / PCB silkscreen (e.g. `R1O2`, `Ul2`, `U|2`, `STM32F4O1`, `RO102`)
    // Normal words & technical acronyms like `ISO9001`, `GPIO12`, `I2C`, `CO2`, `H2O` stay intact.
    for i in 0..len {
        let prev_is_digit = i > 0 && chars[i - 1].is_ascii_digit();
        let next_is_digit = i + 1 < len && chars[i + 1].is_ascii_digit();

        match chars[i] {
            'l' | '|' => {
                if prev_is_digit || next_is_digit {
                    chars[i] = '1';
                }
            }
            'O' | 'o' => {
                let after_digit = prev_is_digit
                    && (next_is_digit
                        || digit_count >= 2
                        || has_digit_after_run(&chars, i, |c| matches!(c, 'O' | 'o')));
                let pcb_prefix_zero = i == 1
                    && is_pcb_single_prefix(chars[0])
                    && count_leading_digits(&chars[2..]) >= 2;
                if after_digit || pcb_prefix_zero {
                    chars[i] = '0';
                }
            }
            'I' => {
                let after_digit = prev_is_digit && (next_is_digit || digit_count >= 2);
                let pcb_prefix_one = i == 1
                    && is_pcb_single_prefix(chars[0])
                    && count_leading_digits(&chars[2..]) >= 2;
                if after_digit || pcb_prefix_one {
                    chars[i] = '1';
                }
            }
            _ => {}
        }
    }

    chars.into_iter().collect()
}

fn fix_code_run(run: &str) -> String {
    // Preserve URLs intact.
    let lower = run.to_ascii_lowercase();
    if lower.starts_with("http://") || lower.starts_with("https://") {
        return run.to_string();
    }

    // Check if run is a dotted numeric sequence like `192.168.O.l` or `v1.O`.
    let dot_parts: Vec<&str> = run.split('.').collect();
    let numeric_dot_parts = dot_parts
        .iter()
        .filter(|p| !p.is_empty() && p.chars().all(|c| c.is_ascii_digit()))
        .count();
    let in_numeric_dotted_run = dot_parts.len() >= 2 && numeric_dot_parts >= 1;

    let mut out = String::with_capacity(run.len());
    let mut seg_start = 0usize;
    for (idx, ch) in run.char_indices() {
        if matches!(ch, '-' | '_' | '/' | ':' | '.' | ',') {
            if idx > seg_start {
                out.push_str(&fix_alnum_segment(
                    &run[seg_start..idx],
                    in_numeric_dotted_run,
                ));
            }
            out.push(ch);
            seg_start = idx + ch.len_utf8();
        }
    }
    if seg_start < run.len() {
        out.push_str(&fix_alnum_segment(&run[seg_start..], in_numeric_dotted_run));
    }
    out
}

fn filter_code_serial_line(line: &str) -> String {
    let normalized = normalize_fullwidth_line(line);
    let collapsed = collapse_code_spaces(&normalized);
    if collapsed.is_empty() {
        return String::new();
    }

    let mut out = String::with_capacity(collapsed.len());
    let mut run_start: Option<usize> = None;

    for (idx, ch) in collapsed.char_indices() {
        if is_code_run_char(ch) {
            if run_start.is_none() {
                run_start = Some(idx);
            }
        } else {
            if let Some(start) = run_start.take() {
                out.push_str(&fix_code_run(&collapsed[start..idx]));
            }
            out.push(ch);
        }
    }
    if let Some(start) = run_start {
        out.push_str(&fix_code_run(&collapsed[start..]));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wb(text: &str, x: f32, y: f32, width: f32, height: f32) -> OcrWordBox {
        OcrWordBox {
            text: text.to_string(),
            x,
            y,
            width,
            height,
        }
    }

    #[test]
    fn removes_spurious_japanese_spaces_while_preserving_english_spaces() {
        assert_eq!(
            clean_japanese_spaces("東京 都 渋谷 区 1 - 2 - 3"),
            "東京都渋谷区1 - 2 - 3"
        );
        assert_eq!(
            clean_japanese_spaces("会議 は 10 時 から です 。"),
            "会議は10時からです。"
        );
        assert_eq!(
            clean_japanese_spaces("Hello World from KiriOCR 2026"),
            "Hello World from KiriOCR 2026"
        );
        assert_eq!(
            clean_japanese_spaces("Rust と GPUI で 超 軽量 アプリ を 作成 ！"),
            "RustとGPUIで超軽量アプリを作成！"
        );
        assert_eq!(
            clean_japanese_spaces("Hello , World ! ( test )"),
            "Hello, World! (test)"
        );
    }

    #[test]
    fn standard_mode_preserves_lines_and_cleans_cjk_words() {
        let doc = OcrDocument {
            language: "ja".into(),
            lines: vec![
                OcrLineBox {
                    text: "請求 書 番号 : INV - 001".into(),
                    words: vec![
                        wb("請求", 10.0, 10.0, 40.0, 20.0),
                        wb("書", 52.0, 10.0, 20.0, 20.0),
                        wb("番号", 74.0, 10.0, 40.0, 20.0),
                        wb(":", 116.0, 10.0, 8.0, 20.0),
                        wb("INV-001", 130.0, 10.0, 70.0, 20.0),
                    ],
                },
                OcrLineBox {
                    text: "Open AI API Key".into(),
                    words: vec![
                        wb("Open", 10.0, 40.0, 40.0, 20.0),
                        wb("AI", 55.0, 40.0, 20.0, 20.0),
                        wb("API", 80.0, 40.0, 30.0, 20.0),
                        wb("Key", 115.0, 40.0, 30.0, 20.0),
                    ],
                },
            ],
            ..Default::default()
        };

        assert_eq!(
            format_document(&doc, FormatMode::Standard),
            "請求書番号: INV-001\nOpen AI API Key"
        );
    }

    #[test]
    fn single_line_mode_joins_cjk_without_space_and_english_with_space() {
        let doc_jp = OcrDocument {
            language: "ja".into(),
            lines: vec![
                OcrLineBox {
                    text: "画面 を 切り 抜い て".into(),
                    words: vec![],
                },
                OcrLineBox {
                    text: "すぐ に コピー でき ます 。".into(),
                    words: vec![],
                },
            ],
            ..Default::default()
        };
        assert_eq!(
            format_document(&doc_jp, FormatMode::SingleLine),
            "画面を切り抜いてすぐにコピーできます。"
        );

        let doc_en = OcrDocument {
            language: "en-US".into(),
            lines: vec![
                OcrLineBox {
                    text: "Fast offline".into(),
                    words: vec![],
                },
                OcrLineBox {
                    text: "screen OCR".into(),
                    words: vec![],
                },
            ],
            ..Default::default()
        };
        assert_eq!(
            format_document(&doc_en, FormatMode::SingleLine),
            "Fast offline screen OCR"
        );
    }

    #[test]
    fn table_tsv_mode_clusters_rows_and_aligns_columns_including_missing_cells() {
        let doc = OcrDocument {
            language: "ja".into(),
            lines: vec![
                // Row 0: Header
                OcrLineBox {
                    text: "品 名 数量 金額".into(),
                    words: vec![
                        wb("品", 20.0, 20.0, 20.0, 20.0),
                        wb("名", 42.0, 20.0, 20.0, 20.0),
                        wb("数量", 200.0, 21.0, 40.0, 20.0),
                        wb("金額", 340.0, 19.0, 40.0, 20.0),
                    ],
                },
                // Row 1: Item 1 (right-aligned number under 数量)
                OcrLineBox {
                    text: "りんご 3 300 円".into(),
                    words: vec![
                        wb("りんご", 20.0, 60.0, 60.0, 20.0),
                        wb("3", 225.0, 61.0, 14.0, 20.0),
                        wb("300", 335.0, 60.0, 32.0, 20.0),
                        wb("円", 369.0, 60.0, 20.0, 20.0),
                    ],
                },
                // Row 2: Total row with empty middle column!
                OcrLineBox {
                    text: "合計 300 円".into(),
                    words: vec![
                        wb("合計", 20.0, 100.0, 40.0, 20.0),
                        wb("300", 335.0, 100.0, 32.0, 20.0),
                        wb("円", 369.0, 100.0, 20.0, 20.0),
                    ],
                },
            ],
            ..Default::default()
        };

        let tsv = format_document(&doc, FormatMode::TableTsv);
        assert_eq!(tsv, "品名\t数量\t金額\nりんご\t3\t300円\n合計\t\t300円");
    }

    #[test]
    fn table_tsv_handles_empty_document_gracefully() {
        let empty = OcrDocument::default();
        assert!(empty.is_empty());
        assert_eq!(format_document(&empty, FormatMode::TableTsv), "");
        assert_eq!(format_document(&empty, FormatMode::Standard), "");
        assert_eq!(format_document(&empty, FormatMode::SingleLine), "");
    }

    #[test]
    fn table_tsv_picks_best_overlapping_column_when_first_column_is_blank() {
        let doc = OcrDocument {
            language: "ja".into(),
            lines: vec![
                OcrLineBox {
                    text: "項目 値".into(),
                    words: vec![
                        // Col 0: [10..80], Col 1: [110..190] (gap = 30px > 23px)
                        wb("項目", 10.0, 10.0, 70.0, 20.0),
                        wb("値", 110.0, 10.0, 80.0, 20.0),
                    ],
                },
                OcrLineBox {
                    text: "999".into(),
                    words: vec![
                        // col_pad = 7px -> Col 0 padded right edge = 87px.
                        // Cell [85..185] barely grazes Col 0 by 2px, while overlapping Col 1 by 75px.
                        wb("999", 85.0, 45.0, 100.0, 20.0),
                    ],
                },
            ],
            ..Default::default()
        };
        assert_eq!(format_document(&doc, FormatMode::TableTsv), "項目\t値\n\t999");
    }

    #[test]
    fn markdown_mode_formats_table_as_gfm_with_optional_captions_and_pipe_escape() {
        let doc = OcrDocument {
            language: "ja".into(),
            lines: vec![
                OcrLineBox {
                    text: "部品発注リスト".into(),
                    words: vec![wb("部品発注リスト", 20.0, 10.0, 220.0, 22.0)],
                },
                OcrLineBox {
                    text: "部品番号 品名 数量".into(),
                    words: vec![
                        wb("部品番号", 20.0, 60.0, 80.0, 20.0),
                        wb("品名", 180.0, 60.0, 40.0, 20.0),
                        wb("数量", 360.0, 60.0, 40.0, 20.0),
                    ],
                },
                OcrLineBox {
                    text: "R102 A|B抵抗 20".into(),
                    words: vec![
                        wb("R102", 20.0, 100.0, 50.0, 20.0),
                        wb("A|B抵抗", 180.0, 100.0, 80.0, 20.0),
                        wb("20", 365.0, 100.0, 25.0, 20.0),
                    ],
                },
                OcrLineBox {
                    text: "合計 20".into(),
                    words: vec![
                        wb("合計", 20.0, 140.0, 40.0, 20.0),
                        wb("20", 365.0, 140.0, 25.0, 20.0),
                    ],
                },
                OcrLineBox {
                    text: "・備考テスト".into(),
                    words: vec![wb("・備考テスト", 20.0, 190.0, 180.0, 20.0)],
                },
            ],
            ..Default::default()
        };

        let md = format_document(&doc, FormatMode::Markdown);
        assert_eq!(
            md,
            "部品発注リスト\n\n| 部品番号 | 品名 | 数量 |\n| --- | --- | --- |\n| R102 | A\\|B抵抗 | 20 |\n| 合計 |  | 20 |\n\n- 備考テスト"
        );
    }

    #[test]
    fn markdown_mode_separates_continuous_append_blocks_cleanly() {
        let block1 = OcrDocument {
            language: "ja".into(),
            lines: vec![
                OcrLineBox {
                    text: "項目 値".into(),
                    words: vec![
                        wb("項目", 10.0, 10.0, 40.0, 20.0),
                        wb("値", 160.0, 10.0, 25.0, 20.0),
                    ],
                },
                OcrLineBox {
                    text: "電圧 3.3V".into(),
                    words: vec![
                        wb("電圧", 10.0, 50.0, 40.0, 20.0),
                        wb("3.3V", 160.0, 50.0, 45.0, 20.0),
                    ],
                },
            ],
            ..Default::default()
        };
        let block2 = OcrDocument {
            language: "ja".into(),
            lines: vec![
                OcrLineBox {
                    text: "・確認事項1".into(),
                    words: vec![],
                },
                OcrLineBox {
                    text: "• 確認事項2".into(),
                    words: vec![],
                },
            ],
            ..Default::default()
        };

        let combined = format_documents(&[block1, block2], FormatMode::Markdown);
        assert_eq!(
            combined,
            "| 項目 | 値 |\n| --- | --- |\n| 電圧 | 3.3V |\n\n- 確認事項1\n- 確認事項2"
        );
    }

    #[test]
    fn code_serial_filter_fixes_pcb_serial_hex_and_fullwidth_without_breaking_english_words() {
        // PCB silkscreen, hex, serial numbers, pure numeric confusions, and fullwidth ASCII
        assert_eq!(filter_code_serial_text("R1O2  C04  Ul2  U|2"), "R102 C04 U12 U12");
        assert_eq!(filter_code_serial_text("Ox1AOF  0x 1AlO  0xDEAD_BEEF"), "0x1A0F 0x1A10 0xDEAD_BEEF");
        assert_eq!(filter_code_serial_text("SN - 2O26 - O4l8"), "SN-2026-0418");
        assert_eq!(filter_code_serial_text("Ｒ１Ｏ２　ＳＮ－２０２６－０４１８"), "R102 SN-2026-0418");
        assert_eq!(filter_code_serial_text("R 102  C 04  3 . 3V  100 , 000"), "R102 C04 3.3V 100,000");
        assert_eq!(filter_code_serial_text("12S4  8B0  10O  O418  l234"), "1254 880 100 0418 1234");
        assert_eq!(filter_code_serial_text("192.16B.O.l"), "192.168.0.1");
        assert_eq!(filter_code_serial_text("STM32F4O1  RO102  UI12"), "STM32F401 R0102 U112");
        assert_eq!(filter_code_serial_text("RIØ2  CØ4  2Ø  LOT-AlØ8"), "R102 C04 20 LOT-A108");

        // Normal English words, technical acronyms, URLs, and Japanese katakana MUST NOT be corrupted
        assert_eq!(
            filter_code_serial_text("Hello World OPEN SERIAL BOARD IO OK BUILD"),
            "Hello World OPEN SERIAL BOARD IO OK BUILD"
        );
        assert_eq!(
            filter_code_serial_text("ISO9001 BIOS12 IO123 GPIO12 I2C USB3 H2O CO2 S1 B2"),
            "ISO9001 BIOS12 IO123 GPIO12 I2C USB3 H2O CO2 S1 B2"
        );
        assert_eq!(
            filter_code_serial_text("https://example.com/v1/info"),
            "https://example.com/v1/info"
        );
        assert_eq!(
            filter_code_serial_text("コード・数値モードのシリアル確認: SN-2O26-O4l8"),
            "コード・数値モードのシリアル確認: SN-2026-0418"
        );
    }
}
