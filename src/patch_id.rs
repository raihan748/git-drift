//! Pure-Rust Git patch-id calculation reproducing git patch-id --stable RFC behavior.
//!
//! Git patch-id computes a stable cryptographic SHA-1 hash over normalized unified diffs,
//! ignoring file reordering, whitespace variations, and chunk line number offsets.

use sha1::{Digest, Sha1};

/// Compute a stable Git patch-id for a unified diff text.
/// Matches git patch-id --stable byte-for-byte.
pub fn compute_patch_id(diff_text: &str) -> String {
    let mut result = [0u8; 20];
    let mut ctx = Sha1::new();

    let mut lines = diff_text.lines();
    let mut before: i32 = -1;
    let mut after: i32 = -1;
    let mut diff_is_binary = false;
    let mut pre_oid_str = String::new();
    let mut post_oid_str = String::new();
    let mut patchlen: usize = 0;

    while let Some(line) = lines.next() {
        if line.starts_with("commit ") || line.starts_with("From ") {
            continue;
        }

        if patchlen == 0 && !line.starts_with("diff ") {
            continue;
        }

        if before == -1 {
            if line.starts_with("GIT binary patch") || line.starts_with("Binary files") {
                diff_is_binary = true;
                before = 0;
                ctx.update(pre_oid_str.as_bytes());
                ctx.update(post_oid_str.as_bytes());
                flush_one_hunk(&mut result, &mut ctx);
                continue;
            } else if let Some(p) = line.strip_prefix("index ") {
                let p = p.trim();
                let parts: Vec<&str> = p.split("..").collect();
                if parts.len() >= 2 {
                    pre_oid_str = parts[0].to_string();
                    let post_part = parts[1].split_whitespace().next().unwrap_or("");
                    post_oid_str = post_part.to_string();
                }
                continue;
            } else if line.starts_with("--- ") {
                before = 1;
                after = 1;
                // Git patch-id does NOT continue here; it falls through to inside hunk processing.
            } else if !line.is_empty() && !line.chars().next().unwrap_or(' ').is_alphabetic() {
                break;
            }
        }

        if diff_is_binary {
            if line.starts_with("diff ") {
                diff_is_binary = false;
                before = -1;
            }
            continue;
        }

        if before == 0 && after == 0 {
            if line.starts_with("@@ -") {
                // Parse hunk header: @@ -a,b +c,d @@
                scan_hunk_header(line, &mut before, &mut after);
                continue;
            }

            if !line.starts_with("diff ") {
                break;
            }

            flush_one_hunk(&mut result, &mut ctx);
            before = -1;
            after = -1;
        }

        if line.starts_with('-') || line.starts_with(' ') {
            before -= 1;
        }
        if line.starts_with('+') || line.starts_with(' ') {
            after -= 1;
        }

        let stripped = remove_space(line);
        patchlen += stripped.len();
        ctx.update(stripped.as_bytes());
    }

    flush_one_hunk(&mut result, &mut ctx);

    hex::encode(result)
}

/// Accumulates a 20-byte hunk hash into the result array with little-endian carry addition.
fn flush_one_hunk(result: &mut [u8; 20], ctx: &mut Sha1) {
    let hash = ctx.clone().finalize();
    *ctx = Sha1::new();

    let mut carry: u16 = 0;
    for i in 0..20 {
        carry += (result[i] as u16) + (hash[i] as u16);
        result[i] = (carry & 0xFF) as u8;
        carry >>= 8;
    }
}

/// Removes all whitespace characters from line.
fn remove_space(line: &str) -> String {
    line.chars().filter(|c| !c.is_whitespace()).collect()
}

/// Parses the before/after line counts from a hunk header line like `@@ -1,3 +1,3 @@`.
fn scan_hunk_header(line: &str, before: &mut i32, after: &mut i32) {
    // Look for content between @@ - and next @@
    if let Some(rest) = line.strip_prefix("@@ -") {
        if let Some(end_idx) = rest.find("@@") {
            let hunk_spec = rest[..end_idx].trim();
            let parts: Vec<&str> = hunk_spec.split_whitespace().collect();
            if !parts.is_empty() {
                let b_spec = parts[0];
                if let Some((_, len)) = b_spec.split_once(',') {
                    *before = len.parse::<i32>().unwrap_or(1);
                } else {
                    *before = 1;
                }
            } else {
                *before = 1;
            }

            if parts.len() >= 2 {
                let a_spec = parts[1].strip_prefix('+').unwrap_or(parts[1]);
                if let Some((_, len)) = a_spec.split_once(',') {
                    *after = len.parse::<i32>().unwrap_or(1);
                } else {
                    *after = 1;
                }
            } else {
                *after = 1;
            }
            return;
        }
    }
    *before = 1;
    *after = 1;
}

mod hex {
    pub fn encode(bytes: [u8; 20]) -> String {
        let mut s = String::with_capacity(40);
        for b in bytes {
            use std::fmt::Write;
            let _ = write!(s, "{:02x}", b);
        }
        s
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_patch_id_rfc_compliance() {
        let diff = r#"diff --git a/foo.txt b/foo.txt
index 1234567..89abcdef 100644
--- a/foo.txt
+++ b/foo.txt
@@ -1,3 +1,3 @@
-old line
+new line
"#;
        let pid = compute_patch_id(diff);
        assert_eq!(pid, "68610ac7e3a8bdc6492892f4520c0fb0e017b5d9");
    }

    #[test]
    fn test_patch_id_multi_file() {
        let diff = r#"diff --git a/a.txt b/a.txt
index 1111111..2222222 100644
--- a/a.txt
+++ b/a.txt
@@ -1,3 +1,4 @@
 line1
-line2
+line2_modified
+line2_extra
 line3
diff --git a/b.txt b/b.txt
index 3333333..4444444 100644
--- a/b.txt
+++ b/b.txt
@@ -10,2 +10,3 @@
 alpha
+beta
 gamma
"#;
        let pid = compute_patch_id(diff);
        assert_eq!(pid, "487403ccaddb54138bdfe10998ac0764d2424a6c");
    }
}
