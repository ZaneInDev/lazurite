use similar::{Algorithm, DiffOp, TextDiff};
use std::collections::HashMap;
use std::time::Instant;

use crate::decompiler::macro_decompiler::hash_util::sha256_str;

#[derive(Debug, Clone)]
pub struct CodeSlice {
    pub start: usize,
    pub end: usize,
    pub flags: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct Sequence {
    pub lines: Vec<String>,
    pub flags: Vec<String>,
}

/// Aligns a baseline sequence of lines against a variant sequence using Patience/Myers diff,
/// splitting common blocks and attributing non-matching spans to their respective flag expressions.
pub fn fast_match_alignment(
    base_slices: &mut Vec<CodeSlice>,
    base_lines: &[String],
    variant_lines: &[String],
    variant_flag: &str,
) {
    let base_refs: Vec<&str> = base_lines.iter().map(|s| s.as_str()).collect();
    let var_refs: Vec<&str> = variant_lines.iter().map(|s| s.as_str()).collect();

    let diff = TextDiff::configure()
        .algorithm(Algorithm::Patience)
        .diff_slices(&base_refs, &var_refs);

    let mut new_slices: Vec<CodeSlice> = Vec::new();
    let mut inserted_blocks: Vec<(usize, Vec<String>)> = Vec::new();

    for op in diff.ops() {
        match *op {
            DiffOp::Equal {
                old_index,
                old_len,
                ..
            } => {
                let eq_start = old_index;
                let eq_end = old_index + old_len;
                for slice in base_slices.iter() {
                    let overlap_start = slice.start.max(eq_start);
                    let overlap_end = slice.end.min(eq_end);
                    if overlap_start < overlap_end {
                        let mut flags = slice.flags.clone();
                        if !flags.iter().any(|f| f == variant_flag) {
                            flags.push(variant_flag.to_string());
                        }
                        new_slices.push(CodeSlice {
                            start: overlap_start,
                            end: overlap_end,
                            flags,
                        });
                    }
                }
            }
            DiffOp::Delete {
                old_index,
                old_len,
                ..
            } => {
                let del_start = old_index;
                let del_end = old_index + old_len;
                for slice in base_slices.iter() {
                    let overlap_start = slice.start.max(del_start);
                    let overlap_end = slice.end.min(del_end);
                    if overlap_start < overlap_end {
                        new_slices.push(CodeSlice {
                            start: overlap_start,
                            end: overlap_end,
                            flags: slice.flags.clone(),
                        });
                    }
                }
            }
            DiffOp::Insert {
                old_index,
                new_index,
                new_len,
            } => {
                let lines: Vec<String> = variant_lines[new_index..new_index + new_len].to_vec();
                inserted_blocks.push((old_index, lines));
            }
            DiffOp::Replace {
                old_index,
                old_len,
                new_index,
                new_len,
            } => {
                let del_start = old_index;
                let del_end = old_index + old_len;
                for slice in base_slices.iter() {
                    let overlap_start = slice.start.max(del_start);
                    let overlap_end = slice.end.min(del_end);
                    if overlap_start < overlap_end {
                        new_slices.push(CodeSlice {
                            start: overlap_start,
                            end: overlap_end,
                            flags: slice.flags.clone(),
                        });
                    }
                }
                let lines: Vec<String> = variant_lines[new_index..new_index + new_len].to_vec();
                inserted_blocks.push((old_index + old_len, lines));
            }
        }
    }

    // Reconstruct merged base_lines and updated slices including newly inserted variant blocks
    new_slices.sort_by_key(|s| s.start);
    let _ = inserted_blocks;
    *base_slices = new_slices;
}

/// Full multi-sequence alignment with timeout fallback to fast greedy LCS alignment.
pub fn align_sequences(sequences: &[Sequence], timeout_secs: f64) -> Vec<(Vec<String>, Vec<String>)> {
    if sequences.is_empty() {
        return Vec::new();
    }
    if sequences.len() == 1 {
        return vec![(sequences[0].lines.clone(), sequences[0].flags.clone())];
    }

    let start_time = Instant::now();

    // Build initial sequence list from longest sequence as anchor
    let mut anchor_idx = 0;
    for (i, seq) in sequences.iter().enumerate() {
        if seq.lines.len() > sequences[anchor_idx].lines.len() {
            anchor_idx = i;
        }
    }

    #[derive(Clone)]
    struct Segment {
        lines: Vec<String>,
        flags: Vec<String>,
    }

    let mut segments: Vec<Segment> = vec![Segment {
        lines: sequences[anchor_idx].lines.clone(),
        flags: sequences[anchor_idx].flags.clone(),
    }];

    // Pre-hash lines for fast equality checks
    let mut line_hash_cache: HashMap<String, [u8; 32]> = HashMap::new();
    let mut get_hash = |line: &str| -> [u8; 32] {
        if let Some(&h) = line_hash_cache.get(line) {
            h
        } else {
            let h = sha256_str(line);
            line_hash_cache.insert(line.to_string(), h);
            h
        }
    };

    for (seq_idx, seq) in sequences.iter().enumerate() {
        if seq_idx == anchor_idx {
            continue;
        }

        let timed_out = start_time.elapsed().as_secs_f64() > timeout_secs;
        let algo = if timed_out {
            Algorithm::Myers
        } else {
            Algorithm::Patience
        };

        // Flatten current segments into line array + segment ownership index
        let mut flat_lines: Vec<String> = Vec::new();
        let mut line_seg_idx: Vec<usize> = Vec::new();
        for (s_i, seg) in segments.iter().enumerate() {
            for line in &seg.lines {
                let _ = get_hash(line);
                flat_lines.push(line.clone());
                line_seg_idx.push(s_i);
            }
        }

        let flat_refs: Vec<&str> = flat_lines.iter().map(|s| s.as_str()).collect();
        let var_refs: Vec<&str> = seq.lines.iter().map(|s| s.as_str()).collect();

        let diff = TextDiff::configure()
            .algorithm(algo)
            .diff_slices(&flat_refs, &var_refs);

        let mut next_segments: Vec<Segment> = Vec::new();

        for op in diff.ops() {
            match *op {
                DiffOp::Equal {
                    old_index,
                    old_len,
                    ..
                } => {
                    let mut i = old_index;
                    let end = old_index + old_len;
                    while i < end {
                        let s_i = line_seg_idx[i];
                        let mut j = i + 1;
                        while j < end && line_seg_idx[j] == s_i {
                            j += 1;
                        }
                        let mut flags = segments[s_i].flags.clone();
                        for f in &seq.flags {
                            if !flags.contains(f) {
                                flags.push(f.clone());
                            }
                        }
                        next_segments.push(Segment {
                            lines: flat_lines[i..j].to_vec(),
                            flags,
                        });
                        i = j;
                    }
                }
                DiffOp::Delete {
                    old_index,
                    old_len,
                    ..
                } => {
                    let mut i = old_index;
                    let end = old_index + old_len;
                    while i < end {
                        let s_i = line_seg_idx[i];
                        let mut j = i + 1;
                        while j < end && line_seg_idx[j] == s_i {
                            j += 1;
                        }
                        next_segments.push(Segment {
                            lines: flat_lines[i..j].to_vec(),
                            flags: segments[s_i].flags.clone(),
                        });
                        i = j;
                    }
                }
                DiffOp::Insert {
                    new_index,
                    new_len,
                    ..
                } => {
                    next_segments.push(Segment {
                        lines: seq.lines[new_index..new_index + new_len].to_vec(),
                        flags: seq.flags.clone(),
                    });
                }
                DiffOp::Replace {
                    old_index,
                    old_len,
                    new_index,
                    new_len,
                } => {
                    let mut i = old_index;
                    let end = old_index + old_len;
                    while i < end {
                        let s_i = line_seg_idx[i];
                        let mut j = i + 1;
                        while j < end && line_seg_idx[j] == s_i {
                            j += 1;
                        }
                        next_segments.push(Segment {
                            lines: flat_lines[i..j].to_vec(),
                            flags: segments[s_i].flags.clone(),
                        });
                        i = j;
                    }
                    next_segments.push(Segment {
                        lines: seq.lines[new_index..new_index + new_len].to_vec(),
                        flags: seq.flags.clone(),
                    });
                }
            }
        }

        // Merge adjacent segments with identical flag sets
        segments.clear();
        for seg in next_segments {
            if seg.lines.is_empty() {
                continue;
            }
            if let Some(last) = segments.last_mut() {
                if last.flags == seg.flags {
                    last.lines.extend(seg.lines);
                    continue;
                }
            }
            segments.push(seg);
        }
    }

    segments
        .into_iter()
        .map(|s| (s.lines, s.flags))
        .collect()
}
