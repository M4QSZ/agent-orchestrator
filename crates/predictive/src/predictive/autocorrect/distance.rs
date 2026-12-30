//! Distancia Damerau-Levenshtein <= 1 sin allocs en heap ponderada por proximidad QWERTY.

fn qwerty_pos(c: char) -> Option<(f32, f32)> {
    let row0 = "qwertyuiop";
    let row1 = "asdfghjklñ";
    let row2 = "zxcvbnm";
    let lc = c.to_ascii_lowercase();
    if let Some(col) = row0.chars().position(|x| x == lc) {
        return Some((0.0, col as f32));
    }
    if let Some(col) = row1.chars().position(|x| x == lc) {
        return Some((1.0, col as f32 + 0.3));
    }
    if let Some(col) = row2.chars().position(|x| x == lc) {
        return Some((2.0, col as f32 + 0.8));
    }
    None
}

fn qwerty_dist(a: char, b: char) -> f32 {
    if a == b {
        return 0.0;
    }
    match (qwerty_pos(a), qwerty_pos(b)) {
        (Some((r1, c1)), Some((r2, c2))) => ((r1 - r2).powi(2) + (c1 - c2).powi(2)).sqrt(),
        _ => 3.5,
    }
}

/// Distancia Damerau-Levenshtein <= 1 con coste continuo ponderado por QWERTY (`None` si distancia > 1).
pub(super) fn weighted_edit_cost(a: &str, b: &str) -> Option<f32> {
    if a == b {
        return Some(0.0);
    }
    let mut ac = ['\0'; 40];
    let mut bc = ['\0'; 40];
    let mut la = 0usize;
    for ch in a.chars() {
        if la >= ac.len() {
            return None;
        }
        ac[la] = ch;
        la += 1;
    }
    let mut lb = 0usize;
    for ch in b.chars() {
        if lb >= bc.len() {
            return None;
        }
        bc[lb] = ch;
        lb += 1;
    }
    if la.abs_diff(lb) > 1 {
        return None;
    }
    if la == lb {
        let mut i = 0;
        let mut cost: Option<f32> = None;
        while i < la {
            if ac[i] != bc[i] {
                if cost.is_some() {
                    return None;
                }
                if i + 1 < la && ac[i] == bc[i + 1] && ac[i + 1] == bc[i] {
                    // Transposición adyacente (`qeu` -> `que`, `teh` -> `the`): typo muy claro.
                    cost = Some(0.55);
                    i += 2;
                    continue;
                }
                let kd = qwerty_dist(ac[i], bc[i]);
                // Sustitución en tecla adyacente (`buts` -> `bugs`, `sifue` -> `sigue`) cuesta mucho menos.
                cost = Some(if kd <= 1.45 {
                    0.72
                } else if kd <= 2.2 {
                    1.15
                } else {
                    1.55
                });
            }
            i += 1;
        }
        cost
    } else {
        let (short, slen, long, llen) = if la < lb {
            (&ac, la, &bc, lb)
        } else {
            (&bc, lb, &ac, la)
        };
        let (mut si, mut li) = (0usize, 0usize);
        let mut skipped_idx: Option<usize> = None;
        while si < slen && li < llen {
            if short[si] == long[li] {
                si += 1;
                li += 1;
            } else if skipped_idx.is_none() {
                skipped_idx = Some(li);
                li += 1;
            } else {
                return None;
            }
        }
        let idx = skipped_idx.unwrap_or(llen.saturating_sub(1));
        // Letra duplicada accidental (`errror` -> `error`) o letra faltante interior (`necesto` -> `necesito`).
        let is_double = (idx > 0 && long[idx] == long[idx - 1])
            || (idx + 1 < llen && long[idx] == long[idx + 1]);
        Some(if is_double { 0.60 } else { 0.95 })
    }
}
