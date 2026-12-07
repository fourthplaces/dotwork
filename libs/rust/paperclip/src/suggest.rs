//! Pure-std deterministic fuzzy suggestion engine for compiler diagnostics.
//!
//! Uses Optimal String Alignment (restricted Damerau-Levenshtein) distance with case-insensitive
//! scoring, prefix preference, and strict lexicographical tie-breaking so both humans and LLMs
//! receive crisp, deterministic `"Did you mean ...?"` suggestions.

use std::collections::BTreeSet;

/// Compute the Optimal String Alignment (Damerau-Levenshtein) edit distance between two Unicode
/// strings, counting insertions, deletions, substitutions, and adjacent transpositions as cost 1.
pub fn damerau_levenshtein(a: &str, b: &str) -> usize {
    let a_chars: Vec<char> = a.chars().collect();
    let b_chars: Vec<char> = b.chars().collect();
    let n = a_chars.len();
    let m = b_chars.len();

    if n == 0 {
        return m;
    }
    if m == 0 {
        return n;
    }

    let width = m + 1;
    let mut dp = vec![0usize; (n + 1) * width];
    for i in 0..=n {
        dp[i * width] = i;
    }
    for (j, cell) in dp.iter_mut().enumerate().take(m + 1) {
        *cell = j;
    }

    for i in 1..=n {
        for j in 1..=m {
            let cost = usize::from(a_chars[i - 1] != b_chars[j - 1]);
            let mut best = (dp[(i - 1) * width + j] + 1)
                .min(dp[i * width + (j - 1)] + 1)
                .min(dp[(i - 1) * width + (j - 1)] + cost);
            if i > 1
                && j > 1
                && a_chars[i - 1] == b_chars[j - 2]
                && a_chars[i - 2] == b_chars[j - 1]
            {
                best = best.min(dp[(i - 2) * width + (j - 2)] + 1);
            }
            dp[i * width + j] = best;
        }
    }

    dp[n * width + m]
}

fn max_edit_distance(query_len: usize) -> usize {
    match query_len {
        0 => 0,
        1..=2 => 1,
        3..=5 => 2,
        6..=9 => 3,
        n => (n / 3).min(4),
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct MatchRank<'a> {
    /// 0 = exact case-insensitive match, 1 = edit/leaf distance match, 2 = prefix-only match
    tier: u8,
    /// Case-insensitive Damerau-Levenshtein distance (lower is better)
    ci_distance: usize,
    /// 0 if candidate starts with query (case-insensitive), 1 if query starts with candidate, 2 otherwise
    prefix_penalty: u8,
    /// Prefer direct full-name matches over trailing-leaf matches when distance & prefix tie
    is_leaf_match: bool,
    /// Case-sensitive distance to prefer exact casing when tied
    cs_distance: usize,
    /// Length difference to prefer closer-length candidates
    len_diff: usize,
    /// Deterministic lexicographical tie-breaker
    candidate: &'a str,
}

fn score_candidate<'a>(query: &str, query_lower: &str, query_len: usize, cand: &'a str) -> Option<MatchRank<'a>> {
    if query.is_empty() || cand.is_empty() || cand == query {
        return None;
    }
    let cand_lower = cand.to_lowercase();
    let cand_len = cand_lower.chars().count();
    let ci_distance = damerau_levenshtein(query_lower, &cand_lower);
    let cs_distance = damerau_levenshtein(query, cand);
    let len_diff = query_len.abs_diff(cand_len);

    let is_cand_prefix = query_len >= 2 && cand_lower.starts_with(query_lower);
    let is_query_prefix = cand_len >= 2 && query_lower.starts_with(&cand_lower);
    let prefix_penalty = if is_cand_prefix {
        0
    } else if is_query_prefix {
        1
    } else {
        2
    };

    if ci_distance == 0 {
        return Some(MatchRank {
            tier: 0,
            ci_distance: 0,
            prefix_penalty,
            is_leaf_match: false,
            cs_distance,
            len_diff,
            candidate: cand,
        });
    }

    let threshold = max_edit_distance(query_len);
    let max_len = query_len.max(cand_len);
    if ci_distance <= threshold && ci_distance < max_len {
        return Some(MatchRank {
            tier: 1,
            ci_distance,
            prefix_penalty,
            is_leaf_match: false,
            cs_distance,
            len_diff,
            candidate: cand,
        });
    }

    // Allow strong prefix matches (e.g. `prim` -> `primary`, `btn` -> `btnPrimary`) or a 1-edit
    // typo on a prefix (e.g. `hvoer` -> `hovered`) when length gap is modest.
    if (is_cand_prefix && (query_len >= 3 || query_len * 3 >= cand_len))
        || (is_query_prefix && cand_len >= 3 && len_diff <= 4)
    {
        return Some(MatchRank {
            tier: 2,
            ci_distance,
            prefix_penalty,
            is_leaf_match: false,
            cs_distance,
            len_diff,
            candidate: cand,
        });
    }

    if query_len >= 4 && cand_len > query_len && cand_len - query_len <= 4 {
        let cand_prefix: String = cand_lower.chars().take(query_len).collect();
        let prefix_dist = damerau_levenshtein(query_lower, &cand_prefix);
        if prefix_dist <= 1 {
            return Some(MatchRank {
                tier: 2,
                ci_distance: prefix_dist + (cand_len - query_len),
                prefix_penalty: 1,
                is_leaf_match: false,
                cs_distance,
                len_diff,
                candidate: cand,
            });
        }
    }

    // For unqualified queries (e.g. `lght`, `accnt`, `badg`) against dotted candidates
    // (`theme.light`, `theme.accent`, `header.badge`), match against the trailing leaf segment.
    if !query.contains('.') {
        if let Some((_, leaf)) = cand.rsplit_once('.') {
            let leaf_lower = leaf.to_lowercase();
            let leaf_len = leaf_lower.chars().count();
            let leaf_dist = damerau_levenshtein(query_lower, &leaf_lower);
            let leaf_max = query_len.max(leaf_len);
            if leaf_dist == 0 || (leaf_dist <= threshold && leaf_dist < leaf_max) {
                return Some(MatchRank {
                    tier: if leaf_dist == 0 { 0 } else { 1 },
                    ci_distance: leaf_dist,
                    prefix_penalty: if query_len >= 2 && leaf_lower.starts_with(query_lower) {
                        0
                    } else {
                        2
                    },
                    is_leaf_match: true,
                    cs_distance: damerau_levenshtein(query, leaf),
                    len_diff: query_len.abs_diff(leaf_len),
                    candidate: cand,
                });
            }
        }
    }

    None
}

/// Return up to `k` best fuzzy suggestions for `query` from `candidates`, deterministically ordered.
pub fn suggest_top_k<'a>(
    query: &str,
    candidates: impl IntoIterator<Item = &'a str>,
    k: usize,
) -> Vec<&'a str> {
    if query.is_empty() || k == 0 {
        return Vec::new();
    }
    let query_lower = query.to_lowercase();
    let query_len = query_lower.chars().count();

    let mut seen = BTreeSet::new();
    let mut scored: Vec<MatchRank<'a>> = Vec::new();
    for cand in candidates {
        if !seen.insert(cand) {
            continue;
        }
        if let Some(rank) = score_candidate(query, &query_lower, query_len, cand) {
            scored.push(rank);
        }
    }
    scored.sort();
    scored.into_iter().take(k).map(|r| r.candidate).collect()
}

/// Return the single closest fuzzy suggestion for `query` from `candidates`, if one clears the
/// similarity threshold.
pub fn suggest_closest<'a>(
    query: &str,
    candidates: impl IntoIterator<Item = &'a str>,
) -> Option<&'a str> {
    suggest_top_k(query, candidates, 1).into_iter().next()
}

/// Format a deterministic, concise list of available candidates (capped at `max_items`).
pub fn format_available_list(candidates: &[String], max_items: usize) -> String {
    let unique: BTreeSet<&str> = candidates.iter().map(String::as_str).collect();
    let total = unique.len();
    if total == 0 {
        return String::new();
    }
    let shown: Vec<String> = unique
        .into_iter()
        .take(max_items)
        .map(|s| format!("`{s}`"))
        .collect();
    if total > max_items {
        format!("{}, ... (+{} more)", shown.join(", "), total - max_items)
    } else {
        shown.join(", ")
    }
}

/// Build an optional `" Did you mean `best`?"` suffix suitable for appending to a diagnostic message.
pub fn did_you_mean_suffix(query: &str, candidates: &[String]) -> String {
    match suggest_closest(query, candidates.iter().map(String::as_str)) {
        Some(best) => format!(" Did you mean `{best}`?"),
        None => String::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn damerau_levenshtein_handles_transpositions_and_edits() {
        assert_eq!(damerau_levenshtein("accent", "accent"), 0);
        assert_eq!(damerau_levenshtein("accnt", "accent"), 1);
        assert_eq!(damerau_levenshtein("accetn", "accent"), 1); // transposition
        assert_eq!(damerau_levenshtein("hvoer", "hover"), 1); // transposition
        assert_eq!(damerau_levenshtein("", "abc"), 3);
    }

    #[test]
    fn suggest_closest_prefers_closest_and_breaks_ties_deterministically() {
        let cands = ["surface", "accent", "ink", "muted"];
        assert_eq!(suggest_closest("accnt", cands), Some("accent"));
        assert_eq!(suggest_closest("ACCENT", cands), Some("accent"));
        assert_eq!(suggest_closest("surfce", cands), Some("surface"));
        assert_eq!(suggest_closest("zzzzzz", cands), None);

        // Tie-breaking: "cat" vs ["bat", "hat"] -> both distance 1 -> lexicographical "bat"
        assert_eq!(suggest_closest("cat", ["hat", "bat"]), Some("bat"));
        assert_eq!(suggest_closest("cat", ["bat", "hat"]), Some("bat"));
    }

    #[test]
    fn suggest_closest_matches_prefixes_and_formats_lists() {
        assert_eq!(
            suggest_closest("prim", ["secondary", "primary", "muted"]),
            Some("primary")
        );
        let many: Vec<String> = (1..=10).map(|i| format!("tok{i:02}")).collect();
        let formatted = format_available_list(&many, 4);
        assert_eq!(formatted, "`tok01`, `tok02`, `tok03`, `tok04`, ... (+6 more)");
    }
}
